#!/usr/bin/env python3
"""Import Hopper's library (MIT, https://github.com/hopper-rust/hopper) into the porter's data files.

    python tools/import_hopper.py <hopper checkout> <horizon-src>

Hopper maps "this Fabric/NeoForge/Minecraft thing" to "this Horizon thing" in ~1,500 TOML files. This script
converts them, keeping the provenance (`hopper:<path>` in a `source` column) and checking every Horizon name against
the Horizon checkout given (the user's fork), because Hopper targets upstream Horizon and Sunrise:

  docs/porting/java-map.hopper.tsv             verified call/type rows (loaded BEFORE java-map.tsv: our rows win)
  docs/porting/java-map.hopper.unverified.tsv  hints only (name not found, or arguments not checkable)
  docs/porting/mixin-map.tsv                   Mixin target (class, method) -> hook, loaded by src/extras.rs
  docs/porting/event-map.tsv                   Fabric event field / NeoForge event class -> hook (translator, hook notes)
  docs/porting/hopper-config-gui.md            config / gui / keys / types entries as cookbook rows
  docs/porting/wanted-apis.md                  ranked Horizon gap list (missing/ and the survey's most wanted)
  docs/porting/hopper-import.txt               counts of the last run

The library is treated as data. Run again after updating the checkout; the outputs are overwritten.
"""
import collections
import glob
import os
import re
import sys
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "docs", "porting")


def read(p):
    with open(p, encoding="utf-8", errors="replace") as f:
        return f.read()


def clean(s):
    return re.sub(r"\s+", " ", str(s or "")).strip()


# ---------------------------------------------------------------- the Horizon checkout


def split_params(text):
    out, depth, cur = [], 0, ""
    for ch in text:
        if ch in "<([":
            depth += 1
        elif ch in ">)]":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


class Horizon:
    """Hooks, host/Part functions (with their parameters) and types of a Horizon checkout."""

    def __init__(self, src):
        self.src = src
        vocab = os.path.join(src, "crates", "horizon-mod-vocab", "src")
        if not os.path.isdir(vocab):
            sys.exit(f"{src} is not a Horizon checkout (no crates/horizon-mod-vocab/src)")
        self.hooks = set()
        self.fns = collections.defaultdict(list)  # name -> [(owner, [(pname, ptype)], host_param?)]
        self.types = set()
        files = []
        for root, _, names in os.walk(vocab):
            files += [os.path.join(root, n) for n in names if n.endswith(".rs")]
        for crate in ("horizon-mod-api", "horizon-core"):
            for root, _, names in os.walk(os.path.join(src, "crates", crate, "src")):
                files += [os.path.join(root, n) for n in names if n.endswith(".rs")]
        build = os.path.join(src, "target", "debug", "build")
        for stem in ("mod_api_generated.rs", "mod_api_generated_host.rs"):
            cands = glob.glob(os.path.join(build, "horizon-mod-vocab-*", "out", stem)) + glob.glob(os.path.join(build, "horizon-mod-vocab", "*", "out", stem))
            if cands:
                files.append(max(cands, key=os.path.getmtime))
        for f in files:
            text = re.sub(r"\s+", " ", re.sub(r"//[^\n]*", "", read(f)))
            for m in re.finditer(r"#\[hook\(.*?\)\] (?:pub )?fn (\w+)", text):
                self.hooks.add(m.group(1))
            for m in re.finditer(r"\b(?:struct|enum|trait|type|union) (\w+)", text):
                self.types.add(m.group(1))
            headers = [(m.start(), m.group(1)) for m in re.finditer(r"\b(?:impl(?: <[^>]*>)?(?: [\w:<>, ']+ for)? |trait )(\w+)", text)]
            for m in re.finditer(r"\bfn (\w+) ?(?:<[^>(]*>)? ?\(", text):
                i, depth = m.end(), 1
                while i < len(text) and depth:
                    depth += {"(": 1, ")": -1}.get(text[i], 0)
                    i += 1
                params = split_params(text[m.end():i - 1])
                owner = ""
                for pos, name in headers:
                    if pos < m.start():
                        owner = name
                    else:
                        break
                ps, host = [], False
                for p in params:
                    if re.match(r"&?\s*(mut )?self\b", p) or p.startswith("mut self"):
                        continue
                    n, _, t = p.partition(":")
                    n, t = n.strip().removeprefix("mut ").strip(), t.strip()
                    if n in ("host", "level") and "Host" in t or "Host" in t and n == "host":
                        host = True
                    else:
                        ps.append((n, t))
                self.fns[m.group(1)].append((owner, ps, host))
        for line in read(os.path.join(HERE, "..", "src", "hooks.tsv")).splitlines():
            if line and not line.startswith("#"):
                self.hooks.add(line.split("\t")[1])

    def fn(self, name, owner=None):
        rows = self.fns.get(name, [])
        if owner:
            rows = [r for r in rows if r[0] == owner] or []
        return rows[0] if rows else None


# ---------------------------------------------------------------- our own tables


def our_rows():
    rows = {}
    for line in read(os.path.join(OUT, "java-map.tsv")).splitlines():
        if not line or line.startswith("#"):
            continue
        f = line.split("\t") + [""] * 7
        rows[(f[0], f[1], f[2], f[3])] = f[4]
    return rows


def simple(cls):
    return cls.rsplit(".", 1)[-1].rsplit("$", 1)[-1]


def nested(cls):
    """`a.b.Outer$Inner` -> `Outer.Inner`."""
    return cls.rsplit(".", 1)[-1].replace("$", ".")


def keys_of(entry):
    """(class, member) pairs the entry answers for: its own and each Yarn alias."""
    f = entry["from"]
    out = [(f["class"], f.get("member"))]
    for a in f.get("aliases", []):
        c, _, m = a.partition("#")
        out.append((c, m or (f.get("member") if False else None)))
    return out


def ref_matches(ref_type, owner):
    base = ref_type.replace("&", "").replace("mut", "").strip()
    if not base.endswith("Ref"):
        return False
    base = base[:-3].lower()
    o = owner.lower()
    return base in o or (base == "living" and "living" in o)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    hop, hz = sys.argv[1], sys.argv[2]
    H = Horizon(hz)
    lib = os.path.join(hop, "library")
    entries = []
    for f in sorted(glob.glob(os.path.join(lib, "**", "*.toml"), recursive=True)):
        rel = os.path.relpath(f, hop).replace("\\", "/")
        with open(f, "rb") as fh:
            e = tomllib.load(fh)
        e["_path"] = rel
        e["_area"] = rel.split("/")[1]
        e["_gen"] = e["_area"] == "generated"
        entries.append(e)
    ours = our_rows()
    ours_text = "\n".join(ours.values()) + read(os.path.join(HERE, "api-map-hand.md"))
    ours_by_name = collections.defaultdict(list)
    for (k, o, n, a), t in ours.items():
        ours_by_name[(o, n)].append((a, t))

    st = collections.Counter()
    verified, hints, mixins, events, notes_md, conflicts = {}, {}, {}, {}, collections.defaultdict(list), []
    seen_rows = {}

    def target_of(e):
        for k in ("hook", "host", "api", "rust", "missing"):
            if e["to"].get(k):
                return k, e["to"][k]
        return None, None

    for e in entries:
        kind, tgt = target_of(e)
        st["entries"] += 1
        st[f"area:{e['_area']}"] += 1
        info = e["info"]
        src = "hopper:" + e["_path"]
        note = clean(info.get("notes"))
        if kind is None:
            continue
        if e["_gen"]:
            # skip what our api-map / java-map already covers
            name = re.split(r"::|\.", tgt)[-1]
            cov = bool(name) and (f".{name}(" in ours_text or f"host.{name}" in ours_text or f"`{name}`" in ours_text or tgt in ours_text)
            if cov or any((simple(c), m) in ours_by_name for c, m in keys_of(e) if m):
                st["generated_covered"] += 1
                continue
            st["generated_new"] += 1
        loader = e["from"]["loader"]
        cls, member = e["from"]["class"], e["from"].get("member")
        # ---- hooks: events and mixin targets
        if kind == "hook":
            ok = tgt in H.hooks
            st["hook_verified" if ok else "hook_unverified"] += 1
            for c, m in keys_of(e):
                if m is None and loader == "neoforge" or (m and m.isupper()):
                    events.setdefault((loader, nested(c), m or ""), (tgt, info["status"], note, src, ok))
                elif m:
                    mixins.setdefault((simple(c), "new" if m == "<init>" else m), (tgt, info["status"], note, src, ok))
                elif e["_area"] in ("types", "gui"):
                    notes_md[e["_area"]].append((nested(c), "", f"hook `{tgt}`" + ("" if ok else " (not in the fork)"), note, src))
                else:
                    events.setdefault((loader, nested(c), ""), (tgt, info["status"], note, src, ok))
            # a call row as a hint, so a todo says which hook the Java belongs to
            for c, m in keys_of(e):
                if m and not m.isupper():
                    hints.setdefault((simple(c), "new" if m == "<init>" else m, ""), (f"todo!(\"belongs in hook {tgt}\")", f"hook `{tgt}`{'' if ok else ' (NOT in the fork)'}: {note}", src))
            continue
        if kind == "missing":
            st["missing"] += 1
            continue
        # ---- areas that become cookbook rows
        if e["_area"] in ("config", "gui", "keys") or (e["_area"] == "types" and kind in ("rust",)):
            ok = None
            if kind in ("host", "api"):
                last = re.split(r"::|\.", tgt)[-1]
                ok = last in H.fns or last in H.types
            notes_md[e["_area"]].append((nested(cls), member or "", f"{kind} `{tgt}`" + ("" if ok in (None, True) else " (name not in the fork)"), note, src))
            st[f"cookbook_{e['_area']}"] += 1
            if e["_area"] != "types":
                continue
            continue
        # ---- calls and types
        for c, m in keys_of(e):
            owner = simple(c)
            if m is None:
                # whole class: a type row when it names a mod_api type that exists
                if kind == "api" and re.fullmatch(r"(?:mod_api::)?(?:\w+::)*[A-Z]\w*", tgt) and tgt.split("::")[-1] in H.types and ("type", owner, "", "") not in ours:
                    tpl = tgt if tgt.startswith("mod_api::") else "mod_api::" + tgt.split("::")[-1]
                    if tgt.count("::") >= 1 and not tgt.startswith("mod_api::"):
                        tpl = "mod_api::" + tgt.split("::")[-1]
                    verified.setdefault(("type", owner, "", ""), (tpl, "", note, src))
                    st["type_rows"] += 1
                else:
                    notes_md["types"].append((nested(c), "", f"{kind} `{tgt}`", note, src))
                continue
            name = "new" if m == "<init>" else m
            hit = None
            if kind == "host":
                fnname = tgt.split(".", 1)[1] if "." in tgt else tgt
                if tgt.startswith("host."):
                    hit = ("host", fnname, H.fn(fnname))
                else:
                    hit = ("other", fnname.split("::")[-1], H.fn(fnname.split("::")[-1]))
            elif kind == "api":
                parts = tgt.split("::")
                if len(parts) >= 2 and parts[-1][:1].islower():
                    hit = ("method", parts[-1], H.fn(parts[-1], parts[-2]) or H.fn(parts[-1]), parts[-2])
                elif parts[-1][:1].islower():
                    hit = ("other", parts[-1], H.fn(parts[-1]))
                else:
                    hit = ("type", parts[-1], parts[-1] in H.types)
            elif kind == "rust":
                hits = None
            row = None
            if hit and hit[0] in ("host", "method") and hit[2]:
                owner_ty, ps, hosted = hit[2]
                recv = bool(ps) and ref_matches(ps[0][1], owner)
                if hit[0] == "host":
                    args = ["$0" if i == 0 and recv else f"${i + (0 if recv else 1)}" for i, _ in enumerate(ps)]
                    tpl = f"host.{hit[1]}({', '.join(args)})"
                else:
                    # `Type::method`: Java receiver is the Ref
                    tref = hit[3]
                    recv_ok = tref.endswith("Ref") and ref_matches(tref, owner)
                    args = (["host"] if hosted else []) + [f"${i + 1}" for i in range(len(ps))]
                    tpl = f"$0.{hit[1]}({', '.join(args)})"
                    recv = recv_ok
                    ps = [(None, None)] + ps if True else ps
                    # arity counts Java arguments: the receiver is not one
                    ps = ps[1:]
                if hit[0] == "host":
                    arity = len(ps) - (1 if recv else 0)
                else:
                    arity = len(ps)
                if recv:
                    ret = ""
                    n2 = note
                    row = ("call", owner, name, str(arity), tpl, ret, n2, src)
                    st["call_verified"] += 1
                else:
                    ahint = ", ".join(f"{p[0]}: {p[1]}" for p in ps if p[0])
                    row = None
                    hints.setdefault((owner, name, str(len(ps))), (tpl.replace("$0", "$0"), f"name found in the fork, receiver or arguments unchecked ({ahint}); {note}", src))
                    st["call_hint_args"] += 1
            elif hit and hit[0] == "other" and hit[2]:
                hints.setdefault((owner, name, ""), (f"todo!(\"{tgt}\")", f"name found in the fork; {note}", src))
                st["call_hint_name"] += 1
            elif hit and hit[0] == "type" and hit[2]:
                hints.setdefault((owner, name, ""), (f"todo!(\"{tgt}\")", f"type `{tgt}` found in the fork; {note}", src))
                st["call_hint_name"] += 1
            else:
                hints.setdefault((owner, name, ""), (f"todo!(\"{tgt}\")", f"NOT FOUND in the fork: `{tgt}`; {note}", src))
                st["call_unverified"] += 1
            if kind == "rust":
                hints.setdefault((owner, name, ""), (f"todo!(\"plain Rust: {tgt}\")", f"plain Rust ({tgt}); {note}", src))
                st["call_hint_name"] += 1
            if row:
                key = ("call", row[1], row[2], row[3])
                clash = ours_by_name.get((row[1], row[2]), [])
                mine = [t for a, t in clash if a in (row[3], "")] or ([] if not clash else [])
                if clash and any(a in (row[3], "") for a, _ in clash) or ("call", row[1], row[2], row[3]) in ours:
                    st["conflict"] += 1
                    conflicts.append((f"{row[1]}.{row[2]}/{row[3]}", (mine or [t for _, t in clash])[0], row[4], src))
                    continue
                if key in verified:
                    st["duplicate"] += 1
                    continue
                verified[key] = (row[4], row[5], row[6], row[7])

    # --------------------------------------------------------------- write
    os.makedirs(OUT, exist_ok=True)
    hdr = "# Imported from Hopper (MIT, https://github.com/hopper-rust/hopper) by tools/import_hopper.py. See THIRD-PARTY-NOTICES.md. Do not edit by hand.\n"
    cols = "# kind\towner\tname\tarity\ttemplate\tret\tnote\tsource\n"
    with open(os.path.join(OUT, "java-map.hopper.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(hdr + "# Verified against the Horizon checkout the importer was given (name and signature); loaded before java-map.tsv, so our rows win.\n" + cols)
        for (k, o, n, a), (tpl, ret, note, src) in sorted(verified.items()):
            if k == "type":
                f.write(f"type\t{o}\t\t\t{tpl}\t\t{note[:160]}\t{src}\n")
            else:
                f.write(f"call\t{o}\t{n}\t{a}\t{tpl}\t{ret}\t{note[:200]}\t{src}\n")
    with open(os.path.join(OUT, "java-map.hopper.unverified.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(hdr + "# Hints only (never applied): the name or its arguments could not be checked against the fork. Same columns; see java-map.unverified.tsv.\n" + cols)
        for (o, n, a), (tpl, note, src) in sorted(hints.items()):
            f.write(f"call\t{o}\t{n}\t{a}\t{tpl}\t\t{note[:240]}\t{src}\n")
    with open(os.path.join(OUT, "mixin-map.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(hdr + "# Mixin target class (simple name) and method -> Horizon hook. Loaded by src/extras.rs after the built-in table. `new` is a constructor.\n# class\tmethod\thook\tstatus\tnote\tsource\n")
        for (c, m), (hk, s, note, src, ok) in sorted(mixins.items()):
            if ok:
                f.write(f"{c}\t{m}\t{hk}\t{s}\t{note[:200]}\t{src}\n")
    with open(os.path.join(OUT, "event-map.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(hdr + "# Fabric event field (`ClientTickEvents` + `END_CLIENT_TICK`) or NeoForge event class (`ClientTickEvent.Post`, empty member) -> Horizon hook. Loaded by src/hooks.rs.\n# loader\tclass\tmember\thook\tstatus\tnote\tsource\n")
        for (ld, c, m), (hk, s, note, src, ok) in sorted(events.items()):
            if ok:
                f.write(f"{ld}\t{c}\t{m}\t{hk}\t{s}\t{note[:200]}\t{src}\n")
    n_mix = sum(1 for v in mixins.values() if v[4])
    n_ev = sum(1 for v in events.values() if v[4])
    unver_hooks = sorted({v[0] for v in list(mixins.values()) + list(events.values()) if not v[4]})

    with open(os.path.join(OUT, "hopper-config-gui.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# Config, GUI, key and type mappings (from Hopper)\n\nImported by `tools/import_hopper.py` from [Hopper](https://github.com/hopper-rust/hopper) (MIT, see THIRD-PARTY-NOTICES.md); do not edit by hand. "
                "For the content and client roles: what a Fabric/NeoForge config, widget, key or basic type becomes in Horizon. The target names were checked against the Horizon checkout the importer ran on; `(name not in the fork)` marks the ones that were not. Provenance is the last column.\n")
        for area, title in (("config", "Config screens (Cloth Config, YACL, ModMenu, NeoForge config)"), ("gui", "Screen widgets"), ("keys", "Key bindings"), ("types", "Basic types and class-level mappings")):
            f.write(f"\n## {title}\n\n| Java | member | Horizon | note | source |\n|---|---|---|---|---|\n")
            seen = set()
            for c, m, t, note, src in sorted(notes_md[area]):
                if (c, m, src) in seen:
                    continue
                seen.add((c, m, src))
                f.write(f"| `{c}` | {('`'+m+'`') if m else ''} | {t.replace('|', '/')} | {note.replace('|', '/')} | {src} |\n")

    # ---- wanted APIs
    miss = []
    for e in entries:
        k, t = target_of(e)
        if k == "missing":
            miss.append(e)
    surv = read(os.path.join(hop, "survey", "README.md")) if os.path.isfile(os.path.join(hop, "survey", "README.md")) else ""
    wanted_lib = {}
    sec = re.search(r"## Mapped, but no Horizon API yet\n(.*?)\n## ", surv, re.S)
    for m in re.finditer(r"\| `([^`]+)` \| (\d+) \|", sec.group(1) if sec else ""):
        wanted_lib[m.group(1)] = int(m.group(2))
    with open(os.path.join(OUT, "wanted-apis.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# Wanted Horizon APIs (gap list, ranked)\n\nBuilt by `tools/import_hopper.py` from Hopper's `missing/` entries and survey ([Hopper](https://github.com/hopper-rust/hopper), MIT). "
                "Ranked by how many of the 100 most downloaded Fabric/NeoForge client mods (Modrinth, 26.x) Hopper's survey found needing them; use it to pick what `gap-reporter` writes first. "
                "Hopper targets upstream Horizon and Sunrise: `fork` says whether the Sunrise name it cites exists in the fork.\n\n")
        f.write("## Mapped, but no Horizon API\n\n| mods | entry | what | Sunrise has | in the fork | notes | source |\n|---|---|---|---|---|---|---|\n")
        rows = []
        for e in entries:
            k, t = target_of(e)
            if k != "missing" and not wanted_lib.get(e["_path"][len("library/"):-5]):
                continue
            eid = e["_path"][len("library/"):-5]
            sun = e.get("sunrise", {})
            sname = sun.get("host") or sun.get("api") or sun.get("hook") or ""
            infork = ""
            if sname:
                last = re.split(r"::|\.", sname)[-1]
                infork = "yes" if last in H.fns or last in H.hooks or last in H.types else "no"
            rows.append((-wanted_lib.get(eid, 0), eid, e, sname, infork))
        for neg, eid, e, sname, infork in sorted(rows, key=lambda r: (r[0], r[1])):
            c = nested(e["from"]["class"]) + ("." + e["from"]["member"] if e["from"].get("member") else "")
            f.write(f"| {-neg or ''} | `{eid}` | `{c}` | {('`'+sname+'`') if sname else ''} | {infork} | {clean(e['info'].get('notes')).replace('|', '/')[:220]} | hopper:{e['_path']} |\n")
        # survey tables
        mine_owner = collections.Counter(o for (_, o, _, _) in ours)
        sec = re.search(r"## Unknown Minecraft, Fabric and NeoForge classes\n.*?\n\n\| Class.*?\n\|[-| ]+\|\n(.*?)\n\n## ", surv, re.S)
        f.write("\n## Classes the surveyed mods use that Hopper does not know\n\nBy number of mods. `our rows` is how many `java-map.tsv` rows the porter has for that class (0 means our translator has nothing either).\n\n| mods | class | members used most | our rows |\n|---|---|---|---|\n")
        for line in (sec.group(1) if sec else "").splitlines():
            m = re.match(r"\| `([^`]+)` \| (\d+) \| (.*) \|$", line)
            if m:
                f.write(f"| {m.group(2)} | `{m.group(1)}` | {m.group(3)} | {mine_owner.get(simple(m.group(1)), 0)} |\n")
        sec = re.search(r"## Unknown mixin targets\n\n\| Target \| Mods \|\n\|[-| ]+\|\n(.*?)\n\n## ", surv, re.S)
        f.write("\n## Mixin targets with no mapping\n\n| mods | target |\n|---|---|\n")
        for line in (sec.group(1) if sec else "").splitlines():
            m = re.match(r"\| `([^`]+)` \| (\d+) \|$", line)
            if m:
                f.write(f"| {m.group(2)} | `{m.group(1)}` |\n")
        sec = re.search(r"## Library mods the ports would depend on\n\n.*?\n\|[-| ]+\|\n(.*?)\n\n## ", surv, re.S)
        f.write("\n## Library mods ports would depend on\n\n| mods | class |\n|---|---|\n")
        for line in (sec.group(1) if sec else "").splitlines():
            m = re.match(r"\| `([^`]+)` \| (\d+) \|$", line)
            if m:
                f.write(f"| {m.group(2)} | `{m.group(1)}` |\n")

    n_ver = sum(1 for k in verified if k[0] == "call")
    summary = [
        f"entries read: {st['entries']}",
        *[f"  {k}: {v}" for k, v in sorted(st.items()) if k.startswith("area:")],
        f"generated entries already covered by our tables (skipped): {st['generated_covered']}; new: {st['generated_new']}",
        f"call rows verified (java-map.hopper.tsv): {n_ver}; type rows verified: {st['type_rows']}",
        f"call hints, name found but arguments/receiver unchecked: {st['call_hint_args']}; name/type found, template is a todo: {st['call_hint_name']}; NOT found in the fork: {st['call_unverified']}",
        f"hook entries: verified {st['hook_verified']}, not in the fork {st['hook_unverified']} ({', '.join(unver_hooks[:12])}{'...' if len(unver_hooks) > 12 else ''})",
        f"mixin-map.tsv rows: {n_mix}; event-map.tsv rows: {n_ev}",
        f"missing entries: {st['missing']}",
        f"conflicts with our rows (ours kept): {st['conflict']}; duplicates inside Hopper: {st['duplicate']}",
        "conflict sample:",
        *[f"  {k}\n    ours:   {a}\n    hopper: {b}   [{s}]" for k, a, b, s in conflicts[:12]],
    ]
    text = "\n".join(summary) + "\n"
    with open(os.path.join(OUT, "hopper-import.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(text)


if __name__ == "__main__":
    main()

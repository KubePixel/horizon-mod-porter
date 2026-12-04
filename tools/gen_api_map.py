#!/usr/bin/env python3
"""Regenerate docs/porting/api-map.md and docs/porting/host-methods.md from a Horizon checkout.

    python tools/gen_api_map.py [path/to/horizon-src]      # default: $HORIZON_SRC, ../horizon-src, E:/Horizon/horizon-src

Reads, never copies Java: the `#[hook(... neoforge = "...")]` labels of
crates/horizon-mod-vocab/src/hooks/*.rs, docs/design/mod-api/neoforge-extensions.md (the verdict tables),
docs/neoforge-events-coverage.md, and the `*Host` traits of crates/horizon-mod-vocab/src/host/*.rs.
The hand-written part (common vanilla calls) is tools/api-map-hand.md, inlined at the top.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "docs", "porting")


def find_src():
    cands = [sys.argv[1] if len(sys.argv) > 1 else None, os.environ.get("HORIZON_SRC"),
             os.path.join(HERE, "..", "..", "horizon-src"), "E:/Horizon/horizon-src"]
    for c in cands:
        if c and os.path.isdir(os.path.join(c, "crates", "horizon-mod-vocab")):
            return os.path.abspath(c)
    sys.exit("pass the path of a Horizon checkout (horizon-src)")


def read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def first_sentence(doc):
    text = " ".join(l.strip().lstrip("/").strip() for l in doc.strip().splitlines())
    text = re.sub(r"\s+", " ", text).replace("|", "\\|")
    m = re.match(r"(.{20,220}?[.:])(\s|$)", text)
    return (m.group(1) if m else text[:220]).strip()


def hooks(src):
    """[(neoforge label, fn, side, scope, summary)]"""
    out = []
    d = os.path.join(src, "crates", "horizon-mod-vocab", "src", "hooks")
    pat = re.compile(r"((?:[ \t]*///[^\n]*\n)*)[ \t]*#\[hook\((.*?)\)\]\s*fn (\w+)", re.S)
    for name in sorted(os.listdir(d)):
        if not name.endswith(".rs"):
            continue
        for doc, attr, fn in pat.findall(read(os.path.join(d, name))):
            def get(k):
                m = re.search(rf'\b{k}\s*=\s*"([^"]*)"', attr)
                return m.group(1) if m else ""
            fab = re.search(r"fabric\s*=\s*\[(.*?)\]", attr, re.S)
            out.append({"nf": get("neoforge"), "fabric": re.findall(r'"([^"]*)"', fab.group(1)) if fab else [],
                        "fn": fn, "side": get("side"), "scope": get("scope"), "doc": first_sentence(doc)})
    return out


def extension_rows(src):
    """[(interface, method, verdict, horizon)] from the verdict tables."""
    rows, iface = [], ""
    for line in read(os.path.join(src, "docs", "design", "mod-api", "neoforge-extensions.md")).splitlines():
        h = re.match(r"## `?([A-Za-z]+)`?\s*$", line)
        if h:
            iface = h.group(1)
            continue
        if not line.startswith("| `"):
            continue
        cells = [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]
        if len(cells) < 3 or cells[1] not in ("Covered", "Partial", "Missing", "n/a"):
            continue
        rows.append((iface, cells[0].strip("`"), cells[1], cells[2]))
    return rows


def event_rows(src):
    rows = []
    for line in read(os.path.join(src, "docs", "neoforge-events-coverage.md")).splitlines():
        m = re.match(r"\| `([^`]+)` \| ([^|]+) \| (.*) \|\s*$", line)
        if m:
            rows.append((m.group(1), m.group(2).strip(), m.group(3).strip()))
    return rows


def host_methods(src):
    """{area: [(fn, side, summary)]} for the Host traits both sides' mods call (not the handle backends)."""
    d = os.path.join(src, "crates", "horizon-mod-vocab", "src", "host")
    res = {}
    for name in sorted(os.listdir(d)):
        if not name.endswith(".rs"):
            continue
        text = read(os.path.join(d, name))
        # only traits that are not `*Backend`
        for tm in re.finditer(r"pub trait (\w+)[^{]*\{(.*?)\n\}\n", text, re.S):
            if tm.group(1).endswith("Backend"):
                continue
            body = tm.group(2)
            for m in re.finditer(r"((?:[ \t]*///[^\n]*\n)+)(?:[ \t]*#\[[^\n]*\n)*[ \t]*fn (\w+)", body):
                doc = m.group(1)
                side = re.match(r"\s*///\s*Side:\s*(\w+)", doc)
                doc_lines = [l for l in doc.splitlines() if not re.match(r"\s*///\s*Side:", l)]
                res.setdefault(name[:-3], []).append((m.group(2), side.group(1) if side else "", first_sentence("\n".join(doc_lines))))
    return res


def rev_of(src):
    try:
        return subprocess.check_output(["git", "-C", src, "rev-parse", "--short=40", "HEAD"], text=True,
                                       stderr=subprocess.DEVNULL).strip()
    except Exception:
        return "unknown"


def main():
    src = find_src()
    rev = rev_of(src)
    hs, ext, ev, host = hooks(src), extension_rows(src), event_rows(src), host_methods(src)
    os.makedirs(OUT, exist_ok=True)
    hand = read(os.path.join(HERE, "api-map-hand.md")).rstrip() + "\n"

    L = []
    L.append("# API map: Java (NeoForge 26.3 and vanilla) to Horizon\n")
    L.append(f"The generated parts (sections 2 to 4) come from Horizon `{rev}` by `python tools/gen_api_map.py <horizon-src>`; "
             "do not edit them by hand. Section 1 is hand-written (`tools/api-map-hand.md`). Names only: no Java code is "
             "reproduced. To look something up fast: `grep -n \"Block.animateTick\" docs/porting/api-map.md`.\n")
    L.append("How to read a row: a **hook** is a method of `mod_api::Hooks` (global, every mod hears it and filters); a "
             "**Part method** (scope `block`, `item`, `block_entity`, `menu`, `entity`...) runs only for the objects the mod "
             "attached its Part to in `register`. **side** is where it runs (`server`, `client`, `both`). Host methods are in "
             "[host-methods.md](host-methods.md). Details of any hook: `crates/horizon-mod-vocab/src/hooks/<fn>.rs` in Horizon.\n")
    L.append("## 1. Common vanilla calls the ports needed\n")
    L.append(hand)

    L.append("\n## 2. NeoForge event or method label to Horizon hook\n")
    L.append(f"{len(hs)} hooks. The label is what the hook's `neoforge =` says it answers (several labels = one hook answers all).\n")
    L.append("| NeoForge | Horizon hook | Side | Scope | When / what |\n|---|---|---|---|---|")
    rows = []
    for h in hs:
        labels = [x.strip() for x in h["nf"].split(",") if x.strip()] or [""]
        for lab in labels:
            rows.append((lab.lower(), lab, h))
    for _, lab, h in sorted(rows, key=lambda r: (r[0] == "", r[0], r[2]["fn"])):
        scope = h["scope"] or "global"
        L.append(f"| {('`' + lab + '`') if lab else '(Horizon only)'} | `{h['fn']}` | {h['side']} | {scope} | {h['doc']} |")

    L.append("\n## 3. NeoForge extension methods (`IBlockExtension`, `IItemExtension`...)\n")
    L.append("Verdict: **Covered** (a Part method, hook or data field answers it), **Partial** (close, but object, moment or "
             "arguments differ: read the notes in `docs/design/mod-api/neoforge-extensions.md`), **Missing** (a gap: write GAPS.md), "
             "**n/a** (the architecture removes the need).\n")
    cur = None
    for iface, method, verdict, how in ext:
        if iface != cur:
            cur = iface
            L.append(f"\n### `{iface}`\n\n| Method | Verdict | Horizon |\n|---|---|---|")
        L.append(f"| `{method}` | {verdict} | {how.replace(chr(10), ' ')[:200]} |")

    L.append("\n## 4. NeoForge events and their Horizon answer\n")
    L.append("| Event | Status | Horizon |\n|---|---|---|")
    for e, st, hz in ev:
        L.append(f"| `{e}` | {st} | {hz[:240]} |")
    text = "\n".join(L) + "\n"
    with open(os.path.join(OUT, "api-map.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)

    H = ["# Horizon host methods\n",
         f"Generated from Horizon `{rev}` by `python tools/gen_api_map.py`; do not edit. Every method of the `Host` traits a mod "
         "can call, by area (file of `crates/horizon-mod-vocab/src/host/`). `side` is where it works (`both`, `server`, "
         "`client`). Reach them through the `host` argument of a hook (`ServerHost`, `ClientHost`, `Host`). Full signatures: "
         "`grep -n \"fn <name>\" crates/horizon-mod-vocab/src/host/<area>.rs`.\n"]
    for area, ms in host.items():
        H.append(f"\n## {area}\n\n| Method | Side | What |\n|---|---|---|")
        for fn, side, doc in ms:
            H.append(f"| `{fn}` | {side} | {doc} |")
    with open(os.path.join(OUT, "host-methods.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(H) + "\n")
    print(f"api-map.md: {len(hs)} hooks, {len(ext)} extension rows, {len(ev)} events; "
          f"host-methods.md: {sum(len(v) for v in host.values())} methods (Horizon {rev})")


if __name__ == "__main__":
    main()

"""Import the Mixin routes users shared (open issues labelled mixin-share) into docs/porting/mixin-shared.tsv.

    python tools/import_mixin_shares.py [--repo KubePixel/horizon-mod-porter]

Needs the GitHub CLI signed in. Rows are validated (vanilla names, a known status, no local paths, short
notes) and stay unverified: the porter offers them after the checked table. A maintainer confirms a row
with REA and moves it into the fork's docs/mod-api/mixin-targets.tsv, then closes the issue. Issues are
never closed or edited here.
"""
import json, re, subprocess, sys
from pathlib import Path

SHARED = Path(__file__).resolve().parent.parent / "docs/porting/mixin-shared.tsv"
COLUMNS = ["rank", "class", "member", "mods_using", "kinds", "status", "horizon", "selector", "evidence", "notes"]
STATUSES = {"hook", "host", "native", "n/a", "gap", "gap?"}
CLASS = re.compile(r"^(net/minecraft|com/mojang)/[\w/$]+$")
MEMBER = re.compile(r"^([\w$<>]+|\*)$")
PRIVATE = re.compile(r"[A-Za-z]:[\\/]|/home/|/Users/|\\Users\\|~/")


def rows_of(body):
    block = re.search(r"```tsv\n(.*?)```", body or "", re.S)
    if not block:
        return []
    lines = [l for l in block.group(1).splitlines() if l.strip()]
    if not lines or lines[0].split("\t") != COLUMNS:
        return []
    return [l.split("\t") for l in lines[1:]]


def valid(f):
    if len(f) != len(COLUMNS):
        return False
    _, cls, member, _, _, status, horizon, _, _, notes = f
    hooks_ok = status != "hook" or re.fullmatch(r"[\w, ]+", horizon)
    return bool(CLASS.match(cls) and MEMBER.match(member) and status in STATUSES and hooks_ok
                and len(notes) <= 520 and not any(PRIVATE.search(v) for v in f))


def main():
    repo = sys.argv[sys.argv.index("--repo") + 1] if "--repo" in sys.argv else "KubePixel/horizon-mod-porter"
    issues = json.loads(subprocess.check_output(
        ["gh", "issue", "list", "--repo", repo, "--label", "mixin-share", "--state", "open",
         "--limit", "500", "--json", "number,body"], text=True))
    text = SHARED.read_text(encoding="utf-8")
    header = [l for l in text.splitlines() if l.startswith("#") or l.startswith("issue\t")]
    have = {tuple(l.split("\t")) for l in text.splitlines() if l and not l.startswith("#") and not l.startswith("issue\t")}
    added = refused = 0
    for issue in sorted(issues, key=lambda i: i["number"]):
        for f in rows_of(issue["body"]):
            if not valid(f):
                refused += 1
                continue
            row = (str(issue["number"]), *[v.strip() for v in f])
            if row not in have:
                have.add(row)
                added += 1
    body = sorted(have, key=lambda r: (r[2], r[3], int(r[0])))
    SHARED.write_text("\n".join(header + ["\t".join(r) for r in body]) + "\n", encoding="utf-8")
    print(f"{len(issues)} issues: {added} rows added, {refused} refused, {len(body)} shared rows in {SHARED.name}")


if __name__ == "__main__":
    main()

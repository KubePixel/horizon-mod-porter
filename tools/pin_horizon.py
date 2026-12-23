#!/usr/bin/env python3
"""Moves the porter to the commit a Horizon checkout is at: the pin, the hook catalog, the API map, and the tables
copied from the fork with the Mixin names made from them.

    python tools/pin_horizon.py [path/to/horizon-src]      # default ../horizon-src

The commit must be pushed and the checkout clean. Builds go to CARGO_TARGET_DIR. Run the tests after it.
"""
import glob
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
VERSIONS = "1.20.1,1.20.4,1.20.6,1.21,1.21.1,1.21.3,1.21.4,1.21.5,1.21.8,1.21.11,26.x"


def out(*cmd, cwd):
    return subprocess.run(cmd, cwd=cwd, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def main():
    src = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "horizon-src"))
    if out("git", "status", "--porcelain", "--untracked-files=no", cwd=src).strip():
        sys.exit(f"{src} has uncommitted changes")
    rev = out("git", "rev-parse", "HEAD", cwd=src).strip()

    # The build script's output, by the path cargo itself reports: the target folder may hold other checkouts' too.
    messages = out("cargo", "check", "-q", "-p", "horizon-mod-vocab", "--message-format=json", cwd=src)
    dirs = [m for l in messages.splitlines() if "build-script-executed" in l and "horizon-mod-vocab" in l
            for m in re.findall(r'"out_dir":"([^"]+)"', l)]
    hooks = [f for d in dirs for f in glob.glob(os.path.join(glob.escape(d.replace("\\\\", "\\")), "mod_api_generated.rs"))]
    if len(hooks) != 1:
        sys.exit(f"expected one mod_api_generated.rs, found {hooks}")

    old = open(os.path.join(HERE, "src/horizon_rev.txt"), encoding="utf-8").read().strip()
    for name in ("src/horizon_rev.txt", "Cargo.toml"):
        path = os.path.join(HERE, name)
        with open(path, encoding="utf-8", newline="") as f:
            text = f.read()
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(text.replace(old, rev))
    for table in ("mod-api/mixin-targets.tsv", "mod-api/mixin-candidates.tsv", "fabric-map.tsv", "fabric-injected-map.tsv"):
        shutil.copyfile(os.path.join(src, "docs", table), os.path.join(HERE, "docs/porting", os.path.basename(table)))
    for cmd in (
        ["cargo", "run", "-q", "--example", "snapshot_hooks", "--", src, hooks[0]],
        [sys.executable, "tools/gen_api_map.py", src],
        ["cargo", "run", "-q", "--", "mixin-names", "--canonical", "1.21.1", "--versions", VERSIONS, "--out", "docs/porting/mixin-names"],
    ):
        subprocess.run(cmd, cwd=HERE, check=True)
    print(f"{old[:10]} -> {rev[:10]}")


if __name__ == "__main__":
    main()

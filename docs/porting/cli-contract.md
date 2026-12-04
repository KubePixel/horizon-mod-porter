# What the porting workflow expects from the CLI

This page describes what the CLI **does today** (`src/kitcli.rs`, `src/script.rs`, `src/settings.rs`). If the CLI changes, change this page **and** the roles in
`.agents/roles/`, nothing else. `<crate>` is `out/<modid>`.

## Commands

| Command | Behaviour |
|---|---|
| `horizon-mod-porter translate <crate> [--force] [--include-skipped] [--check] [--map FILE]` | Pre-translates `<crate>/decompiled/` into `<crate>/src/ported/` (cargo feature `ported`) and writes `<crate>/TRANSLATION.md`. Refuses to touch an existing `src/ported/` without `--force` (then it is kept as `src/ported.orig-N/`). `convert --decompile --translate` does it right after the conversion. Library, tutorial, datagen and compat classes are skipped (`--include-skipped` forces them; see `docs/porting/translate.md`); `--check` runs `cargo check --features ported` and replaces each statement that fails with a `todo!("quarantined: ...")`. Mapping table: `docs/porting/java-map.tsv`, plus `<crate>/java-map.tsv` and each `--map FILE` (later rows win). |
| `horizon-mod-porter build <crate> [--release\|--fast]` | Builds the crate's runner and assembles the package (default profile: debug). Log: `<crate>/target/kit/test/build-runner.log`. Exit 0 only when it builds. |
| `horizon-mod-porter server <crate> [script]` | Starts the packaged dedicated server (`<crate>/target/kit/test/server`), waits until it is ready, runs the script, prints every answer, stops with a plain `stop`. Exit 1 when an `@expect` or `@reject` fails, a log line is flagged (error, exception, missing asset...), or the server does not stop cleanly (crash reports). Log: `<crate>/target/kit/test/server.log`. |
| `horizon-mod-porter client <crate> [script] [--shots DIR]` | Launches an offscreen client through `horizon-ctl`, runs the script (default: `@wait 2`, `@shot start`), checks every screenshot for missing textures, prints their paths. Screenshots: `<crate>/verify/screenshots/<name>.png` (`--shots DIR` to move them). Log: `<crate>/target/kit/test/client.log`. Exit 1 on a failed step, a flagged screenshot or log line. |
| `horizon-mod-porter verify <crate> [--debug\|--fast] [--no-client] [--skip-tests] [--ignore TEXT]` | Runs the crate's `cargo test` (`target/kit/test/cargo-test.log`), a smoke server and client scenario, then every `<crate>/scenarios/*.server` and `*.client`; writes `<crate>/VERIFY.md` (one check per line with status, time, evidence) and exits non-zero on any failure. `--ignore TEXT` suppresses log lines containing TEXT. |
| `horizon-mod-porter package <crate> [--pin COMMIT]` | Packs the mod into `<crate>/target/horizon-mod/<id>.hmod` and reads it back with the package crate's own checks. `--pin COMMIT` (40 lowercase hex) replaces the `[native] horizon` commit and also unpacks the files to `target/horizon-mod/staged/<id>/`, a project folder for `horizon-launcher native-build`. |

The script is a positional argument after the crate, or `--script FILE`.

## Kit folder

`<crate>/target/kit/` holds everything the commands generate (never edit it):

| Path | What |
|---|---|
| `runner/` | the generated runner crate (its own `target/` when Horizon comes from git; with a local `HORIZON_SRC` the checkout's `target/` is used) |
| `run/` | the assembled package (`Jugar.bat`, `Servidor.bat`, `LEEME.txt`, the mod) |
| `test/` | server and client working folders, `server.log`, `client.log`, `cargo-test.log`, `build-runner.log`, the generated smoke `scenarios/` |

## Script directives

One step per line; `#` starts a comment; any line that is not a directive is a command (a server console command without the slash, or a `horizon-ctl` command on the client).

```
# comment
setblock 3 -60 3 mymod:lantern     # a console command
@wait 5                            # seconds (0..3600) to let output arrive
@expect "Dump End"                 # server: this text must have appeared since the previous @expect (or the start)
@reject "ERROR"                    # server: this text must not appear in the log so far
@restart                           # server: stop (no save-all) and start again, to test persistence
@shot lantern                      # client (also @screenshot): <shots dir>/lantern.png; the name is letters, digits, _ - .
@click 200 120                     # client: a GUI pixel click
@key e                             # client: tap one key
```

Not supported: `@bots`, `@join`, `@world`, `@hover`. A client scenario runs in a single player world; to test a server use a `.server` scenario. Planners keep scenarios inside this list and mark the rest "manual".

## Settings

For `build`, `server`, `client`, `verify`: a flag, then an environment variable, then `horizon-porter.toml`.

| Setting | Flag | Environment | `horizon-porter.toml` key |
|---|---|---|---|
| prepared Horizon resources (needs `horizon-resources.json` or `asset-index.json`) | `--resources DIR` | `HORIZON_RESOURCES` | `resources` |
| a Horizon checkout to build against (default: a `horizon-src` beside the project or the working directory) | `--horizon-src DIR` | `HORIZON_SRC` | `horizon_src` |
| `horizon-ctl` (default: `<horizon-src>/target/{fast,release,debug}`, then `PATH`) | `--horizon-ctl EXE` | `HORIZON_CTL` | `horizon_ctl` |

`horizon-porter.toml` is looked up at `$HORIZON_PORTER_CONFIG`, the working directory, the project's ancestors, then `~/.horizon-mod-porter.toml`. `CARGO_BUILD_JOBS` is inherited by the cargo runs; `CARGO_TARGET_DIR` is not (the runner builds in the kit folder or the Horizon checkout).

## Files the workflow reads and writes

| Path (under `out/<modid>/`) | Written by | Read by |
|---|---|---|
| `PORTING.md` | `convert` | planner, workers |
| `TRANSLATION.md`, `src/ported/`, `java-map.tsv` | `translate` (the map: agents) | planner, workers, `gap-reporter` |
| `PLAN.md` | planner, then workers tick their unit | orchestrator, verifier |
| `scenarios/*.server`, `*.client` | planner, workers | `server`, `client`, `verify` |
| `VERIFY.md`, `verify/screenshots/` | `verify`, `client` | verifier |
| `ISSUES.md` | verifier | orchestrator, workers |
| `GAPS.md` | workers, gap-reporter | final report |
| `REPORT.md` | orchestrator | the user |

## Still wished for (roles work around each missing item and say so)

| Wanted | Used by |
|---|---|
| `verify --only <scenario>` and distinct exit codes (build failure, start failure, expectation failure) | `content-fixer`, `worker` |
| `@hover` and a way to open a block's menu from a client scenario | `client-specialist` |
| `report <jar> --json` (counts: classes, blocks, items, block entities, Mixins with target/method/At and side, unmapped APIs, libraries, `c:` tags) | `triage`, `mixin-porter` |
| Mixin list in `PORTING.md` as a table (class, target, method, injection point, handler summary, client-only) | `mixin-porter` |
| `convert` extracts and converts jar-in-jar libraries (`META-INF/jarjar/`) into `out/<lib>/` and records them against `docs/porting/libraries.md` | `library-porter` |
| Multi-mod `convert` writes the dependency order and flags data-only mods in `out/PORTING.md` | `pack-orchestrator`, `triage` |
| `verify` writes a one-line machine verdict (`verify: PASS\|PASS WITH GAPS\|FAIL`) and the percent per scenario into `VERIFY.md` | `pack-orchestrator` |
| `build --dependency <libid>=<path>` or a `[dependencies]` entry generated from `horizon-mod.toml` for ported libraries | `library-porter` |

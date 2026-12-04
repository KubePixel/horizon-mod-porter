# What the porting workflow expects from the CLI

The agents' instructions assume these subcommands. If the CLI differs, change this page **and** the roles in
`.agents/roles/`, nothing else.

| Command | Expected behaviour |
|---|---|
| `horizon-mod-porter build <out/modid>` | Builds the crate against the pinned (or local, see `HORIZON_SRC`) Horizon and prints compiler errors; exit 0 only when it builds. |
| `horizon-mod-porter server <out/modid> [script]` | Starts a dedicated server with the mod, waits for it to be ready, runs the script, prints every answer, stops with a plain `stop` (not `save-all`). Exit non-zero if it does not start or an `@expect` fails. |
| `horizon-mod-porter client <out/modid> [script]` | Launches an offscreen client (joins the server of the script, or a single player world), runs the script, writes screenshots to `<out/modid>/verify/screenshots/`, prints their paths. |
| `horizon-mod-porter verify <out/modid>` | Builds, runs every `scenarios/*.server` and `scenarios/*.client`, writes `<out/modid>/VERIFY.md` (per scenario: pass/fail, output excerpt, screenshot paths, server log errors and warnings) and exits non-zero on any failure. |

## Scenario files (assumed format)

`out/<modid>/scenarios/<unit>.server`, one line each:

```
# comment
setblock 3 -60 3 mymod:lantern          # a game console command, without the slash
@wait 5                                  # seconds of server time to drain output
@expect "Dump End"                       # a substring that must have appeared since the last @expect (fails otherwise)
@reject "ERROR"                          # a substring that must not appear
@restart                                 # stop (no save-all) and start again, to test persistence
@bots 4                                  # optional: pressure for spawn tests
```

`out/<modid>/scenarios/<unit>.client`:

```
# comment
@join server                             # or: @world <name>
give @s mymod:lantern
@screenshot lantern_item                 # writes screenshots/<unit>_lantern_item.png
@click 200 120                           # GUI pixel click; @key <name>; @wait <seconds>
```

If the CLI offers fewer features, planners keep scenarios inside what it supports and note the rest as "manual".

## Files the workflow reads and writes

| Path (under `out/<modid>/`) | Written by | Read by |
|---|---|---|
| `PORTING.md` | `convert` | planner, workers |
| `PLAN.md` | planner, then workers tick their unit | orchestrator, verifier |
| `scenarios/*.server`, `*.client` | planner, workers | `server`, `client`, `verify` |
| `VERIFY.md`, `verify/screenshots/` | `verify` | verifier |
| `ISSUES.md` | verifier | orchestrator, workers |
| `GAPS.md` | workers, gap-reporter | final report |
| `REPORT.md` | orchestrator | the user |

## What the specialist roles additionally want (wishlist; roles work around each missing item and say so)

| Wanted | Used by |
|---|---|
| `build|server|client|verify` honour `CARGO_TARGET_DIR`, `CARGO_BUILD_JOBS` and `HORIZON_SRC` (a gap branch's worktree) and write their log to `out/<modid>/verify/*.log`, so long runs can be backgrounded and read after the completion notice | all, `gap-implementer` |
| `verify --only <scenario>` and `server|client` exit codes distinguishing build failure, start failure, `@expect` failure | `content-fixer`, `worker` |
| Missing-texture / unknown-model / raw-translation-key scan of the client and server logs, listed in `VERIFY.md` as its own section | `client-specialist`, `content-fixer`, `verifier` |
| `@click`, `@key`, `@hover` and a way to open a block's menu from a client scenario; `@screenshot` returning paths | `client-specialist` |
| `report <jar> --json` (counts: classes, blocks, items, block entities, Mixins with target/method/At and side, unmapped APIs, libraries, `c:` tags) | `triage`, `mixin-porter` |
| Mixin list in `PORTING.md` as a table (class, target, method, injection point, handler summary, client-only) | `mixin-porter` |
| `convert` extracts and converts jar-in-jar libraries (`META-INF/jarjar/`) into `out/<lib>/` and records them against `docs/porting/libraries.md` | `library-porter` |
| Multi-mod `convert` writes the dependency order and flags data-only mods in `out/PORTING.md` | `pack-orchestrator`, `triage` |
| `verify` writes a one-line machine verdict (`verify: PASS|PASS WITH GAPS|FAIL`) and the percent per scenario into `VERIFY.md` | `pack-orchestrator` |
| `build --dependency <libid>=<path>` or a `[dependencies]` entry generated from `horizon-mod.toml` for ported libraries | `library-porter` |

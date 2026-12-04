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

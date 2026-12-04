# What the porting workflow expects from the CLI

This page describes what the CLI **does today** (`src/kitcli.rs`, `src/script.rs`, `src/settings.rs`). If the CLI changes, change this page **and** the roles in
`.agents/roles/`, nothing else. `<crate>` is `out/<modid>`.

## Commands

| Command | Behaviour |
|---|---|
| `horizon-mod-porter api <query> [--horizon-src DIR]` | **The authoritative signature lookup.** Reads the CURRENT Horizon checkout (`HORIZON_SRC`, `--horizon-src`, or a `horizon-src` beside the project): the vocabulary source (`crates/horizon-mod-vocab/src`: hooks, host methods, Part methods, types), the compiled `mod_api_generated.rs` (exact trait methods and event structs) when it is newer than the sources, and `horizon-core`/`horizon-mod-api` for types such as `BlockPos`, `Compound`, `Direction`. The query is a name (`animate_tick`, `LevelRef`, `ClipHit`), `Owner::name` (`BlockPart::use_on`; `Owner::` lists an owner's items), or a NeoForge name (`addHitEffects`); case and underscores do not matter. Each hit prints kind, owner, `file:line`, the `#[hook]` side/scope/NeoForge label, the doc comment and the signature (a struct or enum with its fields). The first line names the checkout rev. A type's methods may live on a trait it implements (`LevelRef::block_state` is `LevelHost::block_state`): query the bare name. `api-map.md` and `host-methods.md` are generated from the pinned rev and say which hook answers a Java name; use `api` to confirm any signature before coding. |
| `horizon-mod-porter warm [<crate>] [--release\|--fast]` | Pre-builds Horizon (the runner's dependencies) in the shared target folder, without the mod, so the first `build` of every mod only compiles the mod. Without a crate it uses the first `out/*/horizon-mod.toml` folder. Log: `<crate>/target/kit/test/warm.log`. |
| `horizon-mod-porter translate <crate> [--force] [--include-skipped] [--check] [--map FILE]` | Pre-translates `<crate>/decompiled/` into `<crate>/src/ported/` (cargo feature `ported`) and writes `<crate>/TRANSLATION.md`. Refuses to touch an existing `src/ported/` without `--force` (then it is kept as `src/ported.orig-N/`). `convert --decompile --translate` does it right after the conversion. Library, tutorial, datagen and compat classes are skipped (`--include-skipped` forces them; see `docs/porting/translate.md`); `--check` runs `cargo check --features ported` and replaces each statement that fails with a `todo!("quarantined: ...")`. Mapping table: `docs/porting/java-map.tsv`, plus `<crate>/java-map.tsv` and each `--map FILE` (later rows win). |
| `horizon-mod-porter build <crate> [--release\|--fast]` | Builds the crate's runner and assembles the package (default profile: debug) in the one shared target folder (below). Cold: ~6 min (15 on a busy machine) the first time anywhere, 20-45 s afterwards; a line says so up front. For a fast API-fixing loop use `cargo check` in the crate (about 3 s) and build only to run a scenario. Do not edit the crate while it builds: cargo restarts the runner build (a mid-build edit cost a benchmark 4 min 40 s). Log: `<crate>/target/kit/test/build-runner.log`. Exit 0 only when it builds. |
| `horizon-mod-porter server <crate> [script]` | Starts the packaged dedicated server (`<crate>/target/kit/test/server`), waits until it is ready, runs the script, prints every answer, stops with a plain `stop`. Exit 1 when an `@expect` or `@reject` fails, a log line is flagged (error, exception, missing asset...), or the server does not stop cleanly (crash reports). Log: `<crate>/target/kit/test/server.log`. |
| `horizon-mod-porter client <crate> [script] [--shots DIR]` | Launches an offscreen client through `horizon-ctl`, runs the script (default: `@wait 2`, `@shot start`), checks every screenshot for missing textures, prints their paths. Screenshots: `<crate>/verify/screenshots/<name>.png` (`--shots DIR` to move them). Log: `<crate>/target/kit/test/client.log`. Exit 1 on a failed step, a flagged screenshot or log line. |
| `horizon-mod-porter verify <crate> [--release\|--fast] [--no-client] [--skip-tests] [--ignore TEXT]` | **Builds the debug profile, exactly like `build`** (so a green `build` is reused: no rebuild); `--release` is opt-in (cold ~15 min) and prints a note up front. Runs the crate's `cargo test` (`target/kit/test/cargo-test.log`), a smoke server and client scenario, then every `<crate>/scenarios/*.server` and `*.client`; writes `<crate>/VERIFY.md` (one check per line with status, time, evidence) and exits non-zero on any failure. `--ignore TEXT` suppresses log lines containing TEXT, on top of the built-in list (`logscan::DEFAULT_IGNORE`: the harmless `No key layers in MapLike[{}]` error the kit's flat default world logs on every boot). |
| `horizon-mod-porter package <crate> [--pin COMMIT]` | Packs a copy of the crate without its kit folders (`decompiled/`, `src/ported/`, `src/ported.orig-*/`, `target/`, `verify/`, `scenarios/`, `.git`, `.cargo`, `java-source/`): they are never packed and never make the packer refuse. Packs the mod into `<crate>/target/horizon-mod/<id>.hmod` and reads it back with the package crate's own checks. `--pin COMMIT` (40 lowercase hex) replaces the `[native] horizon` commit and also unpacks the files to `target/horizon-mod/staged/<id>/`, a project folder for `horizon-launcher native-build`. |

The script is a positional argument after the crate, or `--script FILE`. A relative path is tried under the crate folder first (`scenarios/u0.server` works from any directory), then as given.

## Kit folder

`<crate>/target/kit/` holds everything the commands generate (never edit it):

| Path | What |
|---|---|
| `runner/` | the generated runner crate; it builds in the shared target folder, not here |
| `run/` | the assembled package (`Jugar.bat`, `Servidor.bat`, `LEEME.txt`, the mod) |
| `test/` | server and client working folders, `server.log`, `client.log`, `cargo-test.log`, `build-runner.log`, the generated smoke `scenarios/` |

## Script directives

One step per line; `#` starts a comment; any line that is not a directive is a command: a server console command (without the slash) in a `.server` script, a `horizon-ctl` command in a `.client` script.

```
# comment
setblock 3 -60 3 mymod:lantern     # a console command
@wait 5                            # both: seconds (0..3600) to let output arrive
@expect "Dump End"                 # server: this text must be in the output since the previous COMMAND
@reject "ERROR"                    # server: this text must not appear anywhere in the log so far
@reject-since "ERROR"              # server: this text must not appear in the output since the previous command
@restart                           # server: stop (no save-all) and start again, to test persistence
@shot lantern                      # client (also @screenshot): <shots dir>/lantern.png; the name is letters, digits, _ - .
@click 200 120                     # client: a GUI pixel click
@key e                             # client: tap one key
```

**`@expect` semantics.** It sees only the output since the previous command step (the command's own answer plus anything printed while `@wait`ing; `@wait` does not move the window, `@restart` starts it at the restart). Several `@expect` after one command all see the same output, so a command whose answer has two lines you want can be followed by two `@expect`. A failing `@expect` prints the command and the last 8 lines of that output. `@reject` still checks the whole log (so it cannot say "this line is gone now"): use `@reject-since` for that.

**Server setup directives**, applied before the script's first step wherever they stand in the file (they are hoisted, and the world is fresh each run):

| Directive | Effect |
|---|---|
| `@world normal` / `@world flat` | `level-type` in `server.properties` (default flat: no animals) |
| `@difficulty peaceful\|easy\|normal\|hard` | `difficulty` (default peaceful: no monsters, and a hostile `summon` is refused) |
| `@seed N` | `level-seed` |
| `@gamerule NAME VALUE` | `gamerule NAME VALUE` once the server is up; the old names `doMobSpawning`, `doDaylightCycle`, `doWeatherCycle` map to `spawn_mobs`, `advance_time`, `advance_weather` (26.x renamed game rules to snake case); a refused rule fails the scenario |
| `@time day\|noon\|sunset\|night\|midnight\|sunrise\|TICKS` | `time set TICKS` (1000, 6000, 12000, 13000, 18000, 23000) |
| `@property KEY VALUE` | any `server.properties` key (`spawn-animals`, `spawn-monsters`, `spawn-protection`, `view-distance`, `max-players`...) |

Natural-spawn recipe: `@world normal`, `@difficulty hard`, `@gamerule doMobSpawning true`, `@time midnight`. With any of `@world`, `@difficulty`, `@seed`, `@property` the test server's `server.properties` is rewritten from the kit defaults plus your keys; without them a hand-edited file is kept.

**Client script vocabulary.** A `.client` script is run by `horizon-ctl script --keep-going`: after the `@` directives above (`@shot`, `@click`, `@key`, `@wait`; `@wait N` becomes `sleep N`) every line is passed to the `horizon-ctl` command of that name, so everything `horizon-ctl help` lists works. The groups, with the commands a port uses most:

| Group | Commands |
|---|---|
| world | `give ITEM [N]`, `setblock X Y Z BLOCK[props]`, `fill X1 Y1 Z1 X2 Y2 Z2 BLOCK`, `summon KIND [X Y Z] [baby]`, `time TICKS`, `effect ID SECONDS [AMP]`, `effects`, `xp LEVELS`, `enchant ID LEVEL`, `potion ITEM POTION`, `container X Y Z [ITEM N]`, `wait TICKS` (game ticks, 20 per second), `render-distance N` |
| any server command | `command TEXT` (the slash is optional), `chat TEXT`: `command gamerule spawn_mobs true`, `command difficulty hard`, `command time set midnight` |
| observe | `state`, `looking-at`, `entities [RADIUS] [TYPE]`, `block X Y Z`, `blocks X1 Y1 Z1 X2 Y2 Z2` (counts), `find-block BLOCK [RADIUS]`, `light ...`, `inventory`, `screen`, `ui`, `menu`, `messages [N]`, `chat-log [N]`, `events [--since SEQ]`, `narration` |
| move and aim | `tp X Y Z`, `goto X Y Z`, `move forward\|back\|left\|right SECONDS`, `jump`, `look YAW PITCH`, `turn DYAW DPITCH`, `look-at X Y Z`, `look-at block X Y Z [FACE]`, `look-at entity ID`, `mouse-move DX DY` |
| act | `break X Y Z`, `place X Y Z [--item ITEM]`, `interact X Y Z [FACE] [--sneak]` (right-click a block), `use-item [--hold S]`, `attack [ID]`, `interact-entity ID`, `select SLOT\|ITEM`, `drop [all]`, `hunt ID`, `collect [R]`, `key KEY down\|up\|tap`, `hold KEY SECONDS`, `mouse left\|right down\|up\|click`, `stop`, `release` |
| screens | `open-inventory`, `click-slot SLOT [right] [shift]`, `close`, `click ID` (a widget of `ui`), `click-button LABEL`, `click-at X Y`, `drag-at`, `scroll-at X Y N`, `set ID VALUE`, `type TEXT`, `options-get`, `options-set KEY VALUE`, `pause`, `resume`, `respawn` |
| diagnostics | `status`, `hello`, `logs [--lines N]`, `stats`, `bench SECONDS`, `memory` |

Replies are JSON on stdout of `horizon-ctl`; the kit prints them and fails the step when a reply looks like a failure (`"ok":false`, `error`, `unknown`...). There is no `@expect` on a client script: assert by reading the printed replies (`entities 32 zombie` prints the entities as JSON), or run the same check on a server script.

**Bots are not available yet** (the Horizon fix is in progress): `horizon-bots` is refused by any `side = "both"` mod and by the default whitelist, and a `server` scenario has **no player**, so nothing that needs one (natural spawns near a player, menus, rendering) can be proved there. **Prove spawns with a client scenario**: a creative single-player world, a controlled box, then count and compare:

```
# scenarios/spawn.client
command gamerule spawn_mobs true
command difficulty hard
time 18000
tp 0.5 80 0.5
@wait 5
entities 32 zombie        # before
wait 600                  # 30 s of game time
entities 32 zombie        # after: the new entries are the spawns; compare ids and positions in the replies
@shot night
```

Not supported: `@bots`, `@join`, `@hover`. Planners keep scenarios inside this list and mark the rest "manual".

**Content values.** A block declaration's `"sounds"` is the id of a block whose sound type to use (`"minecraft:oak_planks"`, not `"minecraft:wood"`). A bad content value crashes the server while it loads: the kit then prints the first error lines of the server log as the likely cause plus its last 40 lines (an early exit is detected within a second; it does not wait for the boot timeout).

## Settings

For `build`, `server`, `client`, `verify`: a flag, then an environment variable, then `horizon-porter.toml`.

| Setting | Flag | Environment | `horizon-porter.toml` key |
|---|---|---|---|
| prepared Horizon resources (needs `horizon-resources.json` or `asset-index.json`) | `--resources DIR` | `HORIZON_RESOURCES` | `resources` |
| a Horizon checkout to build against (default: a `horizon-src` beside the project or the working directory) | `--horizon-src DIR` | `HORIZON_SRC` | `horizon_src` |
| `horizon-ctl` (default: `<horizon-src>/target/{fast,release,debug}`, then `PATH`) | `--horizon-ctl EXE` | `HORIZON_CTL` | `horizon_ctl` |

| the ONE cargo target folder of every mod's runner (default `<out>/.target`, beside the crate folders) | `--target-dir DIR` | `HORIZON_PORTER_TARGET` | `target_dir` |

All mods share that folder, so Horizon compiles once (first build ~6-15 min, then 20-45 s per mod); `warm` does the first build alone. Builds in one folder queue on cargo's lock: run one at a time. A second folder is a second cold build.

`horizon-porter.toml` is looked up at `$HORIZON_PORTER_CONFIG`, the working directory, the project's ancestors, then `~/.horizon-mod-porter.toml`. `CARGO_BUILD_JOBS` is inherited by the cargo runs; `CARGO_TARGET_DIR` is not (use `--target-dir`).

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

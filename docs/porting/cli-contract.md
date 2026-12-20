# What the porting workflow expects from the CLI

This page describes what the CLI **does today** (`src/kitcli.rs`, `src/script.rs`, `src/settings.rs`). If the CLI changes, change this page **and** the roles in
`.agents/roles/`, nothing else. `<crate>` is `out/<modid>`.

## Commands

| Command | Behaviour |
|---|---|
| `horizon-mod-porter api <query> [--horizon-src DIR]` | **The authoritative signature lookup.** Each source file's items are kept in the user cache folder (`horizon-mod-porter/api-index.json`, keyed by path, size and modification time), so a query reads only changed files (about 0.5 s debug instead of seconds to minutes on a busy disk). Reads the CURRENT Horizon checkout (`HORIZON_SRC`, `--horizon-src`, or a `horizon-src` beside the project): the vocabulary source (`crates/horizon-mod-vocab/src`: hooks, host methods, Part methods, types), the compiled `mod_api_generated.rs` (exact trait methods and event structs) when it is newer than the sources, and `horizon-core`/`horizon-mod-api` for types such as `BlockPos`, `Compound`, `Direction`. The query is a name (`animate_tick`, `LevelRef`, `ClipHit`), `Owner::name` (`BlockPart::use_on`; `Owner::` lists an owner's items), or a NeoForge name (`addHitEffects`); case and underscores do not matter. Each hit prints kind, owner, `file:line`, the `#[hook]` side/scope/NeoForge label, the doc comment and the signature (a struct or enum with its fields). Methods a one-arm `macro_rules!` generates (`play_to_server_typed` from `typed_methods!(...)` in `payload/typed.rs`) are found too, at the macro call. The first line names the checkout rev. A type's methods may live on a trait it implements (`LevelRef::block_state` is `LevelHost::block_state`): query the bare name. `api-map.md` and `host-methods.md` are generated from the pinned rev and say which hook answers a Java name; use `api` to confirm any signature before coding. A Java name no Horizon item is named after (Mojang, Fabric, Architectury: `causeFoodExhaustion`, `Player.displayClientMessage`, `canPlayerReceive`) is answered from the porter's tables instead: its `java-map*.tsv` rows, its rows in the Fabric maps and `library-map.tsv` (`PlayerInteractEvents.USE_ENTITY`, `CollectiveBlockEvents.BLOCK_RIGHT_CLICK`, `Platform.getConfigFolder`), `mixin-candidates.tsv` entries, the Horizon items those rows call, and the items whose doc comment cites the name. |
| `horizon-mod-porter convert <input> [--decompile] [--translate] [--out DIR]` | Besides the crate (see AGENTS.md): writes `<out>/.gitignore` (`/.target/`, `*/target/`, `*/decompiled/`, `*/src/ported/`, `*/.cargo/`...) so a `git add -A` in a project that keeps `out/` never swallows the shared build folder (existing lines are kept, missing ones added), and, when a `horizon-src` checkout is found (beside the project, `--horizon-src` of the kit commands, `HORIZON_SRC`), an uncommitted `<crate>/.cargo/config.toml` that patches `horizon-mod-api` to that checkout, so `cargo check` and `cargo test` in the crate build against the same Horizon the kit's runner uses (the crate's `.gitignore` lists it; it is never packed). With such a checkout, `Cargo.toml`'s `rev` and `[native] horizon` pin the checkout's HEAD when a remote branch has it (else the porter's compiled-in rev); `package --pin` rewrites the `[native] horizon` line whatever it holds. With `HORIZON_RESOURCES` set, `convert` also routes templates shipped under `data/minecraft/structure/` into the mod's namespace (`src/structfix.rs`; pitfalls 95). |
| `horizon-mod-porter convert <input> --decompile-only [--out DIR]` | Writes only `<out>/<mod id>/decompiled/` (replacing an old one), exactly as `convert --decompile` makes it (remap, Parchment, `_jars/`): the conversion runs in a scratch folder and only `decompiled/` is copied, so an existing crate's `src/`, `PORTING.md` and other files stay as they are (no `--force`, no `src.orig-N`). For a crate converted without `--decompile`; `translate <crate>` next if wanted. |
| `--help`, `-V`/`--version`, argument errors | Help and the version print without reading the terms or touching the network; the terms and the required Mixin share (`mixin_share::pending`) run only once a command's arguments parsed, so a mistyped command or option never files anything. The share files a row once per machine (`mixin-share-sent.tsv` in the user cache folder, keyed by class, member and answer, recorded per issue), under a lock so parallel porter runs do not file the same rows twice. |
| `horizon-mod-porter decompile <jar> --out <dir> [--vineflower JAR]` | Decompiles the jar (remapped to Mojang names first when it needs it, like `convert`) into `<dir>`, and every jar packed inside it (`META-INF/jars/`, `META-INF/jarjar/`) into `<dir>/_jars/<name>/`. Writes nothing else: no crate, no `out/<id>/`, no PORTING.md. For reading a library or a dependency. `convert --decompile` also puts packed jars, libraries and bundled mods alike, in `decompiled/_jars/<name>/`; `translate` skips that folder (skip reason "packed jar"). |
| `horizon-mod-porter surface <library package> <crate or jar>... [--out FILE]` | What each dependent uses of a library, from its Java (`decompiled/`, else `source/` or `java-source/`; `_jars/` left out; a jar, or a crate with none of them but a `<out>/.remapped/<id>.jar`, is decompiled into a temporary folder first, named by its mod id): one line per name, `name<TAB>crate:n crate:n`, names sorted. A name is a library class the dependent imports (n = files importing it), `Class.method()` (calls), `Class.FIELD` (reads) or `Class.FIELD.register()` (event registrations). The package is written `fuzs.puzzleslib` or `fuzs/puzzleslib`. |
| `horizon-mod-porter warm [<crate>] [--release\|--fast]` | Pre-builds Horizon (the runner's dependencies) in the shared target folder, without the mod, so the first `build` of every mod only compiles the mod. Without a crate it uses the first `out/*/horizon-mod.toml` folder. Log: `<crate>/target/kit/test/warm.log`. |
| `horizon-mod-porter convert <input> [--no-remap] [--no-parchment] [--fetch-source [--allow-licence]]` | Before anything else a Forge/NeoForge 1.17-1.20.4 jar (SRG names) or Fabric/Quilt jar (intermediary names) is remapped to Mojang names into `<out>/.remapped/<modid>.jar` (downloads cached and hash-checked; `--no-remap` skips; a failed remap warns and goes on with the original names). With `--decompile`, Mojang-named code gets Parchment parameter names and javadoc (`--no-parchment` skips). `--fetch-source` downloads the official GitHub source (open licence; unknown needs `--allow-licence`; ARR never) into `<crate>/source/` and uses it as `--source`. All three are recorded under "Names and source" in `PORTING.md`. Licences never block `convert`, `--decompile`, remapping, `translate`, `build`, `verify` or `package`; only `--fetch-source` is gated (refused or no source: it warns and `--decompile` still works). An obfuscated jar (ProGuard-style short names) is detected, noted in `PORTING.md` and still decompiled. `package` warns once when the mod's licence is not open (distributing the `.hmod` needs the author's permission) and still packs. |
| `horizon-mod-porter translate <crate> [--force] [--include-skipped] [--include-client] [--check] [--map FILE]` | Pre-translates `<crate>/decompiled/` into `<crate>/src/ported/` (cargo feature `ported`) and writes `<crate>/TRANSLATION.md`. Refuses to touch an existing `src/ported/` without `--force` (then it is kept as `src/ported.orig-N/`, unless the new translation is identical; `convert --force` likewise keeps `src/` as `src.orig-N/` only when it differs from what the porter last wrote or from the new output; an old `src/` that is the new output plus a translation (`src/ported/`, candidate blocks, `mod ported;`) keeps that translation in place, stamped or not, and no copy is made). `convert --decompile --translate` does it right after the conversion. Library, tutorial, datagen, compat and **client** classes (renderers, screens, anything importing `net.minecraft.client`) are skipped (`--include-skipped` forces them, `--include-client` only the client ones; see `docs/porting/translate.md`): the client classes are listed in TRANSLATION.md under "Client classes: port by hand with client-specialist". Each translated override or event listener is also placed as a commented candidate (`//~ >>> translated candidate ... <<<`, without the decompiled lines) inside the hook stub it answers in `src/lib.rs`, with a reuse estimate (statements mechanical / all, todo, quarantined); `--check` runs `cargo check --features ported` and replaces each statement that fails with a `todo!("quarantined: ...")`. Mapping table: `docs/porting/java-map.tsv`, plus `<crate>/java-map.tsv` and each `--map FILE` (later rows win). |
| `horizon-mod-porter build <crate> [--release\|--fast] [--align-deps]` | First warns about each `path` dependency (a ported library) whose `Cargo.toml` pins another Horizon rev than the crate (`verify` too; the runner cannot link two `horizon-mod-api` revs); `--align-deps` moves that dependency's rev and `[native]` pins to the crate's instead. Then makes `horizon-mod.toml`'s `[native]` pins follow the crate: `horizon` = the `horizon-mod-api` rev in `Cargo.toml`, `mixins` = the porter's Mixin tool (one line each, rewritten only when they differ; `package` does the same). Builds the crate's runner and assembles the package (default profile: debug); each ported library the crate links (a `path` dependency with `default-features = false`, declared in `horizon-mod.toml` `[dependencies]`) is linked with its entry point, registered and staged as its own mod in `target/kit/run/horizon-native-mods/<lib>/`, as the launcher installs it, so the game never refuses the mod for a missing dependency in the one shared target folder (below). Cold: ~6 min (15 on a busy machine) the first time anywhere, 20-45 s afterwards; a line says so up front. For a fast API-fixing loop use `cargo check` in the crate (about 3 s) and build only to run a scenario. Do not edit the crate while it builds: cargo restarts the runner build (a mid-build edit cost a benchmark 4 min 40 s). Log: `<crate>/target/kit/test/build-runner.log`. Exit 0 only when it builds. |
| `horizon-mod-porter server <crate> [script]` | Starts the packaged dedicated server (`<crate>/target/kit/test/server`; its `config/` starts empty each run, then gets `<crate>/scenarios/config/`, so files an earlier run wrote never change the result; the client's does the same), waits until it is ready, runs the script, prints every answer, stops with a plain `stop`. Exit 1 when an `@expect` or `@reject` fails, a log line is flagged (error, exception, missing asset...), or the server does not stop cleanly (crash reports). Log: `<crate>/target/kit/test/server.log`. |
| `horizon-mod-porter client <crate> [script] [--shots DIR]` | Launches an offscreen client through `horizon-ctl` (with `<crate>/scenarios/config/` copied into its `config/` and `<crate>/scenarios/gamedir/**` into the game folder's root, as `server` does; one client per machine: a run waits for another one's end and prints its queue position and time waited every minute), runs the script (default: `@wait 2`, `@shot start`), checks every screenshot for missing textures, prints their paths. Screenshots: `<crate>/verify/screenshots/<name>.png` (`--shots DIR` to move them). Log: `<crate>/target/kit/test/client.log` (the game's whole `latest.log`, read once the game has exited, so the mod's lines written during the scenario are in it; a run first waits for an exiting game to release the log lock); each script line with its reply (`command tag @p list -> {"chat":[...]}`) in `client-replies.txt` and the mod's own `log` lines (`[mod_<id>]`) in `client-mod.log` beside it, and `verify` quotes both in VERIFY.md. Exit 1 on a failed step, a flagged screenshot or log line. |
| `horizon-mod-porter verify <crate> [--release\|--fast] [--no-client] [--skip-tests] [--ignore TEXT]` | **Builds the debug profile, exactly like `build`** (so a green `build` is reused: no rebuild); `--release` is opt-in (cold ~15 min) and prints a note up front. Runs the crate's `cargo test` in the shared target folder, so Horizon is not rebuilt (`target/kit/test/cargo-test.log`), a smoke server and client scenario, then every `<crate>/scenarios/*.server` and `*.client`; writes `<crate>/VERIFY.md` (one check per line with status, time, evidence; every server answer up to 200; the previous run kept as `VERIFY.prev.md`; everything from a `<!-- manual -->` line on in the old file, hand-written notes, is kept at the end of the new one; `verify-pack` does the same) and exits non-zero on any failure. `--ignore TEXT` suppresses log lines containing TEXT, on top of the built-in list (`logscan::DEFAULT_IGNORE`: the harmless `No key layers in MapLike[{}]` error the kit's flat default world logs on every boot). |
| `horizon-mod-porter pack-check <crate>...` | Before building several mods together: reads each crate's `horizon-mod.toml`, `data/`, `assets/` and Rust (`content.rs` lists and literal `register_recipe_type` / `register_raw_recipe_serializer` / `*_key("ns:id")` calls; no game needed) and prints `CONFLICT:` lines for the same recipe type or serializer registered by two mods, the same block / item / entity_type id, the same `data/` or `assets/` file path in two mods (tag files and atlases merge, so they are skipped), and file names the packer refuses (only `[a-z0-9_.-]`, so `$` is refused). `info:` lines list shared namespaces (`namespaces = [...]` or a mod id claimed twice): information, the engine is being changed to merge them. Exit 1 on any conflict. `warning:` lines (never an exit code) name a file path and a problem that makes data fail in this pack: a `components` key (recipe ingredient, item data) naming a data component no crate registers (found in `fn component_types`: quoted ids, or bare names in the crate's own namespace), and a block / item / entity_type tag entry in a pack mod's namespace that no crate declares (`required: false` entries and `#tags` are skipped; fluid tags are not checked). Limit: a recipe type registered with a computed id (`format!("create:{name}")`) or a bare name in `RECIPE_TYPES` is not seen. |
| `horizon-mod-porter build-pack <crate>... [--out DIR] [--release\|--fast] [--force]` | Several crates in one game: runs `pack-check` (conflicts stop it unless `--force`), packages each crate (as `package`) and unpacks the `.hmod` into `<DIR>/target/kit/run/horizon-native-mods/<id>/`, writes a runner (`<DIR>/target/kit/runner`, package `pack-runner`) with every crate as a path dependency (default features on, so a library with a `standalone` feature is linked into its dependents and also registered as its own mod; libraries are listed first), a `ModEntry` per mod and the `BUILT` list, builds it in the shared target folder and writes `Jugar.bat` / `Servidor.bat` beside `pack-runner.exe`. Default `DIR` is `pack/`. Packing is sequential and can take minutes for big asset sets; it prints `<id> packaged in Xs` per crate and a summary with the five slowest (parallel packing is not done). |
| `horizon-mod-porter verify-pack <library> <dependent>... [--out DIR] [--no-client] [--release\|--fast]` | A library with its dependents in one game: `build-pack` of the listed crates into `DIR` (default `<library>/target/kit/with-dependents`), every crate's `scenarios/config/` and `scenarios/gamedir/` staged into `DIR/scenarios/` (a later crate's file wins), then every `scenarios/*.server` (and `*.client` unless `--no-client`) of each crate, in the order given, on that pack (`server-pack` / `client-pack` rules: data warnings are not failures). Writes `DIR/VERIFY.md` (`verify-pack: PASS\|FAIL`, one row per scenario with its first failure); exit 1 on any failure or when no crate has a scenario. |
| `horizon-mod-porter server-pack <DIR> [script] [--bots N]`, `client-pack <DIR> [script] [--shots DIR]` | `server` / `client` over a built pack folder: same scripts, same checks, output in `<DIR>/target/kit/test/`; the log scan names every mod in the pack. Pack runs differ from single-mod runs: `--boot-timeout` / `HORIZON_PORTER_BOOT_TIMEOUT` work and the default timeout counts the content files of every unpacked mod; `server-pack` sets `pause-when-empty-seconds=-1` unless the scenario has its own `@property` for it (a soak never runs paused); the known data warnings (invalid ingredient, unresolved tag, `Couldn't load tag`, unresolved required entries, missing model/texture/translation, unknown block/item) print as `WARN [data]` and do not fail the run, while panics, `ERROR` lines, refused or disabled mods (`Horizon: ... disabled`, `content not loaded`) still print `FAIL`. `--ignore TEXT` and `--ignore-file FILE` (one TEXT per line) excuse lines in every run command. |
| `horizon-mod-porter package <crate> [--pin COMMIT]` | Packs a copy of the crate without its kit folders (`tests/, demo/, examples/, any nested target/ (outside assets/ and data/), decompiled/`, `src/ported/`, `src/ported.orig-*/`, `target/`, `verify/`, `scenarios/`, `.git`, `.cargo`, `java-source/`): they are never packed and never make the packer refuse. Packs the mod into `<crate>/target/horizon-mod/<id>.hmod` and reads it back with the package crate's own checks. `--pin COMMIT` (40 lowercase hex) replaces the `[native] horizon` commit and also unpacks the files to `target/horizon-mod/staged/<id>/`, a project folder for `horizon-launcher native-build`. |

The script is a positional argument after the crate, or `--script FILE`. A relative path is tried under the crate folder first (`scenarios/u0.server` works from any directory), then as given.

## Kit folder

`<crate>/target/kit/` holds everything the commands generate (never edit it):

| Path | What |
|---|---|
| `runner/` | the generated runner crate; it builds in the shared target folder, not here |
| `run/` | the assembled package (`Jugar.bat`, `Servidor.bat`, `LEEME.txt`, the mod) |
| `test/` | server and client working folders, `server.log`, `client.log`, `cargo-test.log`, `build-runner.log`, the generated smoke `scenarios/` |

## Script directives

One step per line; a line starting with `#` is a comment (a `#` anywhere else is text, passed on as written: `type #ff0000`, `command execute if block 0 0 0 #minecraft:logs`; the `#` notes after the steps below are for this page only); any line that is not a directive is a command: a server console command (without the slash) in a `.server` script, a `horizon-ctl` command in a `.client` script.

```
# comment
setblock 3 -60 3 mymod:lantern     # a console command
@wait 5                            # both: seconds (0..3600) to let output arrive
@expect "Dump End"                 # server: this text must be in the output since the previous COMMAND
@expect[120] "Located"             # server: the same, waiting up to 120 s for it
time query day                     # 26.x: "Timeline minecraft:day is at N tick(s)" (`time query daytime` is gone: refused when parsed)
@reject "ERROR"                    # server: this text must not appear anywhere in the log so far
@allow-error "Bad value for"       # server and client: a flagged log line containing this text is expected (the scenario provokes it), not a failure
@reject-since "ERROR"              # server: this text must not appear in the output since the previous command
@restart                           # server: stop (no save-all) and start again, to test persistence
@shot lantern                      # client (also @screenshot): <shots dir>/lantern.png; the name is letters, digits, _ - .
@click 200 120                     # client: a GUI pixel click (GUI scale 3 at 1280x720 = 426x240 GUI pixels)
@click-ui 600 400                  # client: the same, in screen pixels of the window
@look-block 3 -60 3                # client: aim at the block's centre
@bots 1 --goto 0.5,80,0.5          # server: a bot joins; @count TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N] counts entities in a box
@key e                             # client: tap one key
@open-mod-config mymod             # client (also @config-screen): Options > Mods, search the mod's name, press Config
```

**`@expect` semantics.** When the text is not there yet, `@expect` waits for it: up to the seconds of `@expect[N]`, else 120 s after a `locate` or `place` command (also inside `execute ... run`: a structure search or placement answers after 30-90 s) and 10 s after any other (a mod's own log lines arrive late); late lines join that command's answer in the output. The text may be quoted (`"a b"`) and hold `\"` for a quote. It sees only the output since the previous command step (the command's own answer plus anything printed while `@wait`ing; `@wait` does not move the window, `@restart` starts it at the restart). Several `@expect` after one command all see the same output, so a command whose answer has two lines you want can be followed by two `@expect`. A failing `@expect` prints the command and the last 8 lines of that output. `@reject` still checks the whole log (so it cannot say "this line is gone now"): use `@reject-since` for that.

**Server setup directives**, applied before the script's first step wherever they stand in the file (they are hoisted, and the world is fresh each run):

| Directive | Effect |
|---|---|
| `@world normal` / `@world flat` | `level-type` in `server.properties` (default flat: no animals) |
| `@difficulty peaceful\|easy\|normal\|hard` | `difficulty` (default peaceful: no monsters, and a hostile `summon` is refused) |
| `@seed N` | `level-seed` |
| `@gamerule NAME VALUE` | `gamerule NAME VALUE` once the server is up; the old names `doMobSpawning`, `doDaylightCycle`, `doWeatherCycle` map to `spawn_mobs`, `advance_time`, `advance_weather` (26.x renamed game rules to snake case); a refused rule fails the scenario |
| `@time day\|noon\|sunset\|night\|midnight\|sunrise\|TICKS` | `time set TICKS` (1000, 6000, 12000, 13000, 18000, 23000) |
| `@property KEY VALUE` | any `server.properties` key (`spawn-animals`, `spawn-monsters`, `spawn-protection`, `view-distance`, `max-players`, `white-list`...) |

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

**Bots in a server scenario.** A natural spawn, a siege, a menu or anything else that needs a player on a `server` scenario uses Horizon's own bots (`horizon-bots`):

| Directive | Effect |
|---|---|
| `@bots N [--goto X,Y,Z] [--behaviour stand\|goto\|...] [more horizon-bots flags]` | starts N bots against the test server (`--accept-server-mods`, so a `side = "both"` mod accepts them; flying bots, creative server) and waits until the server logged their joins (a bot that exits early is started again, up to 3 tries). Default behaviour `stand` (`goto` with `--goto`): they stay where the server puts them, use `tp`. They are stopped before the server is. `@restart` disconnects them (start them again). `horizon-mod-porter server <crate> script --bots N` is a first `@bots N`. |
| `@bots N ...` in a `.client` scenario | the client opens its world to LAN (`publish false <free port>`) and N bots join it there; the script runs on after they joined (45 s; a failure is a reply line `@bots N failed: ...`, which fails the scenario). The client sees them as other players (their fishing lines, a second rider). They are stopped before `quit`. |
| `@use X Y Z FACE [TICK]` (before a `@bots`) | the bots of the NEXT `@bots` line right-click that block face (`ServerboundUseItemOnPacket`: main hand, the face's centre; FACE `down up north south west east`) TICK ticks after joining (default: 60, each next queued action 20 later). Sent through `horizon-bots --raw`, so the bot must be within reach (`--goto`) and hold what it should use (`--give` or a `give` before). |
| `@click-action ID SNBT [TICK]` (before a `@bots`) | the same bots send a custom click action (`ServerboundCustomClickActionPacket`, what a dialog button or a `custom` text click sends): ID (`deathfinder:teleport`) and its payload written as SNBT (`{pos:[I;1,2,3],dimension:"minecraft:overworld"}`), encoded as network NBT. |
| `@interact SELECTOR [S]` (before a `@bots`) | the bots of the NEXT `@bots` line right-click (main hand, `ServerboundInteractPacket` INTERACT) each entity the selector names, once, as soon as the server shows it to them, S seconds after joining (default 5; horizon-bots `--interact-after`). A selector (`@e[type=villager,limit=1]`) is resolved to UUIDs when the bots start (`execute as SEL run data get entity @s UUID`; no match fails the scenario); a UUID or a player name is passed as it is. Several `@interact` lines add targets (horizon-bots `--interact UUID,..`). Works in `.server` and `.client` scenarios; the bot must be within reach (`--goto`). |
| `@count TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N\|<=N\|=N]` | counts the entities of TYPE (`minecraft:zombie` or `zombie`; a `#tag` is passed to the selector as written, but count by type to be sure: in the kit's own run `#minecraft:undead` counted 0 while 10 zombies stood in the box) in the block box (corners inclusive) with `execute if entity @e[...]` and prints the parseable line `COUNT type=minecraft:zombie box=X1,Y1,Z1..X2,Y2,Z2 n=3`; with a check the scenario fails when the count does not satisfy it. A following `@expect "n=3"` sees the line. The console answers `Test passed. Count: N` or `Test failed` (no match); the kit reads both. |

Where `horizon-bots` comes from: `--horizon-bots EXE`, `HORIZON_BOTS` or `horizon_bots` in `horizon-porter.toml` when given; else, with a local Horizon checkout, the kit runner's second binary `porter-bots` (built by `build` in the shared target folder from the very Horizon the runner links, so nothing else to build; it wins over any other horizon-bots however new, because a server refuses bots of an older Horizon build: after the checkout moves, `build` again); else a build in the checkout (`target/*/horizon-bots`) or the PATH, the newest. The kit's `server.properties` has `white-list=false`, `force-gamemode=true` and `allow-flight=true`. Bot output is in `target/kit/test/bots.log`, its report in `bots.json`.

`server.log` is written **while the scenario runs** (each line when it arrives), so another process can wait on it (`Done (`, `joined the game`). A native mod's `log::info!` / `warn!` lines are in it too: Horizon writes records of mod crates (target `mod_<id>`) only to the server's `logs/latest.log`, never to the console, so the kit follows that file and forwards those lines (`[12:00:00] [Server thread/INFO]: [mod_tm] text`) to `server.log`, to the scenario output and to `@expect` (the command's window also waits ~150 ms for them once a mod has logged).

Spawn proof, one scenario (see the cookbook, "Prove a spawn with a bot"):

```
@world normal
@difficulty hard
@gamerule doMobSpawning true
@time midnight
@bots 1 --goto 0.5,80,0.5
@wait 60
@count minecraft:zombie -40 60 -40 40 100 40 >=1
```

Large regions: `fill` and `blocks` over more than 32768 blocks (the server's limit per command) are split by the kit into boxes of at most 32768 blocks (`fill ... block [mode]` keeps its extra words; a `blocks` count is then printed per box).
Without a bot, a `client` scenario (creative single-player world) also proves things: `summon`, `entities 32 zombie`, `wait 600`, `entities`, `@shot`. Its world starts at noon, so a summoned zombie or other undead burns and is gone before `wait 600` ends: `command time set night` (or `time 18000`) before the summon, a helmet, or `command effect give @e[type=minecraft:zombie] minecraft:fire_resistance infinite 0 true` (pitfalls 66).

Client scenario directives (besides `@shot`, `@key`, `@wait`):

| Directive | Effect |
|---|---|
| `@click X Y` (= `click-at X Y`) | **GUI pixels at the current GUI scale**: the window's pixels divided by the scale (a 1280x720 window has scale 3, so 426x240 GUI pixels; `ui`/`screen` bounds are in GUI pixels; a mod screen's click hook gets coordinates relative to the screen) |
| `@click-ui X Y` | the same click given in **screen pixels** of the window; the driver divides by the GUI scale (auto scale: the largest whole number leaving 320x240 GUI pixels, 3 at 1280x720) |
| `@look-block X Y Z` | aims at the block's centre (`look-at X+.5 Y+.5 Z+.5`), waits, aims again (retries) and prints `looking-at`; reliable for small blocks where `look-at block` says "no face visible" |
| `@stage [Y]` (also `@world flat`) | the client cannot create a flat world: this puts a 33x33 stone stage at Y (default 200) with 8 blocks of air above it and the player on it, before the first step |
| `@open-mod-config MODID` (also `@config-screen`) | opens the mod's config screen without coordinates: `options mods`, `ui` to find the search box, `click` it, `type` the mod's name (the crate's `horizon-mod.toml` `name` for its own id, else the id with `_`/`-` as spaces; the Mods list searches names and selects a lone match), `click-button Config`. Each step's `command -> reply` is in the replies; a missing search box says `failed`. Then `ui`, `@shot` and clicks act on the mod's screen |
| `give ITEM` then `select` | the kit waits 12 ticks between a `give` and the next `select` (the stack is not in the inventory for ~10 ticks) unless a `wait`/`@wait` already came |

Not supported: `@join`, `@hover`. Planners keep scenarios inside this list and mark the rest "manual".

**Content values.** A block declaration's `"sounds"` is the id of a block whose sound type to use (`"minecraft:oak_planks"`, not `"minecraft:wood"`). A bad content value crashes the server while it loads: the kit then prints the first error lines of the server log as the likely cause plus its last 40 lines (an early exit is detected within a second; it does not wait for the boot timeout).

## Settings

For `build`, `server`, `client`, `verify`: a flag, then an environment variable, then `horizon-porter.toml`.

| Setting | Flag | Environment | `horizon-porter.toml` key |
|---|---|---|---|
| prepared Horizon resources (needs `horizon-resources.json` or `asset-index.json`) | `--resources DIR` | `HORIZON_RESOURCES` | `resources` |
| a Horizon checkout to build against (default: a `horizon-src` beside the project or the working directory) | `--horizon-src DIR` | `HORIZON_SRC` | `horizon_src` |
| `horizon-ctl` (default: the shared target folder, where `build` links it from horizon-client-lib when none is found, then `<horizon-src>/target/{fast,release,debug}`, then `PATH`) | `--horizon-ctl EXE` | `HORIZON_CTL` | `horizon_ctl` |

| `horizon-bots` for `@bots` (default: `porter-bots` built into the shared target folder with a local checkout, else `<horizon-src>/target/*/horizon-bots`, else the PATH) | `--horizon-bots EXE` | `HORIZON_BOTS` | `horizon_bots` |

| the ONE cargo target folder of every mod's runner (default `<out>/.target`, beside the crate folders) | `--target-dir DIR` | `HORIZON_PORTER_TARGET` | `target_dir` |

**`verify` needs the resources.** Without `HORIZON_RESOURCES` (or `--resources`, or `resources` in `horizon-porter.toml`) the checks up to "assets: lang keys, models, textures" run and the "game runs" check fails with the missing-resources message, so `server` and `client` scenarios never start. Set it before the first `verify`.

The crate's own `cargo test` (run by `verify`) uses that folder too. All mods share it, so Horizon compiles once (first build ~6-15 min, then 20-45 s per mod); `warm` does the first build alone. Builds in one folder queue on cargo's lock: run one at a time. A second folder is a second cold build.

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

**Boot timeout and dependency options.** `server` and `verify` wait for `Done (` 300 s plus 1 s per 50 files in `assets/` and `data/`; `--boot-timeout SECS` or `HORIZON_PORTER_BOOT_TIMEOUT` overrides, and a timeout failure says so. `convert --dep <jar|crate>` (repeatable) names dependencies whose byte-identical files are not carried again; `verify` reports models of a foreign namespace as "assets: missing from an unported dependency: <ns>" (skipped, not failed).

**Quotes in client scripts.** `horizon-ctl script` splits each line like a shell and eats quotes, so the porter escapes the quotes, backslashes and `#` that sit inside `{...}` or `[...]` (SNBT and JSON arguments) when it writes the script: `data merge block 1 2 3 {id:"x"}` reaches the game with its quotes. Quotes outside braces keep their shell meaning (`say "a b"` is one argument). `looks_failed` reads a JSON reply by its `ok` flag and `chat` lines (an `options-get` reply with `key.keyboard.unknown` is no failure; `{"ok":true,"chat":["Expected literal ,"]}` is).

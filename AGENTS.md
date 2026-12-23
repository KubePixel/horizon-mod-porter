# horizon-mod-porter: instructions for agents

This file is the single source of instructions for coding agents (Codex reads it; Claude Code loads it
through `CLAUDE.md`, and the `/port-mod` skill follows the "Port a mod" section below).

## What this repository is

A Rust CLI that turns a NeoForge or Fabric mod (`.jar`, a jar renamed to `.zip`, a zip of jars, or a
modpack) into Horizon native Rust mod crates. [Horizon](https://github.com/KubePixel/kuberizon) is
Minecraft 26.3 rewritten in Rust; Java jars cannot run in it, so a mod is ported to a native Rust mod
against the `horizon-mod-api` crate.

The tool does the mechanical part: it carries the mod's content (assets and data, upgraded to 26.3),
generates a crate with a registration for every block and item and one stub per loader API the jar
references, and writes `PORTING.md`. The logic is then ported by you, from the mod's Java source.

Code map:

| File | What |
|---|---|
| `src/main.rs` | The CLI (`convert`, `report`, options) |
| `src/input.rs` | What an input is (by contents, never extension); zips of jars and modpacks |
| `src/convert.rs` | One mod into one crate: carry, scan, generate, safe overwrite |
| `src/classfile.rs`, `src/analyze.rs` | A small class-file reader (descriptors, bodies of constant lambdas, annotations, string constants) and what it finds: vanilla overrides, Mixins, menus, config specs, block classes |
| `src/blocks.rs` | Block declarations derived from blockstates, models and tags (template choice, `state_properties`, shapes, air-like blocks) |
| `src/registry.rs` | The mod's registration code (`--source` or `decompiled/`) read as text: block and item keys (literals, `String.format`, `+` patterns), `Properties` chains, class chains, `createBlockStateDefinition`, `registerDefaultState`, `getBurnTime` |
| `src/blockfix.rs` | The Java-aware pass over block declarations: template, `properties`, typed `state_properties`, `state_light`, fuel and stack size from `registry`; declares blocks with no twin on stone, drops unregistered ones, keeps item-only registrations items, moves recipes back from `outside/` |
| `src/assetfix.rs`, `src/datafix.rs` | Asset tidying (texture folders, root-level models and textures, empty namespaces, atlases, Forge markers, books, orphan models, own lang/GUI sprites a refused carry skipped) and 1.21 data (recipe ingredients, split or renamed tag entries, `#minecraft:dyeable` to per-item `crafting_dye` recipes and `cauldron_can_remove_dye`) |
| `src/structfix.rs` | What horizon-port-pack leaves in `outside/` though the game reads it as the mod's: files that replace vanilla's (`data/minecraft/`, not tags) become the data pack `data/<id>/vanilla_overrides/`, which `lib.rs` registers with `add_pack_finders`; a data-only jar's structure sets that stand on their own come back with what they reach |
| `src/blockconv.rs` | Puzzles Lib's `BlockConversionHandler`: the data files of the mod's block in place of a vanilla one and `src/block_conversion.rs` |
| `src/depdup.rs` | Drops carried files byte-identical to a dependency's (jars of the same zip or pack, `--dep`, ported libraries in libraries.md) and lists the rest of a dependency's namespace |
| `src/extras.rs` | `c:` tags used, recipe types, creative tab / menu / config declarations, override and Mixin to hook mappings, junk assets, packed libraries |
| `src/pack.rs`, `src/packcheck.rs` | `build-pack` (several crates in one generated runner: path dependencies, `ModEntry` list, `BUILT`, libraries first, each crate packaged and unpacked to `horizon-native-mods/<id>/`; `server-pack` / `client-pack` reuse the `drive` functions with a synthetic project `pack`) and `pack-check` (conflicts read from the crates' files before building) |
| `src/surface.rs` | `surface <library package> <crates...>`: each library class, call, field and event registration per dependent, from their Java |
| `src/scan.rs` | Loader APIs a jar references (constant pools and member names, via horizon-port-pack) |
| `src/api.rs` | `api <query>`: signatures and docs read from the current Horizon checkout (vocab source plus the compiled `mod_api_generated.rs` when fresh) |
| `src/hooks.rs`, `src/hooks.tsv` | Hook signatures (snapshot) and the hook catalog's answer per NeoForge name |
| `src/generate.rs` | The generated `Cargo.toml`, `horizon-mod.toml`, `src/lib.rs`, `src/content.rs` |
| `src/porting.rs` | `PORTING.md` and the multi-mod summary |
| `src/terms.rs`, `src/mixin_share.rs` | The terms accepted once before any work (disclaimer and Mixin sharing); `mixin-share` (rows the published table lacks, `--send` files them as an issue through `gh`); `pending` sends unsent rows before every command (required) |
| `src/decompile.rs` | `--decompile` with Vineflower (download, hash check, cache); the default of the agent workflow when there is no source |
| `src/net.rs` | Bounded, hash-checked, cached downloads (user cache folder) |
| `src/mappings.rs`, `src/remap.rs` | Remapping old jars to Mojang names before everything else: Mojang's official mappings, MCPConfig (SRG) or Fabric intermediary, composed in memory and applied by AutoRenamingTool / tiny-remapper run as `java -jar` (jar into `<out>/.remapped/`) |
| `src/parchment.rs` | Parchment parameter names and javadoc applied to decompiled Mojang-named code (tree-sitter, matched by method name and parameter types) |
| `src/official.rs` | Opt-in `--fetch-source`: the official GitHub source (tag for the jar's version) when the licence is open |
| `src/translate/` | `translate`: tree-sitter parse of `decompiled/` into the annotated pre-translation `src/ported/` (feature `ported`) and `TRANSLATION.md`; `map.rs` loads `docs/porting/java-map.tsv` (and the unverified hints table), `expr.rs` translates statements and expressions, `mod.rs` the whole-program index, the classes, skip routes and the report, `check.rs` the `--check` quarantine loop, `prelude.rs.in` the generated prelude (NBT, config builder, `AsAny`); the class model is in `docs/porting/translate.md` |
| `fixture/` | A tiny mod written for the tests (sources only; tests build the jar) |
| `docs/porting/` | The porting knowledge base: `api-map.md`, `host-methods.md` (generated by `tools/gen_api_map.py` from a Horizon checkout), `cookbook.md`, `pitfalls.md`, `cli-contract.md` |
| `.agents/roles/`, `.claude/agents/`, `.claude/skills/port-mod/` | The porting agents: role prompts (one source of truth), Claude Code subagents and the `/port-mod` orchestrator |
| `tools/` | `import_hopper.py` (imports [Hopper](https://github.com/hopper-rust/hopper)'s MIT-licensed mapping library: `python tools/import_hopper.py <hopper checkout> <horizon-src>` writes `docs/porting/java-map.hopper*.tsv` (loaded before `java-map.tsv`, so our rows win), `mixin-map.tsv` (read by `src/extras.rs`), `event-map.tsv` (read by `src/hooks.rs`), `hopper-config-gui.md`, `wanted-apis.md`; every row carries `hopper:<path>`; notice in `THIRD-PARTY-NOTICES.md`), `gen_api_map.py` (regenerates the API map: `python tools/gen_api_map.py <horizon-src>`), `api-map-hand.md` (its hand-written section) |

## Run it

```sh
cargo run -- convert path/to/mod.jar --out out                      # -> out/<modid>/
cargo run -- convert mod.jar --source path/to/java/src --out out     # with the author's source
cargo run -- convert mods.zip --out out                              # every jar inside -> out/<modid>/, plus out/PORTING.md
cargo run -- convert pack.mrpack --out out [--fetch]                 # a modpack; --fetch downloads listed jars (Modrinth)
cargo run -- convert mod.jar --decompile --out out                   # Java into out/<modid>/decompiled/ (the agent workflow's default without --source)
cargo run -- convert mod.jar --fetch-source --out out                # opt-in: official source into out/<modid>/source/ (open licence; --allow-licence for unknown)
cargo run -- convert mod.jar --decompile [--no-parchment] [--no-remap]   # Mojang names first (SRG/intermediary jars are remapped), Parchment names in decompiled/
cargo run -- report mod.jar [--no-remap]                             # just the report, on stdout
cargo run -- convert mod.jar --decompile --translate --out out     # plus the annotated pre-translation: out/<modid>/src/ported/ + TRANSLATION.md
cargo run -- translate out/<modid> [--force] [--include-skipped] [--check] [--map extra.tsv]  # (re)translate decompiled/ (--force keeps the old src/ported as src.orig-N; --check type-checks and quarantines)
cargo run -- build out/<modid>                                       # build the crate (also: server, client, verify; see docs/porting/cli-contract.md)
cargo run -- verify out/<modid>                                      # build + scenarios -> out/<modid>/VERIFY.md, non-zero exit on failure
```

What an input is comes from its contents: a jar renamed to `.zip` converts exactly like the jar (same
output; the same metadata, assets, data and constant-pool references are read). A zip with jars
inside, or a modpack manifest, is the multi-mod case; a zip with only `data/` or `assets/` at its root
is a data-only mod. `--source` may be a folder or a zip; for a multi-mod input, a folder with one
subfolder per mod id (`<source>/<modid>/`).

## Port a mod

The goal: port the mod's **logic** quickly and mostly unattended, with evidence that it works. The same workflow runs in Claude Code
(`/port-mod`, subagents in `.claude/agents/`) and Codex (this section; you play the roles yourself, or spawn one agent per role if your
setup allows). **One source of truth for each role:** `.agents/roles/*.md` (core: `planner`, `worker`, `verifier`, `gap-reporter`; specialists below). Knowledge base:
`docs/porting/` (`api-map.md` Java to Horizon, `cookbook.md` recipes, `pitfalls.md` traps seen in real ports, `host-methods.md`,
`cli-contract.md` for what `build|server|client|verify` do, `libraries.md` for libraries already ported).
Read `pitfalls.md` "Converter output to check by hand" and "Scenarios" before porting. A port is not done until each problem in its REPORT.md
"Porter problems" is already a `pitfalls.md` entry, or has been added as a new one.

1. **Convert.** A jar alone is enough: `horizon-mod-porter convert <mod.jar> --decompile --translate --out out` is the **default** when the user gives no
   `--source` (whatever the mod's licence: conversion, decompiling, remapping, translating, building, verifying and packing are never gated on it; the notice informs and the user
   is responsible). With the author's source: `convert <mod.jar> --source <java source> --out out`. With `--fetch-source` the official source is used when the licence allows it
   (open licence, GitHub), else it falls back to decompiling. The crate is `out/<modid>/`. Read `out/<modid>/PORTING.md`: identity, carried content, every referenced loader API with
   its Horizon answer, block declarations to check (marked guesses), recipe types, `c:` tags, Mixins and overrides, missing parts, checklist.
   **Pre-translate** (when the Java is `decompiled/`; add `--translate` to `convert --decompile`, or run `horizon-mod-porter translate out/<modid>`).
   Every class gets a Rust module `out/<modid>/src/ported/<package>/<class>.rs` (feature `ported`, off until you enable it module by module) with
   fields, translated signatures, mechanically translated bodies, one `//~ java:` comment per original line, the mapped Horizon call where
   `docs/porting/java-map.tsv` has one and `todo!("java: <call>; horizon: <guess or unmapped>")` where it has not, and a `//~ horizon: hook ...`
   note on every override or event listener naming the hook it belongs to. `out/<modid>/TRANSLATION.md` has the totals, the **ranked list of unmapped
   APIs** (the gap list), and per-package and per-class tables. The output contains decompiled lines: it stays in `out/`, never in a repository.
   **Teach the table:** when you learn a mapping, add a row to `docs/porting/java-map.tsv` (shared) or to `out/<modid>/java-map.tsv` (this mod only):
   `call<TAB>Owner<TAB>method<TAB>arity<TAB>template<TAB>result type<TAB>note`, template with `$0` receiver, `$1..$9` arguments, `$*` all arguments,
   `host` the hook's host argument; `type`, `field` and `super` rows are described in the file's header. `translate --force` then redoes the rest.
2. **Plan** (role `planner`; optional for a port of 5 units or fewer: list the units in the reply and write only the scenarios). With `TRANSLATION.md`: split units by package/subsystem (its "By package" table), cluster by route and by todo load. Read the Java by feature and write `out/<modid>/PLAN.md`: independent **work units**, each with the Rust and data
   files it touches, its dependencies, and a verify scenario (`out/<modid>/scenarios/<unit>.server|client`). Units that touch the same file are
   ordered or merged. Gaps (no Horizon route) are marked now. Mixins go through `mixin-porter` first, libraries are looked up in `docs/porting/libraries.md`, and each unit has a `kind` (`logic`, `client`, `content`) that names its owner role.
3. **Port the units** (role `worker`, one unit each). **Start from `src/ported/<class>.rs`, do not write the system from the Java:** read the `//~ java:`
   lines against the translation, fix the `todo!`s (the message holds the Java call and the best guess), move the code into the hooks and Parts the `//~ horizon:`
   notes name (`src/lib.rs`, a `BlockPart`...), delete the class from `src/ported/` when it lives in the real modules (when none is left to use, `horizon-mod-porter translate out/<modid> --drop` removes `src/ported/`, its `mod` line and the `ported` feature), and enable the `ported` module by
   module (`cargo check --features ported`; the crate itself must build without it). Translated structs are plain data: fields and `new` are mechanical,
   superclass behaviour (`super`), `instanceof`, anonymous classes and NBT are the usual `todo!`s. Map every other Java call with `api-map.md`, follow `cookbook.md`, put pure rules in testable
   code, un-comment only the `//~ ` stubs you port, add unit tests, then `horizon-mod-porter build out/<modid>`, `cargo test` (with `CARGO_TARGET_DIR` set to the kit's shared target folder, or it compiles Horizon again), and the unit's
   scenarios with `horizon-mod-porter server|client out/<modid> <script>` until green. Independent units may run in parallel (separate git
   worktrees, separate `CARGO_TARGET_DIR`); dependent ones in order. A missing Horizon API goes to role `gap-reporter`: a `GAPS.md` entry with the
   exact hook or host method wanted and a workaround; never invented behaviour. `gap-implementer` then builds it in the user's Horizon fork when they have one.
4. **Verify** (role `verifier`). `horizon-mod-porter verify out/<modid>` builds, runs every scenario and writes `VERIFY.md` (exit code non-zero on
   any failure). Open the screenshots and read the server output; file each failure in `ISSUES.md` with expected, seen, evidence and suspect.
5. **Loop.** Workers fix the open issues, verify again. Stop when verify passes, or only gap-caused issues remain, or an issue survived 5 rounds
   (report it as blocked with its evidence).
6. **Report** `out/<modid>/REPORT.md`: feature checklist (percent per unit and the kind of evidence: unit test, server run, screenshot; drawing is
   0% without a screenshot), the `VERIFY.md` verdict, `GAPS.md` (one line each), approximations, what was not verified. Tick `PORTING.md`.
7. **Play it.** `horizon-launcher native-build out/<modid> --instance <instance> --trust-native-code`, then compare with the original.
   `cargo horizon-mod update` moves the `[native]` pin.

### Specialists and hand-offs

Roles never spawn each other; each ends its report with `NEXT:` lines and the orchestrator (the `/port-mod` main session, or you in Codex) starts the next role.

| Role | Does | Gets work from | Hands off to |
|---|---|---|---|
| `triage` | effort estimate and lane per mod (`data`, `small`, `medium`, `large`) | convert output | `pack-orchestrator`, the user |
| `pack-orchestrator` | many mods: order by dependency, parallel with a build cap, `PACK.md`, keeps going past failures | `triage` | per mod: the flow below; libraries first |
| `library-porter` | ports a shared library once, row in `docs/porting/libraries.md` | planner (unported library), pack order | dependents depend on it |
| `mixin-porter` | routes each Mixin: hook / Part / host method / data / attachment / native route / gap | planner (PORTING.md lists Mixins) | workers (routed units), `gap-reporter` |
| `content-fixer` | block declarations, models, lang, recipes, tags, loot: fast loop on `VERIFY.md` | planner (`content` units), verifier | verifier |
| `client-specialist` | renderers, models, overlays, particles, screens/menus, keybinds, sounds; opens its screenshots | planner (`client` units), verifier | verifier |
| `gap-reporter` | writes the `GAPS.md` entry and the workaround | worker, mixin-porter, client-specialist | `gap-implementer` |
| `gap-implementer` | builds the API in the user's Horizon fork (own worktree, branch handed back, never pushed) | `gap-reporter` | the worker removes the workaround after the user merges |

**Mixins are documented as mods are ported.** The fork's `docs/mod-api/mixin-targets.tsv` maps the vanilla members mods patch to Horizon (hook /
host / native / n/a / gap), keyed by 1.21.1 names with per-version name tables in `mixin-names/`. `mixin-porter` reads each unmapped target with REA
(`tools/rea_vanilla.py` in the fork) and adds its row, so every port widens the table; `gap-implementer` updates the row (gap to hook or host) when it
lands the API. Refresh the porter's copies after any change (see `mixin-porter.md` step 7).
**Shared routes.** Sharing is required: users accept, with the disclaimer, that the Mixin rows their ports add are sent back, and the porter sends
unsent rows before every command (a public issue labelled `mixin-share`; it stops while they cannot be sent). Maintainers import open ones with `python tools/import_mixin_shares.py` into `docs/porting/mixin-shared.tsv`; the porter
offers those as **shared, unverified** routes after the checked table and the Hopper map. Confirm one with REA, move it into the fork table, then close the issue.

A **data-only mod** (no Java classes of its own) skips planning: `convert`, `content-fixer`, `verify`. The user's Horizon fork path comes from them (default
`../horizon-src`); without one, gaps are only written down.

### Definition of done and evidence

Every role has a "Definition of done" in its file. The evidence kinds, weakest to strongest: *compiled* (proves nothing about behaviour), *unit test* (pure rules,
the Java's numbers), *server run* (a scenario's `@expect` lines or output), *screenshot* (opened and described). A claim without its evidence is written "not verified".
Drawing is 0% without a screenshot; a unit is `done` only with tests plus its scenario; a pass is read from `VERIFY.md`, never from a worker's report.

### Parallelism and build budget

- **One shared target folder.** The kit builds every mod's runner in the same folder (default `<out>/.target`; `--target-dir`, `HORIZON_PORTER_TARGET` or `target_dir` in
  `horizon-porter.toml` change it), so Horizon compiles once (first build ~6-15 min, later 20-45 s; `horizon-mod-porter warm` does the first one on its own).
  Builds in one folder queue on cargo's lock, so run one build at a time per folder; a second folder costs a second cold build. Do not edit the crate while a build runs.
- **`CARGO_BUILD_JOBS`.** Set it to about cores divided by the number of concurrent builds (default budget: 2 builds). Reading, planning, triage and
  screenshots are not builds and may run freely.
- **Never two builds of the same crate at once** (same target dir or same worktree): they block on the directory lock and waste the slot. Never build the Horizon
  fork's game crate twice either; `cargo check -p <crate>` while working, the full build only to run a scenario.
- **The 180 s foreground limit.** A shell call that may exceed it (build, `verify`, a server or client run) goes in the background; then wait for its completion
  notice. Do not poll with `sleep` or `until` loops, and do not start the same build again while one runs.
- One game client per machine at a time (ports, graphics memory); servers on distinct ports.

Building against a local Horizon checkout: when a `horizon-src` sits beside the project, `convert` writes an uncommitted `.cargo/config.toml` into the crate (a `[patch]` of `horizon-mod-api` to that checkout, git-ignored, never packed) so `cargo check`/`cargo test` use the same Horizon the kit runs; `cargo test` through the kit uses the shared target folder (no second cold build). `convert` also writes `<out>/.gitignore` (`/.target/`, per-crate `target/`, `decompiled/`, `src/ported/`, `.cargo/`). Otherwise the commented `path` line in the crate's `Cargo.toml`, or
`cargo check --config 'patch."https://github.com/KubePixel/kuberizon".horizon-mod-api.path="../horizon-src/crates/horizon-mod-api"'`.

### Headless, one command

The user starts a whole port and walks away; **these runs execute commands on their machine** (cargo, a game server, a game window, git) without
asking, and that is their responsibility (README "Port a mod with an AI agent"):

```sh
claude -p "/port-mod path/to/mod.jar --source path/to/java/src" --allowedTools "Bash,Edit,Write,Read,Glob,Grep,Agent"
codex exec --sandbox danger-full-access "Port path/to/mod.jar to Horizon: follow AGENTS.md section 'Port a mod' and the roles in .agents/roles/. Source: path/to/java/src. Output in out/."
```

## Rules

- Port only from the source the user provides (`--source`), from `source/` when the user ran
  `--fetch-source` (official repository; only this download is licence-gated: open licence, `--allow-licence` for unknown, never ARR; refused or none, decompile instead),
  or from `decompiled/` (the default for a jar alone, any licence). Never fetch, read or guess a third party's code otherwise. Prefer official source over decompiled code.
  Never commit or publish decompiled code; `package` of a mod whose licence is not open warns that distributing the `.hmod` needs the author's permission, and still packs.
- Never commit or publish `decompiled/` (the generated `.gitignore` excludes it). Decompiled code is the
  mod author's work; the user is responsible for having the right to use it (see `PORTING.md`).
- Keep the behaviour: a port does what the original does, numbers and edge cases included. When Horizon
  lacks a hook, say so in `PORTING.md` instead of inventing behaviour.
- Unattended runs (`claude -p`, `codex exec`) run commands on the user's machine; stay inside the working copy, never touch files outside it, never push, publish or upload, except the Mixin sharing the terms require (the porter sends new table rows itself before each command; `mixin-porter.md` step 8).
- Never put a user's name or email in generated files or commits.
- This repository never commits third-party jars, mappings, Parchment data or decompiled code. Tests use `fixture/` and tiny fake mappings written in the test; the real downloads run only in `#[ignore]` tests.

## Horizon's API docs

- The modding book: <https://github.com/KubePixel/kuberizon/tree/main/docs/modding/src>
  (start with `start/first-mod.md`, `start/writing-hooks.md`, `concepts/parts.md`,
  `concepts/registry-keys.md`).
- Hook declarations (one file per hook, with its NeoForge and Fabric counterparts):
  <https://github.com/KubePixel/kuberizon/tree/main/crates/horizon-mod-vocab/src/hooks>
- NeoForge coverage: <https://github.com/KubePixel/kuberizon/blob/main/docs/neoforge-events-coverage.md>,
  <https://github.com/KubePixel/kuberizon/blob/main/docs/neoforge-parity.md>,
  <https://github.com/KubePixel/kuberizon/blob/main/docs/design/mod-api/neoforge-extensions.md>.
- Porting packs: <https://github.com/KubePixel/kuberizon/blob/main/docs/modpacks.md>.

### Look up a NeoForge method's Horizon equivalent

1. `PORTING.md` already answers every name the jar references.
2. For another name, run `horizon-mod-porter api <name>` (a hook, host method, Part method, type, `Owner::method` or the NeoForge name): it prints the signature
   and doc comment from the CURRENT Horizon checkout and is the authoritative reference (the generated `api-map.md`/`host-methods.md` are pinned to the rev at their top). Without
   it, search the hook declarations for it:
   `grep -rn "neoforge = \".*ServerTickEvent" crates/horizon-mod-vocab/src/hooks` in a Horizon checkout
   (or GitHub code search in `KubePixel/kuberizon`). The `fn` after the match is the hook; its doc comment
   says when it fires, which side, and how to cancel or answer.
3. Extension methods (`IBlockExtension.getLightEmission`) are usually Part methods (`BlockPart`,
   `ItemPart`, `EntityPart`); capabilities are mod API constants (`mod_api::ITEMS`).
4. Not found: check `docs/neoforge-events-coverage.md` for why (data, load phases, no hook).

## Develop this tool

- Rust toolchain stable; Java (JDK 21+) for the fixture tests (`javac`; tests skip without it).
- The Horizon crates are git dependencies on `KubePixel/kuberizon` at the commit in
  `src/horizon_rev.txt`. Against a local checkout, add an uncommitted `.cargo/config.toml`:

  ```toml
  [patch."https://github.com/KubePixel/kuberizon"]
  horizon-port-pack = { path = "../horizon-src/crates/horizon-port-pack" }
  horizon-mod-package = { path = "../horizon-src/crates/horizon-mod-package" }
  ```
- `cargo test` runs the unit and fixture tests. `cargo test -- --ignored` also `cargo check`s generated
  crates against `HORIZON_SRC` (default `../horizon-src`) and downloads Vineflower.
- Moving to a newer Horizon: update the `rev` in `Cargo.toml` and `src/horizon_rev.txt` (it must be a commit on `KubePixel/kuberizon`), build any crate
  that depends on `horizon-mod-api` from that checkout, then
  `cargo run --example snapshot_hooks -- <checkout> <target>/debug/build/horizon-mod-vocab/*/out/mod_api_generated.rs` (the newest one)
  and run `cargo test -- --ignored every_hook_stub_cargo_checks`. `python tools/gen_api_map.py <checkout>` pins the same rev at the top of the docs; a test checks they agree. Remapping, Parchment and `--fetch-source` need the network
  (`cargo test -- --ignored` runs those tests); the remapper jars are pinned by SHA-256 in `src/remap.rs`, the rest is checked against the servers' published hashes.
- Mixin targets: `docs/porting/mixin-targets.tsv` is a copy of the fork's `docs/mod-api/mixin-targets.tsv`. Refresh it with
  `cp <horizon-src>/docs/mod-api/mixin-targets.tsv docs/porting/mixin-targets.tsv`, then run the tests. `docs/porting/mixin-aliases.tsv`
  (1.21.1 names to the Hopper map's 26.x names) is ours; edit it by hand. `docs/porting/mixin-candidates.tsv` is a copy of the fork's
  generated `docs/mod-api/mixin-candidates.tsv` (vanilla members Horizon's doc comments say they port; `python tools/mixin_doc_index.py`
  there): `extras::mixin_route_in` falls back to it after the table and the Hopper map, as a `candidate` route. Refresh it the same way.
- Fabric API answers: `docs/porting/fabric-map.tsv` (events) and `fabric-injected-map.tsv` (injected interfaces) are copies of the fork's
  `docs/` files of the same names (refresh with `cp`, like the Mixin table); `docs/porting/fabric-classes.tsv` (the other API classes:
  registries, networking, renderers) is ours, by hand. `docs/porting/library-map.tsv` (ours, by hand) answers the loader-abstraction libraries the same way (Architectury, Puzzles Lib, Collective: their events to hooks, their calls to Horizon calls; the call templates are `java-map.tsv` rows): `scan` lists every member of `dev.architectury`, `fuzs.puzzleslib` and `com.natamus.collective` a jar references, so PORTING.md shows them as `Library` rows. `hooks::fabric` reads all four: a 1.21.x name is also tried in its 26.3 spelling
  (`World` to `Level`) and a callback type (`ClientTickEvents.EndWorldTick`) picks its event field.
- Block class tags: `docs/porting/block-classes.tsv` (vanilla block class TAB `horizon:class/*` tag, read by `translate` for `instanceof`) is the
  table of the fork's `docs/modding/src/how-to/world/block-class-tags.md`, columns swapped; refresh it from that table after the fork adds classes.
- Mixin names per Minecraft version: `docs/porting/mixin-names/<V>.tsv` (generated, see its README; `cargo run -- mixin-names ...`) translate a jar's V-named Mixin target to the table's 1.21.1 names (`src/mixin_names.rs`, used by `extras::mixin_route_in`). Regenerate after the table changes.
- Commits: plain messages, no co-author trailers.
- After moving to a newer Horizon, regenerate the API map: `python tools/gen_api_map.py <horizon-src>` and commit `docs/porting/`.

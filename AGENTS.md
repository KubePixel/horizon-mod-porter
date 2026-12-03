# horizon-mod-porter: instructions for agents

This file is the single source of instructions for coding agents (Codex reads it; Claude Code loads it
through `CLAUDE.md`, and the `/port-mod` skill follows the "Port a mod" section below).

## What this repository is

A Rust CLI that turns a NeoForge or Fabric mod (`.jar`, a jar renamed to `.zip`, a zip of jars, or a
modpack) into Horizon native Rust mod crates. [Horizon](https://github.com/KubePixel/horizon) is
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
| `src/extras.rs` | `c:` tags used, recipe types, creative tab / menu / config declarations, override and Mixin to hook mappings, junk assets, packed libraries |
| `src/scan.rs` | Loader APIs a jar references (constant pools and member names, via horizon-port-pack) |
| `src/hooks.rs`, `src/hooks.tsv` | Hook signatures (snapshot) and the hook catalog's answer per NeoForge name |
| `src/generate.rs` | The generated `Cargo.toml`, `horizon-mod.toml`, `src/lib.rs`, `src/content.rs` |
| `src/porting.rs` | `PORTING.md` and the multi-mod summary |
| `src/decompile.rs` | Opt-in `--decompile` with Vineflower (download, hash check, cache) |
| `fixture/` | A tiny mod written for the tests (sources only; tests build the jar) |

## Run it

```sh
cargo run -- convert path/to/mod.jar --out out                      # -> out/<modid>/
cargo run -- convert mod.jar --source path/to/java/src --out out     # with the author's source
cargo run -- convert mods.zip --out out                              # every jar inside -> out/<modid>/, plus out/PORTING.md
cargo run -- convert pack.mrpack --out out [--fetch]                 # a modpack; --fetch downloads listed jars (Modrinth)
cargo run -- convert mod.jar --decompile --out out                   # opt-in: Java into out/<modid>/decompiled/
cargo run -- report mod.jar                                          # just the report, on stdout
```

What an input is comes from its contents: a jar renamed to `.zip` converts exactly like the jar (same
output; the same metadata, assets, data and constant-pool references are read). A zip with jars
inside, or a modpack manifest, is the multi-mod case; a zip with only `data/` or `assets/` at its root
is a data-only mod. `--source` may be a folder or a zip; for a multi-mod input, a folder with one
subfolder per mod id (`<source>/<modid>/`).

## Port a mod

1. **Convert.** `horizon-mod-porter convert <mod.jar> --source <java source> --out <dir>` (add
   `--decompile` only if the user asks for it and has no source). The crate is `<dir>/<modid>/`.
2. **Read `PORTING.md`.** It lists the mod's identity, what was carried, every referenced loader API
   with its Horizon answer and coverage, what is missing, and a checklist.
3. **Find the logic.** From the user's `--source` if given; else from `decompiled/` if present; never
   from anywhere else. Go file by file through the checklist.
4. **Port into the generated hooks.** Each stub in `src/lib.rs` names the Java API it stands for and
   links its Horizon docs. Move the Java listener's behaviour into the stub. Per-block or per-item
   behaviour goes into the generated Part (`ModBlockPart`, `ModItemPart`...), attached in `register`
   to the keys in `src/content.rs` (`r.block_part(keys.blocks.glow_block, ModBlockPart)`). APIs
   answered by the mod API (capabilities) go into `register`. Stubs are commented out with `//~ `
   (an implemented hook subscribes the mod, so a fresh crate subscribes to nothing): remove the prefix of
   the ones you port and leave the rest. `PORTING.md` also lists block declarations to check (every one is
   a marked guess), the mod's recipe types (already registered raw in `register`), `c:` tags, Mixins and
   vanilla overrides with their hooks, and any libraries packed in the jar.
5. **Check.** `cargo check` (and `cargo test` if you added tests) in the crate. To build against a
   local Horizon checkout instead of the git dependency, use the commented `path` line in its
   `Cargo.toml`, or `cargo check --config 'patch."https://github.com/KubePixel/horizon".horizon-mod-api.path="../horizon-src/crates/horizon-mod-api"'`.
6. **Run in Horizon.** `horizon-launcher native-build <crate> --instance <instance> --trust-native-code`,
   then play and compare with the original. `cargo horizon-mod update` moves the `[native]` pin.
7. Tick the checklist in `PORTING.md` as you go; record what could not be reproduced.

## Rules

- Port only from the source the user provides (`--source`), or from `decompiled/` when the user ran
  `--decompile`. Never fetch, read or guess a third party's code otherwise.
- Never commit or publish `decompiled/` (the generated `.gitignore` excludes it). Decompiled code is the
  mod author's work; the user is responsible for having the right to use it (see `PORTING.md`).
- Keep the behaviour: a port does what the original does, numbers and edge cases included. When Horizon
  lacks a hook, say so in `PORTING.md` instead of inventing behaviour.
- Never put a user's name or email in generated files or commits.
- This repository never commits third-party jars, mappings or decompiled code. Tests use `fixture/`.

## Horizon's API docs

- The modding book: <https://github.com/KubePixel/horizon/tree/main/docs/modding/src>
  (start with `start/first-mod.md`, `start/writing-hooks.md`, `concepts/parts.md`,
  `concepts/registry-keys.md`).
- Hook declarations (one file per hook, with its NeoForge and Fabric counterparts):
  <https://github.com/KubePixel/horizon/tree/main/crates/horizon-mod-vocab/src/hooks>
- NeoForge coverage: <https://github.com/KubePixel/horizon/blob/main/docs/neoforge-events-coverage.md>,
  <https://github.com/KubePixel/horizon/blob/main/docs/neoforge-parity.md>,
  <https://github.com/KubePixel/horizon/blob/main/docs/design/mod-api/neoforge-extensions.md>.
- Porting packs: <https://github.com/KubePixel/horizon/blob/main/docs/modpacks.md>.

### Look up a NeoForge method's Horizon equivalent

1. `PORTING.md` already answers every name the jar references.
2. For another name, search the hook declarations for it:
   `grep -rn "neoforge = \".*ServerTickEvent" crates/horizon-mod-vocab/src/hooks` in a Horizon checkout
   (or GitHub code search in `KubePixel/horizon`). The `fn` after the match is the hook; its doc comment
   says when it fires, which side, and how to cancel or answer.
3. Extension methods (`IBlockExtension.getLightEmission`) are usually Part methods (`BlockPart`,
   `ItemPart`, `EntityPart`); capabilities are mod API constants (`mod_api::ITEMS`).
4. Not found: check `docs/neoforge-events-coverage.md` for why (data, load phases, no hook).

## Develop this tool

- Rust toolchain stable; Java (JDK 21+) for the fixture tests (`javac`; tests skip without it).
- The Horizon crates are git dependencies on `KubePixel/horizon` at the commit in
  `src/horizon_rev.txt`. Against a local checkout, add an uncommitted `.cargo/config.toml`:

  ```toml
  [patch."https://github.com/KubePixel/horizon"]
  horizon-port-pack = { path = "../horizon-src/crates/horizon-port-pack" }
  horizon-mod-package = { path = "../horizon-src/crates/horizon-mod-package" }
  ```
- `cargo test` runs the unit and fixture tests. `cargo test -- --ignored` also `cargo check`s generated
  crates against `HORIZON_SRC` (default `../horizon-src`) and downloads Vineflower.
- Moving to a newer Horizon: update the `rev` in `Cargo.toml` and `src/horizon_rev.txt`, build any crate
  that depends on `horizon-mod-api` from that checkout, then
  `cargo run --example snapshot_hooks -- <checkout> <target>/debug/build/horizon-mod-vocab-*/out/mod_api_generated.rs`
  and run `cargo test -- --ignored every_hook_stub_cargo_checks`. Not done yet: remapping Forge 1.20.1-1.20.4
  SRG and Fabric intermediary names to Mojang names (it needs downloaded mappings with pinned hashes).
- Commits: plain messages, no co-author trailers.

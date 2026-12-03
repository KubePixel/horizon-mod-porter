# horizon-mod-porter

Convert a NeoForge (or Fabric) Minecraft mod into a [Horizon](https://github.com/KubePixel/horizon)
native Rust mod crate, with all of its content, and let Claude Code or Codex port its logic.

Horizon is Minecraft 26.3 rewritten in Rust. Java mods cannot run in it: a mod is ported to a native
Rust mod written against the `horizon-mod-api` crate. This tool does the mechanical part of that port.

## Disclaimer

This software is provided **as is, without warranty of any kind**. Whoever uses it is **solely
responsible** for how they use it and for having the rights or permission to convert, modify and
distribute the mods they process: respect each mod's licence and the Minecraft EULA. The authors and
contributors are not responsible for any use or misuse of this tool, nor for the converted output.

**Decompilation** (`--decompile`, off unless you pass it) produces Java code that is the mod author's
work. Using it is your sole responsibility: check the mod's licence, prefer the official source when
the licence is open, never redistribute or publish decompiled code, and distribute a port derived from
it only as the author's licence or permission allows. The authors of this tool are not responsible for
what you do with decompiled code.

This project is not affiliated with or endorsed by Mojang, Microsoft, NeoForge, Fabric or any mod author.

### Aviso legal (español)

Este software se ofrece **tal cual, sin garantía de ningún tipo**. Quien lo usa es el **único
responsable** de cómo lo usa y de tener los derechos o el permiso para convertir, modificar y distribuir
los mods que procesa: respeta la licencia de cada mod y el EULA de Minecraft. Los autores y
colaboradores no se hacen responsables de ningún uso o mal uso de esta herramienta ni del resultado
convertido. La **descompilación** (`--decompile`, solo si la pides) genera código que es obra del autor
del mod: usarlo es tu exclusiva responsabilidad; revisa su licencia, prefiere el código fuente oficial si
la licencia es abierta, no redistribuyas ni publiques el código descompilado y distribuye un port
derivado de él solo con la licencia o el permiso del autor. Este proyecto no está afiliado ni respaldado
por Mojang, Microsoft, NeoForge, Fabric ni ningún autor de mods.

## What it does

`horizon-mod-porter convert <mod.jar>` writes a ready-to-build crate, `<out>/<modid>/`:

| File | What |
|---|---|
| `Cargo.toml` | Depends on `horizon-mod-api` from KubePixel/horizon, pinned to the commit the stubs match |
| `horizon-mod.toml` | The Horizon manifest: id, name, version, authors, licence, description from the jar's metadata; `ported_from`; the `[native]` pin |
| `assets/`, `data/` | The mod's content, carried and upgraded to 26.3 formats by horizon-port-pack: blocks, items, models, textures, recipes, loot tables, tags, lang, worldgen |
| `src/content.rs` | A registration (registry key) for every block and item, plus the ids of its blockstates, item definitions, loot tables, recipes, tags and translation keys |
| `src/lib.rs` | A public `Mod` and its `Hooks` impl: `register` (with the mod's own recipe types registered raw), and one stub per NeoForge event, capability or extension method (and Fabric API callback, vanilla-method override and Mixin target that maps to a hook), with the Horizon hook's exact signature and a link to its docs. Stubs are **commented out** (`//~ `): remove the prefix of one to port it, so a fresh crate subscribes to nothing |
| `src/config.rs` | A config skeleton (file name, kind, option names from lang keys), when the jar registers a `ModConfigSpec` |
| `data/<id>/horizon/{creative_tab,menu}/` | A creative tab (from the jar's tab and `itemGroup.*` lang) and a menu declaration per menu class; the menu's slot counts are a marked guess |
| `PORTING.md` | Identity (with the Minecraft version and loader the jar targets), what was carried, every block declaration's derivation, `c:` tags used, recipe types, vanilla overrides and Mixins mapped to hooks, packed libraries, every referenced API with its Horizon equivalent and coverage, what is missing, and a checklist of logic to port |
| `outside/` | Files the carry could not place (other namespaces, files the game would refuse), for review |

- **Data-only mods** (blocks, items, recipes, worldgen... and no behaviour in code) convert fully.
- **Mods with code** get their content, the skeleton and the report; the logic is then ported, by you
  or your agent, from **your own source** (`--source`), file by file into the generated hooks.

How it reads a jar: its metadata (`neoforge.mods.toml`, `mods.toml`, `fabric.mod.json`), its assets and
data, and the names in its class files' constant pools (which events it listens to, which
capabilities and extension methods it uses). It does not decompile unless you pass `--decompile`.
Getting the mod's source is your business: use your own mod's source, or a source the licence lets
you use.

### Zips and modpacks

What an input is comes from its **contents, never its extension**:

- A jar renamed to `.zip` is still that mod and converts exactly like the jar (same output): the same
  metadata, assets, data and constant-pool references are read, and no class body is decompiled.
- A zip with jars inside (anywhere), a Modrinth `.mrpack`, a CurseForge zip (`manifest.json` +
  `overrides/`) or a Prism / MultiMC export converts every mod jar into `<out>/<modid>/`, in dependency
  order, plus a summary `<out>/PORTING.md`. Jars the pack only lists by download are reported as
  "not included", and downloaded (from Modrinth, by hash) only with `--fetch`.
- A zip with only `data/` or `assets/` at its root (a data or resource pack) converts as a data-only mod.

Archives are read with horizon-port-pack's zip-bomb guards, and entries with `..` or absolute names are
refused.

## Install

```sh
cargo install --git https://github.com/KubePixel/horizon-mod-porter
```

Needs a stable Rust toolchain. Java (17+) only for `--decompile`.

## Usage

```sh
horizon-mod-porter convert mymod.jar                                   # -> out/mymod/
horizon-mod-porter convert mymod.jar --source ~/code/mymod/src/main/java --out ports
horizon-mod-porter convert mymod.jar --source mymod-src.zip            # a zip of your source works too
horizon-mod-porter convert mods.zip --source ~/code/sources --out ports # <sources>/<modid>/ per mod
horizon-mod-porter convert pack.mrpack --out ports --fetch
horizon-mod-porter convert mymod.jar --decompile                        # opt-in, see the Disclaimer
horizon-mod-porter report mymod.jar                                     # only the report, on stdout
```

- `--out <dir>`: where crates go (default `out`).
- `--force`: regenerate an existing crate. Without it an existing folder is never touched; with it the
  generated files are rewritten, `assets/`, `data/` and `outside/` replaced, the previous `src/` kept as
  `src.orig-N/`, and everything else (your files, `decompiled/`) left alone.
- `--decompile`: decompile the classes into `<out>/<modid>/decompiled/` with
  [Vineflower](https://github.com/Vineflower/vineflower) (Apache-2.0). It is not bundled: on first use
  it is downloaded from Maven Central, checked against a SHA-256 pinned in the source and cached in your
  user cache folder; `--vineflower <jar>` uses a local copy. Before decompiling the tool prints the
  mod's licence and source URL from its metadata; the notice is repeated in `PORTING.md`. Skipped for a
  mod whose `--source` you give. The generated `.gitignore` excludes `decompiled/`.

Then build the crate: `cargo check`, and `horizon-launcher native-build out/mymod --instance <instance>
--trust-native-code` to play it in Horizon (see the
[native mod guide](https://github.com/KubePixel/horizon/blob/main/docs/modding/src/start/first-mod.md)).

## With Claude Code or Codex

The repository carries the instructions agents need:

- `AGENTS.md` (Codex, and every agent): the workflow, rules and where Horizon's API docs are.
- `CLAUDE.md` loads `AGENTS.md` for Claude Code, and `/port-mod <jar|zip> [source]` runs the workflow
  (`.claude/skills/port-mod/`).

The workflow: convert → read `PORTING.md` → port the logic from your `--source` (or `decompiled/`)
file by file into the generated hooks → `cargo check` → run it in Horizon.

## Limits

- The logic is not translated: hooks are stubs until ported. Only the APIs the class files name are
  found; behaviour reached through vanilla method overrides without a NeoForge extension is listed by
  class and method name in `PORTING.md`.
- Extension methods are matched by the vanilla package a class extends (`IBlockExtension` for blocks...)
  and kept only when the hook catalog knows the name.
- Fabric: content and identity convert; Fabric API classes are matched to hooks that list them as
  counterparts, others are reported for a lookup by behaviour.
- Mods for Minecraft before 1.21: their data is carried with horizon-port-pack's upgrades, and `PORTING.md`
  and the run print the detected Minecraft version and loader. Forge (SRG) and Fabric (intermediary) names
  are **not remapped yet**, so their API report and decompiled code use obfuscated member names.
- Block declarations come from the jar's data, not its code: the blockstate's properties choose a vanilla
  template that has all of them (six-way `facing`, `axis`, `waterlogged`; properties no template has are
  declared with `state_properties`; axis blocks use `basalt`, never a log), models give shapes (element
  boxes, rotated per variant) and invisibility (an empty model or an `AirBlock` class gives `minecraft:air`
  with no item), tags give `requires_tool` and the tool hint, and a block class whose name matches the
  block (`FooBlock` for `foo`) gives `waterlogged`, `ENTITYBLOCK_ANIMATED` and air. Hardness, resistance,
  sounds, map colour and light level live in code and are not carried (light constants are listed). Every
  derivation is a marked guess in `PORTING.md`.
- `c:` convention tags: the mod's own `data/c/tags/` files are carried; the tags its recipes and tags use
  are listed in `PORTING.md` and nothing is generated for them (Horizon has a built-in `c:` set).
- Menu slot counts, the creative tab icon and order, and config option defaults are not in the class
  files' structure: they are marked guesses or skeletons. Block entity type ids and the blocks they
  cover are not read (they are data built in code).
- `--decompile` also decompiles the jar-in-jar libraries (`META-INF/jarjar/`, `META-INF/jars/`), each into
  `decompiled/<library>/`; without it they are listed.

## Licence

LGPL-3.0-or-later, like Horizon. See [LICENSE](LICENSE).

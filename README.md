# horizon-mod-porter

Convert a NeoForge (or Fabric) Minecraft mod into a [Horizon](https://github.com/KubePixel/kuberizon)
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

**Mixin sharing (required).** The first time you run the porter it asks you to accept this disclaimer
together with Mixin sharing, a condition of using the porter (type `accept`; unattended runs pass
`--accept-terms` or set `HORIZON_PORTER_ACCEPT_TERMS=1`). When your ports resolve Mixin routes (new rows
of `docs/porting/mixin-targets.tsv`: vanilla class and member names, the Horizon route, a one-line note),
the next porter command sends those rows to the project as a public issue in this repository, through
your GitHub CLI (signed in: `gh auth login`), under this repository's licence. Nothing else is sent: no
mod or Mojang code, file contents, local paths or personal data. Shared rows are reviewed before they
join the table. While rows wait and cannot be sent, the porter stops until they are.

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

**Envío de mixins (obligatorio).** La primera vez que usas el porter te pide aceptar este aviso junto con
el envío de mixins, que es condición para usarlo (escribe `accept`; las ejecuciones desatendidas pasan
`--accept-terms` o `HORIZON_PORTER_ACCEPT_TERMS=1`). Cuando tus ports resuelven rutas de mixins (filas
nuevas de `docs/porting/mixin-targets.tsv`: nombres de clase y miembro de vanilla, la ruta en Horizon y
una nota de una línea), el siguiente comando del porter las envía al proyecto como un issue público en
este repositorio, con tu GitHub CLI (con sesión iniciada: `gh auth login`) y bajo la licencia del
repositorio. No se envía nada más: ni código de mods o de Mojang, ni contenido de archivos, rutas locales
o datos personales. Las filas se revisan antes de entrar en la tabla. Mientras haya filas pendientes que
no se puedan enviar, el porter se detiene hasta enviarlas.

## What it does

`horizon-mod-porter convert <mod.jar>` writes a ready-to-build crate, `<out>/<modid>/`:

| File | What |
|---|---|
| `Cargo.toml` | Depends on `horizon-mod-api` from KubePixel/kuberizon, pinned to the commit the stubs match |
| `horizon-mod.toml` | The Horizon manifest: id, name, version, authors, licence, description from the jar's metadata; `ported_from`; the `[native]` pin |
| `assets/`, `data/` | The mod's content, carried and upgraded to 26.3 formats by horizon-port-pack: blocks, items, models, textures, recipes, loot tables, tags, lang, worldgen |
| `src/content.rs` | A registration (registry key) for every block and item, plus the ids of its blockstates, item definitions, loot tables, recipes, tags and translation keys |
| `src/lib.rs` | A public `Mod` and its `Hooks` impl: `register` (with the mod's own recipe types registered raw), and one stub per NeoForge event, capability or extension method (and Fabric API callback, vanilla-method override and Mixin target that maps to a hook), with the Horizon hook's exact signature and a link to its docs. Stubs are **commented out** (`//~ `): remove the prefix of one to port it, so a fresh crate subscribes to nothing |
| `src/data.rs` | With `--decompile`/`--source`, when the Java reads `ResourceManager`: the mod's own text resources outside vanilla's folders (`assets/<id>/config/*.json`) embedded with `include_str!`, `data::get("ns:path")` and `data::list("ns:dir/")` |
| `src/config.rs` | The config: a TOML skeleton (file name, kind, `section.key = default`) when the jar registers a `ModConfigSpec`, and, with `--decompile`, its builder chain, Puzzles Lib's `@Config` classes and YACL's `@SerialEntry` classes as Rust |
| `data/<id>/horizon/{creative_tab,menu}/` | A creative tab (from the jar's tab and `itemGroup.*` lang) and a menu declaration per menu class; the menu's slot counts are a marked guess |
| `PORTING.md` | Identity (with the Minecraft version and loader the jar targets), what was carried, every block declaration's derivation, `c:` tags used, recipe types, vanilla overrides and Mixins mapped to hooks, packed libraries, every referenced API with its Horizon equivalent and coverage, what is missing, and a checklist of logic to port |
| `outside/` | Files the carry could not place (other namespaces, files the game would refuse), for review; `PORTING.md` counts them per folder |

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
- A version wrapper (a jar with no classes of its own whose `META-INF/jars/` hold one mod built for several
  Minecraft versions) converts the inner jar for the pack's Minecraft version, else the newest, alone or inside a pack.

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
horizon-mod-porter convert mymod.jar --decompile                        # see the Disclaimer (the AI workflow runs this by default without --source)
horizon-mod-porter report mymod.jar                                     # only the report, on stdout
horizon-mod-porter convert mymod.jar --decompile --translate           # plus an annotated Rust pre-translation of the Java
horizon-mod-porter translate out/mymod [--check]                       # translate an already decompiled crate (again: --force; --check quarantines what does not type-check)
```

- `--out <dir>`: where crates go (default `out`).
- `--force`: regenerate an existing crate. Without it an existing folder is never touched; with it the
  generated files are rewritten, `assets/`, `data/` and `outside/` replaced, the previous `src/` kept as
  `src.orig-N/` when someone may have edited it, and everything else (your files, `decompiled/`) left alone.
- `--decompile`: decompile the classes into `<out>/<modid>/decompiled/` with
  [Vineflower](https://github.com/Vineflower/vineflower) (Apache-2.0). It is not bundled: on first use
  it is downloaded from Maven Central, checked against a SHA-256 pinned in the source and cached in your
  user cache folder; `--vineflower <jar>` uses a local copy. Before decompiling the tool prints the
  mod's licence and source URL from its metadata; the notice is repeated in `PORTING.md`. Skipped for a
  mod whose `--source` you give. The generated `.gitignore` excludes `decompiled/`.
  For Mojang-named jars (NeoForge 1.20.5+, or remapped ones) the nearest [Parchment](https://parchmentmc.org)
  release (CC0, from maven.parchmentmc.org) is applied to the decompiled source afterwards: real parameter
  names and Minecraft's javadoc on methods that match a Minecraft method by name and parameter types
  (`--no-parchment` opts out; the choice is printed and kept in `PORTING.md`).
- `--fetch-source`: when the jar's metadata (`displayURL`, `issueTrackerURL`, a `sourcesUrl`-like key,
  `contact.sources`) or Modrinth (by the jar's hash) names a GitHub repository and the licence is open source
  (MIT, Apache-2.0, GPL family, MPL, BSD...), download the tag for the jar's version (else the default branch,
  with a warning) into `<out>/<modid>/source/` and use it as `--source`, preferred over decompiling. Repository,
  ref and licence go to `PORTING.md`. A licence that is unknown or custom needs `--allow-licence`; All Rights
  Reserved is never fetched. Nothing is fetched without the flag.

- `--translate` (with `--decompile`) and the `translate <out/modid>` command: parse the decompiled Java with
  tree-sitter and write, per class, a Rust module under `<out>/<modid>/src/ported/` (cargo feature `ported`,
  so the crate builds without it) plus `TRANSLATION.md`. Each module has the struct and fields, translated
  signatures, mechanical bodies with the original lines kept as `//~ java:` comments, the Horizon call where
  [`docs/porting/java-map.tsv`](docs/porting/java-map.tsv) knows it and `todo!("java: ...; horizon: ...")`
  where it does not, and the hook each vanilla override or event listener corresponds to. It is a starting
  point for the agents (they fix and move code instead of writing every system), not a finished port.
  `TRANSLATION.md` has the totals, the ranked list of unmapped APIs and a package/class table for planning.
  The output holds decompiled lines: keep it in your out folder, never publish it. Add rows to the
  mapping table (or a crate-local `java-map.tsv`) as you learn mappings; `translate --force` redoes the rest.

Then build the crate: `cargo check`, and `horizon-launcher native-build out/mymod --instance <instance>
--trust-native-code` to play it in Horizon (see the
[native mod guide](https://github.com/KubePixel/kuberizon/blob/main/docs/modding/src/start/first-mod.md)).

## Port a mod with an AI agent

`convert` does the mechanical part; an agent ports the **logic**. The repository carries a complete workflow for Claude Code and Codex:
convert, then plan, port independent units in parallel, verify in a real game server and client, and loop until it passes or only missing
Horizon APIs remain.

```sh
horizon-mod-porter convert mymod.jar --source ~/code/mymod/src/main/java --out out   # content + crate + PORTING.md
horizon-mod-porter build  out/mymod      # compile the crate
horizon-mod-porter server out/mymod scenarios/u1.server   # dedicated server with the mod, run a script, print the answers
horizon-mod-porter client out/mymod scenarios/u1.client   # offscreen client, screenshots into out/mymod/verify/
horizon-mod-porter verify out/mymod      # build + every scenario -> out/mymod/VERIFY.md, non-zero exit on failure
```

What the agents use (all in this repository):

| What | Where |
|---|---|
| Workflow and rules (Codex reads it, Claude Code loads it through `CLAUDE.md`) | `AGENTS.md`, section "Port a mod" |
| Role prompts, one source of truth (core: planner, worker, verifier, gap-reporter; specialists: gap-implementer, mixin-porter, client-specialist, content-fixer, library-porter, triage, pack-orchestrator) | `.agents/roles/*.md` |
| Claude Code subagents and the orchestrating `/port-mod` skill | `.claude/agents/`, `.claude/skills/port-mod/` |
| Java to Horizon map (generated from a Horizon checkout by `tools/gen_api_map.py`), host methods | `docs/porting/api-map.md`, `host-methods.md` |
| Recipes (blocks, block entities, menus, items, recipes, spawns, commands, config, networking, rendering, moving structures...) | `docs/porting/cookbook.md` |
| Traps found in real ports | `docs/porting/pitfalls.md` |
| Shared libraries ported once (GeckoLib, Curios, ...), read by the planner | `docs/porting/libraries.md` |

What the run produces in `out/<modid>/`: `PLAN.md` (units, files, scenarios), the ported crate with unit tests, `scenarios/`, `VERIFY.md` with
screenshots, `ISSUES.md`, `GAPS.md` (exact hooks or host methods Horizon still lacks, with the workaround used) and `REPORT.md` (feature
checklist with the evidence for each item). Interactive: open Claude Code here and type `/port-mod mymod.jar --source <src>`, or tell Codex
"port mymod.jar following AGENTS.md".

Specialists remove the measured bottlenecks: `gap-implementer` builds a missing Horizon API in your Horizon fork (own worktree, tests, docs, your
checkout path; the port continues with a workaround and you merge the branch), `mixin-porter` routes every Mixin to a hook or the native route,
`client-specialist` owns drawing and GUIs and reads its own screenshots, `content-fixer` fixes what `verify` flags in data and assets, `library-porter`
ports a shared library once, and for a whole modpack `triage` shows an estimate per mod before anything starts and `pack-orchestrator` runs the mods in
dependency order, in parallel with a build cap, tracking `PACK.md`. Hand-offs are in `AGENTS.md`, section "Port a mod".

### One command, no supervision

```sh
# Claude Code
claude -p "/port-mod mymod.jar --source ~/code/mymod/src/main/java" --allowedTools "Bash,Edit,Write,Read,Glob,Grep,Agent"
# Codex
codex exec --sandbox danger-full-access "Port mymod.jar to Horizon following AGENTS.md section 'Port a mod' and .agents/roles/. Source: ~/code/mymod/src/main/java. Output in out/."
```

The permission flags are what an unattended port needs: shell commands (`cargo`, `git`, the game's server and client), file edits and, in Codex,
a sandbox that allows building and launching the game. Flags change between versions; check `claude --help` and `codex exec --help`.

**Warning: an unattended run executes commands on your machine, decides for itself which ones, and edits files without asking. It can start
processes, use the network (crate and Horizon downloads) and write files. Run it in a throw-away checkout or a virtual machine, with nothing in
the working copy you cannot lose, and read the diff afterwards. What it does is your responsibility, as is having the rights to the mod and
its source (see the Disclaimer).** `--dangerously-skip-permissions` and `--dangerously-bypass-approvals-and-sandbox` are stronger still and
not needed.

## Limits

- The logic is not ported by `convert`: hooks are stubs until ported (`translate` adds an annotated, partly mechanical starting point for decompiled Java). Only the APIs the class files name are
  found; behaviour reached through vanilla method overrides without a NeoForge extension is listed by
  class and method name in `PORTING.md`.
- Extension methods are matched by the vanilla package a class extends (`IBlockExtension` for blocks...)
  and kept only when the hook catalog knows the name.
- Fabric: content and identity convert; Fabric API classes are matched to hooks that list them as
  counterparts, others are reported for a lookup by behaviour.
- Mods for Minecraft before 1.21: their data is carried with horizon-port-pack's upgrades, and `PORTING.md`
  and the run print the detected Minecraft version and loader. Forge/NeoForge 1.17-1.20.4 (SRG) and Fabric/Quilt (intermediary) jars are **remapped to Mojang names first**
  (before the scan, report, decompile and translate): Mojang's official mappings plus MCPConfig or Fabric intermediary are
  downloaded (hash-checked, cached in your user cache folder) and applied with AutoRenamingTool (LGPL-2.1) or
  tiny-remapper (LGPL-3.0) run as `java -jar` (Java 17+). The remapped jar is `<out>/.remapped/<modid>.jar`, never
  committed; Mojang's mappings are Mojang's and used locally. `--no-remap` skips it. Mixin refmaps are not remapped.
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

Part of the mapping data (`docs/porting/*hopper*`, `mixin-map.tsv`, `event-map.tsv`, `wanted-apis.md`) is imported from [Hopper](https://github.com/hopper-rust/hopper) (MIT, (c) 2026 selfmonoraque5 and the Hopper contributors); see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

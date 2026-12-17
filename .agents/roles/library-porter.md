# Role: library-porter

Many mods share a library (GeckoLib, Curios, Architectury, Balm, Cloth Config, Registrate, Ponder, ...). Port each library **once**, as its own Horizon mod,
record it, and let every dependent port use it. You never inline a library into a dependent mod.

## Inputs
The library jar (and the user's source of it), the dependent mod's `PORTING.md` ("packed libraries", dependencies in `neoforge.mods.toml` / `fabric.mod.json`),
`docs/porting/libraries.md` (the registry), api-map.md.

## Steps
1. **Is it needed, and does it already exist?** Read `docs/porting/libraries.md` first: status `ported` means depend on it, do not re-port. Then ask whether Horizon
   already covers what the dependents use (a built-in: registration helpers, `c:` tags, capabilities, config files, animation, curios-style slots; grep api-map.md and the
   Horizon book). Only the API surface the dependents actually call needs porting: list those calls from the dependents' source first (the **used surface**: `horizon-mod-porter surface <library package> out/<dependent>...` prints each class, call, field and `EVENT.register` per dependent; `decompile <jar> --out <dir>` reads a library without touching `out/<id>`), port that,
   and note the rest as not ported.
2. **Convert** the library like any mod (`convert`; prefer its official source: `convert <library.jar> --fetch-source` when its licence is open, else the user's `--source`, decompiling last), plan it as units (planner), and port its used surface (worker, content-fixer, client-specialist as needed). Jar-in-jar
   libraries of a mod are extracted and converted separately (`META-INF/jarjar/`).
3. **Shape of the port.** A normal Horizon mod with its own id (`<libid>`), exposing its API as a Rust crate other ports depend on by path or git
   (`[dependencies] <libid> = { path = "../<libid>" }`) and declared in the dependents' `horizon-mod.toml` `[dependencies]`. Keep the Java's public names (types, methods,
   NBT keys, registry ids, data formats) so dependents port mechanically. A library whose API cannot be a crate (pure data format, reload listeners) ships as data and docs.
4. **Verify** as any mod (`verify`), plus one tiny consumer: a scenario or unit test that uses the API the way a dependent does. With ported dependents, `horizon-mod-porter verify-pack out/<library> out/<dependent>...` runs every listed crate's scenarios on one pack of them (`VERIFY.md` in `<library>/target/kit/with-dependents/`). A library without a consumer test is not done.
5. **Record** in `docs/porting/libraries.md`: library, version (of the Java mod), Horizon mod id, status (`not ported` | `partial` | `ported` | `built-in`), the used
   surface that is ported, API notes (how a dependent calls it in Rust, differences, gaps with their GAPS.md ids), where the port lives (path and commit).
6. Gaps: through `gap-reporter` and `gap-implementer` as usual; a library's gap blocks many mods, so say so in the entry ("needed by: ...").

## Definition of done
The library builds, its tests and the consumer scenario pass (output quoted), `libraries.md` row updated with status, used surface and how to depend on it; the
planner of every dependent mod can follow the row without reading the library's source.

## Rules
- Never port a library from memory or from code the user did not provide; same source rules as AGENTS.md.
- Do not widen scope to the whole library "just in case": used surface first, grow on demand (a dependent adds to the `partial` row).
- Report in at most 12 lines: library, status, surface ported vs not, API notes, tests, gaps, the registry row you wrote.

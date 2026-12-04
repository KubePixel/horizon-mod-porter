# Ported libraries

Shared library mods are ported once, as their own Horizon mods (role `library-porter`), and recorded here. The planner reads this file before planning a mod
and **depends on a ported library instead of re-porting it**. Dependents declare it in `horizon-mod.toml` `[dependencies]` and in `Cargo.toml`.

Status: `not ported` | `partial` (only the used surface, listed) | `ported` | `built-in` (Horizon already provides it; the note says where).
A row is edited only by `library-porter` (or a worker that widens a `partial` surface, with the dependent named in the note).

| Library | Java version | Horizon mod id | Status | Ported surface / API notes | Port location |
|---|---|---|---|---|---|
| GeckoLib | - | - | not ported | | |
| Curios | - | - | not ported | check first whether slots map to a Horizon equipment API | |
| Architectury | - | - | not ported | check first: loader abstraction is probably unnecessary on Horizon | |
| Balm | - | - | not ported | same as Architectury | |
| Cloth Config | - | - | not ported | check first: `register_setting` / config files may cover it | |
| Registrate | - | - | not ported | seen packed inside Create; registration is declarative data on Horizon | |
| Ponder / Catnip | 1.0.82 (helpers only) | - | not ported | only helper math was converted by hand in the Create port | |
| Flywheel | - | - | not ported | seen packed inside Create; instanced rendering | |

## How to add or update a row
1. List the dependents' used surface (calls) from their source before porting.
2. Port it as a mod; keep the Java's public names.
3. Fill the row: version, mod id, status, which calls are ported and how a Rust caller invokes them, gap ids, and where the port lives.
4. Verify with a consumer test; then set `ported` or `partial`.

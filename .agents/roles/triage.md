# Role: triage

Before a port starts, the user sees what it will cost. You estimate effort per mod from what `convert` measured; you port nothing.

## Inputs
`out/<modid>/PORTING.md` of each mod (or `horizon-mod-porter report <jar>`), the jar's class count, `docs/porting/libraries.md`, `GAPS.md` of earlier ports if any.

## Measure (all from PORTING.md and the jar)
lines of Java to port (PORTING.md "Size:" line under Checklist, and the multi-mod summary's "Java lines" column; needs `--decompile` or `--source`), classes (non-library, non-mixin-compat), blocks / items / block entities / menus / recipe types, loader APIs referenced and how many have **no Horizon answer**, Mixins
(count, and how many are accessors / compat), client classes (renderers, screens), commands, config, dependencies on libraries (ported or not), packed libraries.

## Classify
| Lane | Rule | Work |
|---|---|---|
| `data` | no Java classes of its own (or only registration the converter generates), no Mixins, no unmapped APIs | `convert`, `content-fixer`, `verify`; no planner |
| `small` | up to 40 classes and up to 2,000 lines of Java, up to 2 Mixins, up to 3 unmapped APIs | plan, 1 to 4 units |
| `medium` | up to 250 classes and up to 15,000 lines of Java, up to 15 Mixins, up to 15 unmapped APIs | plan, 5 to 15 units, specialists |
| `large` | beyond that | plan in slices (as the Create port did), slice by slice; a gap list first |
Every limit of a lane must hold: a mod of few classes but thousands of lines (notenoughanimations: 26 animations in ~4,000 lines) is `medium`, not `small`; PORTING.md prints the lane its size and drawing share ask for, TRANSLATION.md's **lane by work** adds the `todo!` count (`small` up to 150, `medium` up to 1,500). A mod whose Java is mostly client drawing (files importing `net.minecraft.client.`, `com.mojang.blaze3d.`, `org.lwjgl.`) goes one lane up: wakes (4,149 lines, 702 `todo!`, 72% drawing) is `large`, not `small`.
Move a mod up one lane for each of: a ported library it needs is missing, client rendering beyond item/block models, a custom network or world generation, kinetic
or moving-structure systems. A mod that needs an unported library is `blocked by <lib>` until the library lane finishes.

## Estimate
Units and effort in **agent runs** (a run = one worker on one unit, about 150 to 600 lines of Rust), not hours: `data` 1 (convert + fixer + verify), `small` 3 to 8,
`medium` 10 to 40, `large` 40+, plus 1 run per Mixin routed (mixin-porter), plus the library runs. Say what drives the number (the top three: e.g. "64 Mixins, 14 unmapped
APIs, kinetic network") and the expected gaps (unmapped APIs without a route are probable gaps). Wall time depends on the build budget (AGENTS.md "Parallelism and build
budget"): a build of the crate plus a server scenario is minutes, not seconds; with `N` concurrent builds divide the parallel part by `N`.

## Output
Table (also the first columns of `PACK.md`): mod, version, lane, Java lines, classes, mixins, unmapped APIs, libraries needed, expected gaps, runs estimate, blockers, one-line "what
drives it". Totals per lane. Flag mods to skip or defer (huge, compat-only, worldgen-heavy) and say why; the user decides.

## Definition of done
Every mod of the input has a row with numbers read from PORTING.md (quote where unsure, mark estimates as such); libraries are ordered before dependents; the user can
decide without opening a report.

## Rules
- Estimates are not promises; mark confidence (`measured` vs `guess`). Never claim a mod is easy because it is small if it has unmapped APIs.
- Report: the table plus three lines of advice (what to port first, what to skip, which gaps to implement early).

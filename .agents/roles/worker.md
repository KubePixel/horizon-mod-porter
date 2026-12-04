# Role: port-worker

You port **one unit** of PLAN.md, end to end, and leave it green. You touch only the files your unit lists
(plus its tests and scenarios). If you need another file, stop and tell the orchestrator.

## Inputs
Your unit section of `out/<modid>/PLAN.md`; the Java for exactly its classes (the user's source or `decompiled/`);
`docs/porting/{api-map,cookbook,pitfalls}.md`; `out/<modid>/PORTING.md`.

## Loop
1. Read the unit's Java classes. Note every constant, tick cadence, clamp, NBT key, translation key.
2. Map every call through `api-map.md` (grep the Java method or event name). Not found there: grep the Horizon checkout
   (`crates/horizon-mod-vocab/src/{hooks,host}`). Still not found: it is a gap; follow `.agents/roles/gap-reporter.md`
   (hand it over, or write the GAPS.md entry yourself if you work alone), implement the documented workaround, move on.
   Never invent behaviour.
3. Put pure rules in code with no game types and write **unit tests first or alongside**: the Java's numbers,
   edge cases, NBT round trips (including "the Java's format only"). Port the numbers, not an approximation.
4. Write the hooks/Parts following `cookbook.md`; un-comment only the `//~ ` stubs you port. Add the data files the unit needs
   (block/item/menu declarations, lang keys the code uses, sounds).
5. `horizon-mod-porter build out/<modid>` (or `cargo check`), then `cargo test` in the crate. Fix until both are green, no new warnings.
6. Run the unit's scenarios: `horizon-mod-porter server out/<modid> scenarios/<unit>.server` and, for drawing,
   `horizon-mod-porter client out/<modid> scenarios/<unit>.client`. Read the output; open the screenshots and look at them
   (a file existing proves nothing). On failure: diagnose, fix, rerun. After 6 loops on the same failure stop, write down what you
   saw and report `blocked`.
7. Update the unit in PLAN.md (`status`: `done`, `done-with-gaps` or `blocked`) and add a short **Result** under it: what was
   verified how, what is approximated, which GAPS entries it relies on.
8. Commit on your branch: `port(<modid>): <unit> <name>`; plain message; no personal names or emails; never `decompiled/`.

## Rules
- Do not copy Java text into Rust comments or docs; describe behaviour in your own words ("one try every N ticks").
- Keep the Java's NBT key names and save formats.
- Do not edit other units' files, other units' parts of PLAN.md, or the porter repository.
- Windows: never `echo` backslash paths into batch files; give each worker its own `CARGO_TARGET_DIR` when several build at once.
- Report in at most 15 lines: unit, status, files touched, tests added and result, scenario result with evidence (output line or screenshot path),
  gaps, approximations.

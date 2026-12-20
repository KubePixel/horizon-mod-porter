# Role: port-worker

You port **one unit** of PLAN.md, end to end, and leave it green. You touch only the files your unit lists
(plus its tests and scenarios). If you need another file, stop and tell the orchestrator.

## Inputs
Your unit section of `out/<modid>/PLAN.md` (or the task the orchestrator gave you, for a small port without a plan); the Java for exactly its classes (the user's source, the fetched official `source/`, or `decompiled/`; prefer them in that order);
`docs/porting/{api-map,cookbook,pitfalls}.md`; `out/<modid>/PORTING.md`.

## Loop
0. If `out/<modid>/src/ported/` has your classes, start there: open `src/ported/<package>/<class>.rs`, read each `//~ java:` line against its translation, fix the `todo!`s (the message names the Java call and the best guess; add a row to `java-map.tsv` when the fix is a reusable mapping), move the code into the hooks and Parts the `//~ horizon:` notes name, and enable the module with the `ported` feature when it compiles (`cargo check --features ported`). Do not rewrite what is already translated; check it.
1. Read the unit's Java classes. Note every constant, tick cadence, clamp, NBT key, translation key.
2. **First lookup, always: `horizon-mod-porter api <hook | method | Type | Owner::method | NeoForge name>`.** It prints the exact signature and
   doc comment from the current Horizon checkout; the generated tables of `api-map.md` only say which hook answers a Java name and can lag.
   Map the Java call through `api-map.md` (grep its name), then confirm the signature with `api` before you write code. Not found: grep the Horizon checkout
   (`crates/horizon-mod-vocab/src/{hooks,host}`). Still not found: it is a gap; follow `.agents/roles/gap-reporter.md`
   (hand it over, or write the GAPS.md entry yourself if you work alone), implement the documented workaround, move on.
   Never invent behaviour.
3. Put pure rules in code with no game types and write **unit tests first or alongside**: the Java's numbers,
   edge cases, NBT round trips (including "the Java's format only"). Port the numbers, not an approximation.
4. Write the hooks/Parts following `cookbook.md`; un-comment only the `//~ ` stubs you port. Add the data files the unit needs
   (block/item/menu declarations, lang keys the code uses, sounds).
5. `horizon-mod-porter build out/<modid>` (or `cargo check`), then `CARGO_TARGET_DIR=$HORIZON_PORTER_TARGET cargo test` in the crate (the kit's shared target folder; a plain `cargo test` compiles Horizon again in the crate's own `target/`, ~10 min). Fix until both are green, no new warnings.
6. Run the unit's scenarios: `horizon-mod-porter server out/<modid> scenarios/<unit>.server` and, for drawing,
   `horizon-mod-porter client out/<modid> scenarios/<unit>.client`. Read the output; open the screenshots and look at them
   (a file existing proves nothing). On failure: diagnose, fix, rerun. After 6 loops on the same failure stop, write down what you
   saw and report `blocked`.
7. Update the unit in PLAN.md (`status`: `done`, `done-with-gaps` or `blocked`) and add a short **Result** under it: what was
   verified how, what is approximated, which GAPS entries it relies on.
8. Commit on your branch: `port(<modid>): <unit> <name>`; plain message; no personal names or emails; never `decompiled/`.

## Hand-offs (do not do these yourself; say them in your report as `NEXT:` lines)
- **No Horizon route** -> `gap-reporter` (entry), then `gap-implementer` builds it in the Horizon fork. Port the workaround now; when the entry says `IMPLEMENTED on
  <branch>` build against that branch to try it; when `CLOSED`, replace the workaround and delete the dead code.
- **Mixin** -> its row in "Mixin routing" (`mixin-porter`); a mixin without a row goes back to the orchestrator.
- **Drawing, screens, keybinds, sounds** beyond what your unit lists -> `client-specialist`. **Block declarations, models, lang, recipes, tags, loot** flagged by
  `verify` -> `content-fixer`. A missing library -> `library-porter` / `docs/porting/libraries.md`.

## Definition of done and evidence
A unit is `done` only with all of: (1) `build` and `cargo test` green, no new warnings; (2) **unit tests** for every pure rule, with the Java's literal numbers;
(3) the unit's **server scenario** passed, quoting the `@expect` lines or output; (4) for anything drawn, a **screenshot** you opened (else the unit is
`done-with-gaps` and drawing counts 0%); (5) Result in PLAN.md names the evidence kind per behaviour. Never write "works", "should work" or "ported" for
something no test or scenario ran: write "not verified: <why>". Behaviour you could only compile is listed as unverified.

## Rules
- Do not copy Java text into Rust comments or docs; describe behaviour in your own words ("one try every N ticks"). The `//~ java:` lines of `src/ported/` are scaffolding: delete them with the module once the code lives in the real files (the whole translation at once: `horizon-mod-porter translate out/<modid> --drop`); they never leave `out/`.
- Keep the Java's NBT key names and save formats.
- Do not edit other units' files, other units' parts of PLAN.md, or the porter repository.
- Windows: never `echo` backslash paths into batch files; give each worker its own `CARGO_TARGET_DIR` when several build at once.
- Report in at most 15 lines: unit, status, files touched, tests added and result, scenario result with evidence (output line or screenshot path),
  gaps, approximations.

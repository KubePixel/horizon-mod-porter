---
name: port-mod
description: Port a NeoForge or Fabric mod to a Horizon native Rust mod, mostly on its own. Use for "/port-mod <jar|zip> [source]", or when asked to convert or port a Minecraft mod jar (or a zip of mods, or a modpack) to Horizon.
---

# /port-mod <jar|zip> [source]

You are the **orchestrator**. The workflow is defined once, in `AGENTS.md`, section "Port a mod"; this skill is how Claude Code runs it
with subagents. The role prompts are shared with Codex in `.agents/roles/*.md`; the subagents in `.claude/agents/` only point at them.
Knowledge base: `docs/porting/` (`api-map.md`, `cookbook.md`, `pitfalls.md`, `host-methods.md`, `cli-contract.md`).

## Flow

1. **Convert.** From this repository: `cargo run --release -- convert <jar|zip> [--source <source>] --out out`
   (with no `--source`, run `convert <jar> --decompile --translate` by default, whatever the licence: it also writes the annotated pre-translation `out/<modid>/src/ported/` and `TRANSLATION.md`; add `--fetch-source` to prefer the official source when its licence allows, else it decompiles. Old Forge/Fabric jars are remapped to Mojang names first, decompiled code gets Parchment names; obfuscated jars are noted in PORTING.md and still decompiled). Crate: `out/<modid>/`. A zip of several mods: one crate each;
   run the **pack flow** (below) instead of the single-mod flow.
   A mod with no Java classes of its own is the **data lane**: spawn `content-fixer`, then `port-verifier`, and stop (no plan).
2. **Plan.** (Optional for a port of 5 units or fewer: skip PLAN.md and port directly with one worker; the scenarios still get written.) Spawn `port-planner` for the mod (it splits units by package/subsystem with `TRANSLATION.md`; the top unmapped APIs there are mapped in `docs/porting/java-map.tsv` or sent to `gap-reporter` first); if PORTING.md lists Mixins, spawn `mixin-porter` first or right after (its routing table goes into PLAN.md); an
   unported library the planner names goes to `library-porter` before the dependent's units start. It writes `out/<modid>/PLAN.md` (a units table with `depends`, files touched, status) and
   `scenarios/`. Read the table. If two units share a file, fix the plan before going on.
3. **Work.** Run units whose `depends` are all `done`:
   - Units that touch **different files** run in parallel: one `port-worker` per unit in a message with several Agent calls, each with
     `isolation: "worktree"` and its own `CARGO_TARGET_DIR`; merge each worktree branch back as it finishes (they do not conflict by
     construction; if one does, resolve it and rerun the unit's tests).
   - Units that share files, or any unit while only one machine slot is free, run one at a time in the main tree.
   - Workers **start from `src/ported/<package>/<class>.rs`** (fix the `todo!`s, move code into the generated hooks, enable the `ported` feature module by module) instead of writing from the Java; tell them their `src/ported/` modules. Mappings they learn go to `java-map.tsv` rows.
   - Spawn by unit `kind`: `logic` -> `port-worker`, `client` -> `client-specialist`, `content` -> `content-fixer`. Tell each: mod id, unit id.
   - Read the `NEXT:` lines of every report. A gap: spawn `gap-reporter`, then, if the user gave a Horizon checkout, `gap-implementer` (background, its own
     worktree; once per gap across all mods); the unit keeps its workaround and the port goes on. When the user merges a gap branch, spawn a worker to swap
     the workaround for the API. Never wait for a gap branch.
   - Respect the build budget (AGENTS.md "Parallelism and build budget"): at most 2 builds at once unless the user said more, never two builds of one crate,
     long runs in the background and wait for the completion notice (no polling).
4. **Verify.** Spawn `port-verifier`; each issue carries an `owner:` role. It runs `horizon-mod-porter verify out/<modid>`, reads VERIFY.md and screenshots, writes `ISSUES.md`.
5. **Loop.** For each open issue spawn its `owner` (`content-fixer` for data findings, `client-specialist` for drawing, `port-worker` for logic) on the unit named in
   it, then verify again.
   Stop when `verify: PASS`, or `PASS WITH GAPS` (only gap-caused issues remain), or after **5 rounds** on the same issue (report it as blocked
   with the evidence; never loop forever, never edit scenarios to make a failure pass).
6. **Report.** Write `out/<modid>/REPORT.md` and show the user: feature checklist with percent and evidence kind per unit, `VERIFY.md` verdict,
   `GAPS.md` (one line each), approximations, what was not verified, how to run it (`horizon-launcher native-build ...`).

## Pack flow (a zip of mods, a modpack, a folder of jars)

You are the `pack-orchestrator` (`.agents/roles/pack-orchestrator.md`). Convert all; spawn `triage` and show the user its table (estimates, lanes, blockers);
write `PACK.md`; run libraries first (`library-porter`, see `docs/porting/libraries.md`), data-lane mods at once, then the other mods in dependency order,
independent mods in parallel (each in its own worktree, own `CARGO_TARGET_DIR`, at most the build cap of concurrent builds), each mod following the single-mod
flow above. Rewrite `PACK.md` after every state change from the mods' `VERIFY.md` (never from workers' words). A blocked or failed mod gets its reason in
`PACK.md` and the run goes on; retry blocked mods once at the end. Subagents cannot spawn subagents: you run each mod's flow yourself and spawn only leaf roles.

## Rules (AGENTS.md "Rules")

- Port only from the user's own source, the fetched official `source/` or the `decompiled/` of the jar (the default, any licence); never fetch or guess third-party code otherwise; never commit or publish `decompiled/`;
  never copy Java into the repository; never put a user's name or email in any file or commit.
- Keep behaviour identical, numbers and edge cases included; missing Horizon API means a GAPS.md entry, not invented behaviour.
- The run executes commands on the user's machine (cargo, a game server, a client window). In a headless run the user took that responsibility;
  otherwise confirm before the first `server` or `client` run.
- Evidence beats claims: a unit is done only when its tests and scenarios pass.

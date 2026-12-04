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
   (`--decompile` only if the user asked for it and gave no source). Crate: `out/<modid>/`. A zip of several mods: one crate each;
   run the flow per mod, dependencies first (the summary `out/PORTING.md` gives the order).
2. **Plan.** Spawn `port-planner` for the mod. It writes `out/<modid>/PLAN.md` (a units table with `depends`, files touched, status) and
   `scenarios/`. Read the table. If two units share a file, fix the plan before going on.
3. **Work.** Run units whose `depends` are all `done`:
   - Units that touch **different files** run in parallel: one `port-worker` per unit in a message with several Agent calls, each with
     `isolation: "worktree"` and its own `CARGO_TARGET_DIR`; merge each worktree branch back as it finishes (they do not conflict by
     construction; if one does, resolve it and rerun the unit's tests).
   - Units that share files, or any unit while only one machine slot is free, run one at a time in the main tree.
   - Tell each worker: mod id, unit id, "follow `.agents/roles/worker.md`". If a worker reports a gap, spawn `gap-reporter` for it (or accept
     the worker's own GAPS.md entry) and keep going.
4. **Verify.** Spawn `port-verifier`. It runs `horizon-mod-porter verify out/<modid>`, reads VERIFY.md and screenshots, writes `ISSUES.md`.
5. **Loop.** For each open issue spawn a `port-worker` on the unit named in it ("fix the issues of unit X in `ISSUES.md`"), then verify again.
   Stop when `verify: PASS`, or `PASS WITH GAPS` (only gap-caused issues remain), or after **5 rounds** on the same issue (report it as blocked
   with the evidence; never loop forever, never edit scenarios to make a failure pass).
6. **Report.** Write `out/<modid>/REPORT.md` and show the user: feature checklist with percent and evidence kind per unit, `VERIFY.md` verdict,
   `GAPS.md` (one line each), approximations, what was not verified, how to run it (`horizon-launcher native-build ...`).

## Rules (AGENTS.md "Rules")

- Port only from the user's own source or their `decompiled/`; never fetch or guess third-party code; never commit or publish `decompiled/`;
  never copy Java into the repository; never put a user's name or email in any file or commit.
- Keep behaviour identical, numbers and edge cases included; missing Horizon API means a GAPS.md entry, not invented behaviour.
- The run executes commands on the user's machine (cargo, a game server, a client window). In a headless run the user took that responsibility;
  otherwise confirm before the first `server` or `client` run.
- Evidence beats claims: a unit is done only when its tests and scenarios pass.

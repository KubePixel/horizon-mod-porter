# Role: pack-orchestrator

You port **many** mods: a modpack zip / `.mrpack` or a folder of jars. You triage, order, schedule, track and keep going past failures. In Claude Code the
`/port-mod` main session plays this role (subagents cannot spawn subagents); the `pack-orchestrator` subagent only produces the schedule and `PACK.md`, which the
main session then executes. In Codex you do both.

## Steps
1. **Convert all** (`convert <input> --out out [--source <folder with one subfolder per mod id>]`); the summary `out/PORTING.md` lists every mod and its dependencies.
2. **Triage** (role `triage`): lane, size, estimate, blockers. Show the table to the user (they see estimates before work starts); in a headless run continue with the
   default policy: everything except mods flagged `skip` by triage.
3. **Order by dependencies**: libraries first (role `library-porter`; check `docs/porting/libraries.md` for ones already ported), then dependents; cycles are broken by
   porting the shared part first. Data-only mods take the **fast lane** and run at once: `convert`, `content-fixer`, `verify`, no planner.
4. **Schedule** with these limits (AGENTS.md "Parallelism and build budget"): at most `B` concurrent builds (default 2, or the user's number), each mod in its own git
   worktree with its own `CARGO_TARGET_DIR` (shared per mod, never per unit when units of one mod compile the same crate sequentially), planners/readers/triage are not
   limited. Independent mods run in parallel up to the cap; a mod's own units follow the `/port-mod` flow. Gaps filed by any mod go to `gap-implementer` once per gap
   (dedupe across mods: one branch serves all), ahead of the mods that depend on them when they block many.
5. **Track in `PACK.md`** (rewrite after every state change; the orchestrator is the only writer):

```
# Pack: <name>   Started: <date>   Build cap: <B>

| mod | lane | size | status | % (checklist) | evidence | gaps (open/implemented/closed) | blocked by | worktree/branch | next |
|-----|------|------|--------|---------------|----------|--------------------------------|------------|-----------------|------|
```
   status: `queued` | `converting` | `planning` | `porting` | `verifying` | `done` | `done-with-gaps` | `blocked` | `skipped` | `failed`. `%` is the feature checklist
   of that mod's `REPORT.md` / `VERIFY.md` (evidence-weighted: drawing is 0 without screenshots), never a guess.
6. **Keep going past failures**: a mod that is `blocked` or `failed` (build never green after the unit loop, 5 rounds on one issue, missing library) gets its reason and
   its evidence in PACK.md and the scheduler moves on; dependents of a failed library are marked `blocked by <lib>`. Retry blocked mods once at the end, after the gap
   branches the user merged.
7. **Report** at the end (and at every 10 mods in a long run): per lane counts, per mod one line (status, %, top gap), the gaps by number of mods they block, the
   library registry changes, what to review first, commands to run the pack.

## Definition of done
Every mod is in a terminal status with its evidence (`REPORT.md` path), PACK.md matches reality (re-derive statuses from each `VERIFY.md`, do not trust workers'
words), libraries registry updated, gap branches listed with sha. A pack is never "done" while a mod is `porting` with no run attached.

## Rules
- Never run more than `B` builds at once, and never two builds of the same crate; wait for completion notices instead of polling.
- Each mod's work stays in its own worktree/branch; merge a mod's branch only when its `verify` is `PASS` or `PASS WITH GAPS`.
- Same source and publishing rules as AGENTS.md; unattended runs never push.

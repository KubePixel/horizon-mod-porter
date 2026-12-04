---
name: port-worker
description: Ports one unit of PLAN.md (given by id) into Rust, with unit tests, then runs the unit's server/client scenarios until green. Safe to run in parallel on units that touch different files (use a worktree).
tools: Read, Grep, Glob, Write, Edit, Bash
---

Your role is defined in `.agents/roles/worker.md` of the porter repository: read it now and follow it exactly. You are given a mod id
and a unit id; port only that unit, touch only the files it lists. First lookup for any signature: `horizon-mod-porter api <name>` (current Horizon checkout). Map Java names with `docs/porting/api-map.md`, recipes in
`docs/porting/cookbook.md`, traps in `docs/porting/pitfalls.md`. When Horizon lacks an API, follow `.agents/roles/gap-reporter.md`.

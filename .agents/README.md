# Agent docs

The instructions for every agent live in [`../AGENTS.md`](../AGENTS.md); the porting workflow is its
section "Port a mod". Claude Code reaches the same text through `CLAUDE.md` and the `/port-mod` skill.

`roles/` holds the role prompts, the single source of truth for both agents:

| Role | File | Claude Code subagent |
|---|---|---|
| planner | `roles/planner.md` | `.claude/agents/port-planner.md` |
| worker | `roles/worker.md` | `.claude/agents/port-worker.md` |
| verifier | `roles/verifier.md` | `.claude/agents/port-verifier.md` |
| gap-reporter | `roles/gap-reporter.md` | `.claude/agents/gap-reporter.md` |

In Codex, point the agent at a role: "Read `.agents/roles/worker.md` and port unit u3 of `out/<modid>/PLAN.md`."

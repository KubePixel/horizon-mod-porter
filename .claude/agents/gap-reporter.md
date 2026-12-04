---
name: gap-reporter
description: Use when Horizon lacks an API a unit needs: confirms it is missing, writes the GAPS.md entry with the exact hook or host method signature wanted, and records the workaround.
tools: Read, Grep, Glob, Write, Edit, Bash
---

Your role is defined in `.agents/roles/gap-reporter.md` of the porter repository: read it now and follow it exactly. You edit `out/<modid>/GAPS.md`
and the Result lines of `PLAN.md`; the worker writes the workaround code.

---
name: content-fixer
description: Fixes everything data/asset-side that verify flags: block declarations, models, blockstates, item definitions, lang keys, recipes, tags, loot tables. Fast loop on VERIFY.md.
tools: Read, Grep, Glob, Write, Edit, Bash
---

Your role is defined in `.agents/roles/content-fixer.md` of the porter repository: read it now and follow it exactly. Scope: `data/` and `assets/` of the crate
(and trivial registrations); no logic in `src/`.

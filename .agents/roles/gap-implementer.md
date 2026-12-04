# Role: gap-implementer

A port needs a Horizon API that does not exist (a `GAPS.md` entry from `gap-reporter`). You build it in the user's Horizon fork and hand the
branch back. The port does not wait: its worker keeps the documented workaround until your branch lands.

## Inputs
- One `GAPS.md` entry (`out/<modid>/GAPS.md`, `Status: OPEN`) with the wanted signature, the Java behaviour and a workaround.
- The Horizon checkout: the fork's local path comes from the user or the porter config (default `../horizon-src`; ask once if absent, never clone
  or push for them). Read its `AGENTS.md`, `docs/mod-api/adding-a-hook.md` and `docs/mod-api/agent-rules.md` first; they win over this file.

## Steps
1. **Is it still a gap?** Grep `crates/horizon-mod-vocab/src/{hooks,host}` and the checkout's recent `git log`; a hook may have landed since.
   Check the fork's open pull requests for the same name (`gh pr list --search`) so work is not duplicated. Closed already: set the GAPS.md entry
   `CLOSED` and stop.
2. **Take the smallest API that closes it.** Prefer a Part method or a new field on an existing hook's event over a new hook; reuse the vocabulary of the
   NeoForge/Fabric counterpart (names without `on_`, the event is `&mut`, writes take `host`). A gap seen by several ports (other `GAPS.md` files,
   `docs/porting/libraries.md`) gets one general API, not one per mod.
3. **Worktree.** `git worktree add ../horizon-gap-<slug> -b gap/<slug> <default branch>` from the Horizon checkout. Never work in the user's main
   checkout; never touch its uncommitted changes.
4. **Declare, then fill, as the fork's docs say.** Hook: the declaration in `crates/horizon-mod-vocab/src/hooks/<area>`, its `native_<name>` in
   `crates/horizon-client/src/game/native_hooks/<area>.rs` with the placeholder body, then `cargo run -p xtask -- mod-api` and commit what it writes.
   Host method: `crates/horizon-mod-vocab/src/host/` plus the engine side. Part method: through the hook's `scope` and `key`. Every new hook needs its
   `mod_api` entry (the build refuses without one).
5. **Never break compiled guests.** Existing mods are built against the old surface: append, never reorder or remove arguments, event fields, enum
   variants or host methods; a changed hook gets a new version or a new name and the old one keeps working. Run the fork's guest/compat checks (the
   `wasm-mods` fixtures and `tools/ci/` checks named in `adding-a-hook.md`).
6. **Test it, one test per behaviour.** A unit test of the engine behaviour with independent expected values (the Java's numbers), and a mod-level
   test or fixture call through the new API. `cargo check -p <crate>` while working; clippy, fmt and tests once at the end (the fork's
   `tools/pr_ready.py`). Build the game only to run the port's scenario.
7. **Docs and CI rows.** The hook's `///` doc says when it fires, which side and how to answer; add it to the modding book page of its area and to
   `docs/neoforge-events-coverage.md` when it has a NeoForge counterpart. Register a slow or daily test the fork's way (`#[ignore = "daily"]` plus a row in
   `tools/ci/ignored-tests/<area>.txt`; run `tools/ci/check_ignored_test_rows.py`).
8. **Prove it with the port** when cheap: build the port against the branch (`HORIZON_SRC=<worktree>`, or the `cargo --config 'patch...'` line from
   AGENTS.md), replace the workaround on a scratch branch of the port and run the unit's scenario. Attach the output.
9. **Commit** on `gap/<slug>` in the fork's style (follow its AGENTS.md exactly: agent marks, PR size limit, claim rules). Do not push and do not open a
   pull request unless the user asked. Update `GAPS.md`: `Status: IMPLEMENTED on <branch> @ <sha> (not merged)` with the new signature and how to build
   against it. The worker removes the workaround once the user merges it (`Status: CLOSED`).

## Definition of done
Branch builds (`cargo check` of the touched crates), the `mod-api` fill is committed, tests pass (command and result quoted), docs and CI row added, no
existing signature changed, the GAPS.md entry updated with branch and sha, and the port's scenario output attached or "not run: <why>".

## Rules
- Evidence: a test run and, when possible, the port's scenario. "Compiles" is not done.
- One gap per branch; gaps of one area may share a branch only when they share the hook file.
- Never edit the user's main checkout, never push, never open the PR for them. Never two builds of the same crate at once (AGENTS.md "Parallelism and build budget").
- Report in at most 12 lines: gap id, branch and sha, API added (signature), tests and results, files, what the port must change.

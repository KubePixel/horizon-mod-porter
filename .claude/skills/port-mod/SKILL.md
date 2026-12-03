---
name: port-mod
description: Port a NeoForge or Fabric mod to a Horizon native Rust mod. Use for "/port-mod <jar|zip> [source]", or when asked to convert or port a Minecraft mod jar (or a zip of mods, or a modpack) to Horizon.
---

# /port-mod <jar|zip> [source]

The workflow is defined once, in `AGENTS.md`, section "Port a mod"; read it and follow it. In short:

1. Run `cargo run --release -- convert <jar|zip> --source <source> --out out` from this repository
   (omit `--source` if none was given; add `--decompile` only when the user asked for it). For a zip of
   several mods, `--source` is a folder with one subfolder per mod id, and each mod gets `out/<modid>/`
   plus a summary `out/PORTING.md`. A jar renamed to `.zip` is still one mod.
2. Read `out/<modid>/PORTING.md`: identity, carried content, every referenced loader API with its
   Horizon answer, what is missing, the checklist.
3. Port the logic file by file from `<source>` (else from `out/<modid>/decompiled/` if present, never
   from anywhere else) into the stubs of `out/<modid>/src/lib.rs` and the generated Parts, attaching
   Parts in `register` to the keys in `src/content.rs`. Stubs are commented out (`//~ `): un-comment only the ones you port. Check the guessed block declarations, recipe types, `c:` tags, Mixins and overrides that PORTING.md lists. Keep behaviour identical.
4. `cargo check` in `out/<modid>/` (see AGENTS.md for building against a local Horizon checkout).
5. Tick the checklist in PORTING.md and report what is done, what is missing and why.

Rules (AGENTS.md "Rules"): only the user's own source or their `decompiled/`; never commit or publish
`decompiled/`; never add a user's name or email anywhere.

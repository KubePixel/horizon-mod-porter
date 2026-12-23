//! horizon-mod-porter: a NeoForge or Fabric mod jar (or a zip of them, or a modpack) into
//! Horizon native Rust mod crates: content carried, registrations and hook stubs generated,
//! and a PORTING.md for the agent or person who ports the logic from the author's own source.
pub mod analyze;
pub mod api;
pub mod archive;
pub mod blockconv;
pub mod blockfix;
pub mod blocks;
pub mod assetfix;
pub mod datafix;
pub mod depdup;
pub mod registry;
pub mod classfile;
pub mod extras;
pub mod convert;
pub mod decompile;
pub mod generate;
pub mod hooks;
pub mod drive;
pub mod input;
pub mod intake;
pub mod kit;
pub mod kitcli;
pub mod logscan;
pub mod mappings;
pub mod meta;
pub mod mixin_census;
pub mod mixin_names;
pub mod mixin_share;
pub mod net;
pub mod official;
pub mod pack;
pub mod packcheck;
pub mod parchment;
pub mod remap;
pub mod porting;
pub mod scan;
pub mod structfix;
pub mod surface;
pub mod scenario;
pub mod script;
pub mod settings;
pub mod terms;
pub mod texcheck;
pub mod translate;
pub mod verify;

pub use convert::Options;

/// One line pointing to the disclaimer, printed by `--help` and every run.
pub const DISCLAIMER: &str = "DISCLAIMER: provided as-is, without warranty; you alone are responsible for having the rights to convert, modify and distribute the mods you process. See README.md#disclaimer.";

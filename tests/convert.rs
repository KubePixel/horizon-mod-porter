//! Builds the fixture mod (fixture/) with javac, converts it, and checks the generated crate.
//! Skipped, with a message, where javac is missing.
use horizon_mod_porter::{Options, convert::Scratch, decompile, generate, hooks, input};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixture")
}

fn files(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, base, out);
        } else {
            out.push((
                p.strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                p,
            ));
        }
    }
}

/// A zip of `entries` (archive name, file) at `path`.
fn zip(path: &Path, entries: &[(String, PathBuf)]) {
    let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, file) in entries {
        w.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(&fs::read(file).unwrap()).unwrap();
    }
    w.finish().unwrap();
}

fn zip_dir(path: &Path, dir: &Path) {
    let mut entries = Vec::new();
    files(dir, dir, &mut entries);
    zip(path, &entries);
}

/// The fixture mod's jar in `tmp`, or None (with a message) without javac.
fn fixture_jar(tmp: &Path) -> Option<PathBuf> {
    if !Command::new("javac")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("SKIPPED: javac is not on PATH; install a JDK to build the fixture mod");
        return None;
    }
    let classes = tmp.join("classes");
    let mut sources = Vec::new();
    for root in ["stubs", "src/main/java"] {
        files(&fixture().join(root), &fixture(), &mut sources);
    }
    let status = Command::new("javac")
        .arg("--release")
        .arg("21")
        .arg("-d")
        .arg(&classes)
        .args(sources.iter().map(|(_, p)| p))
        .status()
        .unwrap();
    assert!(status.success(), "javac failed");
    // The mod's own classes only: the stubs stand for NeoForge and Minecraft.
    let mut entries = Vec::new();
    files(&classes.join("com"), &classes, &mut entries);
    let resources = fixture().join("src/main/resources");
    files(&resources, &resources, &mut entries);
    let jar = tmp.join("fixturemod-1.2.3.jar");
    zip(&jar, &entries);
    Some(jar)
}

fn convert(input: &Path, out: &Path, opts: Options) -> input::Converted {
    input::convert(
        input,
        &Options {
            out: out.to_owned(),
            ..opts
        },
    )
    .unwrap()
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", p.as_ref().display()))
}

#[test]
fn fixture_jar_converts_to_a_crate() {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    let source = fixture().join("src/main/java");
    let done = convert(
        &jar,
        &out,
        Options {
            source: Some(source),
            ..Options::default()
        },
    );
    assert_eq!(done.rows.len(), 1);
    assert!(done.rows[0].code);
    let dir = out.join("fixturemod");

    let manifest = read(dir.join("horizon-mod.toml"));
    horizon_mod_package::manifest::Manifest::parse(&manifest).unwrap();
    for want in [
        "id = \"fixturemod\"",
        "version = \"1.2.3\"",
        "license = \"MIT\"",
        "authors = [\"Fixture Author\"]",
        "[native]",
    ] {
        assert!(
            manifest.contains(want),
            "manifest lacks {want}:\n{manifest}"
        );
    }
    let cargo = read(dir.join("Cargo.toml"));
    assert!(cargo.contains(&format!("rev = \"{}\"", hooks::rev())));
    assert!(cargo.contains("[workspace]"));

    for carried in [
        "assets/fixturemod/blockstates/glow_block.json",
        "assets/fixturemod/textures/block/glow_block.png",
        "assets/fixturemod/lang/en_us.json",
        "data/fixturemod/recipe/glow_block.json",
        "data/fixturemod/loot_table/blocks/glow_block.json",
        "data/fixturemod/horizon/block/glow_block.json",
        "data/minecraft/tags/block/mineable/pickaxe.json",
    ] {
        assert!(dir.join(carried).is_file(), "{carried} not carried");
    }

    let content = read(dir.join("src/content.rs"));
    assert!(
        content.contains("glow_block: r.block_key(\"fixturemod:glow_block\")"),
        "{content}"
    );
    assert!(content.contains("\"block.fixturemod.glow_block\""));
    let lib = read(dir.join("src/lib.rs"));
    for want in [
        "fn server_tick(&self",
        "fn player_logged_in(&self",
        "NeoForge `ServerTickEvent.Post` (hooked)",
        "impl BlockPart for ModBlockPart",
        "fn light_emission(&self",
        "`Capabilities.ItemHandler.BLOCK` -> `mod_api::ITEMS`",
        "content::Keys::request(r)",
    ] {
        assert!(lib.contains(want), "lib.rs lacks {want}:\n{lib}");
    }
    assert!(!lib.contains("todo!"));
    assert!(read(dir.join(".gitignore")).contains("/decompiled/"));

    let porting = read(dir.join("PORTING.md"));
    for want in [
        "| Licence | MIT |",
        "| Minecraft (declared) | [1.21.1,1.22) |",
        "NeoForge `PlayerEvent.PlayerLoggedInEvent` | hooked",
        "NeoForge `IBlockExtension.getLightEmission`",
        "- [ ] `com/example/fixturemod/GlowBlock.java`",
        "- [ ] `Hooks::server_tick`",
    ] {
        assert!(
            porting.contains(want),
            "PORTING.md lacks {want}:\n{porting}"
        );
    }

    // Safe overwrite: refused without --force; with it, the old src/ is kept.
    let again = input::convert(
        &jar,
        &Options {
            out: out.clone(),
            ..Options::default()
        },
    );
    assert!(again.unwrap_err().contains("--force"));
    convert(
        &jar,
        &out,
        Options {
            force: true,
            ..Options::default()
        },
    );
    assert!(dir.join("src.orig-1/lib.rs").is_file());
}

#[test]
fn a_jar_renamed_to_zip_converts_identically() {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let renamed = tmp.0.join("fixture.zip");
    fs::copy(&jar, &renamed).unwrap();
    convert(&jar, &tmp.0.join("a"), Options::default());
    convert(&renamed, &tmp.0.join("b"), Options::default());
    let (mut a, mut b) = (Vec::new(), Vec::new());
    files(&tmp.0.join("a"), &tmp.0.join("a"), &mut a);
    files(&tmp.0.join("b"), &tmp.0.join("b"), &mut b);
    assert_eq!(
        a.iter().map(|f| &f.0).collect::<Vec<_>>(),
        b.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    for ((name, x), (_, y)) in a.iter().zip(&b) {
        assert!(
            fs::read(x).unwrap() == fs::read(y).unwrap(),
            "{name} differs"
        );
    }
}

#[test]
fn a_zip_of_jars_converts_each_in_dependency_order() {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let lib = tmp.0.join("fixturelib-1.0.0.jar");
    zip_dir(&lib, &fixture().join("lib"));
    let pack = tmp.0.join("mods.zip");
    zip(
        &pack,
        &[
            ("mods/fixturemod-1.2.3.jar".into(), jar),
            ("mods/fixturelib-1.0.0.jar".into(), lib),
        ],
    );
    let out = tmp.0.join("out");
    let done = convert(&pack, &out, Options::default());
    let ids: Vec<&str> = done.rows.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["fixturelib", "fixturemod"]);
    assert!(!done.rows[0].code && done.rows[1].code);
    let summary = read(done.summary.unwrap());
    let (lib_at, mod_at) = (
        summary.find("`fixturelib`").unwrap(),
        summary.find("`fixturemod`").unwrap(),
    );
    assert!(lib_at < mod_at, "{summary}");
    assert!(summary.contains("data-only"));
    assert!(
        out.join("fixturelib/data/fixturelib/recipe/glowstone_from_dust.json")
            .is_file()
    );
    assert!(out.join("fixturemod/src/lib.rs").is_file());
}

#[test]
fn a_data_pack_zip_converts_as_a_data_only_mod() {
    let tmp = Scratch::new("test").unwrap();
    let pack = tmp.0.join("Fixture Datapack.zip");
    zip_dir(&pack, &fixture().join("datapack"));
    let out = tmp.0.join("out");
    let done = convert(&pack, &out, Options::default());
    assert_eq!(done.rows[0].id, "fixturepack");
    assert!(!done.rows[0].code);
    let dir = out.join("fixturepack");
    assert!(
        dir.join("data/fixturepack/recipe/stick_from_planks.json")
            .is_file()
    );
    assert!(read(dir.join("src/lib.rs")).contains("impl Hooks for Mod"));
    assert!(read(dir.join("PORTING.md")).contains("None: the jar references no NeoForge"));
}

/// The cached Vineflower jar, when a previous `--decompile` downloaded it.
fn cached_vineflower() -> Option<PathBuf> {
    let p = decompile::cache_dir()?.join(format!("vineflower-{}.jar", decompile::VERSION));
    p.is_file().then_some(p)
}

fn check_decompiled(opts: Options) {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    convert(
        &jar,
        &out,
        Options {
            decompile: true,
            ..opts
        },
    );
    let dir = out.join("fixturemod/decompiled");
    for class in ["FixtureEvents", "GlowBlock", "FixtureMod"] {
        assert!(
            dir.join(format!("com/example/fixturemod/{class}.java"))
                .is_file(),
            "{class}.java not decompiled"
        );
    }
    assert!(read(out.join("fixturemod/PORTING.md")).contains("## Decompiled code"));
}

#[test]
fn decompiles_with_a_local_vineflower() {
    match cached_vineflower() {
        Some(jar) => check_decompiled(Options {
            vineflower: Some(jar),
            ..Options::default()
        }),
        None => eprintln!(
            "SKIPPED: no cached Vineflower; run the ignored decompile test once to download it"
        ),
    }
}

#[test]
#[ignore = "downloads Vineflower from Maven Central and needs Java"]
fn decompiles_after_downloading_vineflower() {
    check_decompiled(Options::default());
}

/// `cargo check` of a generated crate against the Horizon checkout in `HORIZON_SRC`
/// (default `../horizon-src`), with the git dependency patched to it.
fn cargo_check(dir: &Path) {
    let horizon = std::env::var_os("HORIZON_SRC")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../horizon-src"));
    let api = horizon.join("crates/horizon-mod-api");
    assert!(
        api.is_dir(),
        "set HORIZON_SRC to a Horizon checkout ({} is missing)",
        api.display()
    );
    let patch = format!(
        "patch.\"https://github.com/KubePixel/horizon\".horizon-mod-api.path={:?}",
        api.to_string_lossy().replace('\\', "/")
    );
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gen-check");
    let out = Command::new(env!("CARGO"))
        .args(["check", "--quiet", "--config", &patch])
        .env("CARGO_TARGET_DIR", target)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo check failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "builds horizon-mod-api from a Horizon checkout (HORIZON_SRC)"]
fn generated_fixture_crate_cargo_checks() {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    convert(&jar, &tmp.0.join("out"), Options::default());
    cargo_check(&tmp.0.join("out/fixturemod"));
}

#[test]
#[ignore = "builds horizon-mod-api from a Horizon checkout (HORIZON_SRC)"]
fn every_hook_stub_cargo_checks() {
    // One crate with a stub for every hook of the snapshot: proves the snapshot matches the API.
    let tmp = Scratch::new("test").unwrap();
    let dir = tmp.0.join("all_hooks");
    fs::create_dir_all(dir.join("src")).unwrap();
    let all: Vec<String> = hooks::all().map(|h| h.name.to_owned()).collect();
    let plan = generate::Plan {
        id: "all_hooks".into(),
        version: "1".into(),
        original_id: "all_hooks".into(),
        neoforge: [(
            "Every.hook".to_owned(),
            hooks::Answer {
                coverage: "hooked",
                horizon: String::new(),
                stubs: all,
            },
        )]
        .into(),
        ..generate::Plan::default()
    };
    fs::write(dir.join("Cargo.toml"), generate::cargo_toml(&plan)).unwrap();
    fs::write(dir.join("src/lib.rs"), generate::lib_rs(&plan)).unwrap();
    fs::write(dir.join("src/content.rs"), generate::content_rs(&plan)).unwrap();
    cargo_check(&dir);
}

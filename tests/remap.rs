//! Remapping, Parchment and `--fetch-source` on tiny fixture jars written here with javac (stubs
//! stand for Minecraft; no third-party code or mappings are committed). The tests that download
//! mappings, remapper jars, Parchment or source are `#[ignore]`.
use horizon_mod_porter::{Options, convert::Scratch, input, mappings, remap};
use std::{fs, io::Write, path::{Path, PathBuf}, process::Command};

const TYPES: [(&str, &str); 7] = [
    ("net/minecraft/world/level/block/state/BlockState", "BlockState"),
    ("net/minecraft/world/level/Level", "Level"),
    ("net/minecraft/core/BlockPos", "BlockPos"),
    ("net/minecraft/world/entity/player/Player", "Player"),
    ("net/minecraft/world/InteractionHand", "InteractionHand"),
    ("net/minecraft/world/phys/BlockHitResult", "BlockHitResult"),
    ("net/minecraft/world/InteractionResult", "InteractionResult"),
];

fn javac() -> bool {
    Command::new("javac").arg("-version").output().is_ok_and(|o| o.status.success())
}

/// Compiles `files` (path, source) and returns the class files under `dir/classes`.
fn compile(dir: &Path, files: &[(String, String)]) -> PathBuf {
    let src = dir.join("src");
    let mut paths = vec![];
    for (p, text) in files {
        let f = src.join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, text).unwrap();
        paths.push(f);
    }
    let classes = dir.join("classes");
    let st = Command::new("javac").args(["--release", "21", "-d"]).arg(&classes).args(&paths).status().unwrap();
    assert!(st.success());
    classes
}

fn srg_jar(dir: &Path) -> PathBuf {
    srg_jar_with(dir, "MIT", "")
}

/// The SRG fixture with a licence and extra `[[mods]]` lines (`displayURL=...`).
fn srg_jar_with(dir: &Path, licence: &str, extra: &str) -> PathBuf {
    // `ty` keeps vanilla names but the stubs live in package net.minecraft: the descriptors must be
    // the real ones, so the fixture's types are declared under their real packages instead.
    let toml = format!("modLoader=\"javafml\"\nloaderVersion=\"[47,)\"\nlicense=\"{licence}\"\n[[mods]]\n{extra}modId=\"fix\"\nversion=\"1.0.0\"\ndisplayName=\"Fix\"\n[[dependencies.fix]]\nmodId=\"minecraft\"\nmandatory=true\nversionRange=\"[1.20.1]\"\nside=\"BOTH\"\n");
    real_named_jar(dir, "net/minecraft/world/level/block/Block", "m_6227_", ("META-INF/mods.toml", &toml))
}

fn fabric_jar(dir: &Path) -> PathBuf {
    let json = r#"{"schemaVersion":1,"id":"fix","version":"1.0.0","license":"MIT","depends":{"minecraft":"1.20.1"}}"#;
    real_named_jar(dir, "net/minecraft/class_4970", "method_9534", ("fabric.mod.json", json))
}

/// Like [`mod_jar`] but with the Minecraft types under their real package names.
fn real_named_jar(dir: &Path, base: &str, method: &str, meta: (&str, &str)) -> PathBuf {
    let fabric = base.contains("class_");
    let name = |n: &str| -> String {
        if fabric {
            match n {
                "BlockState" => "net.minecraft.class_2680",
                "Level" => "net.minecraft.class_1937",
                "BlockPos" => "net.minecraft.class_2338",
                "Player" => "net.minecraft.class_1657",
                "InteractionHand" => "net.minecraft.class_1268",
                "BlockHitResult" => "net.minecraft.class_3965",
                _ => "net.minecraft.class_1269",
            }
            .to_owned()
        } else {
            TYPES.iter().find(|(_, s)| *s == n).unwrap().0.replace('/', ".")
        }
    };
    let t = |i: usize| name(TYPES[i].1);
    let args = format!("{} a, {} b, {} c, {} d, {} e, {} f", t(0), t(1), t(2), t(3), t(4), t(5));
    let mut files: Vec<(String, String)> = (0..7)
        .map(|i| {
            let full = t(i);
            let (pkg, simple) = full.rsplit_once('.').unwrap();
            (format!("{}.java", full.replace('.', "/")), format!("package {pkg};\npublic class {simple} {{}}\n"))
        })
        .collect();
    let (bpkg, bsimple) = base.rsplit_once('/').unwrap();
    let bfull = base.replace('/', ".");
    files.push((
        format!("{base}.java"),
        format!("package {};\npublic class {bsimple} {{ public {} {method}({args}) {{ return null; }} }}\n", bpkg.replace('/', "."), t(6)),
    ));
    files.push((
        "com/fix/MyBlock.java".into(),
        format!(
            "package com.fix;\npublic class MyBlock extends {bfull} {{ @Override public {r} {method}({args}) {{ return super.{method}(a, b, c, d, e, f); }} }}\n",
            r = t(6)
        ),
    ));
    let classes = compile(dir, &files);
    let jar = dir.join("fix-1.0.0.jar");
    let mut w = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    w.start_file("com/fix/MyBlock.class", opt).unwrap();
    w.write_all(&fs::read(classes.join("com/fix/MyBlock.class")).unwrap()).unwrap();
    w.start_file("assets/fix/lang/en_us.json", opt).unwrap();
    w.write_all(b"{\"block.fix.x\":\"X\"}").unwrap();
    w.start_file(meta.0, opt).unwrap();
    w.write_all(meta.1.as_bytes()).unwrap();
    w.finish().unwrap();
    jar
}

fn members_of(jar: &Path, class: &str) -> Vec<mappings::Member> {
    let mut z = horizon_mod_porter::archive::open(jar).unwrap();
    let mut b = horizon_port_pack::entry::Budget::archive();
    let bytes = horizon_mod_porter::archive::read(&mut z, class, &mut b, 1 << 20).unwrap();
    mappings::class_members(&bytes).unwrap()
}

#[test]
fn class_members_sees_declared_and_referenced_srg_names() {
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("remap-test").unwrap();
    let jar = srg_jar(&tmp.0);
    let m = members_of(&jar, "com/fix/MyBlock.class");
    assert!(m.iter().any(|(o, n, _, meth)| o == "com/fix/MyBlock" && n == "m_6227_" && *meth), "{m:?}");
    assert!(m.iter().any(|(o, n, _, meth)| o == "net/minecraft/world/level/block/Block" && n == "m_6227_" && *meth), "{m:?}");
}

fn check_remapped(jar: &Path, out: &Path, kind: remap::Kind, old: &str) {
    let r = remap::remap(jar, out, kind, "1.20.1").unwrap();
    let m = members_of(&r.jar, "com/fix/MyBlock.class");
    assert!(m.iter().any(|(o, n, d, meth)| o == "com/fix/MyBlock" && n == "use" && *meth && d.contains("Lnet/minecraft/world/InteractionResult;")), "{m:?}");
    assert!(m.iter().any(|(o, n, _, meth)| o != "com/fix/MyBlock" && n == "use" && *meth), "super call not remapped: {m:?}");
    assert!(!m.iter().any(|(_, n, _, _)| n == old), "{m:?}");
}

#[test]
#[ignore = "downloads Mojang mappings, MCPConfig and AutoRenamingTool; needs Java"]
fn srg_jar_is_remapped_to_mojang_names() {
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("remap-test").unwrap();
    let jar = srg_jar(&tmp.0);
    // The stub Block declares the method itself (the real one inherits it from BlockBehaviour): the
    // override and the super call are mapped through the global id.
    let r = remap::remap(&jar, &tmp.0.join("out/fix.jar"), remap::Kind::Srg, "1.20.1").unwrap();
    let m = members_of(&r.jar, "com/fix/MyBlock.class");
    assert!(m.iter().any(|(o, n, _, meth)| o == "com/fix/MyBlock" && n == "use" && *meth), "{m:?}");
    assert!(!m.iter().any(|(_, n, _, _)| n == "m_6227_"), "{m:?}");
}

#[test]
#[ignore = "downloads Mojang mappings, Fabric intermediary and tiny-remapper; needs Java"]
fn intermediary_jar_is_remapped_to_mojang_names() {
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("remap-test").unwrap();
    let jar = fabric_jar(&tmp.0);
    check_remapped(&jar, &tmp.0.join("out/fix.jar"), remap::Kind::Intermediary, "method_9534");
}

#[test]
#[ignore = "downloads mappings and the remapper; the whole pipeline on the SRG fixture"]
fn convert_remaps_first_and_notes_it() {
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("remap-test").unwrap();
    let jar = srg_jar(&tmp.0);
    let out = tmp.0.join("out");
    input::convert(&jar, &Options { out: out.clone(), ..Options::default() }).unwrap();
    assert!(out.join(".remapped/fix.jar").is_file());
    let porting = fs::read_to_string(out.join("fix/PORTING.md")).unwrap();
    assert!(porting.contains("## Names and source") && porting.contains("Remapped before everything else"), "{porting}");
}

#[test]
fn no_remap_leaves_the_jar_and_says_so() {
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("remap-test").unwrap();
    let jar = srg_jar(&tmp.0);
    let out = tmp.0.join("out");
    input::convert(&jar, &Options { out: out.clone(), no_remap: true, ..Options::default() }).unwrap();
    assert!(!out.join(".remapped").exists());
    let porting = fs::read_to_string(out.join("fix/PORTING.md")).unwrap();
    assert!(porting.contains("Not remapped (`--no-remap`)"), "{porting}");
}

fn url_jar(dir: &Path, licence: &str, url: &str) -> PathBuf {
    let json = format!(r#"{{"schemaVersion":1,"id":"fix","version":"1.0.0","license":"{licence}","contact":{{"sources":"{url}"}},"depends":{{"minecraft":"1.21.1"}}}}"#);
    let jar = dir.join("fix-1.0.0.jar");
    let mut w = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    w.start_file("fabric.mod.json", opt).unwrap();
    w.write_all(json.as_bytes()).unwrap();
    w.start_file("assets/fix/lang/en_us.json", opt).unwrap();
    w.write_all(b"{}").unwrap();
    w.finish().unwrap();
    jar
}

#[test]
fn fetch_source_refuses_all_rights_reserved_and_unknown_licences() {
    for (licence, allow, words) in [("All Rights Reserved", true, "not fetched"), ("Custom licence", false, "--allow-licence")] {
        let tmp = Scratch::new("fetch-test").unwrap();
        let jar = url_jar(&tmp.0, licence, "https://github.com/KubePixel/horizon-mod-porter");
        let out = tmp.0.join("out");
        let o = Options { out: out.clone(), fetch_source: true, allow_licence: allow, no_remap: true, ..Options::default() };
        input::convert(&jar, &o).unwrap();
        assert!(!out.join("fix/source").exists());
        let porting = fs::read_to_string(out.join("fix/PORTING.md")).unwrap();
        assert!(porting.contains("Official source not fetched") && porting.contains(words), "{porting}");
    }
}

#[test]
#[ignore = "downloads a GitHub archive (this repository, open licence)"]
fn fetch_source_downloads_and_records_the_repository() {
    let tmp = Scratch::new("fetch-test").unwrap();
    let jar = url_jar(&tmp.0, "LGPL-3.0-or-later", "https://github.com/KubePixel/horizon-mod-porter");
    let out = tmp.0.join("out");
    input::convert(&jar, &Options { out: out.clone(), fetch_source: true, no_remap: true, ..Options::default() }).unwrap();
    assert!(out.join("fix/source/Cargo.toml").is_file());
    let porting = fs::read_to_string(out.join("fix/PORTING.md")).unwrap();
    assert!(porting.contains("github.com/KubePixel/horizon-mod-porter") && porting.contains("LGPL-3.0-or-later"), "{porting}");
}

/// The user's decision: a licence never blocks the jar-only flow. `--fetch-source` is refused for
/// All Rights Reserved, and the run falls back to decompiling (with a Vineflower jar cached by an
/// earlier `--decompile`; skipped without one).
#[test]
fn refused_fetch_falls_back_to_decompiling() {
    let Some(vf) = horizon_mod_porter::decompile::cache_dir()
        .map(|d| d.join(format!("vineflower-{}.jar", horizon_mod_porter::decompile::VERSION)))
        .filter(|p| p.is_file())
    else {
        return eprintln!("SKIPPED: no cached Vineflower");
    };
    if !javac() {
        return eprintln!("SKIPPED: no javac");
    }
    let tmp = Scratch::new("fallback-test").unwrap();
    let jar = srg_jar_with(&tmp.0, "All Rights Reserved", "displayURL=\"https://github.com/KubePixel/horizon-mod-porter\"\n");
    let out = tmp.0.join("out");
    let o = Options { out: out.clone(), fetch_source: true, decompile: true, vineflower: Some(vf), no_remap: true, no_parchment: true, ..Options::default() };
    input::convert(&jar, &o).unwrap();
    assert!(!out.join("fix/source").exists());
    assert!(out.join("fix/decompiled/com/fix/MyBlock.java").is_file());
    let porting = fs::read_to_string(out.join("fix/PORTING.md")).unwrap();
    assert!(porting.contains("Falling back to decompiling") && porting.contains("## Decompiled code"), "{porting}");
}

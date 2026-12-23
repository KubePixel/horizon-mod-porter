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
    // A library packed inside, as jar-in-jar does.
    let nested = tmp.join("nestedlib-1.0.jar");
    zip(
        &nested,
        &[(
            "com/example/fixturemod/FixtureMod.class".into(),
            classes.join("com/example/fixturemod/FixtureMod.class"),
        )],
    );
    entries.push(("META-INF/jarjar/nestedlib-1.0.jar".into(), nested));
    // A separate mod packed inside (its own fabric.mod.json, as cloth-config in a Fabric jar): a dependency, not decompiled.
    let meta = tmp.join("fabric.mod.json");
    fs::write(&meta, r#"{"schemaVersion": 1, "id": "clothlib", "version": "2.0"}"#).unwrap();
    let packed_mod = tmp.join("clothlib-2.0.jar");
    zip(&packed_mod, &[("fabric.mod.json".into(), meta), ("com/example/fixturemod/FixtureMod.class".into(), classes.join("com/example/fixturemod/FixtureMod.class"))]);
    entries.push(("META-INF/jars/clothlib-2.0.jar".into(), packed_mod));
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
    // against a local checkout (HORIZON_SRC) the crate pins its HEAD
    let pinned = horizon_mod_porter::settings::Settings::resolve(&dir, &Default::default()).horizon();
    let pinned = match pinned { horizon_mod_porter::kit::Horizon::Path(s) => horizon_mod_porter::generate::checkout_rev(&s), _ => None };
    assert!(cargo.contains(&format!("rev = \"{}\"", pinned.as_deref().unwrap_or(hooks::rev()))), "{cargo}");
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
    {
        let ignore = read(dir.join(".gitignore"));
        for p in ["/decompiled/", "/src/ported/", "/src/ported.orig-*/", "/target/", "/verify/screenshots/"] {
            assert!(ignore.lines().any(|l| l == p), "{p} missing from the ignore file");
        }
    }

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

    // Safe overwrite: refused without --force; with it, an edited src/ is kept (an untouched one is just regenerated).
    fs::write(dir.join("src/mine.rs"), "// the user's work\n").unwrap();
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
    assert!(dir.join("src.orig-1/lib.rs").is_file() && dir.join("src.orig-1/mine.rs").is_file());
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
    // `.cargo/config.toml` names its own out folder's shared target (with a local checkout)
    for ((name, x), (_, y)) in a.iter().zip(&b).filter(|((n, _), _)| !n.ends_with(".cargo/config.toml")) {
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

/// The mod's block in place of a vanilla one keeps that block as its template: the passes that guess one run before.
#[test]
fn a_replaced_vanilla_block_keeps_its_template() {
    let tmp = Scratch::new("block-conversion").unwrap();
    let jar = tmp.0.join("lamp-1.0.jar");
    let meta = tmp.0.join("fabric.mod.json");
    fs::write(&meta, r#"{"schemaVersion":1,"id":"lamp","version":"1.0","depends":{"minecraft":"1.21.11"}}"#).unwrap();
    zip(&jar, &[("fabric.mod.json".into(), meta.clone()), ("data/lamp/tags/block/kept.json".into(), { let p = tmp.0.join("kept.json"); fs::write(&p, r#"{"values":[]}"#).unwrap(); p })]);
    let source = tmp.0.join("java");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("Lamp.java"),
        r#"class Lamp {
            static final Predicate<Block> FILTER = block -> block instanceof CraftingTableBlock && !(block instanceof LampTable);
            static final TagKey<Block> KEPT_TAG = TAGS.registerBlockTag("kept");
            void a() {
                X.register(BlockConversionHandler.onRegistryEntryAdded(FILTER, LampTable::new, "lamp"));
                Y.register(BlockConversionHandler.onUseBlock(KEPT_TAG, null, () -> true));
            }
        }"#,
    )
    .unwrap();
    let out = tmp.0.join("out");
    convert(&jar, &out, Options { no_remap: true, source: Some(source), ..Options::default() });
    let block: serde_json::Value = serde_json::from_str(&read(out.join("lamp/data/lamp/horizon/block/minecraft/crafting_table.json"))).unwrap();
    assert_eq!(block["template"], "minecraft:crafting_table");
}

/// A library with a crate is declared though only the config screen uses it: its port draws screens too.
#[test]
fn a_ported_library_only_the_config_screen_uses_is_declared() {
    let tmp = Scratch::new("screen-library").unwrap();
    if fixture_jar(&tmp.0).is_none() {
        return;
    }
    let file = |name: &str, text: &str| {
        let p = tmp.0.join(name);
        fs::write(&p, text).unwrap();
        p
    };
    let class = ("com/example/fixturemod/FixtureMod.class".to_owned(), tmp.0.join("classes/com/example/fixturemod/FixtureMod.class"));
    let library = tmp.0.join("cloth-config.jar");
    zip(&library, &[("fabric.mod.json".into(), file("library.json", r#"{"schemaVersion":1,"id":"cloth-config","version":"1"}"#)), class.clone()]);
    let jar = tmp.0.join("glow-1.0.jar");
    let meta = file("glow.json", r#"{"schemaVersion":1,"id":"glow","version":"1.0","depends":{"minecraft":"26.3","cloth-config":"*"}}"#);
    zip(&jar, &[("fabric.mod.json".into(), meta), class, ("META-INF/jars/cloth-config.jar".into(), library)]);
    let (source, out) = (tmp.0.join("java"), tmp.0.join("out"));
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("GlowScreen.java"), "package glow;\nimport me.shedaniel.clothconfig2.api.ConfigBuilder;\npublic class GlowScreen { }").unwrap();
    fs::create_dir_all(out.join("cloth_config")).unwrap();
    fs::write(out.join("cloth_config/horizon-mod.toml"), "id = \"cloth_config\"\n").unwrap();
    convert(&jar, &out, Options { no_remap: true, source: Some(source), ..Options::default() });
    let manifest: toml::Table = read(out.join("glow/horizon-mod.toml")).parse().unwrap();
    assert_eq!(manifest["dependencies"]["cloth_config"].as_str(), Some("*"));
    assert!(read(out.join("glow/Cargo.toml")).contains("\ncloth_config = { path = "));
}

/// A jar at `path` of `files` (name, contents).
fn jar_of(path: &Path, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, contents) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(contents.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// The overlays of `pack.mcmeta` for the newest version the pack supports win over the root's files, and the data is upgraded
/// from that version: 26.2 keeps its word for a tag 26.1 changed the meaning of.
#[test]
fn a_packs_overlays_win_over_its_root_files() {
    let tmp = Scratch::new("overlays").unwrap();
    let jar = tmp.0.join("hills-3.6.jar");
    let (old, new, never) = (r#"{"values":["minecraft:dirt"]}"#, r#"{"values":["minecraft:mud"]}"#, r#"{"values":["minecraft:clay"]}"#);
    let mcmeta = r#"{"pack":{"pack_format":15,"supported_formats":[15,107],"min_format":15,"max_format":107},"overlays":{"entries":[
        {"directory":"f101","formats":[101,512],"min_format":101,"max_format":512},
        {"directory":"f107","formats":[107,512],"min_format":107,"max_format":512},
        {"directory":"f48","formats":48,"min_format":48,"max_format":48}]}}"#;
    let test = r##"{"processors":[{"processor_type":"minecraft:protected_blocks","value":"#minecraft:dirt"}]}"##;
    let entries = [
        ("fabric.mod.json", r#"{"schemaVersion":1,"id":"hills","version":"3.6","depends":{"minecraft":">=1.20"}}"#),
        ("pack.mcmeta", mcmeta),
        ("data/hills/tags/block/a.json", old),
        ("data/hills/tags/block/b.json", old),
        ("data/hills/worldgen/processor_list/c.json", test),
        ("f101/data/hills/tags/block/a.json", old),
        ("f107/data/hills/tags/block/a.json", new),
        ("f107/data/hills/tags/block/only.json", new),
        ("f48/data/hills/tags/block/a.json", never),
    ];
    jar_of(&jar, &entries);
    let out = tmp.0.join("out");
    convert(&jar, &out, Options { no_remap: true, ..Options::default() });
    let dir = out.join("hills");
    let tag = |f: &str| read(dir.join("data/hills/tags/block").join(f));
    assert!(tag("a.json").contains("mud") && tag("b.json").contains("dirt") && tag("only.json").contains("mud"));
    assert!(read(dir.join("data/hills/worldgen/processor_list/c.json")).contains("\"#minecraft:dirt\""), "upgraded as if older than 26.1");
    let notes = read(dir.join("PORTING.md"));
    assert!(notes.contains("Minecraft 26.2") && notes.contains("`f107/data/` (2 files) lies over `data/`"), "{notes}");
}

/// The data of a mod made for the Minecraft Horizon runs is carried as it is.
#[test]
fn a_26_3_data_jars_files_are_not_upgraded() {
    let tmp = Scratch::new("now").unwrap();
    let jar = tmp.0.join("spikes-1.0.jar");
    let feature = r#"{"feature":{"type":"minecraft:simple_block","to_place":{"type":"minecraft:simple","state":{"id":"minecraft:packed_ice"}}},"placement":[]}"#;
    jar_of(&jar, &[
        ("fabric.mod.json", r#"{"schemaVersion":1,"id":"spikes","version":"1.0","depends":{"minecraft":">=1.21.11"}}"#),
        ("pack.mcmeta", r#"{"pack":{"min_format":94,"max_format":[121,0]},"overlays":{"entries":[{"directory":"old","min_format":94,"max_format":[107,1]}]}}"#),
        ("data/other/worldgen/placed_feature/small.json", feature),
        ("data/minecraft/worldgen/placed_feature/ice_spike.json", feature),
        ("old/data/other/worldgen/placed_feature/small.json", "{}"),
    ]);
    let out = tmp.0.join("out");
    convert(&jar, &out, Options { no_remap: true, ..Options::default() });
    let dir = out.join("spikes");
    assert_eq!(read(dir.join("data/other/worldgen/placed_feature/small.json")), feature);
    assert_eq!(read(dir.join("data/spikes/vanilla_overrides/data/minecraft/worldgen/placed_feature/ice_spike.json")), feature);
}

/// 1.21 renamed the data folders: under the old names a file is read by an older game only.
#[test]
fn a_1_21_jars_plural_folders_are_left_out_and_an_older_ones_renamed() {
    let tmp = Scratch::new("plural").unwrap();
    let recipe = r#"{"type":"minecraft:smelting","ingredient":"minecraft:clay","result":{"id":"minecraft:brick"}}"#;
    for (mc, kept) in [("1.21.11", false), ("1.20.6", true)] {
        let jar = tmp.0.join(format!("kiln-{mc}.jar"));
        let meta = format!(r#"{{"schemaVersion":1,"id":"kiln","version":"1.0","depends":{{"minecraft":"{mc}"}}}}"#);
        jar_of(&jar, &[
            ("fabric.mod.json", &meta),
            ("data/kiln/recipes/smelting/brick.json", recipe),
            ("data/kiln/tags/items/clay.json", r#"{"values":["minecraft:clay"]}"#),
            ("data/kiln/recipe/other.json", recipe),
        ]);
        let out = tmp.0.join(mc);
        convert(&jar, &out, Options { no_remap: true, ..Options::default() });
        let dir = out.join("kiln");
        assert!(dir.join("data/kiln/recipe/other.json").is_file());
        assert_eq!(dir.join("data/kiln/recipe/smelting/brick.json").is_file(), kept, "{mc}");
        assert_eq!(dir.join("data/kiln/tags/item/clay.json").is_file(), kept, "{mc}");
        let notes = read(dir.join("PORTING.md"));
        assert_eq!(notes.contains("`data/kiln/recipes/` (1 files) left out") && notes.contains("`data/kiln/tags/items/` (1 files) left out"), !kept, "{notes}");
    }
}

/// A data pack's namespaces are all its own, upgraded, whatever the id its jar has; not those of a mod of the pack.
#[test]
fn every_namespace_of_a_data_only_jar_is_carried() {
    let tmp = Scratch::new("data-namespaces").unwrap();
    let jar = tmp.0.join("fixture-mansion-1.0.jar");
    let own = [
        ("data/structure_/worldgen/structure_set/mansion.json", r#"{"structures":[{"structure":"structure_:mansion","weight":1}],"placement":{"type":"minecraft:random_spread","spacing":32,"separation":8,"salt":1}}"#),
        ("data/structure_/worldgen/processor_list/old.json", r#"{"processors":[{"processor_type":"rule","rules":[{"input_predicate":{"predicate_type":"minecraft:always_true"},"location_predicate":{"predicate_type":"minecraft:always_true"},"output_state":{"Name":"minecraft:oak_log","Properties":{"axis":"y"}}}]}]}"#),
        ("data/unnamed/loot_table/chest.json", r#"{"pools":[]}"#),
        ("data/only_tags/tags/worldgen/biome/has_mansion.json", r#"{"values":["minecraft:dark_forest"]}"#),
        ("assets/pictures/textures/gui/a.png", "png"),
    ];
    let meta = ("fabric.mod.json", r#"{"schemaVersion":1,"id":"fixture_mansion","version":"1.0","depends":{"minecraft":"1.21.11"}}"#);
    jar_of(&jar, &[&[meta], &own[..]].concat());
    let out = tmp.0.join("out");
    let opts = Options { no_remap: true, ..Options::default() };
    let done = convert(&jar, &out, opts.clone());
    assert!(!done.rows[0].code);
    let dir = out.join("fixture_mansion");
    assert!(read(dir.join("horizon-mod.toml")).contains(r#"namespaces = ["only_tags", "pictures", "structure_", "unnamed"]"#));
    for (path, _) in own {
        assert!(dir.join(path).is_file() && !dir.join("outside").join(path).exists(), "missing {path}");
    }
    assert!(!read(dir.join(own[1].0)).contains("\"Name\""), "carried, but not upgraded to 26.3");

    let out = tmp.0.join("with-namespace-owner");
    convert(&jar, &out, Options {
        pack_mods: ["structure_".to_owned()].into(),
        ..opts
    });
    let dir = out.join("fixture_mansion");
    assert!(!dir.join("data/structure_").exists() && dir.join("data/unnamed").exists());
    assert!(dir.join("outside").join(own[0].0).is_file());
}

/// A jar that replaces vanilla's data files: they, upgraded, are a data pack the crate registers, and the namespaces they
/// name are the mod's.
#[test]
fn replacements_of_vanilla_data_become_a_registered_data_pack() {
    let tmp = Scratch::new("overrides").unwrap();
    let jar = tmp.0.join("keep-1.0.jar");
    jar_of(&jar, &[
        ("fabric.mod.json", r#"{"schemaVersion":1,"id":"keep_overhaul","version":"1.0","entrypoints":{"main":["keep.Main"]},"depends":{"minecraft":"1.21.11"}}"#),
        ("data/minecraft/worldgen/structure/fortress.json", r##"{"type":"minecraft:jigsaw","biomes":"#minecraft:has_structure/nether_fortress","start_pool":"keeps:start"}"##),
        ("data/minecraft/worldgen/configured_feature/ore_lamp.json", r#"{"type":"minecraft:simple_block","config":{"to_place":{"type":"minecraft:simple_state_provider","state":{"Name":"minecraft:glowstone"}}}}"#),
        ("data/minecraft/worldgen/noise_settings/caves.json", r#"{"sea_level":32,"surface_rule":{"type":"minecraft:condition","if_true":{"type":"minecraft:biome","biome_is":["keeps:marsh","gone:marsh"]},"then_run":{"type":"minecraft:block","result_state":{"Name":"minecraft:mud"}}}}"#),
        ("data/keeps/worldgen/biome/marsh.json", r#"{"has_precipitation":true,"temperature":0.5,"downfall":0.5,"effects":{},"spawners":{},"spawn_costs":{},"carvers":[],"features":[]}"#),
        ("data/minecraft/worldgen/noise/lamp.json", r#"{"firstOctave":-7,"amplitudes":[1.0]}"#),
        ("data/minecraft/tags/block/lamps.json", r#"{"values":["minecraft:glowstone"]}"#),
        ("data/keeps/worldgen/template_pool/start.json", r#"{"fallback":"minecraft:empty","elements":[{"weight":1,"element":{"element_type":"minecraft:single_pool_element","location":"keeps:hall","processors":"library:moss"}}]}"#),
        ("data/keeps/worldgen/density_function/slope.json", r#"{"type":"minecraft:constant","argument":1.0}"#),
        ("data/keeps/structure/hall.nbt", "\x0a\x00\x00\x00"),
        ("assets/minecraft/textures/block/stone.png", "png"),
        ("assets/minecraft/lang/en_us.json", r#"{"block.minecraft.stone":"Rock"}"#),
        ("data/library/worldgen/processor_list/moss.json", r#"{"processors":[]}"#),
        ("data/stranger/loot_table/a.json", r#"{"pools":[]}"#),
    ]);
    let out = tmp.0.join("out");
    convert(&jar, &out, Options { no_remap: true, pack_mods: ["library".to_owned()].into(), ..Options::default() });
    let dir = out.join("keep_overhaul");
    let pack = dir.join("data/keep_overhaul/vanilla_overrides");
    assert!(read(pack.join("pack.mcmeta")).contains("\"min_format\""));
    assert!(read(pack.join("data/minecraft/worldgen/structure/fortress.json")).contains("keeps:start"));
    let feature = read(pack.join("data/minecraft/worldgen/feature/ore_lamp.json"));
    assert!(!feature.contains("config") && !feature.contains("Name"), "{feature}");
    // terrain that is 26.3's already stays as it is
    let ready = tmp.0.join("ready-1.0.jar");
    let sum = r#"{"type":"minecraft:add","left":0.5,"right":"minecraft:y"}"#;
    jar_of(&ready, &[
        ("fabric.mod.json", r#"{"schemaVersion":1,"id":"ready","version":"1.0","depends":{"minecraft":"1.21.11"}}"#),
        ("data/minecraft/worldgen/density_function/sum.json", sum),
    ]);
    convert(&ready, &out, Options { no_remap: true, ..Options::default() });
    assert_eq!(read(out.join("ready/data/ready/vanilla_overrides/data/minecraft/worldgen/density_function/sum.json")), sum);
    // the mod's own terrain is read from a pack only
    assert!(pack.join("data/keeps/worldgen/density_function/slope.json").is_file() && !dir.join("data/keeps/worldgen/density_function/slope.json").exists());
    assert!(read(pack.join("data/minecraft/worldgen/noise/lamp.json")).contains("base_octave"));
    let mut surface = Vec::new();
    files(&pack.join("data/minecraft/worldgen"), &pack, &mut surface);
    let surface: String = surface.into_iter().map(|f| read(f.1)).collect();
    assert!(surface.contains("keeps:marsh") && !surface.contains("gone:marsh"), "the rule keeps the biomes the mod has: {surface}");
    assert!(dir.join("data/keeps/worldgen/biome/marsh.json").is_file() && !pack.join("data/keeps/worldgen/biome").exists());
    // vanilla's tags are added to from the mod's own data, as before
    assert!(dir.join("data/minecraft/tags/block/lamps.json").is_file() && !dir.join("data/minecraft/worldgen").exists());
    assert!(dir.join("data/keeps/structure/hall.nbt").is_file() && dir.join("data/keeps/worldgen/template_pool/start.json").is_file());
    // the jar is a resource pack too
    assert!(pack.join("assets/minecraft/textures/block/stone.png").is_file() && dir.join("assets/keep_overhaul/lang/en_us.json").is_file());
    // another mod's files, and those nothing of the mod names
    let mut outside = Vec::new();
    files(&dir.join("outside"), &dir.join("outside"), &mut outside);
    assert_eq!(outside.into_iter().map(|f| f.0).collect::<Vec<_>>(), ["data/library/worldgen/processor_list/moss.json", "data/stranger/loot_table/a.json"]);
    assert!(read(dir.join("horizon-mod.toml")).contains(r#"namespaces = ["keeps"]"#));
    let lib = read(dir.join("src/lib.rs"));
    assert!(["ServerData", "ClientResources"].iter().all(|k| lib.contains(&format!(r#"("data/keep_overhaul/vanilla_overrides", PackType::{k}, Text::literal("#))) && lib.contains("PackPosition::Bottom"), "{lib}");
    assert!(read(dir.join("PORTING.md")).contains("1 worldgen/noise, 1 worldgen/noise_settings, 1 worldgen/structure"));
    assert!(!read(dir.join("PORTING.md")).contains("porter_vanilla"));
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
    // Create issue 3: every packed jar, library or bundled mod, is decompiled into its own `_jars/` subfolder.
    assert!(dir.join("_jars/nestedlib-1_0/com/example/fixturemod/FixtureMod.java").is_file());
    assert!(dir.join("_jars/clothlib-2_0").is_dir(), "a packed mod is decompiled for reading too");
    assert!(read(out.join("fixturemod/PORTING.md")).contains("`decompiled/_jars/<library>/`"));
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
        "patch.\"https://github.com/KubePixel/kuberizon\".horizon-mod-api.path={:?}",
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
    // Stubs are commented out (`//~ `) in generated crates: switch them all on for this check.
    fs::write(dir.join("src/lib.rs"), generate::lib_rs(&plan).replace("//~ ", "")).unwrap();
    fs::write(dir.join("src/content.rs"), generate::content_rs(&plan)).unwrap();
    cargo_check(&dir);
}

#[test]
fn blocks_menus_tabs_config_and_hooks_are_derived() {
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    convert(&jar, &out, Options::default());
    let dir = out.join("fixturemod");
    let json = |p: &str| -> serde_json::Value { serde_json::from_str(&read(dir.join(p))).unwrap() };

    // Create issue 1: six-way facing plus waterlogged keeps up/down (never stairs or a pumpkin).
    let crank = json("data/fixturemod/horizon/block/crank.json");
    assert_eq!(crank["template"], "minecraft:waxed_lightning_rod", "{crank}");
    assert!(crank.get("state_properties").is_none());
    assert_eq!(crank["shapes"]["properties"][0], "facing");
    assert_eq!(crank["shapes"]["values"]["up"][0][4], 0.5);
    assert_eq!(crank["shapes"]["values"]["down"][0][1], 0.5);
    assert_eq!(crank["properties"]["requires_tool"], true);
    // ... and a block class whose renderer draws it.
    assert_eq!(crank["properties"]["render_shape"], "ENTITYBLOCK_ANIMATED");
    // Create issue 2: an axis block is not a log (no stripping) and gets a shape per axis.
    let shaft = json("data/fixturemod/horizon/block/shaft.json");
    assert_eq!(shaft["template"], "minecraft:basalt");
    assert_eq!(shaft["shapes"]["properties"][0], "axis");
    assert_eq!(shaft["shapes"]["values"]["y"][0][0], 0.375);
    assert_eq!(shaft["shapes"]["values"]["x"][0][0], 0.0);
    // Torchmaster issue 2: an empty model (and an AirBlock class) is air with no item.
    let ghost = json("data/fixturemod/horizon/block/ghost.json");
    assert_eq!(ghost["template"], "minecraft:air");
    assert_eq!(ghost["item"], false);
    assert_eq!(ghost["properties"]["render_shape"], "INVISIBLE");
    // A full cube stays a plain template.
    assert!(json("data/fixturemod/horizon/block/glow_block.json").get("shapes").is_none());
    // Torchmaster issue 8: source art is not carried.
    assert!(!dir.join("assets/fixturemod/textures/block/glow_block_source.psd").exists());

    // Torchmaster issues 5 and 6: creative tab and menu declarations.
    let tab = json("data/fixturemod/horizon/creative_tab/fixturemod.json");
    assert_eq!(tab["title"], "itemGroup.fixturemod");
    assert!(tab["items"].as_array().unwrap().iter().all(|i| i != "fixturemod:ghost"));
    assert!(tab["items"].as_array().unwrap().iter().any(|i| i == "fixturemod:crank"));
    assert_eq!(json("data/fixturemod/horizon/menu/fixture.json")["slots"], 1);

    // Torchmaster issue 12: a config skeleton, with the stubs commented out.
    let config = read(dir.join("src/config.rs"));
    assert!(config.contains("glow_radius") && !config.contains("title"));
    let lib = read(dir.join("src/lib.rs"));
    assert!(lib.contains("mod config;"));
    assert!(lib.contains("//~ fn register_configs(") && lib.contains("fixturemod-common.toml"));
    // Create issues 6 and 7: a public Mod; no hook is subscribed (every stub is commented).
    assert!(lib.contains("pub struct Mod"));
    assert!(lib.contains("//~ fn server_tick(&self"));
    assert!(!lib.lines().any(|l| l.trim_start().starts_with("fn ") && !l.contains("fn register(")));
    // Create issue 5: the mod's own recipe type is registered.
    assert!(lib.contains("register_raw_recipe_serializer"));
    assert!(read(dir.join("src/content.rs")).contains("\"fixturemod:crushing\""));

    // Torchmaster issues 10, 11, 13: overrides and Mixins mapped to hooks.
    assert!(lib.contains("//~ fn on_block_state_change("), "{lib}");
    let porting = read(dir.join("PORTING.md"));
    for want in [
        "`onPlace` -> `BlockPart::on_block_state_change`",
        "`animateTick` -> `BlockPart::animate_tick`",
        "`getShape` -> data: `shapes`",
        "`getRenderShape` -> data: `render_shape` in the declaration (names ENTITYBLOCK_ANIMATED)",
        "targets `net/minecraft/server/MinecraftServer`: Inject `tickServer` at TAIL -> `server_tick`",
        "Accessor `fixtureOnlyField` -> accessor: use the Horizon read/write of `fixtureOnlyField`",
        "Invoker `fixtureOnlyCall` -> invoker: call the Horizon method that does `fixtureOnlyCall`",
        "`#c:gems/ruby` | 1 | yes",
        "- `fixturemod:crushing`: 1 recipes",
        "constant lambdas returning [15]",
        "menu/fixture.json",
        "creative_tab/fixturemod.json",
        "`src/config.rs`",
        "- `META-INF/jarjar/nestedlib-1.0.jar`",
        "## Dependencies packed in the jar",
        "- `clothlib` 2.0 (`META-INF/jars/clothlib-2.0.jar`)",
        "Detected source | Minecraft 1.21.1, loader neoforge",
        "`fixturemod:crank`: template `minecraft:waxed_lightning_rod`",
    ] {
        assert!(porting.contains(want), "PORTING.md lacks {want}:\n{porting}");
    }
    // The mod's own c: tag is carried, not generated from vanilla.
    assert!(dir.join("data/c/tags/item/gems/ruby.json").is_file());
}

#[test]
fn convert_writes_the_runner_and_the_package_validates() {
    let tmp = Scratch::new("kit").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    convert(&jar, &out, Options::default());
    let dir = out.join("fixturemod");
    let runner = dir.join("target/kit/runner");
    let cargo = read(runner.join("Cargo.toml"));
    assert!(cargo.contains("name = \"fixturemod-runner\""));
    assert!(cargo.contains("package = \"mod-fixturemod\""));
    assert!(read(runner.join("src/main.rs")).contains("modcrate::Mod::default()"));
    assert!(runner.join("build.rs").is_file());
    // The kit lives under target/, which the package never includes.
    let project = horizon_mod_porter::settings::Project::open(&dir).unwrap();
    assert!(horizon_mod_porter::kitcli::pack(&project, None).unwrap().is_file());
    // A pinned package (a local Horizon build) is also unpacked as a folder for the launcher.
    let pin = "1".repeat(40);
    horizon_mod_porter::kitcli::pack(&project, Some(&pin)).unwrap();
    let staged = read(dir.join("target/horizon-mod/staged/fixturemod/horizon-mod.toml"));
    assert!(staged.contains(&format!("horizon = \"{pin}\"")));
    assert!(horizon_mod_porter::kitcli::pack(&project, Some("zz")).is_err());
}

/// The whole flow on the fixture mod: needs a Horizon checkout (HORIZON_SRC or ../horizon-src),
/// its horizon-ctl build and prepared resources (HORIZON_RESOURCES); takes minutes.
#[test]
#[ignore]
fn verify_runs_end_to_end_on_the_fixture() {
    let tmp = Scratch::new("e2e").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    convert(&jar, &out, Options::default());
    let dir = out.join("fixturemod");
    let args = vec![dir.display().to_string(), "--skip-tests".into()];
    let code = horizon_mod_porter::kitcli::run("verify", args, &|| Ok(())).unwrap();
    assert_eq!(code, 0, "{}", read(dir.join("VERIFY.md")));
}

/// The CLI with the share trapped (`HORIZON_PORTER_SHARE_TRAP`: the share code fails at once) and an empty cache folder.
fn porter_trapped(cache: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_horizon-mod-porter"))
        .args(args)
        .env("HORIZON_PORTER_SHARE_TRAP", "1")
        .env("HORIZON_PORTER_ACCEPT_TERMS", "1")
        .env("LOCALAPPDATA", cache)
        .env("XDG_CACHE_HOME", cache)
        .env("HOME", cache)
        .output()
        .unwrap()
}

/// Issue #15: `--version` (then an unknown flag) filed the Mixin share before failing on its arguments.
#[test]
fn parse_errors_help_and_version_never_reach_the_share() {
    let tmp = Scratch::new("test").unwrap();
    let trapped = |o: &std::process::Output| String::from_utf8_lossy(&o.stderr).contains("share code reached");
    for args in [&["--version"][..], &["-V"], &["--help"], &["convert", "--help"], &["build", "out/x", "--version"]] {
        let o = porter_trapped(&tmp.0, args);
        assert!(o.status.success() && !trapped(&o), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    assert!(String::from_utf8_lossy(&porter_trapped(&tmp.0, &["--version"]).stdout).starts_with("horizon-mod-porter "));
    for args in [
        &["convert", "--bogus"][..],
        &["convert"],
        &["frobnicate", "x.jar"],
        &["build", "--bogus"],
        &["build"],
        &["translate", "--bogus"],
        &["decompile", "x.jar"],
        &["mixin-share", "--bogus"],
        &["surface", "fuzs.puzzleslib"],
    ] {
        let o = porter_trapped(&tmp.0, args);
        assert!(!o.status.success() && !trapped(&o), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    // The control: a command whose arguments parse does reach it (so the trap works).
    for args in [&["decompile", "x.jar", "--out", "y"][..], &["mixin-share", "--out", "y.tsv"]] {
        let o = porter_trapped(&tmp.0, args);
        assert!(trapped(&o), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
}

/// `convert --decompile-only` writes `decompiled/` into an existing crate and leaves its `src/` alone.
#[test]
fn decompile_only_keeps_the_crate() {
    let Some(vineflower) = cached_vineflower() else {
        return eprintln!("SKIPPED: no cached Vineflower; run the ignored decompile test once to download it");
    };
    let tmp = Scratch::new("test").unwrap();
    let Some(jar) = fixture_jar(&tmp.0) else {
        return;
    };
    let out = tmp.0.join("out");
    convert(&jar, &out, Options::default());
    let dir = out.join("fixturemod");
    let lib = dir.join("src/lib.rs");
    fs::write(&lib, read(&lib) + "\n// ported by hand\n").unwrap();
    let opts = Options { out: out.clone(), vineflower: Some(vineflower), ..Options::default() };
    let written = input::decompile_only(&jar, &opts).unwrap();
    assert_eq!(written, vec![dir.join("decompiled")]);
    assert!(dir.join("decompiled/com/example/fixturemod/FixtureMod.java").is_file());
    assert!(read(&lib).ends_with("// ported by hand\n"), "src/ is untouched");
    assert!(!dir.join("src.orig-1").exists());
}

/// The packs built into a jar are registered, and none of their files is taken for one the mod reads itself.
#[test]
fn a_jars_packs_are_registered_and_not_embedded() {
    let tmp = Scratch::new("jar-packs").unwrap();
    let jar = tmp.0.join("tint-1.0.jar");
    jar_of(
        &jar,
        &[
            ("fabric.mod.json", r#"{"schemaVersion":1,"id":"tint","version":"1.0","depends":{"minecraft":"1.21.11"}}"#),
            ("assets/tint/tables/own.json", "{}"),
            ("resourcepacks/dark/pack.mcmeta", r#"{"pack":{"description":"Dark","pack_format":75}}"#),
            ("resourcepacks/dark/assets/tint/tables/own.json", r#"{"dark":true}"#),
        ],
    );
    let (source, out) = (tmp.0.join("java"), tmp.0.join("out"));
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("Tint.java"), r#"class Tint { ResourceManager m; void f() { ResourceLoader.registerBuiltinPack(id("dark"), c, Component.literal("Dark"), PackActivationType.NORMAL); } }"#).unwrap();
    convert(&jar, &out, Options { no_remap: true, source: Some(source), ..Options::default() });
    let lib = read(out.join("tint/src/lib.rs"));
    assert!(lib.contains(r#"("assets/tint/resourcepacks/dark", PackType::ClientResources, Text::literal("Dark"), false),"#), "{lib}");
    assert!(!lib.contains("//~ fn add_pack_finders"), "the stub gave way to the code");
    assert!(read(out.join("tint/PORTING.md")).contains("`resourcepacks/dark/`: carried to"));
    let data = read(out.join("tint/src/data.rs"));
    assert!(data.contains("tables/own.json") && !data.contains("resourcepacks"), "{data}");
}

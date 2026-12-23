//! What an input is, read from its contents (never its extension), and the multi-mod case:
//! - a mod: metadata (`META-INF/neoforge.mods.toml`, `META-INF/mods.toml`, `fabric.mod.json`,
//!   `quilt.mod.json`) or class files, whether named .jar or .zip;
//! - many mods: jars inside, anywhere, or a modpack (Modrinth `.mrpack`, CurseForge zip,
//!   Prism / MultiMC export, read by horizon-port-pack's `import`);
//! - a data or resource pack: `data/` or `assets/` at the root and nothing of the above.
use crate::{
    archive,
    convert::{self, Options, Scratch},
    porting::{self, Row},
};
use horizon_port_pack::{classify, entry::Budget, fetch, import, inventory, pipeline};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Mod,
    Many { modpack: bool },
    Pack,
}

pub(crate) const METADATA: [&str; 4] = [
    "META-INF/neoforge.mods.toml",
    "META-INF/mods.toml",
    "fabric.mod.json",
    "quilt.mod.json",
];

pub fn kind(names: &[String]) -> Option<Kind> {
    let has = |n: &str| names.iter().any(|x| x == n);
    if METADATA.iter().any(|m| has(m)) || names.iter().any(|n| n.ends_with(".class")) {
        return Some(Kind::Mod);
    }
    let modpack = has("modrinth.index.json")
        || has("manifest.json")
        || names.iter().any(|n| n.ends_with("mmc-pack.json"));
    if modpack
        || names
            .iter()
            .any(|n| n.to_ascii_lowercase().ends_with(".jar"))
    {
        return Some(Kind::Many { modpack });
    }
    names
        .iter()
        .any(|n| n.starts_with("data/") || n.starts_with("assets/") || n == "pack.mcmeta")
        .then_some(Kind::Pack)
}

/// What one input converted to: its rows, in dependency order, and where the summary went.
#[derive(Debug, Default)]
pub struct Converted {
    pub rows: Vec<Row>,
    /// The top-level `PORTING.md` of a multi-mod input.
    pub summary: Option<PathBuf>,
}

/// A data/resource pack's id: its one own namespace (so its content is carried as the mod's),
/// else its file name as `[a-z0-9_]`, at most 64.
fn pack_id(path: &Path, names: &[String]) -> String {
    const SHARED: [&str; 6] = ["minecraft", "c", "neoforge", "forge", "fabric", "realms"];
    let namespaces: std::collections::BTreeSet<&str> = names
        .iter()
        .filter_map(|n| {
            n.strip_prefix("data/")
                .or_else(|| n.strip_prefix("assets/"))
        })
        .filter_map(|rest| rest.split_once('/').map(|(ns, _)| ns))
        .filter(|ns| !SHARED.contains(ns))
        .collect();
    if let [ns] = namespaces.into_iter().collect::<Vec<_>>()[..]
        && let Some(id) = horizon_port_pack::carry::folder_id(ns)
    {
        return id;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let id: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(64)
        .collect();
    let id = id.trim_matches('_').to_owned();
    if id.is_empty() { "datapack".into() } else { id }
}

/// Unpacks the jars inside `zip_path` (any depth) into `dest`, by file name.
fn jars_inside(zip_path: &Path, dest: &Path) -> Result<Vec<PathBuf>, String> {
    let mut zip = archive::open(zip_path)?;
    let mut budget = Budget::archive();
    let mut out = Vec::new();
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    for name in archive::names(&zip)? {
        if !name.to_ascii_lowercase().ends_with(".jar") || name.ends_with('/') {
            continue;
        }
        if !archive::safe_name(&name) {
            return Err(format!(
                "{}: entry {name:?} is not a safe relative path",
                zip_path.display()
            ));
        }
        let bytes = archive::read(&mut zip, &name, &mut budget, archive::MAX_JAR)?;
        let file = name.rsplit('/').next().unwrap_or(&name);
        let mut to = dest.join(file);
        for n in 2.. {
            if !to.exists() {
                break;
            }
            to = dest.join(format!("{n}-{file}"));
        }
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        out.push(to);
    }
    Ok(out)
}

/// The source for mod `id` of a multi-mod input: `<source>/<id>/` (or a zip of the user's own
/// sources unpacked in `scratch`, then its `<id>/`).
fn source_of(source: Option<&Path>, id: &str) -> Option<PathBuf> {
    source.map(|s| s.join(id)).filter(|p| p.is_dir())
}

/// `convert --decompile-only`: the same conversion with `--decompile` into a scratch folder, of which only each
/// mod's `decompiled/` is kept, replacing `<out>/<id>/decompiled/`; the crate's `src/` and other files stay as they are.
/// Returns the folders written.
pub fn decompile_only(input: &Path, opts: &Options) -> Result<Vec<PathBuf>, String> {
    let scratch = Scratch::new("decompile-only")?;
    let o = Options { out: scratch.0.clone(), force: true, decompile: true, source: None, fetch_source: false, no_packed: true, ..opts.clone() };
    let mut written = Vec::new();
    for r in convert(input, &o)?.rows {
        let from = o.out.join(&r.id).join("decompiled");
        if !from.is_dir() {
            continue;
        }
        let to = opts.out.join(&r.id).join("decompiled");
        if to.exists() {
            fs::remove_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        crate::decompile::copy_tree(&from, &to)?;
        written.push(to);
    }
    Ok(written)
}

/// A jar with no classes of its own whose packed jars are one mod built for several Minecraft versions
/// (`ji-afk-cinematic-fabric-1.21.9-1.21.11.jar` holding `ji-afk-cinematic-fabric-1.21.{9,10,11}-2.4.0.jar`): the inner jar
/// for `want`, else the newest, unpacked into `dest`. `None` for any other jar.
pub fn version_wrapper_pick(jar: &Path, want: Option<&str>, dest: &Path) -> Result<Option<PathBuf>, String> {
    let mut zip = archive::open(jar)?;
    let names = archive::names(&zip)?;
    let nested = crate::extras::nested_jars(&names);
    if nested.len() < 2 || names.iter().any(|n| n.ends_with(".class")) {
        return Ok(None);
    }
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut budget = Budget::archive();
    let mut found: Vec<(String, String, PathBuf)> = Vec::new();
    for n in nested {
        let bytes = archive::read(&mut zip, &n, &mut budget, archive::MAX_JAR)?;
        let file = n.rsplit('/').next().unwrap_or(&n);
        let p = dest.join(file);
        fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        let code = archive::open(&p).and_then(|z| archive::names(&z)).is_ok_and(|n| n.iter().any(|f| f.ends_with(".class")));
        match horizon_port_pack::jar::read(&p) {
            Ok(info) if code && !info.mod_id.is_empty() => {
                let mc = convert::version_hint(file, &crate::meta::read(&p).minecraft).unwrap_or(info.minecraft);
                found.push((info.mod_id, mc, p));
            }
            _ => {}
        }
    }
    let one_mod = found.windows(2).all(|w| w[0].0 == w[1].0);
    let versions: std::collections::BTreeSet<&str> = found.iter().map(|f| f.1.as_str()).collect();
    if !one_mod || versions.len() < 2 {
        return Ok(None);
    }
    let key = |s: &str| s.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let pick = found.iter().find(|f| Some(f.1.as_str()) == want).or_else(|| found.iter().max_by_key(|f| key(&f.1)));
    Ok(pick.map(|f| f.2.clone()))
}

pub fn convert(input: &Path, opts: &Options) -> Result<Converted, String> {
    let zip = archive::open(input)?;
    let names = archive::names(&zip)?;
    drop(zip);
    match kind(&names) {
        Some(Kind::Mod) => {
            let scratch = Scratch::new("wrapper")?;
            let inner = version_wrapper_pick(input, opts.pack_minecraft.as_deref(), &scratch.0)?;
            if let Some(i) = &inner {
                eprintln!("{}: a wrapper of one mod for several Minecraft versions; converting {}", input.display(), i.file_name().unwrap_or_default().to_string_lossy());
            }
            let rows = with_packed(inner.as_deref().unwrap_or(input), opts.source.as_deref(), opts)?;
            Ok(Converted {
                rows,
                summary: None,
            })
        }
        Some(Kind::Pack) => {
            // Under an id-shaped name, so the carry names the mod after the pack.
            let scratch = Scratch::new("pack")?;
            let copy = scratch.0.join(format!("{}.zip", pack_id(input, &names)));
            fs::copy(input, &copy).map_err(|e| format!("{}: {e}", input.display()))?;
            let row = convert::convert(&copy, opts.source.as_deref(), opts)?;
            Ok(Converted {
                rows: vec![row],
                summary: None,
            })
        }
        Some(Kind::Many { modpack }) => many(input, modpack, opts),
        None => Err(format!(
            "{}: not a mod (no mod metadata or classes), a zip of mods or a modpack, or a data/resource pack",
            input.display()
        )),
    }
}

fn many(input: &Path, modpack: bool, opts: &Options) -> Result<Converted, String> {
    let work = Scratch::new("pack")?;
    let log = |line: String| eprintln!("{line}");
    let mut jars = Vec::new();
    let mut not_included = Vec::new();
    let mut title = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if modpack {
        let pack = pipeline::import(input, &work.0, &log)?;
        title = pipeline::title(&pack);
        // A Prism export's jars are staged by the import; the others are listed by download.
        jars.extend(pack.files.iter().filter_map(|f| f.jar.clone()));
        if pack.format != "prism" {
            jars.extend(jars_inside(input, &work.0.join("inside"))?);
        }
        let missing = |pack: &import::Pack| -> Vec<String> {
            pack.files
                .iter()
                .filter(|f| {
                    f.kind() == "mods"
                        && f.jar.is_none()
                        && !work.0.join("jars").join(f.file_name()).is_file()
                })
                .map(|f| f.path.clone())
                .collect()
        };
        not_included = missing(&pack);
        if opts.fetch && !not_included.is_empty() {
            let records = pipeline::inventory(&work.0, false, &log)?;
            let want = |r: &inventory::Record| r.jar.is_none() && r.path.starts_with("mods/");
            fetch::fetch(
                &work.0,
                &records,
                None,
                &want,
                &["https://cdn.modrinth.com/"],
                &log,
            )?;
            not_included = missing(&pack);
            let fetched = work.0.join("jars");
            for f in pack.files.iter().filter(|f| f.jar.is_none()) {
                let p = fetched.join(f.file_name());
                if p.is_file() {
                    jars.push(p);
                }
            }
        }
    } else {
        jars = jars_inside(input, &work.0.join("inside"))?;
    }
    // The user's own sources for several mods: a folder, or a zip unpacked here.
    let source = match &opts.source {
        Some(s) if s.is_file() => {
            let to = work.0.join("source");
            archive::unpack(s, &to)?;
            Some(to)
        }
        other => other.clone(),
    };
    // Dependency order, from each jar's own metadata.
    let mut by_id: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut failed = Vec::new();
    let mut depends = BTreeMap::new();
    let mut versions: BTreeMap<String, usize> = BTreeMap::new();
    let mut loaders: BTreeMap<String, usize> = BTreeMap::new();
    for (n, mut jar) in jars.into_iter().enumerate() {
        if let Some(inner) = version_wrapper_pick(&jar, opts.pack_minecraft.as_deref(), &work.0.join(format!("wrapper-{n}")))? {
            eprintln!("{}: a wrapper of one mod for several Minecraft versions; converting {}", jar.display(), inner.file_name().unwrap_or_default().to_string_lossy());
            jar = inner;
        }
        match convert::mod_id(&jar) {
            Ok(id) if by_id.contains_key(&id) => {
                failed.push((id, "a second jar with the same mod id".into()))
            }
            Ok(id) => {
                let info = horizon_port_pack::jar::read(&jar)?;
                *versions.entry(info.minecraft.clone()).or_default() += 1;
                *loaders.entry(info.loader.clone()).or_default() += 1;
                depends.insert(
                    id.clone(),
                    info.depends.iter().map(|d| d.replace('-', "_")).collect(),
                );
                by_id.insert(id, jar);
            }
            Err(e) => failed.push((
                jar.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                e,
            )),
        }
    }
    let layers = classify::layers(&depends);
    let mut opts = opts.clone();
    opts.depended_on = depends.values().flatten().cloned().collect();
    opts.pack_mods = by_id.keys().cloned().collect();
    if opts.pack_minecraft.is_none() {
        opts.pack_minecraft = versions.into_iter().filter(|(v, _)| !v.is_empty()).max_by_key(|(_, n)| *n).map(|(v, _)| v);
    }
    if opts.pack_loader.is_none() {
        opts.pack_loader = loaders.into_iter().filter(|(l, _)| !l.is_empty()).max_by_key(|(_, n)| *n).map(|(l, _)| l);
    }
    let opts = &opts;
    let mut order: Vec<&String> = by_id.keys().collect();
    order.sort_by_key(|id| (layers.get(*id).copied().unwrap_or(0), (*id).clone()));
    let mut rows = Vec::new();
    for id in order {
        let mut mod_opts = opts.clone();
        mod_opts.dep_sources.extend(depends[id].iter().filter(|d| **d != *id).filter_map(|d| by_id.get(d)).cloned());
        match with_packed(
            &by_id[id],
            source_of(source.as_deref(), id).as_deref(),
            &mod_opts,
        ) {
            Ok(converted) => {
                for mut row in converted {
                    row.layer = layers.get(id).copied().unwrap_or(0);
                    eprintln!("converted {} -> {}", row.id, opts.out.join(&row.id).display());
                    rows.push(row);
                }
            }
            Err(e) => failed.push((id.clone(), e)),
        }
    }
    let summary = opts.out.join("PORTING.md");
    fs::create_dir_all(&opts.out).map_err(|e| format!("{}: {e}", opts.out.display()))?;
    fs::write(
        &summary,
        porting::summary_md(&title, &rows, &failed, &not_included),
    )
    .map_err(|e| format!("{}: {e}", summary.display()))?;
    Ok(Converted {
        rows,
        summary: Some(summary),
    })
}

/// Converts the mod in `jar`, and before it the libraries packed in it that it calls and that have no crate yet and need one (neither ported,
/// nor in the output folder, nor a mod of the same input, nor marked in libraries.md as needing none): the mod's crate links them.
fn with_packed(jar: &Path, source: Option<&Path>, opts: &Options) -> Result<Vec<Row>, String> {
    let scratch = Scratch::new("packed")?;
    let ported = crate::depdup::ported_libraries(include_str!("../docs/porting/libraries.md"));
    let mut rows = vec![];
    let packed = if opts.no_packed { vec![] } else { crate::extras::packed_libraries(jar, &scratch.0)? };
    for (id, inner) in packed {
        let crateless = crate::porting::library_status(&id).is_some_and(|(s, _)| matches!(s.as_str(), "built-in" | "not needed"));
        if crateless || ported.iter().any(|p| p.0 == id) || opts.pack_mods.contains(&id) || opts.out.join(&id).join("horizon-mod.toml").is_file() {
            continue;
        }
        eprintln!("{id}: a library packed in {}, converted first", jar.file_name().unwrap_or_default().to_string_lossy());
        let library = Options { library: true, source: None, fetch_source: false, ..opts.clone() };
        match with_packed(&inner, None, &library) {
            Ok(r) => rows.extend(r),
            // the mod is converted without it, as before
            Err(e) => eprintln!("warning ({id}): the packed library was not converted: {e}"),
        }
    }
    rows.push(convert::convert(jar, source, opts)?);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn kind_comes_from_contents() {
        assert_eq!(
            kind(&v(&["META-INF/neoforge.mods.toml", "assets/a/x.png"])),
            Some(Kind::Mod)
        );
        assert_eq!(kind(&v(&["com/a/B.class"])), Some(Kind::Mod));
        assert_eq!(kind(&v(&["fabric.mod.json"])), Some(Kind::Mod));
        assert_eq!(
            kind(&v(&["mods/a.jar", "mods/b.jar"])),
            Some(Kind::Many { modpack: false })
        );
        assert_eq!(
            kind(&v(&["modrinth.index.json", "overrides/config/x"])),
            Some(Kind::Many { modpack: true })
        );
        assert_eq!(
            kind(&v(&["pack.mcmeta", "data/a/recipe/x.json"])),
            Some(Kind::Pack)
        );
        assert_eq!(kind(&v(&["readme.txt"])), None);
    }

    #[test]
    fn a_version_wrapper_converts_its_inner_jar_for_the_target_minecraft() {
        use std::io::Write;
        let t = Scratch::new("wrapper-test").unwrap();
        let jar = |path: &Path, files: &[(&str, Vec<u8>)]| {
            let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
            for (n, b) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap();
        };
        let mut outer = vec![("fabric.mod.json", br#"{"schemaVersion":1,"id":"x_group","version":"2.4.0","depends":{"minecraft":["1.21.9","1.21.10","1.21.11"]}}"#.to_vec())];
        let mut entries = vec![];
        for v in ["1.21.9", "1.21.11", "1.21.10"] {
            let inner = t.0.join(format!("x-fabric-{v}-2.4.0.jar"));
            let fmj = format!(r#"{{"schemaVersion":1,"id":"x","version":"2.4.0","depends":{{"minecraft":"~{v}"}}}}"#);
            jar(&inner, &[("fabric.mod.json", fmj.into_bytes()), ("x/A.class", vec![0xCA, 0xFE])]);
            entries.push((format!("META-INF/jars/x-fabric-{v}-2.4.0.jar"), fs::read(&inner).unwrap()));
        }
        outer.extend(entries.iter().map(|(n, b)| (n.as_str(), b.clone())));
        let wrapper = t.0.join("wrapper.jar");
        jar(&wrapper, &outer);
        let name = |p: Option<PathBuf>| p.unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(version_wrapper_pick(&wrapper, None, &t.0.join("a")).unwrap()), "x-fabric-1.21.11-2.4.0.jar");
        assert_eq!(name(version_wrapper_pick(&wrapper, Some("1.21.10"), &t.0.join("b")).unwrap()), "x-fabric-1.21.10-2.4.0.jar");
        // A jar with classes of its own (its packed jars are libraries) is not a wrapper.
        outer.push(("y/B.class", vec![0xCA, 0xFE]));
        jar(&wrapper, &outer);
        assert!(version_wrapper_pick(&wrapper, None, &t.0.join("c")).unwrap().is_none());
    }

    #[test]
    fn a_packed_library_the_mod_calls_is_converted_first_and_linked() {
        use std::io::Write;
        let t = Scratch::new("packed-test").unwrap();
        let jar = |files: &[(&str, Vec<u8>)]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            for (n, b) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        // a class `name` that names `other`
        let class = |name: &str, other: &str| {
            let mut b = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 65, 0, 7];
            for (i, n) in [name, "java/lang/Object", other].iter().enumerate() {
                b.extend([1, 0, n.len() as u8]);
                b.extend(n.bytes());
                b.extend([7, 0, i as u8 * 2 + 1]);
            }
            b.extend([0, 0x21, 0, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
            b
        };
        let meta = |id: &str, more: &str| format!(r#"{{"schemaVersion":1,"id":"{id}","version":"1.0","depends":{{"minecraft":"1.21.11"}}{more}}}"#).into_bytes();
        let lib = jar(&[("fabric.mod.json", meta("glow-lib", "")), ("lib/Api.class", class("lib/Api", "lib/Api"))]);
        let plain = jar(&[("fabric.mod.json", meta("toml", r#","custom":{"fabric-loom:generated":true}"#)), ("toml/T.class", class("toml/T", "toml/T"))]);
        let unused = jar(&[("fabric.mod.json", meta("other", "")), ("other/O.class", class("other/O", "other/O"))]);
        // called too, but no crate of ours: another loader's mod, and a library libraries.md says no port needs
        let forge = jar(&[("META-INF/neoforge.mods.toml", b"modLoader=\"javafml\"\nloaderVersion=\"*\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"forgelib\"\nversion=\"1.0\"\n".to_vec()), ("fl/F.class", class("fl/F", "fl/F"))]);
        let crateless = jar(&[("fabric.mod.json", meta("architectury", "")), ("arch/A.class", class("arch/A", "arch/A"))]);
        let input = t.0.join("lamp.jar");
        let files = [
            ("fabric.mod.json", meta("lamp", "")),
            ("x/Main.class", class("x/Main", "lib/Api")),
            ("x/Conf.class", class("x/Conf", "toml/T")),
            ("x/Forge.class", class("x/Forge", "fl/F")),
            ("x/Arch.class", class("x/Arch", "arch/A")),
            ("META-INF/jars/glow-lib-1.0.jar", lib),
            ("META-INF/jars/toml-1.0.jar", plain),
            ("META-INF/jars/other-1.0.jar", unused),
            ("META-INF/jars/forgelib-1.0.jar", forge),
            ("META-INF/jars/architectury-1.0.jar", crateless),
        ];
        fs::write(&input, jar(&files)).unwrap();
        let opts = Options { out: t.0.join("out"), no_remap: true, ..Options::default() };
        let done = convert(&input, &opts).unwrap();
        assert_eq!(done.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["glow_lib", "lamp"]);
        let read = |f: &str| fs::read_to_string(opts.out.join(f)).unwrap();
        assert!(read("lamp/Cargo.toml").contains(r#"glow_lib = { path = ""#) && read("lamp/horizon-mod.toml").contains("glow_lib = \"*\""), "{}", read("lamp/Cargo.toml"));
        assert!(read("glow_lib/Cargo.toml").contains("standalone"));
        // a second run keeps the library's crate
        let again = convert(&input, &Options { force: true, ..opts.clone() }).unwrap();
        assert_eq!(again.rows.len(), 1);
    }

    #[test]
    fn pack_ids_are_folder_ids() {
        assert_eq!(pack_id(Path::new("My Pack-1.2.zip"), &[]), "my_pack_1_2");
        assert_eq!(
            pack_id(
                Path::new("x.zip"),
                &v(&["data/minecraft/tags/x.json", "data/mypack/recipe/y.json"])
            ),
            "mypack"
        );
        assert_eq!(
            pack_id(
                Path::new("!!!.zip"),
                &v(&["data/a/x.json", "data/b/y.json"])
            ),
            "datapack"
        );
    }
}

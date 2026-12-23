//! What a mod's jar holds outside its own namespace though the game reads it as the mod's: the files under
//! `data/minecraft/` that replace vanilla's, and all of a data pack's, whose id is only its file's name.
//! horizon-port-pack leaves both in `outside/`, not upgraded. [`recarry`] has it carry them as the mod's own files.
use horizon_port_pack::{check, upgrade, worldgen::renamed_in_26_3};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::Path,
};

fn files(dir: &Path, ext: &str, base: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, ext, base, out);
        } else if let Some(rel) = p.strip_prefix(base).ok().and_then(|r| r.to_str()).and_then(|r| r.strip_suffix(ext)) {
            out.push(rel.replace('\\', "/"));
        }
    }
}

/// The files under `outside`, read as text to search for ids: a template is gzipped NBT, whose strings are plain bytes.
fn searchable(file: &Path) -> Vec<u8> {
    let raw = fs::read(file).unwrap_or_default();
    let mut out = vec![];
    if raw.starts_with(&[0x1f, 0x8b]) && flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out).is_ok() { out } else { raw }
}

/// The ids of namespace `ns` named in `bytes` (`"ns:path"`, `"#ns:path"`, an NBT string).
fn ids_in(bytes: &[u8], ns: &str) -> BTreeSet<String> {
    let start = format!("{ns}:");
    let of_id = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-/".contains(b);
    // Not the end of a longer namespace. An NBT string follows its length (a zero byte and one that can be any letter).
    let begins = |i: usize| i == 0 || !of_id(&bytes[i - 1]) || i > 1 && bytes[i - 2] == 0;
    let ends = bytes.windows(start.len()).enumerate().filter(|(i, w)| *w == start.as_bytes() && begins(*i)).map(|(i, _)| i + start.len());
    ends.map(|at| {
        let path = bytes[at..].iter().take_while(|b| of_id(b));
        start.clone() + &path.map(|b| *b as char).collect::<String>()
    })
    .collect()
}

/// `data/<ns>/<registry>/<path>.<ext>` as the id `ns:path`: `worldgen/x`, `tags/x` and `tags/worldgen/x` are one registry each.
fn id_of(file: &str) -> Option<String> {
    let (ns, rest) = file.strip_prefix("data/")?.split_once('/')?;
    let folders = if rest.starts_with("tags/worldgen/") { 3 } else if rest.starts_with("tags/") || rest.starts_with("worldgen/") { 2 } else { 1 };
    let path = rest.splitn(folders + 1, '/').nth(folders)?;
    Some(format!("{ns}:{}", path.rsplit_once('.').map_or(path, |p| p.0)))
}

/// The namespace of `<root>/<ns>/<rest>`.
fn namespace(file: &str) -> &str {
    file.split('/').nth(1).unwrap_or("")
}

/// The name `data/minecraft/` goes through the carry under, which upgrades only files of namespaces the mod owns.
const VANILLA: &str = "porter_vanilla";

/// The crate's data and resource pack with the mod's replacements of vanilla's files, under `data/<id>/`: Horizon refuses them
/// in the mod's own `data/` and `assets/`, and reads any of them from a pack. `src/lib.rs` registers it.
pub const OVERRIDES: &str = "vanilla_overrides";

/// How many files of each kind the crate at `dir` has in its pack [`OVERRIDES`] (`3 worldgen/structure`).
pub fn override_kinds(dir: &Path, id: &str) -> Vec<String> {
    let root = dir.join(format!("data/{id}/{OVERRIDES}"));
    let (mut found, mut kinds) = (vec![], BTreeMap::<String, usize>::new());
    for top in ["data", "assets"] {
        files(&root.join(top), "", &root, &mut found);
    }
    for f in &found {
        let folders = if f.split('/').nth(2) == Some("worldgen") { 2 } else { 1 };
        *kinds.entry(f.split('/').skip(2).take(folders).collect::<Vec<_>>().join("/")).or_default() += 1;
    }
    kinds.into_iter().map(|(kind, n)| format!("{n} {kind}")).collect()
}

/// Moves `assets/minecraft/` from the crate's `outside/` to its pack [`OVERRIDES`]: a mod's jar is a resource pack above vanilla.
/// Its language files go to the mod's own, as a translation key has no namespace.
pub(crate) fn adopt_assets(dir: &Path, id: &str, name: &str, outside: &mut Vec<String>) -> Result<usize, String> {
    let pack = dir.join(format!("data/{id}/{OVERRIDES}"));
    let (before, mut packed) = (outside.len(), false);
    for f in std::mem::take(outside) {
        let Some(rest) = f.strip_prefix("assets/minecraft/") else {
            outside.push(f);
            continue;
        };
        let own = dir.join(format!("assets/{id}/{rest}"));
        let to = if rest.starts_with("lang/") && !own.exists() { own } else { pack.join(&f) };
        packed |= to.starts_with(&pack);
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::rename(dir.join("outside").join(&f), &to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    if packed {
        write_meta(&pack, name)?;
    }
    Ok(before - outside.len())
}

/// The `pack.mcmeta` of [`OVERRIDES`], for the formats of both its halves.
fn write_meta(pack: &Path, name: &str) -> Result<(), String> {
    let (data, assets) = crate::intake::formats_now();
    let meta = json!({"pack": {"description": format!("{name}: its replacements of vanilla's files"), "min_format": assets, "max_format": data}});
    fs::write(pack.join("pack.mcmeta"), meta.to_string()).map_err(|e| e.to_string())
}

/// Writes the data files of `jar`, made for the Minecraft Horizon runs, over the ones carried from it: the carry's upgrades take
/// the fields of a 26.3 feature for a mistake and drop them. Only for a mod without code, whose files need nothing else.
pub(crate) fn keep_data(jar: &Path, carried: &Path, id: &str) -> Result<(), String> {
    let mut zip = crate::archive::open(jar)?;
    let mut budget = horizon_port_pack::entry::Budget::archive();
    let pack = carried.join(format!("data/{id}/{OVERRIDES}"));
    for name in crate::archive::names(&zip)?.iter().filter(|n| n.starts_with("data/") && !n.ends_with('/') && crate::archive::safe_name(n)) {
        for to in [carried.join(name), pack.join(name)].into_iter().filter(|p| p.is_file()) {
            let bytes = crate::archive::read(&mut zip, name, &mut budget, horizon_port_pack::entry::MAX_FILE)?;
            fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        }
    }
    Ok(())
}

/// Whether `rest` of `data/minecraft/<rest>` replaces a file of vanilla's (its tags add to them, and the carry keeps those).
fn replaces_vanilla(rest: &str) -> bool {
    rest.contains('/') && !rest.starts_with("tags/") && !crate::convert::mod_read("data", rest)
}

/// Carries `jar` again when the carry in `work` (`carry/`, `outside/`) left files of the mod's outside: its replacements of
/// vanilla's data go to the pack [`OVERRIDES`], with the namespaces they name, and with `data_only` (a mod without code)
/// every other namespace: Java reads them all, and Horizon lets two mods share one. `known`: other mods' namespaces, never the mod's.
pub(crate) fn recarry(jar: &Path, id: &str, work: &Path, known: &BTreeSet<String>, data_only: bool) -> Result<Option<check::Check>, String> {
    let (outside, carried) = (work.join("outside"), work.join("carry"));
    let mut paths = vec![];
    files(&outside, "", &outside, &mut paths);
    let of_vanilla = |f: &str| f.strip_prefix("data/minecraft/").is_some_and(replaces_vanilla);
    let replaced = paths.iter().any(|f| of_vanilla(f));
    let mut others: BTreeSet<&str> = paths.iter().map(|f| namespace(f)).collect();
    others.retain(|ns| !["minecraft", "c", "horizon", "forge", "neoforge", "fabric", id].contains(ns) && !known.contains(&ns.replace('-', "_")));
    // As the carry claims a namespace: the mod's own files, here its replacements of vanilla's, name ids in it.
    let mut whole: BTreeSet<&str> = BTreeSet::new();
    let mut texts: Vec<Vec<u8>> = paths.iter().filter(|f| of_vanilla(f)).map(|f| searchable(&outside.join(f))).collect();
    // One with nothing but tags may be additions to another mod's: only when a biome tag there is one of those named.
    let owned = |ns: &str, named: &BTreeSet<String>| {
        let mut of_ns = paths.iter().filter(|f| namespace(f) == ns).peekable();
        let only_tags = of_ns.clone().all(|f| f.starts_with("data/") && f.split('/').nth(2) == Some("tags"));
        of_ns.peek().is_some() && !named.is_empty() && (!only_tags || of_ns.any(|f| f.contains("/tags/worldgen/biome/") && id_of(f).is_some_and(|id| named.contains(&id))))
    };
    while let Some(ns) = others.iter().find(|ns| !whole.contains(*ns) && texts.iter().any(|t| owned(ns, &ids_in(t, ns)))) {
        whole.insert(ns);
        texts.extend(paths.iter().filter(|f| namespace(f) == *ns).map(|f| searchable(&outside.join(f))));
    }
    if data_only {
        whole = others;
    }
    if !replaced && whole.is_empty() {
        return Ok(None);
    }
    let claims: BTreeSet<&str> = whole.iter().copied().chain([VANILLA]).collect();
    let marker = |ns: &str| format!("data/{ns}/{VANILLA}.json");
    // Under the jar's own name, which is the id of one without metadata.
    let copy = work.join("claimed").join(jar.file_name().unwrap_or_default());
    fs::create_dir_all(work.join("claimed")).map_err(|e| e.to_string())?;
    // The carry takes a namespace for the mod's when a file of the mod's names it and it holds something besides tags.
    let named = json!(claims.iter().map(|ns| format!("{ns}:")).collect::<Vec<_>>()).to_string();
    let markers: Vec<String> = [id].into_iter().chain(claims.iter().copied()).map(marker).collect();
    claimed_copy(jar, &copy, &markers, &named)?;
    let left = work.join("outside-first");
    fs::rename(&outside, &left).map_err(|e| format!("{}: {e}", outside.display()))?;
    let mut check = check::check(&copy, work)?;
    check.namespaces.retain(|ns| ns != VANILLA);
    for m in &markers {
        let _ = fs::remove_file(carried.join(m));
    }
    let pack = format!("data/{id}/{OVERRIDES}");
    // The files the first carry left outside, by the name they are carried under.
    let first: BTreeSet<String> = paths.iter().map(|f| renamed_in_26_3(f).unwrap_or_else(|| f.clone())).collect();
    let mut now = vec![];
    files(&carried, "", &carried, &mut now);
    let mut overrides = 0;
    for f in &now {
        let from = carried.join(f);
        if let Some(rest) = f.strip_prefix(&format!("data/{VANILLA}/")) {
            let to = carried.join(&pack).join("data/minecraft").join(rest);
            if replaces_vanilla(rest) {
                fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
                fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
                overrides += 1;
            }
        } else if first.contains(f) && !whole.contains(namespace(f)) {
            // Of a namespace it claimed, but not the mod's.
            fs::remove_file(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    let _ = fs::remove_dir_all(carried.join("data").join(VANILLA));
    if overrides > 0 {
        write_meta(&carried.join(&pack), &check.name)?;
        upgrade_terrain(&carried, &pack)?;
    }
    // `outside/` keeps, as they came, the files that were not carried.
    let _ = fs::remove_dir_all(&outside);
    fs::rename(&left, &outside).map_err(|e| format!("{}: {e}", left.display()))?;
    for f in &paths {
        let new = renamed_in_26_3(f).unwrap_or_else(|| f.clone());
        if carried.join(&new).is_file() || carried.join(&pack).join(&new).is_file() {
            fs::remove_file(outside.join(f)).map_err(|e| format!("{f}: {e}"))?;
        }
    }
    Ok(Some(check))
}

/// `jar` at `to`, with `data/minecraft/` (not its tags) under the namespace [`VANILLA`] and `text` in the files `markers`.
fn claimed_copy(jar: &Path, to: &Path, markers: &[String], text: &str) -> Result<(), String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", jar.display());
    let mut from = crate::archive::open(jar)?;
    let mut zip = zip::ZipWriter::new(fs::File::create(to).map_err(|e| err(&e))?);
    for m in markers {
        zip.start_file(m, zip::write::SimpleFileOptions::default()).map_err(|e| err(&e))?;
        zip.write_all(text.as_bytes()).map_err(|e| err(&e))?;
    }
    for i in 0..from.len() {
        let entry = from.by_index_raw(i).map_err(|e| err(&e))?;
        let name = entry.name().map_err(|e| err(&e))?.into_owned();
        match name.strip_prefix("data/minecraft/").filter(|r| !r.is_empty() && !r.starts_with("tags/")) {
            Some(rest) => zip.raw_copy_file_rename(entry, format!("data/{VANILLA}/{rest}")),
            None => zip.raw_copy_file(entry),
        }
        .map_err(|e| err(&e))?;
    }
    zip.finish().map(drop).map_err(|e| err(&e))
}

/// Moves the mod's own terrain files to the pack, where Horizon reads them (it reads none from a mod's `data/`), and rewrites
/// them with vanilla's in 26.3's form: the carry upgrades one file at a time, and these name each other's parts.
fn upgrade_terrain(carried: &Path, pack: &str) -> Result<(), String> {
    const KINDS: [&str; 9] = [
        "dimension", "dimension_type", "worldgen/block_state_provider", "worldgen/density_function", "worldgen/material_condition", "worldgen/material_rule", "worldgen/noise",
        "worldgen/noise_settings", "worldgen/world_preset",
    ];
    let terrain = |f: &str| f.strip_prefix("data/").and_then(|r| r.split_once('/')).is_some_and(|(_, rest)| KINDS.iter().any(|k| rest.strip_prefix(k).is_some_and(|r| r.starts_with('/'))));
    let pack = carried.join(pack);
    let mut set = BTreeMap::new();
    for root in [carried, &pack] {
        let mut names = vec![];
        files(&root.join("data"), "", root, &mut names);
        for f in names.into_iter().filter(|f| terrain(f)) {
            let from = root.join(&f);
            let bytes = fs::read(&from).map_err(|e| format!("{f}: {e}"))?;
            fs::remove_file(&from).map_err(|e| format!("{f}: {e}"))?;
            set.insert(f, bytes);
        }
    }
    // A pack made for 26.3, with overlays for older versions (Stellarity), has these names, which the older ones lack.
    // shortcut: terrain with neither a noise nor a sum of functions is taken for old; look at the version when a 26.3 one comes.
    let holds = |b: &[u8], name: &[u8]| b.windows(name.len()).any(|w| w == name);
    if !set.values().any(|b| holds(b, b"\"base_octave\"") || holds(b, b"\"left\"")) {
        // A surface rule keeps only the biomes its pack has.
        let mut whole = set.clone();
        let mut names = vec![];
        files(&carried.join("data"), "", carried, &mut names);
        for f in names.into_iter().filter(|f| f.contains("/worldgen/biome/") && !f.contains("/tags/")) {
            whole.insert(f.clone(), fs::read(carried.join(&f)).map_err(|e| format!("{f}: {e}"))?);
        }
        let (mut new, report) = upgrade::upgrade_pack(&whole);
        new.retain(|f, _| set.contains_key(f) || !whole.contains_key(f));
        for line in report.lines() {
            eprintln!("terrain upgrade: {line}");
        }
        set = new;
    }
    for (f, bytes) in set {
        let to = pack.join(&f);
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&to, bytes).map_err(|e| format!("{f}: {e}"))?;
    }
    Ok(())
}

/// Structure processors horizon-port-pack took out of their lists (types written in Java with no data form: the
/// carry's `carry-report.json` under `work`), each with the processor lists of the jar that name it and the template
/// pools that use those lists or name it inline: a type no pool reaches changes nothing.
pub fn dropped_processors(jar: &Path, work: &Path) -> Vec<String> {
    let mut reports = vec![];
    files(work, "carry-report.json", work, &mut reports);
    let mut dropped: BTreeMap<String, u64> = BTreeMap::new();
    for r in reports {
        let v: Value = fs::read(work.join(format!("{r}carry-report.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for (t, n) in v["worldgen_types"]["processors_dropped"].as_object().into_iter().flatten() {
            *dropped.entry(t.clone()).or_default() += n.as_u64().unwrap_or(0);
        }
    }
    if dropped.is_empty() {
        return vec![];
    }
    let (mut lists, mut pools): (Vec<(String, String)>, Vec<(String, String)>) = (vec![], vec![]);
    if let Ok(mut zip) = crate::archive::open(jar) {
        let mut budget = horizon_port_pack::entry::Budget::archive();
        for name in crate::archive::names(&zip).unwrap_or_default() {
            let Some((ns, rest)) = name.strip_prefix("data/").and_then(|r| r.split_once('/')) else { continue };
            let (kind, path) = match rest.strip_suffix(".json").and_then(|r| r.strip_prefix("worldgen/")).and_then(|r| r.split_once('/')) {
                Some(x) => x,
                None => continue,
            };
            if kind != "processor_list" && kind != "template_pool" {
                continue;
            }
            let Ok(bytes) = crate::archive::read(&mut zip, &name, &mut budget, 1 << 24) else { continue };
            let entry = (format!("{ns}:{path}"), String::from_utf8_lossy(&bytes).into_owned());
            if kind == "processor_list" { lists.push(entry) } else { pools.push(entry) }
        }
    }
    let quoted = |text: &str, id: &str| text.contains(&format!("\"{id}\"")) || id.strip_prefix("minecraft:").is_some_and(|b| text.contains(&format!("\"{b}\"")));
    dropped
        .into_iter()
        .map(|(t, n)| {
            let in_lists: Vec<&str> = lists.iter().filter(|(_, x)| quoted(x, &t)).map(|(id, _)| id.as_str()).collect();
            let users: BTreeSet<&str> = pools
                .iter()
                .filter(|(_, x)| quoted(x, &t) || in_lists.iter().any(|l| quoted(x, l)))
                .map(|(id, _)| id.as_str())
                .collect();
            let lists = if in_lists.is_empty() { String::new() } else { format!(" in `{}`", in_lists.join("`, `")) };
            let used = if users.is_empty() {
                "no template pool of this jar uses it: structures generate as in Java".to_owned()
            } else {
                format!("used by {} template pools (`{}`): those structures generate without it", users.len(), users.into_iter().collect::<Vec<_>>().join("`, `"))
            };
            format!("`{t}` ({n} dropped{lists}): {used}")
        })
        .collect()
}

#[cfg(test)]
mod dropped_tests {
    use std::io::Write;

    #[test]
    fn dropped_processor_types_name_their_lists_and_pools() {
        let t = crate::convert::Scratch::new("dropped").unwrap();
        std::fs::create_dir_all(t.0.join("carry/x")).unwrap();
        std::fs::write(t.0.join("carry/x/carry-report.json"), r#"{"worldgen_types":{"processors_dropped":{"m:pillar":2,"m:armor":1}}}"#).unwrap();
        let jar = t.0.join("a.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        for (n, b) in [
            ("data/a/worldgen/processor_list/pillars.json", r#"{"processors":[{"processor_type":"m:pillar"}]}"#),
            ("data/a/worldgen/processor_list/stands.json", r#"{"processors":[{"processor_type":"m:armor"}]}"#),
            ("data/a/worldgen/template_pool/town/start.json", r#"{"elements":[{"element":{"processors":"a:pillars"}}]}"#),
        ] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let got = super::dropped_processors(&jar, &t.0);
        assert_eq!(got.len(), 2);
        assert!(got[0].starts_with("`m:armor` (1 dropped in `a:stands`): no template pool"), "{got:?}");
        assert!(got[1].contains("used by 1 template pools (`a:town/start`)"), "{got:?}");
    }
}

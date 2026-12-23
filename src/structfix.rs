//! What a mod's jar holds outside its own namespace though the game reads it as the mod's: the files under
//! `data/minecraft/` that replace vanilla's, and structure sets under a namespace no file of the mod's own names.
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

/// Every template location of a pool element (a list element's elements included).
fn locations(el: &Value) -> Vec<&str> {
    match el["elements"].as_array() {
        Some(list) if el["element_type"].as_str().is_some_and(|t| t.ends_with("list_pool_element")) => list.iter().flat_map(locations).collect(),
        _ => el["location"].as_str().into_iter().collect(),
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

/// The files of `outside` each complete structure set there reaches: its structures, their biome tags, pools (start, fallback,
/// jigsaw), templates, processor lists, features and loot. A set that needs a file the jar lacks, or one of a namespace that is not
/// in `mine` (another mod's), stays outside with everything only it reaches.
fn standalone_sets(outside: &Path, paths: &[String], mine: &BTreeSet<&str>, carried: &Path) -> BTreeSet<String> {
    let mut by_id: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for f in paths.iter().filter(|f| mine.contains(namespace(f))) {
        if let Some(id) = id_of(f) {
            by_id.entry(id).or_default().push(f);
        }
    }
    let json = |f: &str| serde_json::from_slice::<Value>(&fs::read(outside.join(f)).ok()?).ok();
    // The file an id needs, unless it is vanilla's or carried already.
    let present = |id: &str, folder: &str, ext: &str| match id.split_once(':') {
        None | Some(("minecraft", _)) => true,
        Some((ns, path)) => {
            let f = format!("data/{ns}/{folder}/{path}.{ext}");
            by_id.get(id).is_some_and(|v| v.contains(&f.as_str())) || carried.join(f).is_file()
        }
    };
    let pool_complete = |pool: &Value| {
        let element = |e: &Value| {
            let own = |key: &str, folder: &str| e[key].as_str().is_none_or(|id| present(id, folder, "json"));
            locations(e).into_iter().all(|l| present(l, "structure", "nbt")) && own("processors", "worldgen/processor_list") && own("feature", "worldgen/placed_feature")
        };
        pool["fallback"].as_str().is_some_and(|f| present(f, "worldgen/template_pool", "json"))
            && pool["elements"].as_array().is_some_and(|v| v.iter().all(|e| element(&e["element"])))
    };
    let set_files = |set: &str| {
        let ns = namespace(set);
        let entries = json(set)?["structures"].as_array().filter(|v| !v.is_empty())?.clone();
        for entry in &entries {
            let id = entry["structure"].as_str().filter(|s| s.split_once(':').is_some_and(|x| x.0 == ns))?;
            let structure = json(&format!("data/{ns}/worldgen/structure/{}.json", &id[ns.len() + 1..]))?;
            let biomes = structure["biomes"].as_str().and_then(|b| b.strip_prefix('#'));
            let complete = present(structure["start_pool"].as_str()?, "worldgen/template_pool", "json")
                && biomes.is_none_or(|b| b.starts_with("c:") || present(b, "tags/worldgen/biome", "json"));
            if !complete {
                return None;
            }
        }
        let mut found = BTreeSet::from([set.to_owned()]);
        let mut left = vec![set.to_owned()];
        while let Some(f) = left.pop() {
            if f.contains("/worldgen/template_pool/") && !json(&f).is_some_and(|p| pool_complete(&p)) {
                return None;
            }
            let text = searchable(&outside.join(&f));
            for named in mine.iter().flat_map(|ns| ids_in(&text, ns)).filter_map(|id| by_id.get(&id)).flatten() {
                if found.insert(named.to_string()) {
                    left.push(named.to_string());
                }
            }
        }
        Some(found)
    };
    paths.iter().filter(|f| mine.contains(namespace(f)) && f.contains("/worldgen/structure_set/") && f.ends_with(".json")).filter_map(|f| set_files(f)).flatten().collect()
}

/// The name `data/minecraft/` goes through the carry under, which upgrades only files of namespaces the mod owns.
const VANILLA: &str = "porter_vanilla";

/// The crate's data pack with the mod's replacements of vanilla's files, under `data/<id>/`: Horizon refuses them in the
/// mod's own `data/`, and reads any of them from a pack. `src/lib.rs` registers it.
pub const OVERRIDES: &str = "vanilla_overrides";

/// How many files of each kind the crate at `dir` has in its pack [`OVERRIDES`] (`3 worldgen/structure`).
pub fn override_kinds(dir: &Path, id: &str) -> Vec<String> {
    let root = dir.join(format!("data/{id}/{OVERRIDES}"));
    let (mut found, mut kinds) = (vec![], BTreeMap::<String, usize>::new());
    files(&root.join("data"), "", &root, &mut found);
    for f in &found {
        let folders = if f.split('/').nth(2) == Some("worldgen") { 2 } else { 1 };
        *kinds.entry(f.split('/').skip(2).take(folders).collect::<Vec<_>>().join("/")).or_default() += 1;
    }
    kinds.into_iter().map(|(kind, n)| format!("{n} {kind}")).collect()
}

/// Whether `rest` of `data/minecraft/<rest>` replaces a file of vanilla's (its tags add to them, and the carry keeps those).
fn replaces_vanilla(rest: &str) -> bool {
    rest.contains('/') && !rest.starts_with("tags/") && !crate::convert::mod_read("data", rest)
}

/// Carries `jar` again when the carry in `work` (`carry/`, `outside/`) left files of the mod's outside: its replacements of
/// vanilla's data go to the pack [`OVERRIDES`], with the namespaces they name, and with `sets` (a data-only mod) the
/// structure sets that stand on their own. `known`: other mods' namespaces, never the mod's.
pub(crate) fn recarry(jar: &Path, id: &str, work: &Path, known: &BTreeSet<String>, sets: bool) -> Result<Option<check::Check>, String> {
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
    let alone = if sets { standalone_sets(&outside, &paths, &others, &carried) } else { BTreeSet::new() };
    if !replaced && alone.is_empty() {
        return Ok(None);
    }
    let claims: BTreeSet<&str> = whole.iter().copied().chain(alone.iter().map(|f| namespace(f))).chain([VANILLA]).collect();
    let wanted: BTreeSet<String> = alone.iter().map(|f| renamed_in_26_3(f).unwrap_or_else(|| f.clone())).collect();
    let marker = |ns: &str| format!("data/{ns}/{VANILLA}.json");
    let copy = work.join("claimed.jar");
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
        } else if first.contains(f) && !whole.contains(namespace(f)) && !wanted.contains(f) {
            // Of a namespace it claimed, but not the mod's.
            fs::remove_file(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    let _ = fs::remove_dir_all(carried.join("data").join(VANILLA));
    if overrides > 0 {
        let format = upgrade::PACK_FORMAT;
        let meta = json!({"pack": {"description": format!("{}: its replacements of vanilla's data", check.name), "min_format": format, "max_format": format}});
        fs::write(carried.join(&pack).join("pack.mcmeta"), meta.to_string()).map_err(|e| e.to_string())?;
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
        let (new, report) = upgrade::upgrade_pack(&set);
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

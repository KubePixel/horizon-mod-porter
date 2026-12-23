//! Structure templates a mod ships under `data/minecraft/structure/` to replace vanilla ones by path. Horizon fences the
//! `minecraft` namespace (the carry parks them in `outside/`), so they move to the mod's namespace: the vanilla template
//! pools that reach a replaced template (directly, by fallback, or through a template whose jigsaws open such a pool)
//! are copied and re-pointed, the vanilla templates those copies still need are copied with re-pointed jigsaws, and the
//! structures, structure sets and structure tags naming the copied pools follow. Needs the vanilla data (prepared resources).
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

fn gunzip(path: &Path) -> Option<Vec<u8>> {
    let mut out = vec![];
    flate2::read::GzDecoder::new(fs::File::open(path).ok()?).read_to_end(&mut out).ok()?;
    Some(out)
}

fn gzip(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut g = flate2::write::GzEncoder::new(fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?, flate2::Compression::default());
    g.write_all(bytes).and_then(|_| g.finish().map(drop)).map_err(|e| format!("{}: {e}", path.display()))
}

/// The NBT string tag `pool` (a jigsaw block's target pool): type 8, name length 4, `pool`.
const POOL_TAG: &[u8] = b"\x08\x00\x04pool";

/// Each jigsaw `pool` value of an uncompressed template, rewritten through `map` (None keeps it). NBT strings carry
/// their own length and nothing around them counts bytes, so a value may change length in place.
fn jigsaw_pools(nbt: &[u8], mut map: impl FnMut(&str) -> Option<String>) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(nbt.len()), 0);
    while let Some(at) = nbt[i..].windows(POOL_TAG.len()).position(|w| w == POOL_TAG).map(|p| p + i) {
        let start = at + POOL_TAG.len();
        let Some(len) = nbt.get(start..start + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize) else { break };
        let Some(value) = nbt.get(start + 2..start + 2 + len).and_then(|v| std::str::from_utf8(v).ok()) else { break };
        out.extend(&nbt[i..start]);
        let v = map(value).unwrap_or_else(|| value.to_owned());
        out.extend((v.len() as u16).to_be_bytes());
        out.extend(v.as_bytes());
        i = start + 2 + len;
    }
    out.extend(&nbt[i..]);
    out
}

/// Every template location of a pool element (a list element's elements included), mutable.
fn locations(el: &mut Value, f: &mut dyn FnMut(&mut Value)) {
    if el["element_type"].as_str().is_some_and(|t| t.ends_with("list_pool_element")) {
        for e in el["elements"].as_array_mut().into_iter().flatten() {
            locations(e, f);
        }
    } else if el.get("location").is_some_and(Value::is_string) {
        f(&mut el["location"]);
    }
}

fn pool_locations(pool: &Value) -> Vec<String> {
    let mut v = vec![];
    for e in pool["elements"].as_array().into_iter().flatten() {
        locations(&mut e["element"].clone(), &mut |l| v.extend(l.as_str().map(str::to_owned)));
    }
    v
}

/// Files linked by a complete structure set in one namespace. Unrelated or incomplete sets stay outside.
pub(crate) fn standalone_structure_files(
    outside: &Path,
    paths: &[String],
    known: &BTreeSet<String>,
) -> BTreeSet<String> {
    let available: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
    paths.iter().filter_map(|path| {
        let (ns, rest) = path.strip_prefix("data/")?.split_once('/')?;
        if known.contains(&ns.replace('-', "_")) || !rest.starts_with("worldgen/structure_set/") || !rest.ends_with(".json") {
            return None;
        }
        standalone_structure_set(outside, path, ns, &available)
    }).flatten().collect()
}

fn standalone_structure_set(
    outside: &Path,
    set_path: &str,
    ns: &str,
    available: &BTreeSet<&str>,
) -> Option<BTreeSet<String>> {
    let read = |path: &str| serde_json::from_slice::<Value>(&fs::read(outside.join(path)).ok()?).ok();
    let resource = |key: &str, folder: &str, ext: &str| {
        let (namespace, id) = key.split_once(':')?;
        let path = format!("data/{ns}/{folder}/{id}.{ext}");
        (namespace == ns && available.contains(path.as_str())).then_some(path)
    };
    let set = read(set_path)?;
    let structures = set["structures"].as_array()?.as_slice();
    if structures.is_empty() {
        return None;
    }
    let mut files = BTreeSet::from([set_path.to_owned()]);
    for entry in structures {
        let structure = resource(entry["structure"].as_str()?, "worldgen/structure", "json")?;
        let pool = resource(read(&structure)?["start_pool"].as_str()?, "worldgen/template_pool", "json")?;
        let pool_data = read(&pool)?;
        let locations = pool_locations(&pool_data);
        // shortcut: only direct template pools with the empty fallback, traverse linked pools when a pack needs them.
        if pool_data["fallback"].as_str()? != "minecraft:empty" || locations.is_empty() {
            return None;
        }
        for location in locations {
            files.insert(resource(&location, "structure", "nbt")?);
        }
        files.extend([structure, pool]);
    }
    Some(files)
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(path, serde_json::to_string_pretty(v).unwrap()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Moves `outside/data/minecraft/structure/**` of the crate at `dir` into namespace `ns` with the pools, structures,
/// sets and tags that reach them (`vdata`: the vanilla `data/` folder). The PORTING.md lines.
pub fn vanilla_structures(dir: &Path, ns: &str, vdata: Option<&Path>) -> Result<Vec<String>, String> {
    let mod_root = dir.join("outside/data/minecraft/structure");
    let mut own = vec![];
    files(&mod_root, ".nbt", &mod_root, &mut own);
    if own.is_empty() {
        return Ok(vec![]);
    }
    let Some(vdata) = vdata.map(|d| d.join("minecraft")).filter(|d| d.join("worldgen/template_pool").is_dir()) else {
        return Ok(vec![format!(
            "{} templates replace vanilla ones in `outside/data/minecraft/structure/` (Horizon fences the `minecraft` namespace): set HORIZON_RESOURCES (prepared resources with `data/`) and convert again to move them to `{ns}:` with the pools, structures and sets that use them",
            own.len()
        )]);
    };
    let own: BTreeSet<String> = own.into_iter().map(|p| format!("minecraft:{p}")).collect();
    let ours = |id: &str| format!("{ns}:{}", id.split_once(':').map_or(id, |x| x.1));
    let pool_dir = vdata.join("worldgen/template_pool");
    let mut ids = vec![];
    files(&pool_dir, ".json", &pool_dir, &mut ids);
    let pools: BTreeMap<String, Value> = ids
        .into_iter()
        .filter_map(|p| Some((format!("minecraft:{p}"), serde_json::from_str(&fs::read_to_string(pool_dir.join(format!("{p}.json"))).ok()?).ok()?)))
        .collect();
    let template_file = |id: &str| {
        let p = format!("{}.nbt", id.split_once(':').map_or(id, |x| x.1));
        if own.contains(id) { mod_root.join(p) } else { vdata.join("structure").join(p) }
    };
    // uncompressed templates: every one a vanilla pool names, and the mod's own
    let mut templates: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for id in pools.values().flat_map(pool_locations).filter(|l| l.starts_with("minecraft:")).chain(own.iter().cloned()) {
        if !templates.contains_key(&id)
            && let Some(b) = gunzip(&template_file(&id))
        {
            templates.insert(id, b);
        }
    }
    let refs: BTreeMap<&String, BTreeSet<String>> = templates
        .iter()
        .map(|(id, b)| {
            let mut s = BTreeSet::new();
            jigsaw_pools(b, |p| {
                s.insert(p.to_owned());
                None
            });
            (id, s)
        })
        .collect();
    let opens_tainted = |id: &String, tainted: &BTreeSet<String>| refs.get(id).is_some_and(|r| !r.is_disjoint(tainted));
    let mut tainted: BTreeSet<String> = BTreeSet::new();
    loop {
        let before = tainted.len();
        for (id, pool) in &pools {
            if !tainted.contains(id)
                && (pool["fallback"].as_str().is_some_and(|f| tainted.contains(f))
                    || pool_locations(pool).iter().any(|l| own.contains(l) || opens_tainted(l, &tainted)))
            {
                tainted.insert(id.clone());
            }
        }
        if tainted.len() == before {
            break;
        }
    }
    let moved: BTreeSet<&String> = templates.keys().filter(|id| own.contains(*id) || opens_tainted(id, &tainted)).collect();
    let data = dir.join("data").join(ns);
    for id in &moved {
        let bytes = jigsaw_pools(&templates[*id], |p| tainted.contains(p).then(|| ours(p)));
        gzip(&data.join("structure").join(format!("{}.nbt", ours(id).split_once(':').unwrap().1)), &bytes)?;
    }
    for id in &tainted {
        let mut pool = pools[id].clone();
        if let Some(f) = pool["fallback"].as_str().filter(|f| tainted.contains(*f)) {
            pool["fallback"] = json!(ours(f));
        }
        for e in pool["elements"].as_array_mut().into_iter().flatten() {
            locations(&mut e["element"], &mut |l| {
                if let Some(s) = l.as_str().filter(|s| moved.contains(&s.to_string())) {
                    *l = json!(ours(s));
                }
            });
        }
        write_json(&data.join(format!("worldgen/template_pool/{}.json", ours(id).split_once(':').unwrap().1)), &pool)?;
    }
    // structures starting in a copied pool, then the sets and tags naming them
    let read_dir_json = |sub: &str| -> Vec<(String, Value)> {
        let d = vdata.join(sub);
        let mut v = vec![];
        files(&d, ".json", &d, &mut v);
        v.into_iter().filter_map(|p| Some((p.clone(), serde_json::from_str(&fs::read_to_string(d.join(format!("{p}.json"))).ok()?).ok()?))).collect()
    };
    let mut structures = BTreeSet::new();
    for (name, mut s) in read_dir_json("worldgen/structure") {
        if let Some(start) = s["start_pool"].as_str().filter(|p| tainted.contains(*p)) {
            s["start_pool"] = json!(ours(start));
            write_json(&data.join(format!("worldgen/structure/{name}.json")), &s)?;
            structures.insert(format!("minecraft:{name}"));
        }
    }
    let mut sets = vec![];
    for (name, mut set) in read_dir_json("worldgen/structure_set") {
        let mut hit = false;
        for e in set["structures"].as_array_mut().into_iter().flatten() {
            if let Some(s) = e["structure"].as_str().filter(|s| structures.contains(*s)) {
                e["structure"] = json!(ours(s));
                hit = true;
            }
        }
        if hit {
            write_json(&data.join(format!("worldgen/structure_set/{name}.json")), &set)?;
            sets.push(name);
        }
    }
    let mut tags = 0;
    for (name, tag) in read_dir_json("tags/worldgen/structure") {
        let add: Vec<String> = tag["values"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|v| structures.contains(*v)).map(|v| ours(v)).collect();
        if !add.is_empty() {
            let p = dir.join(format!("data/minecraft/tags/worldgen/structure/{name}.json"));
            let mut t: Value = fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({"values": []}));
            t["values"].as_array_mut().ok_or("structure tag without values")?.extend(add.into_iter().map(Value::from));
            write_json(&p, &t)?;
            tags += 1;
        }
    }
    let _ = fs::remove_dir_all(&mod_root);
    let copies = moved.iter().filter(|id| !own.contains(**id)).count();
    let mut lines = vec![format!(
        "{} templates that replaced vanilla ones moved from `minecraft:` to `{ns}:` ({copies} vanilla templates copied with re-pointed jigsaws), {} vanilla template pools copied and re-pointed, {} structures and {} structure sets copied, {tags} structure tags extended",
        own.len(),
        tainted.len(),
        structures.len(),
        sets.len()
    )];
    for s in &sets {
        lines.push(format!("switch the vanilla set off in `register`: `r.disable_structure_set(\"minecraft:{s}\")`; the copy `{ns}:{s}` keeps vanilla's placement (a Mixin changing it is code: `register_structure_placement_type`)"));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nbt_with_pool(pool: &str) -> Vec<u8> {
        let mut b = b"\x0a\x00\x00".to_vec();
        b.extend(POOL_TAG);
        b.extend((pool.len() as u16).to_be_bytes());
        b.extend(pool.as_bytes());
        b.push(0);
        b
    }

    #[test]
    fn replaced_templates_move_with_the_pools_that_reach_them() {
        let t = crate::convert::Scratch::new("structfix").unwrap();
        let (crate_dir, v) = (t.0.join("c"), t.0.join("data"));
        let put = |p: &Path, s: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, s).unwrap();
        };
        let vm = v.join("minecraft");
        // centre (vanilla, opens houses) -> houses pool -> house (replaced by the mod); other pool untouched
        put(&vm.join("worldgen/template_pool/village/centers.json"), r#"{"fallback":"minecraft:empty","elements":[{"element":{"element_type":"minecraft:single_pool_element","location":"minecraft:village/centre"}}]}"#);
        put(&vm.join("worldgen/template_pool/village/houses.json"), r#"{"fallback":"minecraft:empty","elements":[{"element":{"element_type":"minecraft:list_pool_element","elements":[{"element_type":"minecraft:single_pool_element","location":"minecraft:village/house"}]}}]}"#);
        put(&vm.join("worldgen/template_pool/other.json"), r#"{"elements":[{"element":{"element_type":"minecraft:single_pool_element","location":"minecraft:other"}}]}"#);
        put(&vm.join("worldgen/structure/village_plains.json"), r#"{"start_pool":"minecraft:village/centers"}"#);
        put(&vm.join("worldgen/structure_set/villages.json"), r#"{"structures":[{"structure":"minecraft:village_plains","weight":1}],"placement":{"type":"minecraft:random_spread"}}"#);
        put(&vm.join("tags/worldgen/structure/village.json"), r#"{"values":["minecraft:village_plains","minecraft:other"]}"#);
        gzip(&vm.join("structure/village/centre.nbt"), &nbt_with_pool("minecraft:village/houses")).unwrap();
        gzip(&vm.join("structure/other.nbt"), &nbt_with_pool("minecraft:empty")).unwrap();
        gzip(&crate_dir.join("outside/data/minecraft/structure/village/house.nbt"), &nbt_with_pool("minecraft:empty")).unwrap();

        let lines = vanilla_structures(&crate_dir, "bv", Some(&v)).unwrap();
        assert!(lines[0].starts_with("1 templates") && lines[0].contains("1 vanilla templates copied") && lines[0].contains("2 vanilla template pools"), "{lines:?}");
        assert!(lines[1].contains("disable_structure_set(\"minecraft:villages\")"));
        let d = crate_dir.join("data/bv");
        assert!(d.join("structure/village/house.nbt").is_file() && !crate_dir.join("outside/data/minecraft/structure").exists());
        assert_eq!(gunzip(&d.join("structure/village/centre.nbt")).unwrap(), nbt_with_pool("bv:village/houses"));
        let houses = fs::read_to_string(d.join("worldgen/template_pool/village/houses.json")).unwrap();
        assert!(houses.contains("\"bv:village/house\"") && houses.contains("\"minecraft:empty\""), "{houses}");
        assert!(!d.join("worldgen/template_pool/other.json").exists());
        assert!(fs::read_to_string(d.join("worldgen/structure/village_plains.json")).unwrap().contains("bv:village/centers"));
        assert!(fs::read_to_string(d.join("worldgen/structure_set/villages.json")).unwrap().contains("bv:village_plains"));
        let tag = fs::read_to_string(crate_dir.join("data/minecraft/tags/worldgen/structure/village.json")).unwrap();
        assert!(tag.contains("bv:village_plains") && !tag.contains("bv:other"), "{tag}");
        // without vanilla data: one line saying how to get the route
        gzip(&crate_dir.join("outside/data/minecraft/structure/x.nbt"), b"").unwrap();
        assert!(vanilla_structures(&crate_dir, "bv", None).unwrap()[0].contains("HORIZON_RESOURCES"));
    }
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

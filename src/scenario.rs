//! The default smoke scenario, generated from the mod's registrations, and the static content
//! checks that need no running game (lang keys, model and texture references).
use crate::generate::Content;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// What a screenshot of the client scenario shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    Block(String),
    /// Up to nine items in the hotbar.
    Items(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub name: String,
    pub subject: Subject,
}

#[derive(Debug, Default)]
pub struct Scenario {
    pub server: String,
    pub client: String,
    pub shots: Vec<Shot>,
    pub blocks: Vec<String>,
    pub items: Vec<String>,
}

/// A file-name-safe form of `ns:path`.
pub fn slug(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Where the server scenario puts block `i`: a grid of 12 x 12 spaced by 2, in layers of 3.
pub fn grid(i: usize) -> (i32, i32, i32) {
    (-11 + (i % 12) as i32 * 2, -60 + (i / 144) as i32 * 3, -11 + (i / 12 % 12) as i32 * 2)
}

/// The ids a player can `give`: the mod's items and the blocks that have an item (`"item": false` has none).
pub fn givable(dir: &Path, c: &Content) -> Vec<String> {
    let mut v = c.items.clone();
    for b in &c.blocks {
        let (ns, path) = split(b);
        let has_item = fs::read(dir.join(format!("data/{ns}/horizon/block/{path}.json")))
            .ok()
            .and_then(|x| serde_json::from_slice::<Value>(&x).ok())
            .is_none_or(|j| j["item"] != Value::Bool(false));
        if has_item && !v.contains(b) {
            v.push(b.clone());
        }
    }
    v
}

pub fn generate(c: &Content, givable: &[String]) -> Scenario {
    let mut s = Scenario { blocks: c.blocks.clone(), items: givable.to_vec(), ..Scenario::default() };
    s.server = "# Generated smoke scenario: every block of the mod placed once.\n@wait 1\n".into();
    for (i, b) in c.blocks.iter().enumerate() {
        let (x, y, z) = grid(i);
        s.server += &format!("setblock {x} {y} {z} {b}\n");
    }
    s.client = "# Generated smoke scenario: every block in front of the camera on a stone stage high in the sky, then the items in the hotbar.\n\
                tp 0.5 250 0.5\nfill -4 249 -4 4 249 8 minecraft:stone\ntime 6000\nlook 0 0\n@wait 2\n"
        .into();
    for b in &c.blocks {
        let name = format!("block_{}", slug(b));
        s.client += &format!("setblock 0 251 3 {b}\n@wait 1\n@shot {name}\n");
        s.shots.push(Shot { name, subject: Subject::Block(b.clone()) });
    }
    s.client += "setblock 0 251 3 minecraft:air\n";
    for (n, chunk) in givable.chunks(9).enumerate() {
        let name = format!("items_{}", n + 1);
        s.client += "command clear\n";
        for i in chunk {
            s.client += &format!("give {i} 1\n");
        }
        s.client += &format!("@wait 1\n@shot {name}\n");
        s.shots.push(Shot { name, subject: Subject::Items(chunk.to_vec()) });
    }
    s
}

/// The JSON files of `folder` (`worldgen/structure`) in the data packs `roots`, by id.
fn registry(roots: &[PathBuf], folder: &str) -> BTreeMap<String, Value> {
    let mut found = BTreeMap::new();
    for root in roots {
        for ns in fs::read_dir(root).into_iter().flatten().flatten() {
            let dir = ns.path().join(folder);
            let mut files = Vec::new();
            json_files(&dir, &mut files);
            for f in files {
                let path = f.strip_prefix(&dir).unwrap().with_extension("").to_string_lossy().replace('\\', "/");
                if let Some(json) = fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                    found.insert(format!("{}:{path}", ns.file_name().to_string_lossy()), json);
                }
            }
        }
    }
    found
}

/// The dimension a structure with these `biomes` generates in: one of the mod's that names the first biome, else vanilla's by
/// the biome's or tag's name.
fn dimension(biomes: &Value, tags: &BTreeMap<String, Value>, dimensions: &BTreeMap<String, Value>) -> String {
    let ids = |v: &Value| match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().or_else(|| x["id"].as_str())).map(str::to_owned).collect(),
        _ => v.as_str().map(str::to_owned).into_iter().collect::<Vec<_>>(),
    };
    let mut first = ids(biomes).into_iter().next().unwrap_or_default();
    // A few steps: a tag may name itself.
    for _ in 0..8 {
        let Some(next) = first.strip_prefix('#').and_then(|t| tags.get(t)).and_then(|t| ids(&t["values"]).into_iter().next()) else { break };
        first = next;
    }
    let named = format!("\"{first}\"");
    if let Some((id, _)) = dimensions.iter().find(|(_, json)| json.to_string().contains(&named)) {
        return id.clone();
    }
    let name = first.rsplit(['/', ':']).next().unwrap_or("");
    let nether = ["soul_sand_valley", "crimson_forest", "warped_forest", "basalt_deltas", "bastion_remnant"];
    let end = ["the_end", "is_end", "small_end_islands"];
    match () {
        _ if name.contains("nether") || nether.contains(&name) => "minecraft:the_nether",
        _ if name.starts_with("end_") || end.contains(&name) => "minecraft:the_end",
        _ => "minecraft:overworld",
    }
    .into()
}

/// The server scenario of a data-only mod: finds and places its structures, each in its dimension, and drops its loot tables.
/// None when it has neither. `packs`: its data packs (`data/`, and the one with its replacements of vanilla's files).
pub fn worldgen(packs: &[PathBuf]) -> Option<String> {
    /// shortcut: the first ones by id, so a mod with hundreds still runs in minutes; write another scenario for the rest.
    const MOST: usize = 24;
    let structures = registry(packs, "worldgen/structure");
    let loot = registry(packs, "loot_table");
    if structures.is_empty() && loot.is_empty() {
        return None;
    }
    let (tags, dimensions) = (registry(packs, "tags/worldgen/biome"), registry(packs, "dimension"));
    let sets = registry(packs, "worldgen/structure_set");
    let placed: BTreeSet<&str> = sets.values().filter_map(|s| s["structures"].as_array()).flatten().filter_map(|s| s["structure"].as_str()).collect();
    let mut out = format!(
        "# Written by horizon-mod-porter: {} of the mod's {} structures and {} of its {} loot tables. What they build and drop is\n\
         # still to compare with Java: add `@expect` lines for it.\n\
         @world normal\n@seed 4242\n@property generate-structures true\n# A far `locate` can take longer than the watchdog lets one tick last.\n@property max-tick-time -1\n@bots 1\n",
        structures.len().min(MOST),
        structures.len(),
        loot.len().min(MOST),
        loot.len()
    );
    let mut by_dimension: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (id, json) in structures.iter().take(MOST) {
        by_dimension.entry(dimension(&json["biomes"], &tags, &dimensions)).or_default().push(id);
    }
    for (dim, ids) in &by_dimension {
        for id in ids {
            // Where the world has it, its rules (biome, height) let it be placed. A vanilla one is in vanilla's own sets.
            let at = if placed.contains(id) || id.starts_with("minecraft:") {
                out += &format!("execute in {dim} run locate structure {id}\n@expect \"The nearest {id} is at\"\n");
                "{located}"
            } else {
                "0 70 0"
            };
            // It is only placed where all of its box is loaded: its reach from the start piece's centre, which is up to 48
            // blocks off. 16 x 16 chunks are the most one command forces.
            let reach = &structures[*id]["max_distance_from_center"];
            let reach = reach.as_i64().or_else(|| reach["horizontal"].as_i64()).unwrap_or(if structures[*id]["start_pool"].is_string() { 80 } else { 128 });
            let reach = (reach + 48).min(128);
            let (to, chunks) = ((reach + 15).min(127), (reach / 8 + 1).pow(2));
            out += &format!(
                "execute in {dim} positioned {at} run forceload add ~-{reach} ~-{reach} ~{to} ~{to}\n@wait {}\n\
                 execute in {dim} positioned {at} run place structure {id} ~ ~ ~\n@expect \"Generated structure\"\n\
                 execute in {dim} run forceload remove all\n",
                5 + chunks / 10
            );
        }
    }
    for id in loot.keys().take(MOST) {
        out += &format!("loot spawn 0 100 0 loot {id}\n@expect \"Dropped\"\n");
    }
    Some(out + "@reject \"panicked\"\n")
}

fn split(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

fn collect(v: &Value, key: Option<&str>, in_textures: bool, out: &mut Vec<(bool, String)>) {
    match v {
        Value::String(s) if in_textures => out.push((true, s.clone())),
        Value::String(s) if matches!(key, Some("model" | "parent")) => out.push((false, s.clone())),
        Value::Object(m) => {
            for (k, x) in m {
                collect(x, Some(k), in_textures || k == "textures", out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, key, in_textures, out)),
        _ => {}
    }
}

fn json_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            json_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

/// A file of the crate's assets (`file`) names another (`reference`) that should be at `want`, and nothing is there.
#[derive(Debug)]
pub struct Missing {
    pub file: String,
    pub reference: String,
    pub want: String,
}

/// The folders of `assets/<namespace>/` whose JSON names models and textures; any other holds a format of its own.
const MODEL_FOLDERS: [&str; 5] = ["blockstates", "equipment", "items", "models", "particles"];

/// The models and textures the crate's assets name and lack, and the files there that are no JSON.
pub fn missing_references(dir: &Path) -> (Vec<Missing>, Vec<String>) {
    let assets = dir.join("assets");
    let namespaces: BTreeSet<String> = fs::read_dir(&assets)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        // what a mod lacks there is vanilla's
        .filter(|ns| ns != "minecraft")
        .collect();
    let mut files = Vec::new();
    for e in fs::read_dir(&assets).into_iter().flatten().flatten() {
        MODEL_FOLDERS.iter().for_each(|f| json_files(&e.path().join(f), &mut files));
    }
    files.sort();
    let (mut missing, mut invalid) = (vec![], vec![]);
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        // `models/entity/` holds formats of the mod's own (its "model" is a shape name), no block or item models.
        if rel.contains("/models/entity/") {
            continue;
        }
        let Some(v) = fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            invalid.push(rel);
            continue;
        };
        let mut refs = Vec::new();
        collect(&v, None, false, &mut refs);
        for (texture, r) in refs {
            if r.starts_with('#') {
                continue;
            }
            let (ns, path) = split(&r);
            if !namespaces.contains(ns) {
                continue; // vanilla or another mod: not ours to check
            }
            let want = if texture {
                // A particle definition names sprites of the particle atlas, under textures/particle/.
                let folder = if rel.contains("/particles/") { "particle/" } else { "" };
                format!("assets/{ns}/textures/{folder}{}.png", path.trim_end_matches(".png"))
            } else {
                format!("assets/{ns}/models/{path}.json")
            };
            if !dir.join(&want).exists() {
                missing.push(Missing { file: rel.clone(), reference: r, want });
            }
        }
    }
    (missing, invalid)
}

/// The crate's list of what its assets lack on purpose: `<path or lang key>: <reason>` a line.
pub const KNOWN_MISSING: &str = "known-missing.txt";

/// [`KNOWN_MISSING`] by path or key, with the reasons; and a problem for each line without one.
pub fn known_missing(dir: &Path) -> (BTreeMap<String, String>, Vec<String>) {
    let (mut known, mut bad) = (BTreeMap::new(), vec![]);
    let text = fs::read_to_string(dir.join(KNOWN_MISSING)).unwrap_or_default();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match line.split_once(": ").filter(|(_, why)| !why.trim().is_empty()) {
            Some((what, why)) => drop(known.insert(what.trim().to_owned(), why.trim().to_owned())),
            None => bad.push(format!("{KNOWN_MISSING}: `{line}` gives no reason (`<path>: <reason>`)")),
        }
    }
    (known, bad)
}

/// The missing models and textures the original jar lacks too, so Java draws the same: the file that names one is the jar's,
/// with that name in it, and the jar has no file so called in the namespace.
pub fn missing_in_the_original(dir: &Path, jar: &Path) -> Result<Vec<String>, String> {
    let mut zip = crate::archive::open(jar)?;
    let names = crate::archive::names(&zip)?;
    let mut budget = horizon_port_pack::entry::Budget::archive();
    let mut out = BTreeSet::new();
    for m in missing_references(dir).0 {
        let (space, name) = (m.want.split('/').take(2).collect::<Vec<_>>().join("/") + "/", format!("/{}", m.want.rsplit('/').next().unwrap_or("")));
        if names.contains(&m.file)
            && !names.iter().any(|n| n.starts_with(&space) && n.ends_with(&name))
            && crate::archive::read(&mut zip, &m.file, &mut budget, 1 << 24).is_ok_and(|b| String::from_utf8_lossy(&b).contains(split(&m.reference).1))
        {
            out.insert(m.want);
        }
    }
    Ok(out.into_iter().collect())
}

/// Problems found in the crate's assets: missing lang keys, models and textures it references, but for those `known`.
/// A missing model or texture of a namespace that is not in `own` (a base mod this one adds to,
/// e.g. `bibliocraft:block/template/*`) goes to the second map, keyed by that namespace.
pub fn static_problems(dir: &Path, c: &Content, own: &[String], known: &BTreeMap<String, String>) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut missing_dep: BTreeMap<String, Vec<String>> = Default::default();
    let mut problems = Vec::new();
    let lang = |ns: &str| -> BTreeSet<String> {
        fs::read(dir.join("assets").join(ns).join("lang/en_us.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Map<String, Value>>(&b).ok())
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    };
    for (kind, ids) in [("block", &c.blocks), ("item", &c.items)] {
        for id in ids {
            let (ns, path) = split(id);
            let keys = lang(ns);
            // Horizon keeps a `/` of the id in the description id (`block.m.a/b`); vanilla's Java turned it into `.`
            let found = [path.to_owned(), path.replace('/', ".")].iter().any(|p| keys.contains(&format!("{kind}.{ns}.{p}")) || keys.contains(&format!("block.{ns}.{p}")));
            if !found && !known.contains_key(&format!("{kind}.{ns}.{path}")) {
                problems.push(format!("lang: no `{kind}.{ns}.{path}` in assets/{ns}/lang/en_us.json"));
            }
        }
    }
    let (missing, invalid) = missing_references(dir);
    problems.extend(invalid.into_iter().map(|f| format!("{f}: not valid JSON")));
    for m in missing.into_iter().filter(|m| !known.contains_key(&m.want)) {
        let line = format!("{}: references {}, but {} does not exist", m.file, m.reference, m.want);
        let ns = split(&m.reference).0;
        if own.iter().any(|o| o == ns) { problems.push(line) } else { missing_dep.entry(ns.to_owned()).or_default().push(line) }
    }
    (problems, missing_dep)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content() -> Content {
        Content {
            blocks: vec!["m:a".into(), "m:b".into()],
            items: (0..11).map(|i| format!("m:i{i}")).collect(),
            ..Content::default()
        }
    }

    #[test]
    fn a_data_only_mods_scenario_reaches_each_structure_in_its_dimension() {
        let tmp = crate::convert::Scratch::new("worldgen-scenario").unwrap();
        assert_eq!(worldgen(std::slice::from_ref(&tmp.0)), None);
        for (file, json) in [
            ("m/worldgen/structure/camp.json", r##"{"biomes":"#minecraft:is_forest","start_pool":"m:camp"}"##),
            ("m/worldgen/structure/pit.json", r##"{"biomes":"#m:hot"}"##),
            ("m/worldgen/structure/isle.json", r#"{"biomes":["m:void_garden"]}"#),
            ("minecraft/worldgen/structure/end_city.json", r##"{"biomes":"#minecraft:has_structure/end_city"}"##),
            ("m/tags/worldgen/biome/hot.json", r#"{"values":["minecraft:basalt_deltas"]}"#),
            ("m/dimension/garden.json", r#"{"generator":{"biome_source":{"biome":"m:void_garden"}}}"#),
            ("m/worldgen/structure_set/all.json", r#"{"structures":[{"structure":"m:camp","weight":1}]}"#),
            ("m/loot_table/chests/pit.json", r#"{"pools":[]}"#),
        ] {
            let f = tmp.0.join(file);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, json).unwrap();
        }
        let s = worldgen(std::slice::from_ref(&tmp.0)).unwrap();
        for want in [
            "@property max-tick-time -1\n",
            "@seed 4242\n",
            "execute in minecraft:overworld run locate structure m:camp\n@expect \"The nearest m:camp is at\"\n",
            "execute in minecraft:overworld positioned {located} run forceload add ~-128 ~-128 ~127 ~127\n",
            "execute in minecraft:overworld positioned {located} run place structure m:camp ~ ~ ~\n@expect \"Generated structure\"\n",
            "execute in minecraft:the_nether positioned 0 70 0 run place structure m:pit ~ ~ ~\n",
            "execute in m:garden positioned 0 70 0 run place structure m:isle ~ ~ ~\n",
            "execute in minecraft:the_end run locate structure minecraft:end_city\n",
            "loot spawn 0 100 0 loot m:chests/pit\n@expect \"Dropped\"\n",
        ] {
            assert!(s.contains(want), "{want}\n{s}");
        }
        assert!(!s.contains("locate structure m:pit"), "no set places it");
        crate::script::parse(&s).unwrap();
    }

    #[test]
    fn scenario_covers_every_registration() {
        let c = content();
        let s = generate(&c, &c.items);
        assert_eq!(s.shots.len(), 2 + 2);
        assert!(s.server.contains("setblock -11 -60 -11 m:a\n"));
        assert!(s.server.contains("setblock -9 -60 -11 m:b\n"));
        assert!(s.client.contains("give m:i10 1"));
        assert!(s.client.contains("@shot items_2"));
        crate::script::parse(&s.server).unwrap();
        crate::script::parse(&s.client).unwrap();
        assert_eq!(s.shots[2].subject, Subject::Items((0..9).map(|i| format!("m:i{i}")).collect()));
    }

    #[test]
    fn grid_positions_are_distinct_and_close() {
        let set: BTreeSet<_> = (0..300).map(grid).collect();
        assert_eq!(set.len(), 300);
        assert!((0..300).all(|i| grid(i).0.abs() <= 12 && grid(i).2.abs() <= 12));
    }

    #[test]
    fn static_checks_find_missing_pieces() {
        let t = crate::convert::Scratch::new("scn").unwrap();
        let w = |p: &str, text: &str| {
            let f = t.0.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        };
        w("assets/m/lang/en_us.json", r#"{"block.m.a":"A"}"#);
        w("assets/m/blockstates/a.json", r#"{"variants":{"":{"model":"m:block/a"}}}"#);
        w("assets/m/models/block/a.json", r##"{"parent":"minecraft:block/cube_all","textures":{"all":"m:block/a","p":"#all"}}"##);
        let c = Content { blocks: vec!["m:a".into(), "m:b".into()], ..Content::default() };
        let own = ["m".to_string()];
        let (p, _) = static_problems(&t.0, &c, &own, &BTreeMap::new());
        assert!(p.iter().any(|x| x.contains("block.m.b")), "{p:?}");
        assert!(p.iter().any(|x| x.contains("textures/block/a.png")), "{p:?}");
        w("assets/m/textures/block/a.png", "x");
        let (p, dep) = static_problems(&t.0, &c, &own, &BTreeMap::new());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(dep.is_empty());
        // A particle definition's sprite lives under textures/particle/.
        w("assets/m/particles/spark.json", r#"{"textures":["m:spark"]}"#);
        w("assets/m/textures/particle/spark.png", "x");
        assert_eq!(static_problems(&t.0, &c, &own, &BTreeMap::new()).0.len(), 1);
        // an entity model format of the mod's own: its "model" names a shape
        w("assets/m/models/entity/rope/hemp.json", r#"{"model":"m:square","textures":{"side":"m:nowhere"}}"#);
        assert_eq!(static_problems(&t.0, &c, &own, &BTreeMap::new()).0.len(), 1);
        // an id with `/`: the game's key keeps it (`block.m.c/d`); the Java's dotted key is accepted too
        let c = Content { blocks: vec!["m:a".into(), "m:c/d".into(), "m:e/f".into()], ..Content::default() };
        w("assets/m/lang/en_us.json", r#"{"block.m.a":"A","block.m.c/d":"C","block.m.e.f":"E"}"#);
        assert!(static_problems(&t.0, &c, &own, &BTreeMap::new()).0.iter().all(|x| !x.starts_with("lang:")));
    }

    #[test]
    fn only_the_games_model_files_are_read_and_a_png_is_named_once() {
        let t = crate::convert::Scratch::new("scn-own").unwrap();
        let w = |p: &str, text: &str| {
            let f = t.0.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        };
        let problems = || static_problems(&t.0, &Content::default(), &["m".to_string()], &BTreeMap::new()).0;
        // another mod's format, one that is no strict JSON either
        w("assets/m/sky/dark.json", r#"{"textures":{"north":"m:sky/5.png","south":"m:sky/none"}}"#);
        w("assets/m/config/a.json", "{ // a comment\n}");
        assert_eq!(problems(), [""; 0]);
        w("assets/m/models/block/a.json", r#"{"textures":{"all":"m:block/a.png"}}"#);
        assert!(problems()[0].ends_with("but assets/m/textures/block/a.png does not exist"));
        w("assets/m/textures/block/a.png", "x");
        assert_eq!(problems(), [""; 0]);
        w("assets/m/models/block/b.json", "{");
        assert_eq!(problems(), ["assets/m/models/block/b.json: not valid JSON"]);
    }

    #[test]
    fn what_the_original_lacks_too_is_no_problem() {
        use std::io::Write;
        let t = crate::convert::Scratch::new("scn-known").unwrap();
        let (dir, jar) = (t.0.join("m"), t.0.join("m.jar"));
        let model = |texture: &str| format!(r#"{{"textures":{{"all":"m:block/{texture}"}}}}"#);
        let mut z = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
        for (name, text) in [("a", model("gone")), ("b", model("moved")), ("c", model("other"))] {
            let name = format!("assets/m/models/block/{name}.json");
            z.start_file(&name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
            let f = dir.join(name);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            // the converter's own change to the last one is its own fault
            fs::write(f, text.replace("other", "renamed")).unwrap();
        }
        z.start_file("assets/m/textures/blocks/moved.png", zip::write::SimpleFileOptions::default()).unwrap();
        z.finish().unwrap();
        let gone = "assets/m/textures/block/gone.png";
        assert_eq!(missing_in_the_original(&dir, &jar).unwrap(), [gone]);
        fs::write(dir.join(KNOWN_MISSING), format!("# why\n{gone}: the original jar lacks it too\nitem.m.x: no name in Java\nassets/m/x.png\n")).unwrap();
        let (known, bad) = known_missing(&dir);
        assert_eq!((known.len(), bad.len()), (2, 1), "{bad:?}");
        let c = Content { items: vec!["m:x".into(), "m:y".into()], ..Content::default() };
        let left = static_problems(&dir, &c, &["m".to_string()], &known).0;
        assert_eq!(left.len(), 3, "{left:?}");
        assert!(!left.iter().any(|l| l.contains("gone") || l.contains("item.m.x")));
    }

    #[test]
    fn models_of_an_unported_base_mod_are_reported_apart() {
        let t = crate::convert::Scratch::new("scn-dep").unwrap();
        let w = |p: &str, text: &str| {
            let f = t.0.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        };
        w("assets/m/lang/en_us.json", r#"{"block.m.a":"A"}"#);
        w("assets/bibliocraft/models/block/shelf_oak.json", r#"{"parent":"bibliocraft:block/template/shelf"}"#);
        w("assets/m/models/block/a.json", r#"{"parent":"bibliocraft:block/template/shelf"}"#);
        let c = Content { blocks: vec!["m:a".into()], ..Content::default() };
        let (own, dep) = static_problems(&t.0, &c, &["m".to_string()], &BTreeMap::new());
        assert!(own.is_empty(), "{own:?}");
        assert_eq!(dep["bibliocraft"].len(), 2, "{dep:?}");
        // a mod that has files in vanilla's folder still finds vanilla's models
        w("assets/minecraft/atlases/blocks.json", r#"{"sources":[]}"#);
        w("assets/m/models/block/b.json", r#"{"parent":"minecraft:block/cube_all"}"#);
        assert_eq!(static_problems(&t.0, &c, &["m".to_string()], &BTreeMap::new()).1.keys().collect::<Vec<_>>(), ["bibliocraft"]);
    }
}

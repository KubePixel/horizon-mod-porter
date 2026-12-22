//! The default smoke scenario, generated from the mod's registrations, and the static content
//! checks that need no running game (lang keys, model and texture references).
use crate::generate::Content;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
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

/// Problems found in the crate's assets: missing lang keys, models and textures it references.
/// A missing model or texture of a namespace that is not in `own` (a base mod this one adds to,
/// e.g. `bibliocraft:block/template/*`) goes to the second map, keyed by that namespace.
pub fn static_problems(dir: &Path, c: &Content, own: &[String]) -> (Vec<String>, std::collections::BTreeMap<String, Vec<String>>) {
    let mut missing_dep: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let assets = dir.join("assets");
    let namespaces: BTreeSet<String> = fs::read_dir(&assets)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let mut problems = Vec::new();
    let lang = |ns: &str| -> BTreeSet<String> {
        fs::read(assets.join(ns).join("lang/en_us.json"))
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
            if !found {
                problems.push(format!("lang: no `{kind}.{ns}.{path}` in assets/{ns}/lang/en_us.json"));
            }
        }
    }
    let mut files = Vec::new();
    json_files(&assets, &mut files);
    files.sort();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        // `models/entity/` holds formats of the mod's own (its "model" is a shape name), no block or item models.
        if rel.contains("/lang/") || rel.contains("/atlases/") || rel.contains("/font/") || rel.contains("/sounds") || rel.contains("/models/entity/") {
            continue;
        }
        let Some(v) = fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            problems.push(format!("{rel}: not valid JSON"));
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
            let want = if texture && rel.contains("/particles/") {
                // A particle definition names sprites of the particle atlas, under textures/particle/.
                format!("assets/{ns}/textures/particle/{path}.png")
            } else if texture {
                format!("assets/{ns}/textures/{path}.png")
            } else {
                format!("assets/{ns}/models/{path}.json")
            };
            if !dir.join(&want).exists() {
                let line = format!("{rel}: references {r}, but {want} does not exist");
                if own.iter().any(|o| o == ns) { problems.push(line) } else { missing_dep.entry(ns.to_owned()).or_default().push(line) }
            }
        }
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
        let (p, _) = static_problems(&t.0, &c, &own);
        assert!(p.iter().any(|x| x.contains("block.m.b")), "{p:?}");
        assert!(p.iter().any(|x| x.contains("textures/block/a.png")), "{p:?}");
        w("assets/m/textures/block/a.png", "x");
        let (p, dep) = static_problems(&t.0, &c, &own);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(dep.is_empty());
        // A particle definition's sprite lives under textures/particle/.
        w("assets/m/particles/spark.json", r#"{"textures":["m:spark"]}"#);
        w("assets/m/textures/particle/spark.png", "x");
        assert_eq!(static_problems(&t.0, &c, &own).0.len(), 1);
        // an entity model format of the mod's own: its "model" names a shape
        w("assets/m/models/entity/rope/hemp.json", r#"{"model":"m:square","textures":{"side":"m:nowhere"}}"#);
        assert_eq!(static_problems(&t.0, &c, &own).0.len(), 1);
        // an id with `/`: the game's key keeps it (`block.m.c/d`); the Java's dotted key is accepted too
        let c = Content { blocks: vec!["m:a".into(), "m:c/d".into(), "m:e/f".into()], ..Content::default() };
        w("assets/m/lang/en_us.json", r#"{"block.m.a":"A","block.m.c/d":"C","block.m.e.f":"E"}"#);
        assert!(static_problems(&t.0, &c, &own).0.iter().all(|x| !x.starts_with("lang:")));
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
        let (own, dep) = static_problems(&t.0, &c, &["m".to_string()]);
        assert!(own.is_empty(), "{own:?}");
        assert_eq!(dep["bibliocraft"].len(), 2, "{dep:?}");
    }
}

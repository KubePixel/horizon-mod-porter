//! Asset tidying after the carry: old texture folder names in models, atlas files vanilla's own
//! models would trip over, Forge-marker blockstates, books and files of mods that are not ported,
//! models nothing reaches, and the mod's own lang and GUI sprites a refused carry did not bring.
use crate::blocks::read_json;
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}};

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    files(dir, "json", &mut v);
    v.sort();
    v
}

fn write(path: &Path, v: &Value) {
    if let Ok(t) = serde_json::to_string_pretty(v) {
        let _ = fs::write(path, t);
    }
}

/// `ns:blocks/x` or `blocks/x` to `block/x` when the texture was carried under `block/`.
fn texture_ref(assets: &Path, ns_default: &str, r: &str) -> Option<String> {
    let (ns, path) = r.split_once(':').map_or((ns_default, r), |(n, p)| (n, p));
    for (old, new) in [("blocks/", "block/"), ("items/", "item/")] {
        if let Some(rest) = path.strip_prefix(old) {
            let tex = assets.join(ns).join("textures");
            if !tex.join(format!("{old}{rest}.png")).exists() && tex.join(format!("{new}{rest}.png")).exists() {
                return Some(if r.contains(':') { format!("{ns}:{new}{rest}") } else { format!("{new}{rest}") });
            }
        }
    }
    None
}

/// Models whose texture references name `blocks/` or `items/` get the folder the textures were carried to.
pub fn fix_texture_folders(assets: &Path) -> usize {
    let mut n = 0;
    for ns in fs::read_dir(assets).into_iter().flatten().flatten() {
        let name = ns.file_name().to_string_lossy().into_owned();
        for p in json_files(&ns.path().join("models")) {
            let Some(mut m) = read_json(&p) else { continue };
            let mut changed = false;
            if let Some(t) = m.get_mut("textures").and_then(Value::as_object_mut) {
                for v in t.values_mut() {
                    if let Some(new) = v.as_str().and_then(|s| texture_ref(assets, &name, s)) {
                        *v = json!(new);
                        changed = true;
                    }
                }
            }
            if changed {
                write(&p, &m);
                n += 1;
            }
        }
    }
    n
}

/// `assets/minecraft/atlases/*.json` makes the asset check flag every vanilla parent model.
pub fn remove_atlases(assets: &Path) -> usize {
    let dir = assets.join("minecraft/atlases");
    let n = json_files(&dir).into_iter().filter(|p| fs::remove_file(p).is_ok()).count();
    let _ = fs::remove_dir(&dir);
    n
}

fn merge(a: &Value, b: &Value) -> Value {
    let mut m = a.as_object().cloned().unwrap_or_default();
    for (k, v) in b.as_object().into_iter().flatten() {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}

fn model_only(v: &Value) -> Value {
    let mut m = Map::new();
    for k in ["model", "x", "y", "uvlock", "weight"] {
        if let Some(x) = v.get(k) {
            m.insert(k.into(), x.clone());
        }
    }
    Value::Object(m)
}

/// A Forge-marker blockstate (`"forge_marker": 1`, `defaults`, per-property variants) as plain variants.
/// None when it holds something a plain blockstate cannot say (per-variant textures, submodels).
pub fn forge_marker_to_variants(bs: &Value) -> Option<Value> {
    bs.get("forge_marker")?;
    let defaults = bs.get("defaults").cloned().unwrap_or(json!({}));
    let mut combos: Vec<(Vec<String>, Value)> = vec![(vec![], defaults.clone())];
    let mut normal: Option<Value> = None;
    for (prop, v) in bs["variants"].as_object()? {
        if prop == "inventory" {
            continue;
        }
        if prop == "normal" {
            normal = Some(v.clone());
            continue;
        }
        let values = v.as_object()?;
        let mut next = vec![];
        for (keys, base) in &combos {
            for (val, over) in values {
                let mut k = keys.clone();
                k.push(format!("{prop}={val}"));
                next.push((k, merge(base, over)));
            }
        }
        combos = next;
    }
    if let Some(n) = normal {
        combos = combos.into_iter().map(|(k, b)| (k, merge(&b, &n))).collect();
    }
    let mut out = Map::new();
    for (mut keys, v) in combos {
        if v.get("textures").is_some() || v.get("submodel").is_some() || v["model"].as_str().is_none() {
            return None;
        }
        keys.sort();
        out.insert(keys.join(","), model_only(&v));
    }
    Some(json!({"variants": out}))
}

pub fn fix_forge_markers(assets: &Path) -> (usize, Vec<String>) {
    let (mut n, mut left) = (0, vec![]);
    let mut all = vec![];
    for ns in fs::read_dir(assets).into_iter().flatten().flatten() {
        all.extend(json_files(&ns.path().join("blockstates")));
    }
    for p in all {
        let Some(bs) = read_json(&p).filter(|b| b.get("forge_marker").is_some()) else { continue };
        match forge_marker_to_variants(&bs) {
            Some(v) => {
                write(&p, &v);
                n += 1;
            }
            None => left.push(p.file_name().unwrap().to_string_lossy().into_owned()),
        }
    }
    (n, left)
}

/// Patchouli books (and their data) are another mod's: a book needs Patchouli, which is not ported.
pub fn remove_unported(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    for top in ["assets", "data"] {
        for ns in fs::read_dir(dir.join(top)).into_iter().flatten().flatten() {
            let p = ns.path().join("patchouli_books");
            if p.is_dir() && fs::remove_dir_all(&p).is_ok() {
                out.push(format!("{top}/{}/patchouli_books", ns.file_name().to_string_lossy()));
            }
        }
    }
    out
}

fn model_refs(m: &Value, out: &mut Vec<String>) {
    match m {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| model_refs(x, out)),
        Value::Object(o) => o.values().for_each(|x| model_refs(x, out)),
        _ => {}
    }
}

fn qualify(ns: &str, s: &str) -> String {
    if s.contains(':') { s.to_owned() } else { format!("{ns}:{s}") }
}

/// Models of the mod's own namespaces that no blockstate, item definition or other model reaches
/// and that name a missing texture or parent: left over from blocks the Java does not register.
pub fn remove_orphan_models(assets: &Path, own: &[String]) -> Vec<String> {
    let mut removed = vec![];
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut models: Vec<(String, PathBuf, Value)> = vec![];
    for ns in fs::read_dir(assets).into_iter().flatten().flatten() {
        let name = ns.file_name().to_string_lossy().into_owned();
        for sub in ["blockstates", "items"] {
            for p in json_files(&ns.path().join(sub)) {
                let mut r = vec![];
                model_refs(&read_json(&p).unwrap_or(Value::Null), &mut r);
                referenced.extend(r.into_iter().filter(|s| !s.contains('/') || s.contains(':') || s.starts_with("block") || s.starts_with("item")).map(|s| qualify(&name, &s)));
            }
        }
        let mroot = ns.path().join("models");
        for p in json_files(&mroot) {
            let rel = p.strip_prefix(&mroot).unwrap().to_string_lossy().replace('\\', "/");
            let id = format!("{name}:{}", rel.trim_end_matches(".json"));
            models.push((id, p.clone(), read_json(&p).unwrap_or(Value::Null)));
        }
    }
    for (_, _, m) in &models {
        if let Some(p) = m["parent"].as_str() {
            referenced.insert(p.to_owned());
        }
        if let Some(o) = m["overrides"].as_array() {
            for ov in o {
                if let Some(s) = ov["model"].as_str() {
                    referenced.insert(s.to_owned());
                }
            }
        }
    }
    let exists = |id: &str| {
        let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
        ns == "minecraft" || assets.join(ns).join("models").join(format!("{path}.json")).exists()
    };
    let tex_ok = |ns: &str, r: &str| {
        let (n, p) = r.split_once(':').unwrap_or((ns, r));
        r.starts_with('#') || n == "minecraft" || assets.join(n).join("textures").join(format!("{p}.png")).exists()
    };
    for (id, path, m) in models {
        let ns = id.split(':').next().unwrap_or("");
        if !own.iter().any(|o| o == ns) || referenced.contains(&id) {
            continue;
        }
        let bad_parent = m["parent"].as_str().is_some_and(|p| !exists(p));
        let bad_tex = m["textures"].as_object().is_some_and(|t| t.values().filter_map(Value::as_str).any(|r| !tex_ok(ns, r)));
        if (bad_parent || bad_tex) && fs::remove_file(&path).is_ok() {
            removed.push(id);
        }
    }
    removed
}

/// Only the dirs a refused carry would not bring: lang, GUI sprites and the rest the mod's code reads by path.
pub fn complement_dirs(path_in_jar: &str, own: &[String]) -> bool {
    let Some(rest) = path_in_jar.strip_prefix("assets/") else { return false };
    let Some((ns, rest)) = rest.split_once('/') else { return false };
    own.iter().any(|o| o == ns) && (rest.starts_with("lang/") || rest.starts_with("textures/gui/") || rest.starts_with("sounds/") || rest == "sounds.json" || rest.starts_with("font/") || rest.starts_with("particles/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, rel: &str, s: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    fn tmp() -> crate::convert::Scratch {
        crate::convert::Scratch::new("assetfix").unwrap()
    }

    #[test]
    fn old_texture_folders_follow_the_carried_ones() {
        let t = tmp();
        put(&t.0, "t/textures/block/a.png", "x");
        put(&t.0, "t/models/block/a.json", r#"{"textures":{"all":"t:blocks/a","p":"blocks/missing"}}"#);
        put(&t.0, "t/textures/item/g.png", "x");
        put(&t.0, "t/models/item/g.json", r#"{"textures":{"layer0":"t:items/g"}}"#);
        assert_eq!(fix_texture_folders(&t.0), 2);
        let m = read_json(&t.0.join("t/models/block/a.json")).unwrap();
        assert_eq!(m["textures"]["all"], "t:block/a");
        assert_eq!(m["textures"]["p"], "blocks/missing");
        assert_eq!(read_json(&t.0.join("t/models/item/g.json")).unwrap()["textures"]["layer0"], "t:item/g");
    }

    #[test]
    fn atlas_files_and_books_are_not_carried() {
        let t = tmp();
        put(&t.0, "assets/minecraft/atlases/blocks.json", "{}");
        put(&t.0, "assets/t/patchouli_books/b/book.json", "{}");
        put(&t.0, "data/t/patchouli_books/b/book.json", "{}");
        assert_eq!(remove_atlases(&t.0.join("assets")), 1);
        assert!(!t.0.join("assets/minecraft/atlases").exists());
        assert_eq!(remove_unported(&t.0).len(), 2);
        assert!(!t.0.join("assets/t/patchouli_books").exists());
    }

    #[test]
    fn a_forge_marker_blockstate_becomes_plain_variants() {
        let bs = json!({"forge_marker": 1, "defaults": {"model": "t:pipe"}, "variants": {
            "normal": [{}], "inventory": [{}],
            "facing": {"north": {"y": 0}, "east": {"y": 90}}, "lit": {"true": {"model": "t:pipe_lit"}, "false": {}}}});
        let v = forge_marker_to_variants(&bs).unwrap();
        let vs = v["variants"].as_object().unwrap();
        assert_eq!(vs.len(), 4);
        assert_eq!(vs["facing=east,lit=true"], json!({"model": "t:pipe_lit", "y": 90}));
        assert_eq!(vs["facing=north,lit=false"], json!({"model": "t:pipe", "y": 0}));
        let with_textures = json!({"forge_marker": 1, "defaults": {"model": "t:m"}, "variants": {"normal": {"textures": {"a": "b"}}}});
        assert!(forge_marker_to_variants(&with_textures).is_none());
        assert!(forge_marker_to_variants(&json!({"variants": {}})).is_none());
    }

    #[test]
    fn orphan_models_with_missing_parts_go_and_reached_ones_stay() {
        let t = tmp();
        put(&t.0, "t/blockstates/a.json", r#"{"variants":{"":{"model":"t:block/a"}}}"#);
        put(&t.0, "t/models/block/a.json", r#"{"parent":"minecraft:block/cube_all","textures":{"all":"t:block/nope"}}"#);
        put(&t.0, "t/models/block/pale_oak_x.json", r#"{"parent":"minecraft:block/cube_all","textures":{"all":"t:block/pale"}}"#);
        put(&t.0, "t/models/block/spare.json", r#"{"parent":"minecraft:block/cube_all","textures":{"all":"t:block/ok"}}"#);
        put(&t.0, "t/textures/block/ok.png", "x");
        let gone = remove_orphan_models(&t.0, &["t".into()]);
        assert_eq!(gone, ["t:block/pale_oak_x"]);
        assert!(t.0.join("t/models/block/a.json").exists() && t.0.join("t/models/block/spare.json").exists());
    }

    #[test]
    fn the_complement_takes_lang_and_gui_sprites_of_own_namespaces_only() {
        let own = ["a".to_owned()];
        assert!(complement_dirs("assets/a/lang/en_us.json", &own));
        assert!(complement_dirs("assets/a/textures/gui/sprites/x.png", &own));
        assert!(!complement_dirs("assets/a/models/block/x.json", &own));
        assert!(!complement_dirs("assets/b/lang/en_us.json", &own));
    }
}

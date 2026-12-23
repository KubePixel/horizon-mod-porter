//! Asset tidying after the carry: old texture folder names in models, tints 26.3 dropped, Forge-marker blockstates, books and files of mods that are not ported,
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

/// Applies `f` to every string in `v`; true when one changed.
fn map_strings(v: &mut Value, f: &dyn Fn(&str) -> Option<String>) -> bool {
    match v {
        Value::String(s) => f(s).map(|n| *s = n).is_some(),
        Value::Array(a) => a.iter_mut().fold(false, |c, x| map_strings(x, f) | c),
        Value::Object(o) => o.values_mut().fold(false, |c, x| map_strings(x, f) | c),
        _ => false,
    }
}

/// Rewrites model references (`parent`, `overrides[].model`) in models and every string in blockstates and item definitions.
fn rewrite_model_refs(assets: &Path, f: &dyn Fn(&str) -> Option<String>) {
    for ns in fs::read_dir(assets).into_iter().flatten().flatten() {
        for sub in ["blockstates", "items", "models"] {
            for p in json_files(&ns.path().join(sub)) {
                let Some(mut m) = read_json(&p) else { continue };
                let changed = if sub == "models" {
                    let mut c = m.get_mut("parent").is_some_and(|s| map_strings(s, f));
                    for ov in m.get_mut("overrides").and_then(Value::as_array_mut).into_iter().flatten() {
                        c |= ov.get_mut("model").is_some_and(|s| map_strings(s, f));
                    }
                    c
                } else {
                    map_strings(&mut m, f)
                };
                if changed {
                    write(&p, &m);
                }
            }
        }
    }
}

/// The tint `minecraft:map_color` of item definitions, which 26.3 refuses with the whole file (its map item has no tint any
/// more), as the constant colour it falls back to. Returns how many definitions under `assets` had it.
pub fn fix_map_tints(assets: &Path) -> usize {
    fn fix(v: &mut Value) -> bool {
        match v {
            Value::Object(o) if o.get("type").is_some_and(|t| t == "minecraft:map_color" || t == "map_color") => {
                *v = json!({"type": "minecraft:constant", "value": o.get("default").cloned().unwrap_or(json!(-1))});
                true
            }
            Value::Object(o) => o.values_mut().fold(false, |c, x| fix(x) | c),
            Value::Array(a) => a.iter_mut().fold(false, |c, x| fix(x) | c),
            _ => false,
        }
    }
    let namespaces = fs::read_dir(assets).into_iter().flatten().flatten();
    let definitions = namespaces.flat_map(|ns| json_files(&ns.path().join("items")));
    definitions.filter(|p| read_json(p).is_some_and(|mut m| fix(&mut m).then(|| write(p, &m)).is_some())).count()
}

fn move_file(from: &Path, to: &Path) -> bool {
    !to.exists() && to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) && fs::rename(from, to).is_ok()
}

/// Direct children of `dir` ending in `.<ext>`.
fn children(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == ext))
        .collect();
    v.sort();
    v
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap().to_string_lossy().into_owned()
}

/// Old layouts of a mod's own namespaces: `textures/blocks|items/` folders, models at the root of
/// `models/` (to `block/` when a blockstate reaches them, else `item/`) and textures at the root of
/// `textures/` (to `block/` or `item/` by the models that name them, to `gui/` when the Java draws
/// them in a screen: `gui` holds their names). References are rewritten. Returns the PORTING.md
/// lines, with the root textures nothing reaches listed as candidate GUI textures.
pub fn fix_root_layout(assets: &Path, own: &[String], gui: &BTreeSet<String>) -> Vec<String> {
    let mut out = vec![];
    for ns in own {
        let root = assets.join(ns);
        let tex = root.join("textures");
        let mut dirs = 0;
        for (old, new) in [("blocks", "block"), ("items", "item")] {
            let mut v = vec![];
            files(&tex.join(old), "png", &mut v);
            files(&tex.join(old), "mcmeta", &mut v);
            for p in v {
                let to = tex.join(new).join(p.strip_prefix(tex.join(old)).unwrap());
                dirs += usize::from(move_file(&p, &to));
            }
            let _ = fs::remove_dir(tex.join(old));
        }
        if dirs > 0 {
            out.push(format!("{dirs} textures of `{ns}` moved from `textures/blocks|items/` to `textures/block|item/`"));
        }
        let mroot = root.join("models");
        let roots: BTreeSet<String> = children(&mroot, "json").iter().map(|p| stem(p)).collect();
        if !roots.is_empty() {
            let local = |s: &str| s.strip_prefix(&format!("{ns}:")).filter(|x| roots.contains(*x)).map(str::to_owned);
            let mut strings = vec![];
            for p in json_files(&root.join("blockstates")) {
                model_refs(&read_json(&p).unwrap_or(Value::Null), &mut strings);
            }
            let mut block: BTreeSet<String> = strings.iter().filter_map(|s| local(s)).collect();
            let mut todo: Vec<String> = block.iter().cloned().collect();
            while let Some(m) = todo.pop() {
                let parent = read_json(&mroot.join(format!("{m}.json"))).and_then(|j| j["parent"].as_str().and_then(local));
                if let Some(p) = parent.filter(|p| block.insert(p.clone())) {
                    todo.push(p);
                }
            }
            let mut map = std::collections::BTreeMap::new();
            for m in &roots {
                let dir = if block.contains(m) { "block" } else { "item" };
                if move_file(&mroot.join(format!("{m}.json")), &mroot.join(dir).join(format!("{m}.json"))) {
                    map.insert(format!("{ns}:{m}"), format!("{ns}:{dir}/{m}"));
                }
            }
            rewrite_model_refs(assets, &|s| map.get(s).cloned());
            out.push(format!("{} models of `{ns}` moved from the root of `models/` to `models/block/` or `models/item/` (the ones a blockstate reaches, with their parents, to `block/`); references rewritten", map.len()));
        }
        let png: BTreeSet<String> = children(&tex, "png").iter().map(|p| stem(p)).collect();
        if png.is_empty() {
            continue;
        }
        let (mut by_block, mut by_any) = (BTreeSet::new(), BTreeSet::new());
        for p in json_files(&mroot) {
            let in_block = p.strip_prefix(&mroot).is_ok_and(|r| r.starts_with("block"));
            let Some(m) = read_json(&p) else { continue };
            for r in m["textures"].as_object().into_iter().flat_map(Map::values).filter_map(Value::as_str) {
                if let Some(x) = r.strip_prefix(&format!("{ns}:")).filter(|x| png.contains(*x)) {
                    by_any.insert(x.to_owned());
                    if in_block {
                        by_block.insert(x.to_owned());
                    }
                }
            }
        }
        let (mut map, mut to_gui, mut candidates) = (std::collections::BTreeMap::new(), vec![], vec![]);
        for x in &png {
            let dir = if by_block.contains(x) {
                "block"
            } else if by_any.contains(x) {
                "item"
            } else if gui.contains(x) {
                "gui"
            } else {
                candidates.push(x.clone());
                continue;
            };
            let mut ok = false;
            for ext in ["png", "png.mcmeta"] {
                ok |= move_file(&tex.join(format!("{x}.{ext}")), &tex.join(dir).join(format!("{x}.{ext}")));
            }
            match (ok, dir) {
                (true, "gui") => to_gui.push(x.clone()),
                (true, _) => {
                    map.insert(format!("{ns}:{x}"), format!("{ns}:{dir}/{x}"));
                }
                _ => {}
            }
        }
        for p in json_files(&mroot) {
            let Some(mut m) = read_json(&p) else { continue };
            if m.get_mut("textures").is_some_and(|t| map_strings(t, &|s| map.get(s).cloned())) {
                write(&p, &m);
            }
        }
        if !map.is_empty() {
            out.push(format!("{} textures of `{ns}` moved from the root of `textures/` to `textures/block/` or `textures/item/`; model references rewritten", map.len()));
        }
        if !to_gui.is_empty() {
            out.push(format!("textures of `{ns}` the Java draws in screens moved to `textures/gui/` (its `textures/<name>.png` paths need `gui/` now): {}", to_gui.join(", ")));
        }
        if !candidates.is_empty() {
            out.push(format!("candidate GUI textures: root textures of `{ns}` no model uses; `sprite(\"{ns}:gui/..\")` only finds `textures/gui/`, so move the ones screens draw: {}", candidates.join(", ")));
        }
    }
    out
}

/// Models of own namespaces whose `loader` is a mod's own (not `minecraft:` or `neoforge:`) lose `loader`, `type` and
/// `connections`: the client logs an ERROR per model it cannot load. Returns their ids.
pub fn drop_foreign_loaders(assets: &Path, own: &[String]) -> Vec<String> {
    let mut out = vec![];
    for ns in own {
        let mroot = assets.join(ns).join("models");
        for p in json_files(&mroot) {
            let Some(mut m) = read_json(&p) else { continue };
            let foreign = m["loader"].as_str().is_some_and(|l| l.split_once(':').is_some_and(|(n, _)| n != "minecraft" && n != "neoforge"));
            let Some(o) = m.as_object_mut().filter(|_| foreign) else { continue };
            let loader = o.remove("loader").and_then(|l| l.as_str().map(str::to_owned)).unwrap_or_default();
            o.remove("type");
            o.remove("connections");
            write(&p, &m);
            let rel = p.strip_prefix(&mroot).unwrap().to_string_lossy().replace('\\', "/");
            out.push(format!("{ns}:{} ({loader})", rel.trim_end_matches(".json")));
        }
    }
    out
}

/// Lang files with `<ns>.block.<name>` / `<ns>.item.<name>` keys (SuperMartijn642 core) for registered names also get
/// `block.<ns>.<name>` / `item.<ns>.<name>`, the keys the game asks for. Returns the keys added.
pub fn lang_aliases(dir: &Path, own: &[String]) -> usize {
    let mut n = 0;
    for ns in own {
        let blocks: BTreeSet<String> = crate::blocks::decls(dir).into_iter().filter(|d| &d.0 == ns).map(|d| d.1).collect();
        let items: BTreeSet<String> = json_files(&dir.join("assets").join(ns).join("items")).iter().map(|p| stem(p)).collect();
        for p in json_files(&dir.join("assets").join(ns).join("lang")) {
            let Some(Value::Object(mut m)) = read_json(&p) else { continue };
            let mut add = vec![];
            for (k, v) in &m {
                let Some((kind, name)) = k.strip_prefix(&format!("{ns}.")).and_then(|r| r.split_once('.')) else { continue };
                let known = match kind {
                    "block" => blocks.contains(name),
                    "item" => items.contains(name),
                    _ => false,
                };
                let std_key = format!("{kind}.{ns}.{name}");
                if known && !m.contains_key(&std_key) {
                    add.push((std_key, v.clone()));
                }
            }
            if !add.is_empty() {
                n += add.len();
                m.extend(add);
                write(&p, &Value::Object(m));
            }
        }
    }
    n
}

fn has_file(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|e| !e.path().is_dir() || has_file(&e.path()))
}

/// Namespace folders with no file in them (`assets/minecraft/` after the atlases went).
pub fn remove_empty_namespaces(assets: &Path) -> usize {
    fs::read_dir(assets)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|ns| ns.path().is_dir() && !has_file(&ns.path()) && fs::remove_dir_all(ns.path()).is_ok())
        .count()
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
/// and that name a missing texture or parent: left over from blocks the Java does not register. `pack`: the assets of the
/// mod's resource pack, whose files reach models too.
pub fn remove_orphan_models(assets: &Path, pack: &Path, own: &[String]) -> Vec<String> {
    let mut removed = vec![];
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut models: Vec<(String, PathBuf, Value)> = vec![];
    for ns in [assets, pack].into_iter().flat_map(fs::read_dir).flatten().flatten() {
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
            // `models/entity/` holds formats the mod's own code reads, reached by no blockstate or item
            if rel.starts_with("entity/") {
                continue;
            }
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

    #[test]
    fn a_map_tint_is_its_default_colour() {
        let t = crate::convert::Scratch::new("maptint").unwrap();
        let (map, other) = (t.0.join("minecraft/items/filled_map.json"), t.0.join("a/items/b/c.json"));
        let of = |tint: Value| json!({"model": {"type": "minecraft:select", "cases": [{"when": "a:chart", "model": {"model": "a:item/chart", "tints": [{"type": "minecraft:constant", "value": -1}, tint]}}]}});
        for p in [&map, &other] {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        write(&map, &of(json!({"type": "minecraft:map_color", "default": 4603950})));
        write(&other, &of(json!({"type": "minecraft:dye", "default": 5})));
        assert_eq!(fix_map_tints(&t.0), 1);
        assert_eq!(read_json(&map).unwrap(), of(json!({"type": "minecraft:constant", "value": 4603950})));
        assert_eq!(read_json(&other).unwrap(), of(json!({"type": "minecraft:dye", "default": 5})));
    }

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
    fn books_are_not_carried() {
        let t = tmp();
        put(&t.0, "assets/t/patchouli_books/b/book.json", "{}");
        put(&t.0, "data/t/patchouli_books/b/book.json", "{}");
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
        put(&t.0, "t/models/entity/rope/hemp.json", r#"{"model":"t:square","textures":{"side":"t:entity/nope"}}"#);
        put(&t.0, "t/textures/block/ok.png", "x");
        // reached by the mod's replacement of a vanilla blockstate
        put(&t.0, "t/models/block/packed.json", r#"{"parent":"minecraft:block/cube_all","textures":{"all":"t:block/pale"}}"#);
        let pack = tmp();
        put(&pack.0, "minecraft/blockstates/stone.json", r#"{"variants":{"":{"model":"t:block/packed"}}}"#);
        let gone = remove_orphan_models(&t.0, &pack.0, &["t".into()]);
        assert_eq!(gone, ["t:block/pale_oak_x"]);
        assert!(t.0.join("t/models/block/a.json").exists() && t.0.join("t/models/block/spare.json").exists());
        assert!(t.0.join("t/models/entity/rope/hemp.json").exists(), "the mod's own reloader reads it");
    }

    #[test]
    fn the_complement_takes_lang_and_gui_sprites_of_own_namespaces_only() {
        let own = ["a".to_owned()];
        assert!(complement_dirs("assets/a/lang/en_us.json", &own));
        assert!(complement_dirs("assets/a/textures/gui/sprites/x.png", &own));
        assert!(!complement_dirs("assets/a/models/block/x.json", &own));
        assert!(!complement_dirs("assets/b/lang/en_us.json", &own));
    }

    #[test]
    fn empty_namespace_folders_go() {
        let t = tmp();
        fs::create_dir_all(t.0.join("minecraft/atlases")).unwrap();
        put(&t.0, "t/lang/en_us.json", "{}");
        assert_eq!(remove_empty_namespaces(&t.0), 1);
        assert!(!t.0.join("minecraft").exists() && t.0.join("t").exists());
    }

    #[test]
    fn root_models_and_textures_move_and_references_follow() {
        let t = tmp();
        put(&t.0, "t/blockstates/can.json", r#"{"variants":{"":{"model":"t:can"}}}"#);
        put(&t.0, "t/models/can.json", r#"{"parent":"t:base","textures":{"all":"t:can_tex"}}"#);
        put(&t.0, "t/models/base.json", r#"{"textures":{"p":"t:base_tex"}}"#);
        put(&t.0, "t/models/wand.json", r#"{"parent":"item/handheld","textures":{"layer0":"t:wand_tex"}}"#);
        put(&t.0, "t/models/item/can.json", r#"{"parent":"t:can"}"#);
        put(&t.0, "t/items/can.json", r#"{"model":{"type":"minecraft:model","model":"t:item/can"}}"#);
        for x in ["can_tex", "base_tex", "wand_tex", "screen", "other"] {
            put(&t.0, &format!("t/textures/{x}.png"), "x");
        }
        put(&t.0, "t/textures/blocks/side.png", "x");
        put(&t.0, "t/textures/items/binder.png", "x");
        let gui = BTreeSet::from(["screen".to_owned()]);
        let notes = fix_root_layout(&t.0, &["t".into()], &gui);
        let rd = |p: &str| read_json(&t.0.join(p)).unwrap();
        assert!(t.0.join("t/models/block/can.json").exists() && t.0.join("t/models/block/base.json").exists());
        assert!(t.0.join("t/models/item/wand.json").exists());
        assert_eq!(rd("t/blockstates/can.json")["variants"][""]["model"], "t:block/can");
        assert_eq!(rd("t/models/item/can.json")["parent"], "t:block/can");
        assert_eq!(rd("t/models/block/can.json")["parent"], "t:block/base");
        assert_eq!(rd("t/models/block/can.json")["textures"]["all"], "t:block/can_tex");
        assert_eq!(rd("t/models/block/base.json")["textures"]["p"], "t:block/base_tex");
        assert_eq!(rd("t/models/item/wand.json")["textures"]["layer0"], "t:item/wand_tex");
        assert!(t.0.join("t/textures/gui/screen.png").exists() && t.0.join("t/textures/other.png").exists());
        assert!(t.0.join("t/textures/block/side.png").exists() && t.0.join("t/textures/item/binder.png").exists());
        assert!(!t.0.join("t/textures/blocks").exists());
        assert!(notes.iter().any(|n| n.contains("candidate GUI textures") && n.contains("other")));
    }

    #[test]
    fn models_with_a_mods_own_loader_lose_the_loader_keys() {
        let t = tmp();
        put(&t.0, "t/models/block/glass.json", r#"{"loader":"fusion:model","type":"connecting","connections":{"x":1},"parent":"block/cube_all","textures":{"all":"t:block/g"}}"#);
        put(&t.0, "t/models/block/plain.json", r#"{"loader":"neoforge:composite","parent":"block/cube"}"#);
        let gone = drop_foreign_loaders(&t.0, &["t".into()]);
        assert_eq!(gone, ["t:block/glass (fusion:model)"]);
        let m = read_json(&t.0.join("t/models/block/glass.json")).unwrap();
        assert!(m.get("loader").is_none() && m.get("type").is_none() && m.get("connections").is_none());
        assert_eq!(m["parent"], "block/cube_all");
        assert!(read_json(&t.0.join("t/models/block/plain.json")).unwrap().get("loader").is_some());
    }

    #[test]
    fn mod_id_first_lang_keys_also_get_the_standard_keys() {
        let t = tmp();
        put(&t.0, "data/t/horizon/block/can.json", "{}");
        put(&t.0, "assets/t/items/gem.json", "{}");
        put(&t.0, "assets/t/lang/en_us.json", r#"{"t.block.can":"Can","t.item.gem":"Gem","t.block.ghost":"G","t.gui.title":"x","item.t.gem":"Own"}"#);
        assert_eq!(lang_aliases(&t.0, &["t".into()]), 1);
        let l = read_json(&t.0.join("assets/t/lang/en_us.json")).unwrap();
        assert_eq!(l["block.t.can"], "Can");
        assert_eq!(l["item.t.gem"], "Own");
        assert!(l.get("block.t.ghost").is_none() && l.get("gui.t.title").is_none());
    }
}

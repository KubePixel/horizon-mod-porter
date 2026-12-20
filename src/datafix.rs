//! Data the carry left in 1.21 form: ingredients in recipes (a recipe of a vanilla type whose
//! ingredient fields still hold `{"item": ..}` objects) and tag entries 26.x renamed or split.
use crate::blocks::read_json;
use horizon_port_pack::carry;
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

fn json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            json_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

fn all(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    json_files(dir, &mut v);
    v.sort();
    v
}

/// `minecraft:crafting_transmute`'s fields, which `carry::upgrade_recipe` does not know.
fn extra_fields(recipe: &mut Value) -> bool {
    let mut changed = false;
    for f in ["input", "material"] {
        if let Some(v) = recipe.get(f).filter(|v| v.is_object() || v.is_array()).cloned()
            && let Some(new) = carry::ingredient(&v)
            && new != v
        {
            recipe[f] = new;
            changed = true;
        }
    }
    changed
}

/// Recipes of vanilla types in the 26.x ingredient format; the ones with no 26.x form are listed.
pub fn fix_recipes(data: &Path) -> (usize, Vec<String>) {
    let (mut n, mut left) = (0, vec![]);
    for ns in fs::read_dir(data).into_iter().flatten().flatten() {
        for p in all(&ns.path().join("recipe")) {
            let Some(mut r) = read_json(&p) else { continue };
            if !r["type"].as_str().is_some_and(|t| t.starts_with("minecraft:")) {
                continue;
            }
            let before = r.clone();
            let ok = carry::upgrade_recipe(&mut r);
            if ok {
                extra_fields(&mut r);
            }
            if r != before {
                if let Ok(t) = serde_json::to_string_pretty(&r) {
                    let _ = fs::write(&p, t);
                }
                n += 1;
            }
            if !ok && has_old_ingredient(&r) {
                left.push(format!("{}/{}", ns.file_name().to_string_lossy(), p.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    (n, left)
}

fn has_old_ingredient(v: &Value) -> bool {
    match v {
        Value::Object(o) => (o.len() == 1 && (o.contains_key("item") || o.contains_key("tag"))) || o.values().any(has_old_ingredient),
        Value::Array(a) => a.iter().any(has_old_ingredient),
        _ => false,
    }
}

/// Entity ids 26.x split in two (the thrown potion): `(kind of tag, old id, replacements)`; an empty
/// replacement list drops the entry.
const SPLIT: &[(&str, &str, &[&str])] = &[("entity_type", "minecraft:potion", &["minecraft:splash_potion", "minecraft:lingering_potion"])];

fn entry_id(e: &Value) -> Option<&str> {
    e.as_str().or(e["id"].as_str())
}

/// Tag files with renamed or split ids fixed in place; returns what changed, one line per file.
pub fn fix_tags(data: &Path) -> Vec<String> {
    let mut out = vec![];
    for ns in fs::read_dir(data).into_iter().flatten().flatten() {
        for p in all(&ns.path().join("tags")) {
            let Some(mut tag) = read_json(&p) else { continue };
            let kind = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let Some(values) = tag["values"].as_array().cloned() else { continue };
            let mut new: Vec<Value> = vec![];
            let mut notes = vec![];
            let mut bare = 0;
            for mut e in values {
                // `"stone"` / `"#logs"`: the game reads no default namespace in a tag entry.
                if let Some(full) = entry_id(&e).filter(|i| !i.is_empty() && !i.contains(':')).map(|i| match i.strip_prefix('#') {
                    Some(t) => format!("#minecraft:{t}"),
                    None => format!("minecraft:{i}"),
                }) {
                    if e.is_string() { e = json!(full) } else { e["id"] = json!(full) }
                    bare += 1;
                }
                let id = entry_id(&e).map(str::to_owned);
                let rule = id.as_deref().and_then(|i| SPLIT.iter().find(|(k, old, _)| (*k == kind || kind.starts_with(&format!("{k}/"))) && *old == i));
                match rule {
                    Some((_, old, with)) => {
                        let required = e.get("required").cloned();
                        for w in *with {
                            new.push(match &required {
                                Some(r) => json!({"id": w, "required": r}),
                                None => json!(w),
                            });
                        }
                        notes.push(if with.is_empty() { format!("dropped `{old}`") } else { format!("`{old}` became {}", with.join(" + ")) });
                    }
                    None => new.push(e),
                }
            }
            if bare > 0 {
                notes.push(format!("{bare} entries without a namespace given `minecraft:`"));
            }
            let mut renamed = Value::Array(new);
            let mut tagv = json!({"values": renamed.clone()});
            if carry::renamed_ids(&mut tagv) {
                notes.push("renamed ids updated".into());
            }
            renamed = tagv["values"].take();
            if !notes.is_empty() {
                tag["values"] = renamed;
                if let Ok(t) = serde_json::to_string_pretty(&tag) {
                    let _ = fs::write(&p, t);
                }
                out.push(format!("tag `{}/{}`: {}", ns.file_name().to_string_lossy(), p.strip_prefix(ns.path().join("tags")).unwrap().to_string_lossy().replace('\\', "/"), notes.join("; ")));
            }
        }
    }
    out
}

/// 1.21's `#minecraft:dyeable` item tag (crafting with dyes, washing in a cauldron) is gone in 26.x: each item gets a
/// `minecraft:crafting_dye` recipe in `ns` and an entry in `#minecraft:cauldron_can_remove_dye`. A tag entry
/// (`#x:y`) has no single result item and is reported instead.
pub fn fix_dyeable(data: &Path, ns: &str) -> Vec<String> {
    let Some(tag) = read_json(&data.join("minecraft/tags/item/dyeable.json")) else { return vec![] };
    let ids: Vec<String> = tag["values"].as_array().into_iter().flatten().filter_map(entry_id).map(str::to_owned).collect();
    let (items, tags): (Vec<String>, Vec<String>) = ids.into_iter().partition(|i| !i.starts_with('#'));
    let mut out: Vec<String> = tags.iter().map(|t| format!("`#minecraft:dyeable` entry `{t}` is a tag: write its `minecraft:crafting_dye` recipes and `cauldron_can_remove_dye` entries by hand")).collect();
    if items.is_empty() {
        return out;
    }
    for i in &items {
        let path = i.rsplit(':').next().unwrap_or(i);
        let f = data.join(ns).join("recipe").join(format!("{path}_dyed.json"));
        if !f.exists() {
            let r = json!({"type": "minecraft:crafting_dye", "dye": "#minecraft:dyes", "result": {"id": i}, "target": i});
            let _ = fs::create_dir_all(f.parent().unwrap());
            let _ = fs::write(&f, serde_json::to_string_pretty(&r).unwrap_or_default());
        }
    }
    let wash = data.join("minecraft/tags/item/cauldron_can_remove_dye.json");
    let mut w = read_json(&wash).unwrap_or_else(|| json!({"values": []}));
    let have: Vec<String> = w["values"].as_array().into_iter().flatten().filter_map(entry_id).map(str::to_owned).collect();
    for i in items.iter().filter(|i| !have.contains(i)) {
        if let Some(v) = w["values"].as_array_mut() {
            v.push(json!(i));
        }
    }
    let _ = fs::create_dir_all(wash.parent().unwrap());
    let _ = fs::write(&wash, serde_json::to_string_pretty(&w).unwrap_or_default());
    out.push(format!("`#minecraft:dyeable` (gone in 26.x): {} items got a `minecraft:crafting_dye` recipe in `{ns}` and a `#minecraft:cauldron_can_remove_dye` entry: {}", items.len(), items.join(", ")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, rel: &str, s: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn old_ingredients_become_26_x_ingredients() {
        let t = crate::convert::Scratch::new("datafix").unwrap();
        put(&t.0, "t/recipe/a.json", r##"{"type":"minecraft:crafting_shaped","pattern":["x"],"key":{"x":{"item":"minecraft:stick"}},"result":{"id":"t:a","count":1}}"##);
        put(&t.0, "t/recipe/b.json", r##"{"type":"minecraft:crafting_transmute","input":{"tag":"c:gems"},"material":{"item":"minecraft:dirt"},"result":{"id":"t:b"}}"##);
        put(&t.0, "t/recipe/own.json", r##"{"type":"t:custom","ingredient":{"item":"minecraft:stick"}}"##);
        let (n, left) = fix_recipes(&t.0);
        assert_eq!((n, left.len()), (2, 0));
        let a = read_json(&t.0.join("t/recipe/a.json")).unwrap();
        assert_eq!(a["key"]["x"], "minecraft:stick");
        let b = read_json(&t.0.join("t/recipe/b.json")).unwrap();
        assert_eq!((b["input"].as_str(), b["material"].as_str()), (Some("#c:gems"), Some("minecraft:dirt")));
        assert_eq!(read_json(&t.0.join("t/recipe/own.json")).unwrap()["ingredient"]["item"], "minecraft:stick");
    }

    #[test]
    fn a_tag_list_mixing_tags_has_no_26_x_form_and_is_reported() {
        let t = crate::convert::Scratch::new("datafix2").unwrap();
        put(&t.0, "t/recipe/m.json", r##"{"type":"minecraft:crafting_shapeless","ingredients":[[{"item":"a:b"},{"tag":"c:d"}]],"result":{"id":"t:m"}}"##);
        let (n, left) = fix_recipes(&t.0);
        assert_eq!((n, left), (0, vec!["t/m.json".to_owned()]));
    }

    #[test]
    fn split_entity_ids_in_tags_are_fixed() {
        let t = crate::convert::Scratch::new("datafix3").unwrap();
        put(&t.0, "t/tags/entity_type/x.json", r#"{"values":["minecraft:potion",{"id":"minecraft:potion","required":false},"minecraft:pig"]}"#);
        put(&t.0, "t/tags/item/y.json", r#"{"values":["minecraft:potion"]}"#);
        let notes = fix_tags(&t.0);
        assert_eq!(notes.len(), 1, "{notes:?}");
        let v = read_json(&t.0.join("t/tags/entity_type/x.json")).unwrap();
        assert_eq!(v["values"], json!(["minecraft:splash_potion", "minecraft:lingering_potion", {"id": "minecraft:splash_potion", "required": false}, {"id": "minecraft:lingering_potion", "required": false}, "minecraft:pig"]));
        assert_eq!(read_json(&t.0.join("t/tags/item/y.json")).unwrap()["values"], json!(["minecraft:potion"]));
    }

    #[test]
    fn tag_entries_without_a_namespace_get_minecraft() {
        let t = crate::convert::Scratch::new("datafix4").unwrap();
        put(&t.0, "fall/tags/block/stone_family.json", r##"{"values":["stone","#logs",{"id":"andesite","required":false},"fall:x"]}"##);
        assert_eq!(fix_tags(&t.0).len(), 1);
        let v = read_json(&t.0.join("fall/tags/block/stone_family.json")).unwrap();
        assert_eq!(v["values"], json!(["minecraft:stone", "#minecraft:logs", {"id": "minecraft:andesite", "required": false}, "fall:x"]));
    }

    #[test]
    fn dyeable_items_get_crafting_dye_recipes_and_cauldron_washing() {
        let t = crate::convert::Scratch::new("datafix5").unwrap();
        put(&t.0, "minecraft/tags/item/dyeable.json", r##"{"values":["minecraft:item_frame",{"id":"minecraft:glow_item_frame","required":false},"#c:frames"]}"##);
        put(&t.0, "minecraft/tags/item/cauldron_can_remove_dye.json", r##"{"values":["minecraft:item_frame"]}"##);
        let notes = fix_dyeable(&t.0, "fif");
        assert_eq!(notes.len(), 2, "{notes:?}");
        let r = read_json(&t.0.join("fif/recipe/glow_item_frame_dyed.json")).unwrap();
        assert_eq!(r, json!({"type": "minecraft:crafting_dye", "dye": "#minecraft:dyes", "result": {"id": "minecraft:glow_item_frame"}, "target": "minecraft:glow_item_frame"}));
        assert!(t.0.join("fif/recipe/item_frame_dyed.json").exists());
        assert_eq!(read_json(&t.0.join("minecraft/tags/item/cauldron_can_remove_dye.json")).unwrap()["values"], json!(["minecraft:item_frame", "minecraft:glow_item_frame"]));
        assert!(fix_dyeable(&t.0.join("none"), "x").is_empty());
    }
}

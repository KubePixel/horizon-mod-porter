//! The jar as the Minecraft it is made for reads it: [`read_as`] writes a copy for horizon-port-pack's carry, which reads only
//! the root `data/` and `assets/` and takes the version from the metadata. In the copy the overlays of `pack.mcmeta` that apply
//! to that version lie over the root's files, the folders that version does not read are left out, the metadata names the
//! version, and vanilla's types are spelled in full.
use crate::{archive, input};
use horizon_port_pack::{carry, entry::{Budget, MAX_TEXT}, jar::escape_string_controls};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

/// A pack format, major and minor.
type Format = (u32, u32);

/// A Minecraft release with the format of its data and of its resource packs (`version.json` of each client jar).
#[derive(Debug, PartialEq)]
pub struct Release {
    pub minecraft: &'static str,
    data: Format,
    assets: Format,
}

/// The releases that changed a format, oldest first, up to the one Horizon runs.
const RELEASES: [Release; 17] = {
    const fn r(minecraft: &'static str, data: Format, assets: Format) -> Release {
        Release { minecraft, data, assets }
    }
    [
        r("1.19", (10, 0), (9, 0)),
        r("1.19.4", (12, 0), (13, 0)),
        r("1.20", (15, 0), (15, 0)),
        r("1.20.2", (18, 0), (18, 0)),
        r("1.20.3", (26, 0), (22, 0)),
        r("1.20.5", (41, 0), (32, 0)),
        r("1.21", (48, 0), (34, 0)),
        r("1.21.2", (57, 0), (42, 0)),
        r("1.21.4", (61, 0), (46, 0)),
        r("1.21.5", (71, 0), (55, 0)),
        r("1.21.6", (80, 0), (63, 0)),
        r("1.21.7", (81, 0), (64, 0)),
        r("1.21.9", (88, 0), (69, 0)),
        r("1.21.11", (94, 1), (75, 0)),
        r("26.1", (101, 1), (84, 0)),
        r("26.2", (107, 1), (88, 0)),
        r("26.3", (121, 0), (97, 1)),
    ]
};

/// The data and the resource pack format of the Minecraft Horizon runs.
pub fn formats_now() -> (Format, Format) {
    let now = &RELEASES[RELEASES.len() - 1];
    (now.data, now.assets)
}

/// Whether `mc` is the Minecraft Horizon runs: its files need no upgrade.
pub fn is_now(mc: &str) -> bool {
    release(mc) == RELEASES.last()
}

fn version(s: &str) -> Vec<u32> {
    s.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// The newest release with a format of its own that is not newer than `minecraft`.
fn release(minecraft: &str) -> Option<&'static Release> {
    RELEASES.iter().rev().find(|r| version(r.minecraft) <= version(minecraft))
}

/// The formats a `pack.mcmeta` entry names: `min_format` and `max_format`, which 1.21.9 and newer read, and the older range
/// (`formats`, a pack's `supported_formats`), as `net.minecraft.server.packs.metadata.pack.PackFormat` decodes them.
#[derive(Debug, Default, Clone, Copy)]
struct Range {
    new: Option<(Format, Format)>,
    old: Option<(u32, u32)>,
}

impl Range {
    fn of(v: &Value, old: &str) -> Range {
        // `Codec.INT` cuts a decimal number: 107.1 is 107.
        let int = |v: &Value| v.as_f64().filter(|n| *n >= 0.0).map(|n| n as u32);
        let format = |v: &Value, minor| match v {
            Value::Array(a) => Some((int(a.first()?)?, a.get(1).map_or(Some(minor), int)?)),
            v => Some((int(v)?, minor)),
        };
        let o = &v[old];
        Range {
            new: format(&v["min_format"], 0).zip(format(&v["max_format"], u32::MAX)),
            old: int(o).map(|n| (n, n)).or_else(|| int(&o[0]).zip(int(&o[1]))).or_else(|| int(&o["min_inclusive"]).zip(int(&o["max_inclusive"]))),
        }
    }

    /// Whether a game of format `at` takes it; `last` is the last format before the minor numbers.
    fn has(&self, at: Format, last: u32) -> bool {
        let old = self.old.map(|(a, b)| ((a, 0), (b, 0)));
        let range = if at.0 <= last { old.or(self.new) } else { self.new.or(old) };
        range.is_some_and(|(a, b)| a <= at && at <= b)
    }
}

/// The last data and resource pack formats without a minor number (`PackFormat.lastPreMinorVersion`).
const LAST_DATA: u32 = 81;
const LAST_ASSETS: u32 = 64;

/// What a jar's `pack.mcmeta` says of its files, and the jar's entries.
pub struct Files {
    names: Vec<String>,
    pack: Range,
    /// Folder and formats, in the order they are laid over the root: a later one wins.
    overlays: Vec<(String, Range)>,
}

impl Files {
    pub fn read(jar: &Path) -> Result<Files, String> {
        let mut zip = archive::open(jar)?;
        let names: Vec<String> = archive::names(&zip)?.into_iter().filter(|n| !n.ends_with('/')).collect();
        let text = archive::read(&mut zip, "pack.mcmeta", &mut Budget::archive(), MAX_TEXT).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let meta: Value = serde_json::from_str(&escape_string_controls(text.trim_start_matches('\u{feff}'))).unwrap_or_default();
        // `OverlayMetadataSection.DIR_VALIDATOR`
        let folder = |d: &&str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
        let overlays = meta["overlays"]["entries"].as_array().into_iter().flatten();
        let overlays = overlays.filter_map(|e| Some((e["directory"].as_str().filter(folder)?.to_owned(), Range::of(e, "formats")))).collect();
        Ok(Files { names, pack: Range::of(&meta["pack"], "supported_formats"), overlays })
    }

    /// The folders of `root` (`data/`, `assets/`) laid over the jar's in a game of release `r`, each with its files.
    fn applied(&self, r: &Release) -> Vec<(&str, &'static str, usize)> {
        let mut out = vec![];
        for (dir, range) in &self.overlays {
            for (root, at, last) in [("data/", r.data, LAST_DATA), ("assets/", r.assets, LAST_ASSETS)] {
                let n = self.names.iter().filter(|n| n.strip_prefix(dir.as_str()).and_then(|n| n.strip_prefix('/')).is_some_and(|n| n.starts_with(root))).count();
                if n > 0 && range.has(at, last) {
                    out.push((dir.as_str(), root, n));
                }
            }
        }
        out
    }

    /// The version to read a jar without code by, where `mc`, the oldest it names, is not the one its files are for:
    /// - With overlays, the newest release the pack supports, or the older one since which its files are the same: that form
    ///   needs the fewest upgrades, and it is what the author keeps for the current game.
    /// - Else the oldest release its formats allow and that reads its folders (`recipe/`, not `recipes/`, says 1.21).
    pub fn release(&self, mc: &str) -> Option<&'static str> {
        if self.names.iter().any(|n| n.ends_with(".class") || n.ends_with(".jar")) {
            return None;
        }
        let data = self.names.iter().any(|n| n.starts_with("data/"));
        let any_folder = |new: fn(&str) -> bool| self.names.iter().any(|n| new(n));
        let singular = any_folder(|n| n.split('/').nth(2).is_some_and(|f| n.starts_with("data/") && ["recipe", "loot_table", "structure", "advancement", "function"].contains(&f)))
            && !any_folder(|n| carry::renamed_in_1_21(n).is_some());
        let fits = |r: &Release| {
            let formats = self.pack.new.is_none() && self.pack.old.is_none() || if data { self.pack.has(r.data, LAST_DATA) } else { self.pack.has(r.assets, LAST_ASSETS) };
            formats && (!singular || r.data >= (48, 0))
        };
        if RELEASES.iter().any(|r| !self.applied(r).is_empty()) {
            let newest = RELEASES.iter().rposition(fits)?;
            let same = |r: &&Release| fits(r) && self.applied(r) == self.applied(&RELEASES[newest]);
            return RELEASES[..=newest].iter().rev().take_while(same).last().map(|r| r.minecraft);
        }
        let stated = release(mc);
        RELEASES.iter().find(|r| fits(r)).filter(|_| !stated.is_some_and(fits)).map(|r| r.minecraft)
    }
}

/// Writes at `to` the jar `jar` (its mod id is `id`) as Minecraft `mc` (`""`: unknown) reads it. Returns PORTING.md notes: none
/// when the copy differs in no more than the version its metadata names.
pub fn read_as(jar: &Path, files: &Files, to: &Path, id: &str, mc: &str) -> Result<Vec<String>, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", jar.display());
    let mut notes = vec![];
    // Each entry of the copy and the jar's it comes from.
    let mut entries: BTreeMap<&str, &str> = files.names.iter().map(|n| (n.as_str(), n.as_str())).collect();
    if let Some(r) = release(mc) {
        for (dir, root, n) in files.applied(r) {
            for name in &files.names {
                if let Some(as_root) = name.strip_prefix(dir).and_then(|n| n.strip_prefix('/')).filter(|n| n.starts_with(root)) {
                    entries.insert(as_root, name);
                }
            }
            notes.push(format!("`{dir}/{root}` ({n} files) lies over `{root}`: the overlay of `pack.mcmeta` for Minecraft {mc}"));
        }
    }
    // 1.21 reads `recipe/`, not `recipes/`: the carry renames those, for the jars of older versions.
    if release(mc).is_some_and(|r| r.data >= (48, 0)) {
        let mut unread: BTreeMap<&str, usize> = BTreeMap::new();
        entries.retain(|name, _| {
            let Some(new) = carry::renamed_in_1_21(name) else { return true };
            let same = name.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
            *unread.entry(&name[..same + name[same..].find('/').unwrap_or(0)]).or_default() += 1;
            false
        });
        notes.extend(unread.iter().map(|(dir, n)| format!("`{dir}/` ({n} files) left out: Minecraft {mc} does not read a folder of that name, so they are not in the Java game (if the mod's own code reads them, copy them from the jar)")));
    }
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    fs::create_dir_all(to.parent().unwrap()).map_err(|e| err(&e))?;
    let mut out = zip::ZipWriter::new(fs::File::create(to).map_err(|e| err(&e))?);
    let mut bare = 0;
    for (name, from) in &entries {
        let edited = if input::METADATA.contains(name) {
            made_for(name, &archive::read(&mut zip, from, &mut budget, MAX_TEXT)?, mc)
        } else if typed(name) {
            let bytes = archive::read(&mut zip, from, &mut budget, MAX_TEXT)?;
            let text = if sets_components(name) { components_in_full(&bytes) } else { in_full(&bytes, name.contains("/worldgen/")) };
            bare += usize::from(text.is_some());
            text
        } else {
            None
        };
        if let Some(text) = edited {
            out.start_file(*name, zip::write::SimpleFileOptions::default()).map_err(|e| err(&e))?;
            out.write_all(text.as_bytes()).map_err(|e| err(&e))?;
        } else {
            let i = zip.index_for_name(from).ok_or_else(|| err(from))?;
            out.raw_copy_file_rename(zip.by_index_raw(i).map_err(|e| err(&e))?, *name).map_err(|e| err(&e))?;
        }
    }
    if !mc.is_empty() && !files.names.iter().any(|n| input::METADATA.contains(&n.as_str())) {
        out.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).map_err(|e| err(&e))?;
        let text = json!({"schemaVersion": 1, "id": id, "version": "", "depends": {"minecraft": mc}}).to_string();
        out.write_all(text.as_bytes()).map_err(|e| err(&e))?;
    }
    out.finish().map_err(|e| err(&e))?;
    if bare > 0 {
        notes.push(format!("{bare} data files name types or item components without a namespace, which is vanilla's: `minecraft:` added, so that they are upgraded and read"));
    }
    Ok(notes)
}

/// The files whose types the carry looks at, and those whose functions set item components.
fn typed(name: &str) -> bool {
    name.ends_with(".json") && (["worldgen/", "recipe/", "recipes/"].iter().any(|f| in_folder(name, f)) || sets_components(name))
}

fn sets_components(name: &str) -> bool {
    ["loot_table/", "loot_tables/", "item_modifier/", "item_modifiers/"].iter().any(|f| in_folder(name, f))
}

fn in_folder(name: &str, folder: &str) -> bool {
    name.strip_prefix("data/").and_then(|n| n.split_once('/')).is_some_and(|n| n.1.starts_with(folder))
}

/// The JSON `bytes` with `minecraft:` before the components that a `set_components` names without it (`rarity`, `!food`), `None`
/// when it has none: Horizon's loot keeps the name as written, and then nothing finds the component.
/// shortcut: a workaround, delete it when the engine's `default_namespace.rs` completes these keys.
fn components_in_full(bytes: &[u8]) -> Option<String> {
    fn walk(v: &mut Value) -> bool {
        let mut changed = false;
        match v {
            Value::Object(o) => {
                let sets = ["type", "function"].iter().filter_map(|k| o.get(*k)?.as_str()).any(|t| matches!(t, "set_components" | "minecraft:set_components"));
                if let Some(Value::Object(c)) = o.get_mut("components").filter(|_| sets) {
                    let bare: Vec<String> = c.keys().filter(|k| !k.contains(':')).cloned().collect();
                    changed = !bare.is_empty();
                    for k in bare {
                        let value = c.remove(&k).unwrap_or_default();
                        let full = k.strip_prefix('!').map_or_else(|| format!("minecraft:{k}"), |k| format!("!minecraft:{k}"));
                        c.insert(full, value);
                    }
                }
                o.values_mut().for_each(|v| changed |= walk(v));
            }
            Value::Array(a) => a.iter_mut().for_each(|v| changed |= walk(v)),
            _ => {}
        }
        changed
    }
    let mut v: Value = serde_json::from_str(&escape_string_controls(std::str::from_utf8(bytes).ok()?)).ok()?;
    walk(&mut v).then(|| format!("{v:#}"))
}

/// The JSON `bytes` with `minecraft:` before the type ids that name no namespace, `None` when it has none: `Identifier` reads
/// them so, the carry takes them for a mod's. `deep`: at any depth (worldgen), else the file's own type (a recipe).
fn in_full(bytes: &[u8], deep: bool) -> Option<String> {
    fn walk(v: &mut Value, deep: bool) -> bool {
        let mut changed = false;
        match v {
            // What a mod's own type holds is read by its code: a `type` there may be any word.
            Value::Object(o) if o.get("type").and_then(Value::as_str).is_some_and(|t| t.contains(':') && !t.starts_with("minecraft:")) => {}
            Value::Object(o) => {
                for (key, v) in o.iter_mut() {
                    if let ("type" | "processor_type" | "element_type" | "predicate_type", Value::String(t)) = (key.as_str(), &mut *v) {
                        if !t.is_empty() && !t.contains(':') {
                            t.insert_str(0, "minecraft:");
                            changed = true;
                        }
                    // A block state's properties: `type` is a slab's half.
                    } else if deep && !["Properties", "properties", "state"].contains(&key.as_str()) {
                        changed |= walk(v, deep);
                    }
                }
            }
            Value::Array(a) if deep => a.iter_mut().for_each(|v| changed |= walk(v, deep)),
            _ => {}
        }
        changed
    }
    let mut v: Value = serde_json::from_str(&escape_string_controls(std::str::from_utf8(bytes).ok()?)).ok()?;
    walk(&mut v, deep).then(|| format!("{v:#}"))
}

/// The metadata file `name` with `mc` as the Minecraft it needs, `None` for another file.
fn made_for(name: &str, bytes: &[u8], mc: &str) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok().filter(|_| !mc.is_empty())?;
    match name {
        "META-INF/mods.toml" | "META-INF/neoforge.mods.toml" => {
            let mut doc: toml::Table = toml::from_str(text).ok()?;
            let deps = doc.entry("dependencies").or_insert_with(|| toml::Table::new().into()).as_table_mut()?;
            for list in deps.iter_mut().filter_map(|(_, v)| v.as_array_mut()) {
                list.retain(|d| d.get("modId").and_then(|v| v.as_str()) != Some("minecraft"));
            }
            let this: toml::Table = toml::from_str(&format!("modId = 'minecraft'\nversionRange = '[{mc}]'")).ok()?;
            deps.insert("minecraft".into(), vec![this].into());
            toml::to_string(&doc).ok()
        }
        "fabric.mod.json" => {
            let mut v: Value = serde_json::from_str(&escape_string_controls(text)).ok()?;
            let root = v.as_object_mut()?;
            root.entry("depends").or_insert_with(|| json!({})).as_object_mut()?.insert("minecraft".into(), json!(mc));
            Some(v.to_string())
        }
        "quilt.mod.json" => {
            let mut v: Value = serde_json::from_str(&escape_string_controls(text)).ok()?;
            let loader = v["quilt_loader"].as_object_mut()?;
            let deps = loader.entry("depends").or_insert_with(|| json!([])).as_array_mut()?;
            deps.retain(|d| d != "minecraft" && d["id"] != "minecraft");
            deps.push(json!({"id": "minecraft", "versions": mc}));
            Some(v.to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(mcmeta: &str, names: &[&str]) -> Files {
        let t = crate::convert::Scratch::new("intake").unwrap();
        let jar = t.0.join("a.jar");
        let mut z = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
        for (n, b) in names.iter().map(|n| (*n, "{}")).chain([("pack.mcmeta", mcmeta)]) {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        Files::read(&jar).unwrap()
    }

    #[test]
    fn overlays_apply_by_the_format_the_game_reads() {
        let f = files(
            r#"{"pack":{"min_format":48,"max_format":107},"overlays":{"entries":[
                {"directory":"old","formats":[48,57]},
                {"directory":"minor","formats":94,"min_format":[94,1],"max_format":[94,1]},
                {"directory":"late","formats":[94,107],"min_format":94.1,"max_format":107.1},
                {"directory":"look","formats":[64,75],"min_format":64,"max_format":75},
                {"directory":"../out","min_format":15,"max_format":999}]}}"#,
            &["old/data/a/x.json", "minor/data/a/x.json", "late/data/a/x.json", "look/assets/a/x.json", "../out/data/a/x.json", "late/readme.txt"],
        );
        let at = |v: &str| f.applied(release(v).unwrap()).into_iter().map(|(d, r, _)| format!("{d}/{r}")).collect::<Vec<_>>();
        assert_eq!(at("1.21.1"), ["old/data/"]);
        assert_eq!(at("1.21.8"), ["look/assets/"]);
        assert_eq!(at("1.21.10"), ["look/assets/"]);
        assert_eq!(at("1.21.11"), ["minor/data/", "late/data/", "look/assets/"]);
        assert_eq!(at("26.2"), ["late/data/"]);
        assert!(at("26.3").is_empty());
    }

    #[test]
    fn types_without_a_namespace_are_vanillas() {
        let loot = json!({"pools": [{"entries": [{"type": "item", "functions": [
            {"function": "set_components", "components": {"rarity": "epic", "!food": {}, "my:x": 1, "custom_data": {"components": {"a": 1}}}},
            {"function": "copy_components", "components": {"a": 1}}]}]}]});
        assert!(sets_components("data/my/loot_table/a.json") && !sets_components("data/my/recipe/loot_table/a.json"));
        let done: Value = serde_json::from_str(&components_in_full(loot.to_string().as_bytes()).unwrap()).unwrap();
        let functions = &done["pools"][0]["entries"][0]["functions"];
        assert_eq!(functions[0]["components"], json!({"minecraft:rarity": "epic", "!minecraft:food": {}, "my:x": 1, "minecraft:custom_data": {"components": {"a": 1}}}));
        assert_eq!(functions[1]["components"], json!({"a": 1}));
        let full = |v: Value, deep| in_full(v.to_string().as_bytes(), deep).map(|t| serde_json::from_str::<Value>(&t).unwrap());
        let list = |capped: &str, rule: &str| {
            json!({"processors": [{"processor_type": capped, "delegate": {"processor_type": rule, "type": "mod:own", "word": {"type": "any"}},
                "state": {"Name": "stone_slab", "Properties": {"type": "bottom"}}}]})
        };
        assert_eq!(full(list("capped", "mod:rule"), true), Some(list("minecraft:capped", "mod:rule")));
        assert_eq!(full(list("minecraft:capped", "mod:rule"), true), None);
        let recipe = |t: &str| json!({"type": t, "result": {"type": "word"}});
        assert_eq!(full(recipe("crafting_shapeless"), false), Some(recipe("minecraft:crafting_shapeless")));
        assert!(typed("data/a/worldgen/processor_list/b/c.json") && typed("data/a/recipe/b.json") && !typed("data/a/tags/recipe/b.json"));
    }

    #[test]
    fn a_pack_with_overlays_is_made_for_the_release_its_newest_files_began_with() {
        let newest = |meta: &str| files(meta, &["data/a/x.json", "o/data/a/x.json", "p/data/a/x.json"]).release("1.20");
        // the newest overlay stays for every later game
        assert_eq!(newest(r#"{"pack":{"min_format":71,"max_format":9999},"overlays":{"entries":[{"directory":"o","min_format":88,"max_format":9999},{"directory":"p","min_format":94,"max_format":9999}]}}"#), Some("1.21.11"));
        // the pack ends at 26.2
        assert_eq!(newest(r#"{"pack":{"pack_format":15,"supported_formats":[15,107],"min_format":15,"max_format":107},"overlays":{"entries":[{"directory":"o","formats":[26,512],"min_format":26,"max_format":512},{"directory":"p","formats":[107,512],"min_format":107,"max_format":512}]}}"#), Some("26.2"));
        // the overlays are for older games: the root's files are 26.3's
        assert_eq!(newest(r#"{"pack":{"min_format":84,"max_format":999},"overlays":{"entries":[{"directory":"o","min_format":[94,1],"max_format":[107,1]}]}}"#), Some("26.3"));
        assert_eq!(newest(r#"{"pack":{"min_format":48,"max_format":107},"overlays":{"entries":[]}}"#), Some("1.21"));
    }

    #[test]
    fn a_pack_without_overlays_is_read_by_a_release_its_files_are_for() {
        let of = |meta: &str, file: &str, mc: &str| files(meta, &[file]).release(mc);
        // 1.21's folder names, in a pack whose range begins before
        let wide = r#"{"pack":{"pack_format":15,"supported_formats":{"min_inclusive":14,"max_inclusive":100}}}"#;
        assert_eq!(of(wide, "data/a/loot_table/x.json", "1.20"), Some("1.21"));
        assert_eq!(of(wide, "data/a/loot_table/x.json", "1.21.11"), None);
        assert_eq!(of(wide, "data/a/loot_tables/x.json", "1.20"), None);
        // a version its formats leave out
        let late = r#"{"pack":{"min_format":[101,1],"max_format":[107,1]}}"#;
        assert_eq!(of(late, "data/a/loot_table/x.json", "1.21.11"), Some("26.1"));
        assert_eq!(of(late, "a/B.class", "1.21.11"), None);
    }
}

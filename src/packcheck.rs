//! `pack-check`: the conflicts that only showed at boot in the first multi-mod run, found from the
//! crates' files before anything is built (no game needed): the same recipe type or serializer
//! registered twice, the same block, item or entity id, the same data file in two mods, and file
//! names the packer refuses. Namespace claims are listed as information.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Things that stop a pack from loading (a refused mod or a crash at boot).
    pub conflicts: Vec<String>,
    /// Things worth knowing (shared namespaces: the engine is being changed to merge them).
    pub info: Vec<String>,
}

/// What one crate declares, read from its files.
#[derive(Debug, Default)]
struct Mod {
    id: String,
    namespaces: Vec<String>,
    /// `block ns:id`, `item ns:id`, `entity_type ns:id`.
    entries: BTreeSet<String>,
    recipe_ids: BTreeSet<String>,
    /// `data/...` and `assets/...` files, relative, `/`-separated.
    files: BTreeSet<String>,
}

/// The packer's rule for one path part: `[a-z0-9_.-]`, not empty, not ending in `.`
/// (mirrors horizon-mod-package `content::check_path`; the engine may relax it).
fn part_ok(p: &str) -> bool {
    !p.is_empty() && !p.ends_with('.') && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
}

pub fn refused_name(rel: &str) -> bool {
    !rel.split('/').all(part_ok)
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, root, out);
        } else if let Ok(r) = p.strip_prefix(root) {
            out.push(r.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if name != "ported" && !name.starts_with("ported.orig-") {
                rs_files(&p, out);
            }
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

/// The string literal right after each `pat` (`pat` ends with `(`); a call with a variable is skipped.
fn literals_after(s: &str, pat: &str) -> Vec<String> {
    s.match_indices(pat)
        .filter_map(|(i, _)| {
            let rest = s[i + pat.len()..].trim_start().strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_owned())
        })
        .collect()
}

fn read(dir: &Path) -> Result<Mod, String> {
    let text = fs::read_to_string(dir.join("horizon-mod.toml")).map_err(|e| format!("{}: not a converted crate ({e})", dir.display()))?;
    let t: toml::Table = text.parse().map_err(|e| format!("{}/horizon-mod.toml: {e}", dir.display()))?;
    let id = t.get("id").and_then(|v| v.as_str()).ok_or(format!("{}: horizon-mod.toml has no id", dir.display()))?.to_owned();
    let mut m = Mod { id, ..Mod::default() };
    m.namespaces = t.get("namespaces").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    for top in ["data", "assets"] {
        let mut v = vec![];
        walk(&dir.join(top), dir, &mut v);
        m.files.extend(v);
    }
    // Declared entries: `data/<ns>/horizon/{block,item,entity_type}/<path>.json`.
    for f in &m.files {
        let parts: Vec<&str> = f.split('/').collect();
        if parts.len() >= 5
            && parts[0] == "data"
            && parts[2] == "horizon"
            && ["block", "item", "entity_type"].contains(&parts[3])
            && let Some(path) = parts[4..].join("/").strip_suffix(".json")
        {
            m.entries.insert(format!("{} {}:{path}", parts[3], parts[1]));
        }
    }
    // Generated registration lists and literal registrations in the Rust.
    let mut rs = vec![];
    rs_files(&dir.join("src"), &mut rs);
    for f in rs {
        let s = fs::read_to_string(&f).unwrap_or_default();
        for (pat, kind) in [("block_key(", "block"), ("item_key(", "item"), ("entity_type_key(", "entity_type"), ("entity_key(", "entity_type")] {
            m.entries.extend(literals_after(&s, pat).into_iter().map(|id| format!("{kind} {id}")));
        }
        for pat in ["register_recipe_type(", "register_raw_recipe_serializer(", "register_recipe_serializer("] {
            m.recipe_ids.extend(literals_after(&s, pat));
        }
        if let Some(i) = s.find("RECIPE_TYPES: &[&str] = &[") {
            let body = &s[i..];
            let body = &body[..body.find("];").unwrap_or(body.len())];
            // Only fully qualified ids: a bare name needs the registering code's prefix (not known here).
            m.recipe_ids.extend(body.split('"').skip(1).step_by(2).filter(|x| x.contains(':')).map(str::to_owned));
        }
    }
    Ok(m)
}

/// Groups `(key, mod)` pairs: the keys held by more than one mod.
fn shared<'a>(items: impl Iterator<Item = (&'a str, &'a str)>) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (k, m) in items {
        by.entry(k).or_default().push(m);
    }
    by.retain(|_, v| v.len() > 1);
    by
}

/// Runs every check over the crates' folders.
pub fn check(dirs: &[PathBuf]) -> Result<Report, String> {
    let mods = dirs.iter().map(|d| read(d)).collect::<Result<Vec<_>, _>>()?;
    let mut ids = BTreeSet::new();
    for m in &mods {
        if !ids.insert(&m.id) {
            return Err(format!("mod id {} is given twice", m.id));
        }
    }
    let mut r = Report::default();
    for (what, pick) in [("recipe type or serializer", 0), ("registry entry", 1)] {
        let items: Vec<(&str, &str)> = mods
            .iter()
            .flat_map(|m| {
                let set = if pick == 0 { &m.recipe_ids } else { &m.entries };
                set.iter().map(|k| (k.as_str(), m.id.as_str())).collect::<Vec<_>>()
            })
            .collect();
        for (k, v) in shared(items.into_iter()) {
            r.conflicts.push(format!("{what} `{k}` is registered by {}", v.join(", ")));
        }
    }
    // Same file in two mods; tag files and atlases merge, so they are not a conflict.
    let files: Vec<(&str, &str)> = mods.iter().flat_map(|m| m.files.iter().filter(|f| !f.split('/').any(|p| p == "tags" || p == "atlases")).map(|f| (f.as_str(), m.id.as_str()))).collect();
    for (k, v) in shared(files.into_iter()) {
        r.conflicts.push(format!("data file `{k}` is in {}", v.join(", ")));
    }
    for m in &mods {
        let bad: Vec<&String> = m.files.iter().filter(|f| refused_name(f)).collect();
        for f in bad.iter().take(5) {
            r.conflicts.push(format!("{}: file name refused by the packer: `{f}`", m.id));
        }
        if bad.len() > 5 {
            r.conflicts.push(format!("{}: ... and {} more refused file names", m.id, bad.len() - 5));
        }
    }
    let mut claims: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for m in &mods {
        for n in &m.namespaces {
            claims.entry(n).or_default().push(&m.id);
        }
        claims.entry(&m.id).or_default().push(&m.id);
    }
    for (ns, who) in claims {
        let mut who: Vec<&str> = who;
        who.sort();
        who.dedup();
        if who.len() > 1 {
            r.info.push(format!("namespace `{ns}` is claimed by {} (the engine is being changed to merge shared data namespaces)", who.join(", ")));
        }
    }
    Ok(r)
}

pub fn print(r: &Report) {
    for i in &r.info {
        println!("info: {i}");
    }
    for c in &r.conflicts {
        println!("CONFLICT: {c}");
    }
    println!("pack-check: {} conflicts, {} notes", r.conflicts.len(), r.info.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn krate(root: &Path, id: &str, toml_extra: &str, files: &[(&str, &str)]) -> PathBuf {
        let d = root.join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("horizon-mod.toml"), format!("id = \"{id}\"\n{toml_extra}\n")).unwrap();
        for (f, body) in files {
            fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            fs::write(d.join(f), body).unwrap();
        }
        d
    }

    #[test]
    fn finds_the_conflicts_of_the_first_integration_run() {
        let t = crate::convert::Scratch::new("pcheck").unwrap();
        let a = krate(&t.0, "a", "", &[
            ("src/content.rs", "pub const RECIPE_TYPES: &[&str] = &[\n    \"create:mixing\",\n];\nfn f(r: &mut R) { r.block_key(\"a:x\"); }"),
            ("data/a/horizon/block/x.json", "{}"),
            ("data/shared/lang/en.json", "{}"),
            ("data/minecraft/tags/block/t.json", "{}"),
        ]);
        let b = krate(&t.0, "b", "namespaces = [\"a\"]", &[
            ("src/lib.rs", "r.register_raw_recipe_serializer(\"create:mixing\", \"create:mixing\");"),
            ("data/a/horizon/block/x.json", "{}"),
            ("data/shared/lang/en.json", "{}"),
            ("data/minecraft/tags/block/t.json", "{}"),
            ("data/b/horizon/menu/auto$1.json", "{}"),
        ]);
        let r = check(&[a, b]).unwrap();
        let all = r.conflicts.join("\n");
        assert!(all.contains("recipe type or serializer `create:mixing` is registered by a, b"), "{all}");
        assert!(all.contains("registry entry `block a:x` is registered by a, b"), "{all}");
        assert!(all.contains("data file `data/shared/lang/en.json` is in a, b"), "{all}");
        assert!(all.contains("b: file name refused by the packer: `data/b/horizon/menu/auto$1.json`"), "{all}");
        assert!(!all.contains("tags"), "tags merge: {all}");
        assert_eq!(r.info.len(), 1);
        assert!(r.info[0].contains("namespace `a` is claimed by a, b"), "{:?}", r.info);
    }

    #[test]
    fn disjoint_mods_have_no_conflicts() {
        let t = crate::convert::Scratch::new("pcheck2").unwrap();
        let a = krate(&t.0, "a", "", &[("data/a/horizon/item/i.json", "{}")]);
        let b = krate(&t.0, "b", "", &[("data/b/horizon/item/i.json", "{}")]);
        assert_eq!(check(&[a, b]).unwrap(), Report::default());
    }
}

//! Files of a dependency's namespace that a dependent carried along (`assets/<dependency>/...`):
//! dropped when a dependency (a jar of the same zip or pack, a crate of a ported library) ships the
//! same bytes; the rest are listed, so an addon's real additions to its parent are visible.
use crate::archive::{self, Zip};
use horizon_port_pack::entry::Budget;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default)]
pub struct Outcome {
    /// `path` and the dependency that has the same file.
    pub dropped: Vec<(String, String)>,
    /// Namespaces that had files dropped and now have none.
    pub emptied: Vec<String>,
    /// Files kept in a foreign namespace, with what is known about them.
    pub kept: Vec<String>,
}

enum Source {
    Jar(String, Zip),
    Dir(String, PathBuf),
}

impl Source {
    fn name(&self) -> &str {
        match self {
            Source::Jar(n, _) | Source::Dir(n, _) => n,
        }
    }
    fn read(&mut self, rel: &str) -> Option<Vec<u8>> {
        match self {
            Source::Jar(_, z) => archive::read(z, rel, &mut Budget::archive(), 1 << 26).ok(),
            Source::Dir(_, d) => fs::read(d.join(rel)).ok(),
        }
    }
}

fn files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, base, out);
        } else if let Ok(r) = p.strip_prefix(base) {
            out.push(r.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn prune(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            prune(&e.path());
            let _ = fs::remove_dir(e.path()); // fails (and is kept) when not empty
        }
    }
}

/// `sources`: dependency jars/zips or crate folders. `own`: this mod's namespaces, never touched.
pub fn apply(dir: &Path, own: &[String], sources: &[PathBuf]) -> Outcome {
    let mut srcs: Vec<Source> = sources
        .iter()
        .filter(|p| *p != dir)
        .filter_map(|p| {
            let n = p.file_stem().map_or_else(|| p.display().to_string(), |s| s.to_string_lossy().into_owned());
            if p.is_dir() { Some(Source::Dir(n, p.clone())) } else { archive::open(p).ok().map(|z| Source::Jar(n, z)) }
        })
        .collect();
    let mut all = Vec::new();
    for part in ["assets", "data"] {
        let mut v = Vec::new();
        files(&dir.join(part), dir, &mut v);
        all.extend(v);
    }
    all.sort();
    let mut out = Outcome::default();
    for rel in all {
        let ns = rel.split('/').nth(1).unwrap_or("");
        if own.iter().any(|o| o == ns) {
            continue;
        }
        let mine = fs::read(dir.join(&rel)).unwrap_or_default();
        let mut differs = None;
        let mut same = None;
        for s in &mut srcs {
            match s.read(&rel) {
                Some(b) if b == mine => {
                    same = Some(s.name().to_owned());
                    break;
                }
                Some(_) => differs = Some(s.name().to_owned()),
                None => {}
            }
        }
        if let Some(from) = same {
            let _ = fs::remove_file(dir.join(&rel));
            out.dropped.push((rel, from));
        } else if ns != "minecraft" {
            let what = match differs {
                Some(d) => format!("differs from `{d}`'s file at the same path (an override)"),
                None if srcs.is_empty() => "no dependency available to compare with".to_owned(),
                None => "not in any dependency (an addition)".to_owned(),
            };
            out.kept.push(format!("`{rel}`: {what}"));
        }
    }
    prune(&dir.join("assets"));
    prune(&dir.join("data"));
    for (rel, _) in &out.dropped {
        let ns = rel.split('/').nth(1).unwrap_or("").to_owned();
        let left = dir.join("assets").join(&ns).exists() || dir.join("data").join(&ns).exists();
        if !left && !out.emptied.contains(&ns) {
            out.emptied.push(ns);
        }
    }
    out
}

/// The namespaces of `ns` that still have files in the crate.
pub fn live_namespaces(dir: &Path, ns: Vec<String>) -> Vec<String> {
    ns.into_iter().filter(|n| dir.join("assets").join(n).exists() || dir.join("data").join(n).exists()).collect()
}

/// PORTING.md lines for an outcome.
pub fn notes(o: &Outcome) -> Vec<String> {
    let mut v = vec![];
    if !o.dropped.is_empty() {
        let list: Vec<String> = o.dropped.iter().map(|(p, d)| format!("`{p}` (= `{d}`)")).collect();
        v.push(format!("{} files byte-identical to a dependency's not carried (the dependency ships them): {}", list.len(), list.join(", ")));
    }
    if !o.kept.is_empty() {
        v.push(format!("{} files in a dependency's namespace kept ({}): {}", o.kept.len(), "the mod adds to or overrides the dependency", o.kept.join("; ")));
    }
    v
}

/// The other names of ported libraries, in one place: the mod ids their jars use on other loaders and versions, and
/// (with a `/`) the Java packages a dependent imports, each with the Horizon mod id of its `libraries.md` row.
pub const LIBRARY_ALIASES: &[(&str, &[&str])] = &[
    ("cloth_config", &["cloth-config", "cloth-config2", "cloth_config2", "me/shedaniel/clothconfig2/", "me/shedaniel/autoconfig/"]),
    ("yet_another_config_lib_v3", &["yet-another-config-lib", "yet_another_config_lib", "yacl", "yacl3", "dev/isxander/yacl3/"]),
    ("midnightlib", &["midnight-lib", "midnight_lib", "eu/midnightdust/lib/"]),
    ("forgeconfigapiport", &["forge-config-api-port", "forgeconfigapiport-fabric", "forgeconfigapiport-neoforge", "fuzs/forgeconfigapiport/"]),
];

/// The Horizon mod id a dependency names (`cloth-config2` -> `cloth_config`; else the id with `-` as `_`).
pub fn library_id(dep: &str) -> String {
    LIBRARY_ALIASES.iter().find(|(_, names)| names.contains(&dep)).map_or_else(|| dep.replace('-', "_"), |(id, _)| (*id).to_owned())
}

/// The library a referenced class (binary name, `me/shedaniel/clothconfig2/api/ConfigBuilder`) belongs to.
pub fn library_of_class(class: &str) -> Option<&'static str> {
    LIBRARY_ALIASES.iter().find(|(_, names)| names.iter().any(|n| n.contains('/') && class.starts_with(n))).map(|(id, _)| *id)
}

/// The `ported` / `partial` rows of `libraries.md` whose port location (last column, an absolute path in backticks)
/// is a crate on this machine: (Horizon mod id, crate folder).
pub fn ported_libraries(table: &str) -> Vec<(String, PathBuf)> {
    table
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            // The id and status come before the notes (which may hold `\|`); the location is the last cell.
            let cells: Vec<&str> = l.trim().trim_matches('|').split('|').map(str::trim).collect();
            if cells.len() < 6 || !matches!(cells[3], "ported" | "partial") {
                return None;
            }
            let dir = cells[cells.len() - 1].split('`').skip(1).step_by(2).map(PathBuf::from).find(|p| p.is_absolute() && p.join("horizon-mod.toml").is_file())?;
            Some((cells[2].trim_matches('`').to_owned(), dir))
        })
        .collect()
}

/// Folders of ported libraries named in `libraries.md`'s last column that exist on this machine.
pub fn library_dirs(table: &str) -> Vec<PathBuf> {
    table
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| l.trim_end_matches('|').rsplit('|').next().map(str::to_owned))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2).map(PathBuf::from).collect::<Vec<_>>())
        .filter(|p| p.is_absolute() && p.is_dir())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::Scratch;

    fn w(root: &Path, rel: &str, b: &str) {
        let f = root.join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, b).unwrap();
    }

    #[test]
    fn library_aliases_resolve_to_the_row_id() {
        assert_eq!(library_id("cloth-config2"), "cloth_config");
        assert_eq!(library_id("cloth-config"), "cloth_config");
        assert_eq!(library_id("yacl"), "yet_another_config_lib_v3");
        assert_eq!(library_id("player-animation-lib"), "player_animation_lib");
        assert_eq!(library_of_class("me/shedaniel/autoconfig/AutoConfig"), Some("cloth_config"));
        assert_eq!(library_of_class("me/shedaniel/clothconfig2/api/ConfigBuilder"), Some("cloth_config"));
        assert_eq!(library_of_class("fuzs/forgeconfigapiport/fabric/api/v5/ConfigRegistry"), Some("forgeconfigapiport"));
        assert_eq!(library_of_class("eu/midnightdust/lib/config/MidnightConfig"), Some("midnightlib"));
        assert_eq!(library_of_class("me/shedaniel/math/Point"), None);
    }

    #[test]
    fn ported_libraries_with_a_crate_on_this_machine() {
        let t = Scratch::new("libs").unwrap();
        w(&t.0, "out/lib_a/horizon-mod.toml", "id = \"lib_a\"\n");
        let at = t.0.join("out/lib_a").to_string_lossy().replace('\\', "/");
        let table = format!(
            "| Library | Java version | Horizon mod id | Status | Notes | Port location |\n|---|---|---|---|---|---|\n\
             | A | 1 | `lib_a` | partial | `x\\|y` calls | `{at}` (consumer: `out/c`) |\n\
             | B | 1 | `lib_b` | partial | none | local port, not published |\n\
             | C | 1 | - | not needed | none | `{at}` |\n"
        );
        assert_eq!(ported_libraries(&table), [("lib_a".to_owned(), PathBuf::from(&at))]);
    }

    #[test]
    fn identical_dependency_files_are_dropped_and_the_namespace_empties() {
        let t = Scratch::new("dd").unwrap();
        let (dep, me) = (t.0.join("base"), t.0.join("addon"));
        w(&dep, "assets/base/textures/a.png", "same");
        w(&dep, "data/base/tags/item/t.json", "{\"values\":[\"x\"]}");
        w(&me, "assets/base/textures/a.png", "same");
        w(&me, "data/base/tags/item/t.json", "{\"values\":[\"x\",\"addon:y\"]}");
        w(&me, "data/base/tags/item/new.json", "{}");
        w(&me, "assets/addon/textures/own.png", "own");
        let o = apply(&me, &["addon".into()], &[dep]);
        assert_eq!(o.dropped, vec![("assets/base/textures/a.png".to_owned(), "base".to_owned())]);
        assert!(!me.join("assets/base").exists() && me.join("assets/addon/textures/own.png").is_file());
        assert!(o.emptied.is_empty(), "data/base still has the addon's tags");
        assert!(o.kept.iter().any(|k| k.contains("t.json") && k.contains("override")));
        assert!(o.kept.iter().any(|k| k.contains("new.json") && k.contains("addition")));
        fs::remove_file(me.join("data/base/tags/item/t.json")).unwrap();
        fs::remove_file(me.join("data/base/tags/item/new.json")).unwrap();
        let o = apply(&me, &["addon".into()], &[]);
        assert!(o.dropped.is_empty());
    }

    #[test]
    fn a_not_carried_file_does_not_keep_a_dependency_namespace_alive() {
        let t = Scratch::new("dd-patch").unwrap();
        let me = t.0.join("m");
        w(&me, "assets/base/patchouli_books/b/en_us/c.json", "{}");
        w(&me, "assets/m/x.json", "{}");
        crate::assetfix::remove_unported(&me);
        let o = apply(&me, &["m".into()], &[]);
        assert!(o.kept.is_empty(), "{:?}", o.kept);
        assert_eq!(live_namespaces(&me, vec!["base".into(), "m".into()]), vec!["m".to_owned()]);
    }

    #[test]
    fn a_dependency_jar_is_compared_and_the_namespace_empties() {
        use std::io::Write;
        let t = Scratch::new("dd-jar").unwrap();
        let jar = t.0.join("lib.jar");
        let mut z = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
        z.start_file("assets/lib/textures/a.png", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"same").unwrap();
        z.finish().unwrap();
        let me = t.0.join("m");
        w(&me, "assets/lib/textures/a.png", "same");
        let o = apply(&me, &["m".into()], &[jar]);
        assert_eq!(o.emptied, vec!["lib".to_owned()]);
        assert!(notes(&o)[0].contains("a.png"));
    }

    #[test]
    fn library_folders_come_from_the_last_column() {
        let t = Scratch::new("dd-lib").unwrap();
        let p = t.0.to_string_lossy().replace('\\', "/");
        let md = format!("| A | 1 | `a` | partial | x `y` | `{p}` (consumer: z) |\n| B | - | - | not ported | n | |\n");
        assert_eq!(library_dirs(&md), vec![PathBuf::from(&p)]);
    }
}

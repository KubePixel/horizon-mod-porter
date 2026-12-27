//! One mod (a jar, a jar renamed to .zip, or a data/resource pack zip) into one crate.
use crate::{
    analyze, archive, assetfix, blockfix, blocks, datafix, decompile, extras, registry,
    generate::{self, Content, Plan},
    hooks, intake, meta,
    porting::{self, Findings, Logic, Row},
    scan,
};
use horizon_port_pack::{carry, check, jar};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Clone)]
pub struct Options {
    /// The crates go to `<out>/<mod id>/`.
    pub out: PathBuf,
    /// The user's own Java source: a folder or a zip; for a multi-mod zip, a folder with one
    /// subfolder per mod id.
    pub source: Option<PathBuf>,
    pub force: bool,
    pub decompile: bool,
    pub vineflower: Option<PathBuf>,
    /// Download the jars a modpack lists but does not contain (Modrinth, by hash).
    pub fetch: bool,
    /// Download the mod's official source (GitHub, open licence) and use it as `--source`.
    pub fetch_source: bool,
    /// With `fetch_source`: accept a licence that is unknown or custom (never All Rights Reserved).
    pub allow_licence: bool,
    /// Do not apply Parchment names and javadoc to decompiled code.
    pub no_parchment: bool,
    /// Mod ids (folder form) other mods of the same input depend on.
    pub depended_on: std::collections::BTreeSet<String>,
    /// Treat the mod as a library whatever the input (`--library`).
    pub library: bool,
    /// Do not remap SRG / intermediary jars to Mojang names.
    pub no_remap: bool,
    /// Jars (or crate folders) of dependencies whose files the mod must not carry a second time
    /// (`--dep`; for a zip or pack, the jars of the mod's dependencies in it).
    pub dep_sources: Vec<PathBuf>,
    /// The Minecraft version most mods of a zip or pack declare: a mod whose declared range admits it
    /// is read (remapped, decompiled) for it instead of its range's lower bound.
    pub pack_minecraft: Option<String>,
    /// The loader most mods of a zip or pack run on: a multi-loader jar (Fabric and NeoForge metadata
    /// in one) is read as that loader's mod, with only that loader's Mixins.
    pub pack_loader: Option<String>,
    /// The mod ids of a zip or pack's jars: an asset namespace equal to one is that mod's (compat files), never claimed.
    pub pack_mods: std::collections::BTreeSet<String>,
    /// Only the mod itself, not the libraries packed in it (`--decompile-only`: they are in its `decompiled/_jars/`).
    pub no_packed: bool,
}

/// Packages (dotted) of a multi-loader jar that belong to the loaders other than `loader`: a package
/// segment named after one (`neoforge`, `forge`, `fabric`, `quilt`) or ending in `_<name>`
/// (`mymod_common_forge`). Only the shortest such prefixes.
pub fn other_loader_packages(names: &[String], loader: &str) -> Vec<String> {
    let others: &[&str] = match loader {
        "fabric" | "quilt" => &["forge", "neoforge"],
        "neoforge" => &["fabric", "quilt", "forge"],
        "forge" => &["fabric", "quilt", "neoforge"],
        _ => &[],
    };
    let mut out = std::collections::BTreeSet::new();
    for n in names.iter().filter(|n| n.ends_with(".class") && !n.starts_with("META-INF/")) {
        let segs: Vec<&str> = n.split('/').collect();
        let pkg = &segs[..segs.len() - 1];
        if let Some(i) = pkg.iter().position(|s| others.iter().any(|o| s == o || s.ends_with(&format!("_{o}")))) {
            out.insert(pkg[..=i].join("."));
        }
    }
    let all: Vec<String> = out.into_iter().collect();
    all.iter().filter(|p| !all.iter().any(|q| q != *p && p.starts_with(&format!("{q}.")))).cloned().collect()
}

/// The newest Minecraft version named in `text` (`1.21.11`, `mc1.21.9`) that `declared` admits.
pub fn version_hint(text: &str, declared: &str) -> Option<String> {
    let key = |s: &str| s.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|t| t.trim_matches('.'))
        .filter(|t| t.starts_with("1.") && t.split('.').count() >= 2 && t.split('.').all(|p| !p.is_empty()))
        .filter(|t| !declared.trim().is_empty() && admits(declared, t))
        .max_by_key(|t| key(t))
        .map(str::to_owned)
}

/// Whether a declared Minecraft range (`>=1.21.9 <1.22`, `~1.21`, `1.21.x`, `[1.21.11,1.22)`, `*`) admits `v`.
pub fn admits(declared: &str, v: &str) -> bool {
    let key = |s: &str| s.split('.').map(|p| p.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let d = declared.trim();
    if d.is_empty() || d == "*" {
        return true;
    }
    if let (Some(open), Some(close)) = (d.chars().next().filter(|c| matches!(c, '[' | '(')), d.chars().last().filter(|c| matches!(c, ']' | ')'))) {
        let inner = &d[1..d.len() - 1];
        let (lo, hi) = inner.split_once(',').unwrap_or((inner, inner));
        let (lo, hi) = (lo.trim(), hi.trim());
        let above = lo.is_empty() || if open == '[' { key(v) >= key(lo) } else { key(v) > key(lo) };
        let below = hi.is_empty() || if close == ']' { key(v) <= key(hi) } else { key(v) < key(hi) };
        return above && below;
    }
    d.split([' ', ',']).map(|t| t.trim_end_matches('-')).filter(|t| !t.is_empty()).all(|t| {
        if let Some(x) = t.strip_prefix(">=") {
            key(v) >= key(x)
        } else if let Some(x) = t.strip_prefix("<=") {
            key(v) <= key(x)
        } else if let Some(x) = t.strip_prefix('>') {
            key(v) > key(x)
        } else if let Some(x) = t.strip_prefix('<') {
            key(v) < key(x)
        } else if let Some(x) = t.strip_prefix('~').or_else(|| t.strip_prefix('^')) {
            {
            // `~1.21.11` and `~1.21` keep 1.21: the first two parts are fixed.
            let fixed = x.split('.').take(2).collect::<Vec<_>>().join(".");
            key(v) >= key(x) && (v == fixed || v.starts_with(&format!("{fixed}.")))
        }
        } else {
            let x = t.trim_start_matches('=');
            match x.strip_suffix(".x") {
                Some(p) => v == p || v.starts_with(&format!("{p}.")),
                None => v == x,
            }
        }
    })
}

/// A fresh scratch folder, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(what: &str) -> Result<Scratch, String> {
        let base = std::env::temp_dir();
        for n in 0..1000 {
            let p = base.join(format!(
                "horizon-mod-porter-{what}-{}-{n}",
                std::process::id()
            ));
            if fs::create_dir(&p).is_ok() {
                return Ok(Scratch(p));
            }
        }
        Err(format!("{}: no free scratch folder", base.display()))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Makes `dir` ready for a generated crate: refused when it holds files, unless `force`. With
/// `force` the generated files are rewritten, `assets/`, `data/` and `outside/` replaced, an
/// existing `src/` kept as `src.orig-N/`, and everything else (`decompiled/`, your files) kept.
fn prepare(dir: &Path, force: bool) -> Result<Option<PathBuf>, String> {
    let occupied = fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some());
    if occupied && !force {
        return Err(format!(
            "{} already exists; pass --force to regenerate it (src/ is kept as src.orig-N/)",
            dir.display()
        ));
    }
    if occupied {
        for gone in ["assets", "data", "outside"] {
            let p = dir.join(gone);
            if p.exists() {
                fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
        let src = dir.join("src");
        // A src/ exactly as the porter left it holds nothing of the user's: regenerate it without a backup.
        if src.exists() && (src_untouched(dir) || unstamped_as_written(dir)) {
            fs::remove_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        }
        if src.exists() {
            let backup = (1..)
                .map(|n| dir.join(format!("src.orig-{n}")))
                .find(|p| !p.exists())
                .unwrap();
            fs::rename(&src, &backup).map_err(|e| format!("{}: {e}", src.display()))?;
            fs::create_dir_all(dir.join("src")).map_err(|e| format!("{}: {e}", dir.display()))?;
            return Ok(Some(backup));
        }
    }
    fs::create_dir_all(dir.join("src")).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(None)
}

/// A mod id or name that says "library" (`puzzleslib`, `Collective Lib`, `fzzy_config_api`): converted alone, such a
/// jar still gets the library shape when it has no blocks or items.
fn library_named(id: &str, name: &str) -> bool {
    let id = id.to_ascii_lowercase();
    let words: Vec<String> = name.split(|c: char| !c.is_alphanumeric()).map(|w| w.to_ascii_lowercase()).collect();
    ["lib", "library", "api"].iter().any(|s| id.ends_with(s)) || words.iter().any(|w| matches!(w.as_str(), "lib" | "library" | "api"))
}

/// The file that records `src/` as the porter wrote it (`convert`, `translate`).
const SRC_STAMP: &str = ".porter-src";

fn src_digest(dir: &Path) -> String {
    tree_digest(&dir.join("src"))
}

/// Backups a `--force` made (`src.orig-N`, `src/ported.orig-N`) that hold exactly what replaced them hold
/// nothing of the user's: removed, and listed.
pub fn drop_same_backups(dir: &Path) -> Vec<PathBuf> {
    let mut gone = vec![];
    for (parent, current, prefix) in [(dir.join("src"), dir.join("src/ported"), "ported.orig-"), (dir.to_owned(), dir.join("src"), "src.orig-")] {
        if !current.is_dir() {
            continue;
        }
        let now = tree_digest(&current);
        for e in fs::read_dir(&parent).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with(prefix) && p.is_dir() && tree_digest(&p) == now && fs::remove_dir_all(&p).is_ok() {
                gone.push(p);
            }
        }
    }
    gone
}

fn tree_digest(src: &Path) -> String {
    use sha1::Digest;
    let mut files = Vec::new();
    files_under(&src, &src, &mut files);
    files.sort();
    let mut h = sha1::Sha1::new();
    for f in files {
        h.update(f.as_bytes());
        h.update([0]);
        h.update(fs::read(src.join(&f)).unwrap_or_default());
        h.update([0]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Records `src/` as just written, so a later `--force` knows whether the user changed it.
pub fn stamp_src(dir: &Path) -> Result<(), String> {
    fs::write(dir.join(SRC_STAMP), src_digest(dir)).map_err(|e| format!("{}: {e}", dir.display()))
}

/// A `src/` with no stamp (converted before the stamp existed, 2026-12-08) that no one ported in: no port
/// documents, and every file written within ten minutes of the first (one convert plus its translate).
/// shortcut: file times stand in for the missing digest; an edit made within those ten minutes is not seen.
fn unstamped_as_written(dir: &Path) -> bool {
    if dir.join(SRC_STAMP).exists() || ["PLAN.md", "REPORT.md", "GAPS.md", "VERIFY.md", "ISSUES.md"].iter().any(|f| dir.join(f).exists()) {
        return false;
    }
    let mut files = vec![];
    files_under(&dir.join("src"), &dir.join("src"), &mut files);
    let times: Option<Vec<std::time::SystemTime>> = files.iter().map(|f| fs::metadata(dir.join("src").join(f)).and_then(|m| m.modified()).ok()).collect();
    match times.as_deref().map(|t| (t.iter().min(), t.iter().max())) {
        Some((Some(a), Some(b))) => b.duration_since(*a).is_ok_and(|d| d.as_secs() <= 600),
        _ => false,
    }
}

fn src_untouched(dir: &Path) -> bool {
    fs::read_to_string(dir.join(SRC_STAMP)).is_ok_and(|s| s.trim() == src_digest(dir))
}

fn files_under(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn sorted_files(dir: &Path, ext: &str) -> Vec<String> {
    let mut v = Vec::new();
    files_under(dir, dir, &mut v);
    v.retain(|f| f.ends_with(ext));
    v.sort();
    v
}

/// The checklist's files of `decompiled/`: the mod's own classes, not the packed jars' (`_jars/<name>/`, libraries ported on their own).
/// A file with empty loop bodies gets a tab and a note after its path (PORTING.md prints it after the file).
fn decompiled_checklist(dir: &Path) -> Vec<String> {
    sorted_files(dir, ".java")
        .into_iter()
        // package-info.java holds annotations or Javadoc, nothing to port
        .filter(|f| !f.starts_with("_jars/") && !f.ends_with("package-info.java") && !crate::porting::in_shaded(f.rsplit_once('/').map_or("", |d| d.0)))
        .map(|f| match empty_loops(&fs::read_to_string(dir.join(&f)).unwrap_or_default())[..] {
            [] => format!("decompiled/{f}"),
            ref lines => format!(
                "decompiled/{f}\t: empty loop body at line {}; Vineflower may have dropped its statements (a record constructor's `entry.threshold = ...`): compare with `javap -c -p`",
                lines.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
            ),
        })
        .collect()
}

/// The 1-based lines of `for`/`while` loops whose body is empty (`{ ; }`, `{ }` or `for (...);`) in decompiled Java.
fn empty_loops(java: &str) -> Vec<usize> {
    let lines: Vec<&str> = java.lines().map(str::trim).collect();
    (0..lines.len())
        .filter(|&i| {
            let l = lines[i];
            if !(l.starts_with("for (") || l.starts_with("while (")) {
                return false;
            }
            // `for (...);`: the header's own `)` right before the `;` (not `for (...) call();`)
            let mut depth = 0;
            let header_end = l.char_indices().find(|&(_, c)| {
                depth += (c == '(') as i32 - (c == ')') as i32;
                c == ')' && depth == 0
            });
            if l.ends_with("{}") || l.ends_with("{ }") || header_end.is_some_and(|(j, _)| l[j + 1..].trim() == ";") {
                return true;
            }
            l.ends_with('{') && lines[i + 1..].iter().find(|n| !n.is_empty() && **n != ";").is_some_and(|n| *n == "}")
        })
        .map(|i| i + 1)
        .collect()
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Takes out of `carried` the blocks and items horizon-port-pack declared after the models of a jar without code, with the item
/// definitions it wrote for them: nothing registers them, vanilla's items draw the models (`minecraft:item_model`).
fn undeclare(carried: &Path, jar_names: &[String], ports: &mut Vec<String>, summary: &mut String) -> Option<String> {
    let mut files = vec![];
    files_under(carried, carried, &mut files);
    let of_carry = |f: &&String| {
        let mut parts = f.split('/');
        matches!((parts.next(), parts.nth(1)), (Some("data"), Some("horizon")) | (Some("assets"), Some("items"))) && !jar_names.contains(*f)
    };
    let gone: Vec<&String> = files.iter().filter(of_carry).collect();
    let declared = gone.iter().filter(|f| f.starts_with("data/")).count();
    gone.iter().for_each(|f| drop(fs::remove_file(carried.join(f))));
    ports.retain(|p| {
        let kept = ![" block", " blocks", " item", " items"].iter().any(|end| p.ends_with(end));
        if !kept {
            *summary = summary.replace(&format!("{p}, "), "").replace(p, "no items");
        }
        kept
    });
    (declared > 0).then(|| format!("{declared} models are not items of the mod, which has no code to register one: vanilla's items draw them"))
}

/// The folders vanilla has in `assets/minecraft/`: a jar's other folders there are its own data.
const VANILLA_ASSET_DIRS: [&str; 15] = [
    "atlases", "blockstates", "equipment", "font", "items", "lang", "models", "particles", "post_effect", "shaders", "sounds", "texts", "textures", "waypoint_style", "icons",
];

/// The folders vanilla (and the loaders) read in `data/minecraft/`, 1.21's plural spellings included.
const GAME_DATA_DIRS: [&str; 58] = [
    "advancement", "advancements", "banner_pattern", "block_transformer", "cat_sound_variant", "cat_variant", "chat_type", "chicken_sound_variant", "chicken_variant",
    "context_float_provider", "context_int_provider", "cow_sound_variant", "cow_variant", "damage_type", "datapacks", "decorated_pot_pattern", "dialog", "dimension",
    "dimension_type", "enchantment", "enchantment_provider", "frog_variant", "function", "functions", "instrument", "item_modifier", "item_modifiers", "jukebox_song",
    "loot_table", "loot_tables", "painting_variant", "pig_sound_variant", "pig_variant", "predicate", "predicates", "recipe", "recipes", "structure", "structures",
    "sulfur_cube_archetype", "tags", "test_environment", "test_instance", "timeline", "trade_set", "trial_spawner", "trim_material", "trim_pattern", "villager_trade",
    "wolf_sound_variant", "wolf_variant", "world_clock", "worldgen", "zombie_nautilus_variant", "fabric", "forge", "neoforge", "horizon",
];

/// `rest` of `<root>/<ns>/<rest>` is a file the game reads nowhere, so only a mod's own reloader does: a folder vanilla does not
/// have, JSON among the sounds (`sounds/blocks/oak.json`), a model that is no block's or item's (`models/entity/m/rope.json`).
pub(crate) fn mod_read(root: &str, rest: &str) -> bool {
    let Some((top, below)) = rest.split_once('/') else { return false };
    match (root, top) {
        ("assets", "sounds") => rest.ends_with(".json"),
        ("assets", "models") => below.contains('/') && !below.starts_with("block/") && !below.starts_with("item/"),
        ("assets", _) => !VANILLA_ASSET_DIRS.contains(&top),
        _ => !GAME_DATA_DIRS.contains(&top),
    }
}

/// Moves the [`mod_read`] files of `data/minecraft/` to the mod's namespace: a native mod may hold vanilla tags there and
/// nothing else, and a merged built-in pack brings such files. PORTING.md lines, one per folder.
fn own_minecraft_data(dir: &Path, id: &str) -> Result<Vec<String>, String> {
    let root = dir.join("data/minecraft");
    let mut moved: std::collections::BTreeMap<String, usize> = Default::default();
    let mut files = vec![];
    files_under(&root, &root, &mut files);
    for f in files.iter().filter(|f| mod_read("data", f)) {
        let (from, to) = (root.join(f), dir.join("data").join(id).join(f));
        if to.exists() {
            continue;
        }
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        let mut up = from.parent();
        while let Some(d) = up.filter(|d| fs::remove_dir(d).is_ok()) {
            up = d.parent();
        }
        *moved.entry(f.split('/').next().unwrap_or("").to_owned()).or_default() += 1;
    }
    Ok(moved.into_iter().map(|(top, n)| format!("`data/minecraft/{top}/` to `data/{id}/{top}/` ({n} files): a mod's own reloader reads it, and Horizon refuses it in vanilla's namespace. Its ids are `{id}:<name>` now, not `minecraft:<name>`")).collect())
}

/// An asset namespace the carry left outside is the mod's own: no known mod (of the pack, a dependency, a library) has
/// it as its id, and it starts with the mod's id (`presencefootstepsmono`, `id + "mono"` in the Java) or the classes name it.
fn own_namespace(ns: &str, ids: &[&str], known: &BTreeSet<String>, mentioned: &BTreeSet<String>) -> bool {
    !known.contains(&ns.replace('-', "_")) && (ids.iter().any(|id| ns.starts_with(id)) || mentioned.contains(ns))
}

/// The `namespaces` a class file names: a string constant that is the namespace (`"borderless"`) or starts with `ns:`.
fn names_namespace(class: &[u8], ns: &str) -> bool {
    let mut exact = (ns.len() as u16).to_be_bytes().to_vec();
    exact.extend_from_slice(ns.as_bytes());
    let id = format!("{ns}:");
    class.windows(exact.len()).any(|w| w == exact.as_slice()) || class.windows(id.len()).any(|w| w == id.as_bytes())
}

/// The `namespaces` some class of `jar` names ([`names_namespace`]).
fn class_mentions(jar: &Path, namespaces: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    if namespaces.is_empty() {
        return Ok(found);
    }
    let mut zip = archive::open(jar)?;
    let mut budget = horizon_port_pack::entry::Budget::archive();
    for name in archive::names(&zip)?.into_iter().filter(|n| n.ends_with(".class")) {
        let Ok(bytes) = archive::read(&mut zip, &name, &mut budget, archive::MAX_JAR) else { continue };
        found.extend(namespaces.iter().filter(|ns| !found.contains(*ns) && names_namespace(&bytes, ns)).cloned().collect::<Vec<_>>());
    }
    Ok(found)
}

/// Moves back from `outside/` what the carry left there but the mod reads: its own asset namespaces (`keep`, see
/// [`own_namespace`]; another mod's compat files stay outside), and the [`mod_read`] files under `assets/minecraft/` and
/// `data/minecraft/` (`config/blockmaps/`), which go to the mod's namespace (not with `data_only`: no code reads them). Returns the namespaces and PORTING.md notes.
fn reclaim_outside(dir: &Path, outside: &mut Vec<String>, id: &str, mod_id: &str, keep: &BTreeSet<String>, data_only: bool) -> Result<(Vec<String>, Vec<String>), String> {
    let mut namespaces = std::collections::BTreeSet::new();
    let mut moved: std::collections::BTreeMap<String, usize> = Default::default();
    let mut kept = Vec::new();
    let mut empty = vec![];
    for f in std::mem::take(outside) {
        let parts: Vec<&str> = f.splitn(3, '/').collect();
        // Java too gets no tag from a file without a byte, and refuses what names the tag: one without values is what was meant.
        if let ["data", ns, rest] = parts[..]
            && !["minecraft", "c"].contains(&ns)
            && rest.starts_with("tags/")
            && fs::read(dir.join("outside").join(&f)).is_ok_and(|b| b.trim_ascii().is_empty())
            && !dir.join(&f).exists()
        {
            fs::create_dir_all(dir.join(&f).parent().unwrap()).map_err(|e| e.to_string())?;
            write(&dir.join(&f), "{\"values\": []}\n")?;
            fs::remove_file(dir.join("outside").join(&f)).map_err(|e| format!("{f}: {e}"))?;
            empty.push(format!("`{f}` is an empty file in the jar, which Java refuses with all that names the tag: carried as a tag without values"));
            continue;
        }
        let to = match parts[..] {
            [root @ ("assets" | "data"), "minecraft", rest] if !data_only && mod_read(root, rest) => format!("{root}/{id}/{rest}"),
            ["assets", ns, _]
                if keep.contains(ns)
                    && ![id, mod_id, "minecraft", "c", "horizon", "realms", "forge", "neoforge", "fabric"].contains(&ns)
                    && ns.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
                    && !ns.starts_with('.')
                    && !ns.ends_with('.') =>
            {
                namespaces.insert(ns.to_owned());
                f.clone()
            }
            _ => {
                kept.push(f);
                continue;
            }
        };
        let (from, dest) = (dir.join("outside").join(&f), dir.join(&to));
        if dest.exists() {
            kept.push(f);
            continue;
        }
        fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::rename(&from, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let mut up = from.parent();
        while let Some(d) = up.filter(|d| d.starts_with(dir.join("outside")) && fs::remove_dir(d).is_ok()) {
            up = d.parent();
        }
        let key = if to == f { format!("`{}/`", parts[..2].join("/")) } else { format!("`{1}/minecraft/{0}/` to `{1}/{id}/{0}/`", parts[2].split('/').next().unwrap_or(""), parts[0]) };
        *moved.entry(key).or_default() += 1;
    }
    *outside = kept;
    let notes = moved.into_iter().map(|(k, n)| format!("{k} ({n} files) carried from `outside/`: the mod reads it (a namespace of its own, or files vanilla does not read)")).chain(empty).collect();
    Ok((namespaces.into_iter().collect(), notes))
}

/// The [`mod_read`] text files under the mod's own asset namespaces (`assets/<ns>/config/*.json`,
/// AmbientSounds' `basic/`): what its Java reads through `ResourceManager`, embedded in `src/data.rs`.
fn read_resources(dir: &Path, own: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    for ns in own {
        let mut f = vec![];
        files_under(&dir.join("assets").join(ns), &dir.join("assets"), &mut f);
        v.extend(
            f.into_iter()
                .filter(|p| p.split_once('/').is_some_and(|(_, rest)| mod_read("assets", rest)))
                .filter(|p| [".json", ".json5", ".txt", ".properties", ".toml", ".cfg", ".csv", ".yml", ".yaml"].iter().any(|e| p.ends_with(e)))
                // include_str! takes UTF-8 text only; a file over 4 MiB is left to `host.resource`.
                .filter(|p| fs::read(dir.join("assets").join(p)).is_ok_and(|b| b.len() <= 4 << 20 && std::str::from_utf8(&b).is_ok()))
                .map(|p| format!("assets/{p}")),
        );
    }
    v.sort();
    v.dedup();
    v
}

/// The namespaces under `<dir>/data/` with files, other than `own`, vanilla's, the convention tags' and the loaders'.
fn data_namespaces(dir: &Path, own: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir.join("data"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !own.contains(&n.as_str()) && !["minecraft", "c", "horizon", "forge", "neoforge", "fabric"].contains(&n.as_str()))
        .filter(|n| n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b)))
        .filter(|n| { let mut f = vec![]; files_under(&dir.join("data").join(n), &dir.join("data"), &mut f); !f.is_empty() })
        .collect();
    v.sort();
    v
}

/// The folder id a mod converts under.
pub fn mod_id(jar: &Path) -> Result<String, String> {
    let info = jar::read(jar)?;
    carry::folder_id(&info.mod_id).ok_or_else(|| {
        format!(
            "{}: mod id {:?} is not [a-z0-9_-]{{1,64}}",
            jar.display(),
            info.mod_id
        )
    })
}

/// Converts the mod at `jar` into `<opts.out>/<mod id>/`. `source` is this mod's own source.
/// The mod's own lang, GUI sprites, sounds, fonts and particles from the jar, for what the carry did not bring.
fn complement_assets(jar: &Path, dir: &Path, own: &[String]) -> Vec<String> {
    let (Ok(mut zip), Some(names)) = (archive::open(jar), archive::open(jar).ok().and_then(|z| archive::names(&z).ok())) else {
        return vec![];
    };
    let mut budget = horizon_port_pack::entry::Budget::archive();
    let mut n = 0;
    for name in names.iter().filter(|n| !n.ends_with('/') && assetfix::complement_dirs(n, own) && archive::safe_name(n)) {
        let to = dir.join(name);
        if to.exists() {
            continue;
        }
        if let Ok(bytes) = archive::read(&mut zip, name, &mut budget, 1 << 24)
            && fs::create_dir_all(to.parent().unwrap()).is_ok()
            && fs::write(&to, bytes).is_ok()
        {
            // The carry may have left the same file aside.
            let outside = dir.join("outside");
            let _ = fs::remove_file(outside.join(name));
            let left = outside.join(name);
            left.ancestors().skip(1).take_while(|d| d.starts_with(&outside)).all(|d| fs::remove_dir(d).is_ok());
            n += 1;
        }
    }
    if n > 0 { vec![format!("{n} lang, GUI sprite, sound, font or particle files of the mod's own namespaces carried from the jar (the carry brought none)")] } else { vec![] }
}

/// Asset and data tidying after the carry: texture folders, tints, Forge markers, books, orphan models, 1.21 data.
fn tidy(dir: &Path, id: &str, own: &[String], stats: &blockfix::Stats, gui: &std::collections::BTreeSet<String>) -> Vec<String> {
    let mut out = vec![];
    let assets = dir.join("assets");
    let pack = dir.join("data").join(dir.file_name().unwrap_or_default()).join(crate::structfix::OVERRIDES).join("assets");
    out.extend(assetfix::fix_root_layout(&assets, own, gui));
    let n = assetfix::lang_aliases(dir, own);
    if n > 0 {
        out.push(format!("{n} lang keys `block.<modid>.<name>` / `item.<modid>.<name>` added from the jar's `<modid>.block.<name>` / `<modid>.item.<name>` keys"));
    }
    let foreign = assetfix::drop_foreign_loaders(&assets, own);
    if !foreign.is_empty() {
        out.push(format!("{} models name a model loader Horizon cannot run (the client logs an ERROR per model); `loader`, `type` and `connections` dropped, so they draw as plain models: {}{}", foreign.len(), foreign.iter().take(20).cloned().collect::<Vec<_>>().join(", "), if foreign.len() > 20 { format!(" and {} more", foreign.len() - 20) } else { String::new() }));
    }
    let n = assetfix::fix_texture_folders(&assets);
    if n > 0 {
        out.push(format!("{n} models: `blocks/` and `items/` texture references rewritten to `block/` and `item/`"));
    }
    let n = assetfix::fix_map_tints(&assets) + assetfix::fix_map_tints(&pack);
    if n > 0 {
        out.push(format!("{n} item definitions with the tint `minecraft:map_color`, which 26.3 refuses: its default colour in its place"));
    }
    let (n, left) = assetfix::fix_forge_markers(&assets);
    if n > 0 {
        out.push(format!("{n} Forge-marker blockstates rewritten as plain variants"));
    }
    out.extend(left.into_iter().map(|f| format!("blockstate `{f}` is a Forge marker the converter cannot rewrite (per-variant textures or submodels): rewrite it by hand")));
    out.extend(assetfix::remove_unported(dir).into_iter().map(|p| format!("`{p}` not carried (a book of Patchouli, which is not ported)")));
    let gone = assetfix::remove_orphan_models(&assets, &pack, own);
    assetfix::remove_empty_namespaces(&assets);
    if !gone.is_empty() {
        out.push(format!("{} models nothing reaches and with a missing texture or parent removed: {}", gone.len(), gone.join(", ")));
    }
    let (n, left) = datafix::fix_recipes(&dir.join("data"));
    if n > 0 {
        out.push(format!("{n} recipes: 1.21 ingredients rewritten in the 26.x format"));
    }
    out.extend(left.into_iter().map(|f| format!("recipe `{f}` holds an ingredient with no 26.x form (a tag inside a list, or a custom type): fix it by hand")));
    out.extend(datafix::fix_tags(&dir.join("data")));
    out.extend(datafix::fix_dyeable(&dir.join("data"), id));
    if stats.declared > 0 {
        out.push(format!("{} blocks with no vanilla twin declared on `minecraft:stone` with their own state properties ({} of their recipes moved back from `outside/`)", stats.declared, stats.recipes_back));
    }
    if !stats.pruned.is_empty() {
        out.push(format!("{} blocks the Java never registers left out with their files: {}", stats.pruned.len(), stats.pruned.join(", ")));
    }
    if !stats.items_only.is_empty() {
        out.push(format!("registered as items, not blocks: {}", stats.items_only.join(", ")));
    }
    out
}

/// Whether two folders are the same one (`out` given relative, the location absolute).
fn kit_same(a: &Path, b: &Path) -> bool {
    a == b || matches!((crate::kit::canon(a), crate::kit::canon(b)), (Ok(x), Ok(y)) if x == y)
}

pub fn convert(jar_in: &Path, source: Option<&Path>, opts: &Options) -> Result<Row, String> {
    let mut info = jar::read(jar_in)?;
    let stated = info.minecraft.clone();
    let declared = meta::read(jar_in).minecraft;
    // A single jar has no pack majority: its file name or version (`mod-1.21.11-2.0.jar`, `2.0+1.21.9`) says which
    // Minecraft it was built for better than its range's lower bound.
    // A data pack in a jar: its pack.mcmeta formats, not a `lowcodefml` loader range, say which Minecraft it is for.
    if let Some(v) = meta::pack_minecraft(jar_in) {
        info.minecraft = v;
    }
    let name_hint = || version_hint(&format!("{} {}", jar_in.file_name().unwrap_or_default().to_string_lossy(), info.version), &declared);
    // `"minecraft": "*"` names no version: the version Loom built it for (its or a packed jar's manifest), the dependencies'
    // build suffixes, the jar name, then the pack's majority.
    let hinted = if declared.trim() == "*" {
        meta::manifest_minecraft(jar_in).or_else(|| meta::jar_dep_minecraft(jar_in)).or_else(name_hint).or_else(|| opts.pack_minecraft.clone())
    } else {
        opts.pack_minecraft.clone().or_else(name_hint)
    };
    if let Some(v) = &hinted
        && info.minecraft != *v
        && admits(&declared, v)
    {
        info.minecraft = v.clone();
    }
    if let Some(v) = intake::Files::read(jar_in)?.release(&info.minecraft).filter(|v| admits(&declared, v)) {
        info.minecraft = v.to_owned();
    }
    let jar_has = |l: &str| {
        let names = archive::open(jar_in).ok().and_then(|z| archive::names(&z).ok()).unwrap_or_default();
        analyze::loader_metadata(l).iter().any(|m| names.iter().any(|n| n == m))
    };
    let multi_loader = ["fabric", "neoforge", "forge"].into_iter().filter(|l| jar_has(l)).count() > 1;
    if let Some(l) = &opts.pack_loader
        && *l != info.loader
        && jar_has(l)
    {
        info.loader = l.clone();
    }
    let id = mod_id(jar_in)?;
    let mut notes: Vec<String> = Vec::new();
    // Old jars name Minecraft by SRG / intermediary names: remap to Mojang names first, so the
    // scan, the report, the decompiler and the translator all see the names the API map knows.
    let mut mojang = crate::remap::mojang_named(&info.loader, &info.minecraft);
    let remapped_path;
    let mut jar = jar_in;
    if let Some(kind) = crate::remap::needed(&info.loader, &info.minecraft) {
        if opts.no_remap {
            notes.push(format!("Not remapped (`--no-remap`): the jar uses {kind:?} names for Minecraft, so API references below may be missed."));
        } else {
            let to = opts.out.join(".remapped").join(format!("{id}.jar"));
            match crate::remap::remap(jar_in, &to, kind, &info.minecraft) {
                Ok(r) => {
                    eprintln!("{id}: remapped to Mojang names -> {}", r.jar.display());
                    notes.push(format!("Remapped before everything else: {} (`{}`, local use only; Mojang's mappings stay Mojang's).", r.note, r.jar.display()));
                    remapped_path = r.jar;
                    jar = &remapped_path;
                    mojang = true;
                }
                Err(e) => {
                    eprintln!("warning ({id}): remapping failed, continuing on the original names: {e}");
                    notes.push(format!("Remapping to Mojang names FAILED ({e}); the jar was read with its original {kind:?} names."));
                }
            }
        }
    }
    let dir = opts.out.join(&id);
    let work = Scratch::new("work")?;
    // horizon-port-pack's carry reads the version again, and the jar's files as they stand: hand it the jar as the game reads it.
    let as_read = work.0.join("as-read").join(jar.file_name().unwrap_or_default());
    let mut read_notes = intake::read_as(jar, &intake::Files::read(jar)?, &as_read, &info.mod_id, &info.minecraft)?;
    if !read_notes.is_empty() || info.minecraft != stated {
        jar = &as_read;
    }
    let mut check = check::check(jar, &work.0)?;
    let meta = meta::read(jar_in);
    let jar_names = archive::names(&archive::open(jar)?)?;
    // The other mods and libraries whose namespaces are never this mod's.
    let known: BTreeSet<String> = opts
        .pack_mods
        .iter()
        .chain(&opts.depended_on)
        .chain(&info.depends)
        .map(|d| d.replace('-', "_"))
        .chain(crate::depdup::LIBRARY_ALIASES.iter().flat_map(|(lib, names)| std::iter::once(*lib).chain(names.iter().copied()).filter(|n| !n.contains('/')).map(|n| n.replace('-', "_"))))
        .collect();
    let data_only = !meta.entrypoints && !jar_names.iter().any(|name| name.ends_with(".class") || name.ends_with(".jar"));
    if let Some(again) = crate::structfix::recarry(jar, &id, &work.0, &known, data_only)? {
        check = again;
    }
    check.loader = info.loader.clone();
    if data_only {
        read_notes.extend(undeclare(&work.0.join("carry"), &jar_names, &mut check.ports, &mut check.summary));
    }
    let catalog = hooks::catalog();
    let refs = scan::scan(jar, &catalog)?;
    let mut analysis = analyze::read(jar)?;
    // Only the Mixins a config of the loader's metadata lists are applied (a multi-loader jar holds every loader's;
    // a jar may keep test or disabled ones): the rest are never routed.
    if let Some(keep) = analyze::loader_mixin_classes(jar_in, &info.loader) {
        let unlisted = analyze::drop_unlisted(&mut analysis.mixins, &keep);
        if !unlisted.is_empty() && !multi_loader {
            notes.push(format!("Mixin classes no `*.mixins.json` of the jar lists (never applied, not routed): `{}`.", unlisted.join("`, `")));
        }
    }
    if let Some((short, all)) = decompile::obfuscated(&jar_names) {
        notes.push(format!("The jar looks obfuscated (ProGuard-style short class names: {short} of {all} classes): names in decompiled code are meaningless (a, b, method_1...); it is decompiled anyway."));
    }
    let backup = prepare(&dir, opts.force)?;
    let other_loaders = if multi_loader { other_loader_packages(&jar_names, &info.loader) } else { Vec::new() };
    if !other_loaders.is_empty() {
        let text = format!("# Packages of the jar's other loaders (generated: a multi-loader jar read as {}); not translated.
{}
", info.loader, other_loaders.join("
"));
        write(&dir.join("translate-skip.txt"), &text)?;
        notes.push(format!("A multi-loader jar read as a {} mod: its other loaders' packages are left out of the translation (`translate-skip.txt`): {}.", info.loader, other_loaders.join(", ")));
    }
    let gi = opts.out.join(".gitignore");
    write(&gi, &generate::out_gitignore(&fs::read_to_string(&gi).unwrap_or_default()))?;

    let carried = work.0.join("carry");
    let mut copied = 0;
    for part in ["assets", "data"] {
        if carried.join(part).is_dir() {
            copied += decompile::copy_tree(&carried.join(part), &dir.join(part))?;
        }
    }
    // Dependency files carried along: dropped when a dependency ships the same bytes.
    let mut dep_srcs = opts.dep_sources.clone();
    dep_srcs.extend(crate::depdup::library_dirs(include_str!("../docs/porting/libraries.md")));
    let mut outside = Vec::new();
    let outside_dir = work.0.join("outside");
    if outside_dir.is_dir() {
        decompile::copy_tree(&outside_dir, &dir.join("outside"))?;
        files_under(&outside_dir, &outside_dir, &mut outside);
        outside.sort();
        // The mod's own `c:` tag files are loader convention data the game reads: keep them in `data/`.
        for f in outside.iter().filter(|f| f.starts_with("data/c/tags/")) {
            let to = dir.join(f);
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::copy(outside_dir.join(f), &to).map_err(|e| format!("{}: {e}", to.display()))?;
            copied += 1;
        }
        outside.retain(|f| !f.starts_with("data/c/tags/"));
    }
    let candidates: BTreeSet<String> = outside.iter().filter_map(|f| f.strip_prefix("assets/")?.split_once('/').map(|(ns, _)| ns.to_owned())).collect();
    let mentioned = class_mentions(jar, &candidates)?;
    let keep: BTreeSet<String> = candidates.into_iter().filter(|ns| own_namespace(ns, &[&id, &info.mod_id], &known, &mentioned)).collect();
    let quarantined = outside.len();
    let (reclaimed_ns, reclaimed) = reclaim_outside(&dir, &mut outside, &id, &info.mod_id, &keep, data_only)?;
    crate::structfix::adopt_assets(&dir, &id, if info.name.is_empty() { &id } else { &info.name }, &mut outside)?;
    copied += quarantined - outside.len();
    // Not-carried files (Patchouli books) go first, so they neither get listed nor keep a namespace alive.
    let unported: Vec<String> = assetfix::remove_unported(&dir).into_iter().map(|p| format!("`{p}` not carried (a book of Patchouli, which is not ported)")).collect();
    let dedup = crate::depdup::apply(&dir, &[id.clone(), info.mod_id.clone()], &dep_srcs);
    let mut findings = Findings {
        junk: extras::remove_junk(&dir),
        detected: match (info.minecraft.as_str(), info.loader.as_str()) {
            ("", "") => String::new(),
            (m, l) => format!(
                "Minecraft {}, loader {}",
                if m.is_empty() { "unknown" } else { m },
                if l.is_empty() { "unknown" } else { l }
            ),
        },
        ..Findings::default()
    };
    if !findings.detected.is_empty() {
        eprintln!("{}: {}", mod_id(jar)?, findings.detected);
    }
    // The carry's manifest lists the namespaces besides the id that the content uses.
    let namespaces: Vec<String> = fs::read_to_string(carried.join("horizon-mod.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("namespaces")?.as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let mut namespaces = crate::depdup::live_namespaces(&dir, namespaces.into_iter().chain(reclaimed_ns).collect());
    // Every other namespace left in `data/` is the mod's too (a data pack's `fall` under the id `mr_fall_effects`):
    // the carry already moved files of namespaces it is not to own into `outside/`.
    namespaces.extend(data_namespaces(&dir, &[&id, &info.mod_id]));
    namespaces.sort();
    namespaces.dedup();
    findings.fixes.extend(read_notes);
    findings.fixes.extend(unported);
    findings.fixes.extend(reclaimed);
    findings.dropped_processors = crate::structfix::dropped_processors(jar, &work.0);
    findings.fixes.extend(crate::depdup::notes(&dedup));
    let mut own_ns = namespaces.clone();
    own_ns.push(id.clone());
    own_ns.push(info.mod_id.clone());
    own_ns.sort();
    own_ns.dedup();
    // Packed jars with their own mod metadata (`fabric.mod.json`, `mods.toml`) are separate mods or libraries: dependencies,
    // listed in PORTING.md, never translated as this mod's code. All of them are decompiled into `decompiled/_jars/`.
    let mut nested_code = false;
    {
        let mut zip = archive::open(jar)?;
        let mut budget = horizon_port_pack::entry::Budget::archive();
        for nested in extras::nested_jars(&jar_names) {
            let bytes = archive::read(&mut zip, &nested, &mut budget, archive::MAX_JAR)?;
            let stem = nested.rsplit('/').next().unwrap_or(&nested).trim_end_matches(".jar");
            let tmp = work.0.join(format!("nested-{stem}.jar"));
            fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
            nested_code |= archive::open(&tmp).and_then(|z| archive::names(&z)).is_ok_and(|n| n.iter().any(|f| f.ends_with(".class")));
            match jar::read(&tmp) {
                Ok(i) if !i.loader.is_empty() && !i.mod_id.is_empty() => findings.nested_mods.push(format!("`{}` {} (`{nested}`)", i.mod_id, i.version)),
                _ => findings.nested.push(nested),
            }
        }
    }
    // The carry refuses a jar whose metadata names an older Minecraft: its lang and GUI sprites still belong to the port.
    findings.fixes.extend(complement_assets(jar, &dir, &own_ns));
    let mut logic = Logic::default();
    let mut java_root: Option<PathBuf> = None;
    let mut fetched = None;
    if source.is_none() && opts.fetch_source {
        let urls: Vec<String> = [&meta.sources, &meta.url, &meta.issues].into_iter().filter(|u| !u.is_empty()).cloned().collect();
        let to = dir.join("source");
        match crate::official::fetch(jar_in, &urls, &info.version, &info.minecraft, &info.license, opts.allow_licence, &to) {
            Ok(f) => {
                for w in &f.warnings {
                    eprintln!("warning ({id}): {w}");
                }
                notes.push(f.notes(&to));
                fetched = Some((to, f));
            }
            Err(e) => {
                let then = if opts.decompile { " Falling back to decompiling the jar." } else { " (add --decompile to port from the jar instead)." };
                eprintln!("warning ({id}): {e}.{then}");
                notes.push(format!("Official source not fetched: {e}.{then}"));
            }
        }
    }
    let source = source.or(fetched.as_ref().map(|(p, _)| p.as_path()));
    if let Some(source) = source {
        let root = if source.is_dir() {
            source.to_owned()
        } else {
            let to = dir.join("java-source");
            let _ = fs::remove_dir_all(&to);
            archive::unpack(source, &to)?;
            to
        };
        java_root = Some(root.clone());
        logic.from = format!("your source in `{}` (file by file)", root.display());
        logic.files = sorted_files(&root, ".java").into_iter().filter(|f| !f.ends_with("package-info.java")).collect();
        if let Some((_, f)) = &fetched {
            logic.from = format!("the official source in `source/` ({}, {}, licence {})", f.repo, f.git_ref, f.licence);
        }
    } else if opts.decompile && (!refs.classes.is_empty() || nested_code) {
        let notice = decompile::notice(&info.name, &info.license, &meta.url);
        eprintln!("NOTICE ({id}): {notice}");
        let vineflower = decompile::vineflower(opts.vineflower.as_deref())?;
        let to = dir.join("decompiled");
        let _ = fs::remove_dir_all(&to);
        // A bundle (libjf) has no classes of its own: only its packed jars are decompiled.
        if refs.classes.is_empty() {
            fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        } else {
            decompile::decompile(jar, &to, &vineflower)?;
        }
        // Mojang-named code: Parchment's parameter names and javadoc (Vineflower cannot apply them).
        let parchment = if mojang && !opts.no_parchment {
            match crate::parchment::fetch(&info.minecraft) {
                Ok((idx, note)) => Some((idx, note)),
                Err(e) => {
                    eprintln!("warning ({id}): no Parchment names: {e}");
                    notes.push(format!("Parchment names not applied: {e}"));
                    None
                }
            }
        } else {
            None
        };
        if let Some((idx, note)) = &parchment {
            let s = crate::parchment::apply_dir(idx, &to)?;
            eprintln!("{id}: {note}: {} methods, {} parameters renamed, {} javadoc blocks", s.methods, s.params, s.javadoc);
            notes.push(format!("{note}, applied to the decompiled code: {} methods, {} parameter names, {} javadoc blocks (matched by method name and parameter types; ambiguous ones left alone).", s.methods, s.params, s.javadoc));
        }
        // Jars packed inside (jar-in-jar, libraries and bundled mods) go to `_jars/<name>/` each.
        let remap = crate::remap::needed(&info.loader, &info.minecraft).filter(|_| !opts.no_remap).map(|k| (k, info.minecraft.as_str()));
        for folder in decompile::decompile_nested(jar, &to, &vineflower, remap)? {
            findings.nested_decompiled = true;
            if let Some((idx, _)) = &parchment {
                crate::parchment::apply_dir(idx, &folder)?;
            }
        }
        java_root = Some(to.clone());
        logic.from = "`decompiled/` (Vineflower output; see the notice above)".into();
        logic.files = decompiled_checklist(&to);
        logic.decompile_notice = Some(notice);
    } else if refs.classes.is_empty() {
        logic.from = "nothing: the mod has no classes, so its content is all of it".into();
    } else {
        logic.from = "your own source, which was not given (`--source <dir|zip>`); the classes are listed by name".into();
        logic.files = refs
            .classes
            .iter()
            .map(|c| format!("{}.class", c))
            .collect();
    }

    if let Some(r) = java_root.as_ref() {
        (logic.java_lines, logic.client_lines) = crate::porting::java_measure(r);
    }
    findings.java_registry = java_root.is_some();
    let (java_texts, own) = java_root.as_ref().map(|r| registry::own_then_packed(r)).unwrap_or_default();
    // The mod's own classes: a packed library's strings and config reads (skinlayers3d's sentry, trender) are not the mod's.
    let own_java = &java_texts[..own];
    findings.builtin_packs = extras::builtin_packs(&dir, &java_texts);
    findings.fixes.extend(own_minecraft_data(&dir, &id)?);
    let config_files;
    (config_files, findings.refused_configs) = extras::foreign_config_names(own_java, &id);
    if !config_files.is_empty() {
        findings.config.push(format!("`horizon-mod.toml`: `config_files` lists `{}`, so the port keeps the Java's file names. Take out what is no file of the config folder.", config_files.join("`, `")));
    }
    let replaced = crate::structfix::override_kinds(&dir, &id);
    if !replaced.is_empty() {
        findings.fixes.push(format!("files that replace vanilla's (`minecraft/`) and the mod's terrain ({}) are the data and resource pack `data/{id}/{}/`, always on and below the player's packs: `add_pack_finders` in `src/lib.rs`. Horizon refuses or ignores them in the mod's own `data/` and `assets/`", replaced.join(", "), crate::structfix::OVERRIDES));
    }
    let reg = java_root.as_ref().map(|_| registry::scan_sources(&java_texts));
    let mut stats = blockfix::prepare(&dir, &own_ns, reg.as_ref(), &mut findings.block_notes);
    let lang = Content::read(&dir, &id).lang_keys;
    findings.block_notes.extend(blocks::refine(&dir, &analysis));
    blockfix::apply(&dir, reg.as_ref(), &mut findings.block_notes, &mut stats);
    blockfix::fix_items(&dir, reg.as_ref(), &mut findings.fixes);
    findings.fixes.extend(tidy(&dir, &info.mod_id, &own_ns, &stats, &analysis.gui_textures));
    // after the passes above, which guess a template for a declared block
    let conversion = crate::blockconv::find(own_java);
    if let Some(c) = &conversion {
        c.write_data(&dir, &id)?;
        findings.fixes.push(format!("`{id}:minecraft/{0}` in place of `minecraft:{0}` (`BlockConversionHandler`): its data files and `src/block_conversion.rs` are generated; its block entity, menu and renderer are not", c.block));
    }
    let gone = crate::scenario::missing_in_the_original(&dir, jar)?;
    let list = dir.join(crate::scenario::KNOWN_MISSING);
    if !gone.is_empty() && !list.exists() {
        let lines: String = gone.iter().map(|f| format!("{f}: the original jar lacks it too\n")).collect();
        write(&list, &format!("# What the mod's assets name and lack on purpose: `<path or lang key>: <reason>` a line. `verify` does not report it.\n{lines}"))?;
        findings.fixes.push(format!("{} models or textures the mod's assets name are not in the original jar either: `{}` lists them, and `verify` does not report them", gone.len(), crate::scenario::KNOWN_MISSING));
    }
    findings.tab = extras::creative_tab(&dir, &id, &info.name, &lang, &analysis, own_java);
    findings.menus = extras::menus(&dir, &id, &analysis);
    // An addon does not own its parent's recipe types: it keeps those recipes as data, the parent registers the types.
    let type_owners = extras::recipe_type_owners(&own_ns, &info.depends, &id);
    let (own_types, foreign_types) = extras::recipe_types(&dir, &type_owners);
    findings.recipe_own = own_types;
    findings.recipe_foreign = foreign_types;
    findings.recipe_classes = analysis.recipe_classes.iter().cloned().collect();
    findings.conv_tags = extras::convention_tags(&dir);
    findings.light_values = analysis.light_values.iter().copied().collect();
    let (overrides, mixins, mut extra_stubs) = extras::behaviour(&analysis, &info.minecraft);
    findings.overrides = overrides;
    findings.mixins = mixins;
    for c in &analysis.menus {
        for h in ["menu_still_valid", "menu_slot_rules"] {
            extra_stubs.entry(h.into()).or_default().push(format!("menu `{c}`"));
        }
    }
    let client_config_read = extras::client_config_read(own_java).map(|why| extra_stubs.entry("client_tick_pre".into()).or_default().push(why)).is_some();
    let content = Content::read(&dir, &id);
    // A pure library: code, no blocks or items, and another mod of the input needs it, or its metadata or name says so.
    let library = opts.library
        || ((opts.depended_on.contains(&id) || meta.library || library_named(&id, &info.name))
            && content.blocks.is_empty()
            && content.items.is_empty()
            && !refs.classes.is_empty());
    // Only a file the Java registers: one it names, or the default name of a mod (not a library) that registers a config.
    let registers = !analysis.config_files.is_empty() || (analysis.config_registered && !library);
    if !analysis.config_classes.is_empty() && !registers {
        notes.push("The Java builds config specs but registers no config file of its own (a config API for its dependents, or nothing registered): no `src/config.rs` skeleton.".into());
    }
    let mut config = (!analysis.config_classes.is_empty() && registers).then(|| generate::ConfigSkeleton {
        file: analysis
            .config_files
            .iter()
            .next()
            .cloned()
            .unwrap_or_else(|| format!("{}-common.toml", info.mod_id)),
        kind: match analysis.config_kinds.iter().next().map(String::as_str) {
            Some("CLIENT") => "Client",
            Some("SERVER") => "Server",
            Some("STARTUP") => "Startup",
            _ => "Common",
        }
        .into(),
        options: extras::config_options(&info.mod_id, &lang),
    });

    // Dependencies with a ported library crate: path dependencies, not re-ports.
    let mut ported = crate::depdup::ported_libraries(include_str!("../docs/porting/libraries.md"));
    // A library packed in the jar that has a crate in the output folder (`input::with_packed` converts it first).
    let packed: Vec<String> = extras::packed_libraries(jar, &work.0.join("packed"))?.into_iter().map(|p| p.0).collect();
    for p in packed.iter().filter(|p| opts.out.join(p).join("horizon-mod.toml").is_file()) {
        if !ported.iter().any(|(l, _)| l == p) {
            ported.push((p.clone(), opts.out.join(p)));
        }
    }
    // Named by any alias (`cloth-config2`), recommended, or only imported (`me.shedaniel.autoconfig`): `depdup::LIBRARY_ALIASES`.
    let named: std::collections::BTreeSet<String> = info.depends.iter().chain(&meta.recommends).map(|d| crate::depdup::library_id(d)).chain(refs.libraries.iter().cloned()).chain(packed).collect();
    let libraries = named
        .iter()
        .filter(|d| **d != id)
        .filter_map(|d| ported.iter().find(|(l, _)| l == d))
        .map(|(l, at)| {
            let sibling = at.parent().zip(dir.parent()).is_some_and(|(a, b)| kit_same(a, b));
            let path = if sibling { format!("../{}", at.file_name().unwrap_or_default().to_string_lossy()) } else { at.to_string_lossy().replace('\\', "/") };
            let package = fs::read_to_string(at.join("Cargo.toml")).ok().and_then(|t| t.parse::<toml::Table>().ok()).and_then(|t| t.get("package")?.get("name")?.as_str().map(str::to_owned)).unwrap_or(format!("mod-{l}"));
            // Only recommended or suggested (seamlesssleep's yacl), never required: an optional dependency, its code behind `if_installed!`.
            let required = info.depends.iter().any(|d| crate::depdup::library_id(d) == *l);
            let optional = !required && meta.recommends.iter().any(|d| crate::depdup::library_id(d) == *l);
            (l.clone(), path, package, optional)
        })
        .collect::<Vec<(String, String, String, bool)>>();
    // The config classes as Rust: live code only when the crate always has the library it uses.
    let config_src = crate::translate::config_src::config_src(own_java, config.as_ref().map_or("Common", |c| c.kind.as_str()), |l| libraries.iter().any(|x| x.0 == l && !x.3));
    if let Some(c) = config.as_mut().filter(|_| !config_src.options.is_empty()) {
        c.options.clone_from(&config_src.options);
    }
    if let Some(c) = &config {
        findings.config.push(format!(
            "`src/config.rs`: skeleton for `{}` ({} config, kind from the class constants; {} options). Register it with the commented `register_configs` stub; parse with `toml` / `serde_json` (add them to Cargo.toml).",
            c.file,
            c.kind,
            c.options.len()
        ));
    }
    if !config_src.code.is_empty() {
        findings.config.push("`src/config.rs` has the Java's config classes as Rust (keys, defaults, ranges, comments): check each `TODO(port)` in it.".into());
    }
    // before the jar's packs join the mod's assets: those the game reads
    let data_files = if java_texts.iter().any(|t| t.contains("ResourceManager") || t.contains("getResource(")) { read_resources(&dir, &own_ns) } else { vec![] };
    let (mut packs, lines) = extras::jar_packs(jar, &dir, &id, &java_texts)?;
    findings.builtin_packs.extend(lines);
    let overrides = format!("data/{id}/{}", crate::structfix::OVERRIDES);
    let kinds: Vec<&str> = [("data", "ServerData"), ("assets", "ClientResources")].into_iter().filter(|(top, _)| dir.join(&overrides).join(top).is_dir()).map(|x| x.1).collect();
    if !kinds.is_empty() {
        let title = format!("Text::literal({})", generate::quote(if info.name.is_empty() { &id } else { &info.name }));
        packs.insert(0, extras::Pack { path: overrides, kinds, title, on: true });
    }
    let mut plan = Plan {
        libraries,
        config_files,
        horizon_rev: String::new(),
        library,
        client_only: meta.client_only && !dir.join("data").is_dir(),
        recipe_types: findings.recipe_own.keys().cloned().collect(),
        config,
        config_src: config_src.code,
        extra_stubs,
        id: id.clone(),
        name: info.name.clone(),
        // A data pack states no version; Horizon's manifest needs one.
        version: if info.version.is_empty() {
            "0.0.0".into()
        } else {
            info.version.clone()
        },
        loader: check.loader.clone(),
        minecraft: meta.minecraft.clone(),
        license: info.license.clone(),
        description: meta.description.clone(),
        authors: meta.authors.clone(),
        url: meta.url.clone(),
        issues: meta.issues.clone(),
        original_id: info.mod_id.clone(),
        namespaces,
        content,
        neoforge: refs
            .neoforge
            .iter()
            .map(|n| (n.clone(), hooks::answer(&catalog, n)))
            .collect(),
        fabric: refs
            .fabric
            .iter()
            // `Class` alone adds nothing when one of its callbacks (`Class.Callback`) is referenced too.
            .filter(|c| !refs.fabric.iter().any(|o| o.starts_with(&format!("{c}."))))
            .map(|c| (c.clone(), hooks::fabric(c)))
            .collect(),
        client_config_read,
        main_config_read: extras::main_config_read(own_java),
        conversion,
        packs,
        entity_types: reg.as_ref().map(|r| registry::entity_types(own_java, r)).unwrap_or_default(),
        data_files,
    };

    let settings = crate::settings::Settings::resolve(&dir, &Default::default());
    let horizon = settings.horizon();
    // Against a local checkout the crate pins that checkout's commit, not the porter's compiled-in one.
    if let crate::kit::Horizon::Path(src) = &horizon {
        plan.horizon_rev = generate::checkout_rev(src).unwrap_or_default();
    }
    logic.notes = notes;
    write(&dir.join("Cargo.toml"), &generate::cargo_toml(&plan))?;
    let manifest = generate::manifest(&plan);
    horizon_mod_package::manifest::Manifest::parse(&manifest)
        .map_err(|e| format!("generated manifest: {e}"))?;
    write(&dir.join("horizon-mod.toml"), &manifest)?;
    write(&dir.join("src/lib.rs"), &generate::lib_rs(&plan))?;
    if plan.has_content() {
        write(&dir.join("src/content.rs"), &generate::content_rs(&plan))?;
    }
    if generate::has_java_compat(&plan) {
        write(&dir.join("src/java_compat.rs"), generate::JAVA_COMPAT)?;
    }
    if let Some(c) = &plan.conversion {
        write(&dir.join("src/block_conversion.rs"), &c.rust(&id))?;
    }
    if !plan.data_files.is_empty() {
        write(&dir.join("src/data.rs"), &generate::data_rs(&plan))?;
    }
    if plan.config.is_some() || !plan.config_src.is_empty() {
        let toml = plan.config.as_ref().map_or(String::new(), |c| format!("pub const DEFAULT_TOML: &str = {};\n", generate::quote(&c.toml())));
        write(&dir.join("src/config.rs"), &format!("//! The original's config (generated by horizon-mod-porter).\n#![allow(dead_code)]\n{toml}{}", plan.config_src))?;
    }
    write(&dir.join(".gitignore"), generate::gitignore())?;
    let packs = [dir.join("data"), dir.join(format!("data/{id}/{}/data", crate::structfix::OVERRIDES))];
    let worldgen = if data_only { crate::scenario::worldgen(&packs) } else { None };
    let first = match worldgen {
        Some(text) => Some(("worldgen", text)),
        None => meta.client_only.then(|| ("boot", generate::BOOT_SERVER.to_owned())),
    };
    if let Some((name, text)) = first {
        let path = dir.join(format!("scenarios/{name}.server"));
        if !path.exists() {
            fs::create_dir_all(dir.join("scenarios")).map_err(|e| e.to_string())?;
            fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    // Against a local Horizon checkout the crate itself builds against it too (not just the runner).
    if let crate::kit::Horizon::Path(src) = &horizon {
        fs::create_dir_all(dir.join(".cargo")).map_err(|e| e.to_string())?;
        let target = std::path::absolute(&settings.target_dir).unwrap_or_else(|_| settings.target_dir.clone());
        write(&dir.join(".cargo/config.toml"), &generate::cargo_patch_config(src, &target))?;
    }
    crate::kit::write_runner(&dir, &id, &plan.version, &horizon)?;
    outside.clear();
    files_under(&dir.join("outside"), &dir.join("outside"), &mut outside);
    outside.sort();
    outside.retain(|f| !f.starts_with("data/c/tags/"));
    write(
        &dir.join("PORTING.md"),
        &porting::porting_md(&plan, &check, &logic, &outside, &findings),
    )?;
    let covered = plan
        .neoforge
        .values()
        .filter(|a| !matches!(a.coverage, "missing" | "no hook"))
        .count()
        + plan.fabric.values().filter(|(h, other)| !h.is_empty() || !other.is_empty()).count();
    // An unstamped src/ that was this output plus an untouched-looking translation keeps its src/ported/ in place.
    if let Some(b) = backup.as_deref().filter(|b| b.is_dir()) {
        crate::translate::adopt_translation(&dir, b)?;
    }
    drop_same_backups(&dir);
    if let Some(b) = backup.filter(|b| b.is_dir()) {
        eprintln!("kept the previous src/ as {} (it differs from the new output)", b.display());
    }
    stamp_src(&dir)?;
    Ok(Row {
        id,
        version: plan.version.clone(),
        // entrypoints, Mixins or a packed jar of classes run code even when the own classes only register things
        code: check.code.behaviour() || !refs.neoforge.is_empty() || !refs.fabric.is_empty() || meta.entrypoints || !findings.mixins.is_empty() || nested_code,
        carried: copied,
        apis: plan.neoforge.len() + plan.fabric.len(),
        covered,
        layer: 0,
        java_lines: logic.java_lines,
    })
}

#[cfg(test)]
mod src_stamp_tests {
    use super::*;

    #[test]
    fn the_checklist_leaves_the_packed_jars_out() {
        let t = Scratch::new("checklist").unwrap();
        for f in ["a/B.java", "_jars/lib/x/Y.java", "a/c.txt", "a/package-info.java", "a/kotlin_shaded/K.java", "a/ktoml_shaded/T.java", "kotlin/Unit.java"] {
            fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            fs::write(t.0.join(f), "x\n").unwrap();
        }
        assert_eq!(decompiled_checklist(&t.0), ["decompiled/a/B.java"]);
        assert_eq!(crate::porting::java_measure(&t.0).0, 1, "shaded Kotlin and ktoml are not the mod's size");
    }

    #[test]
    fn empty_loop_bodies_are_flagged() {
        let java = "for (Entry e : entries) {\n   ;\n}\nwhile (it.hasNext()) {\n   x();\n}\nfor (int i = 0; i < n; i++) {\n}\nwhile (++i < n);\nfor (A a : as) a.run();\n";
        assert_eq!(empty_loops(java), [1, 7, 9]);
        let t = Scratch::new("emptyloop").unwrap();
        fs::write(t.0.join("W.java"), java).unwrap();
        let v = decompiled_checklist(&t.0);
        assert!(v[0].starts_with("decompiled/W.java\t: empty loop body at line 1, 7, 9;") && v[0].contains("javap -c"), "{v:?}");
    }

    #[test]
    fn library_names_are_recognised() {
        assert!(library_named("puzzleslib", "Puzzles Lib") && library_named("x", "Cloth Config API") && library_named("jamlib", "JamLib"));
        assert!(!library_named("collective", "Collective") && !library_named("glib_glow", "Glowing Blocks"));
    }

    #[test]
    fn force_keeps_a_backup_only_of_an_edited_src() {
        let dir = std::env::temp_dir().join(format!("porter-stamp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "generated").unwrap();
        stamp_src(&dir).unwrap();
        prepare(&dir, true).unwrap();
        assert!(!dir.join("src.orig-1").exists(), "an untouched src/ needs no backup");
        fs::write(dir.join("src/lib.rs"), "generated").unwrap();
        stamp_src(&dir).unwrap();
        fs::write(dir.join("src/lib.rs"), "edited").unwrap();
        prepare(&dir, true).unwrap();
        assert!(dir.join("src.orig-1/lib.rs").exists());
        // a backup no edit survived in (the user undid it, or a crate older than the stamp) is dropped
        fs::write(dir.join("src/lib.rs"), "edited").unwrap();
        fs::create_dir_all(dir.join("src/ported.orig-1")).unwrap();
        fs::create_dir_all(dir.join("src/ported")).unwrap();
        fs::write(dir.join("src/ported.orig-1/a.rs"), "x").unwrap();
        fs::write(dir.join("src/ported/a.rs"), "x").unwrap();
        fs::create_dir_all(dir.join("src.orig-2/ported")).unwrap();
        fs::write(dir.join("src.orig-2/lib.rs"), "edited").unwrap();
        fs::write(dir.join("src.orig-2/ported/a.rs"), "x").unwrap();
        assert_eq!(drop_same_backups(&dir).len(), 2);
        assert!(!dir.join("src/ported.orig-1").exists() && !dir.join("src.orig-2").exists());
        assert!(dir.join("src.orig-1/lib.rs").exists(), "an edited backup stays");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unstamped_src_written_in_one_run_needs_no_backup() {
        let t = Scratch::new("unstamped").unwrap();
        let dir = t.0.join("m");
        let write_src = || {
            fs::create_dir_all(dir.join("src/ported")).unwrap();
            fs::write(dir.join("src/lib.rs"), "old generator").unwrap();
            fs::write(dir.join("src/ported/a.rs"), "x").unwrap();
        };
        write_src();
        prepare(&dir, true).unwrap();
        assert!(!dir.join("src.orig-1").exists(), "converted by an older porter, untouched");
        write_src();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        fs::File::options().write(true).open(dir.join("src/lib.rs")).unwrap().set_modified(later).unwrap();
        prepare(&dir, true).unwrap();
        assert!(dir.join("src.orig-1/lib.rs").exists(), "edited an hour later: kept");
        write_src();
        fs::write(dir.join("REPORT.md"), "ported").unwrap();
        prepare(&dir, true).unwrap();
        assert!(dir.join("src.orig-2/lib.rs").exists(), "a port happened: kept");
    }
}

#[cfg(test)]
mod pack_version_tests {
    use std::io::Write;

    #[test]
    fn a_data_pack_jar_is_read_by_its_pack_formats_not_its_lowcodefml_range() {
        let t = super::Scratch::new("packver").unwrap();
        let jar = t.0.join("fall.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        for (n, b) in [
            ("META-INF/mods.toml", "modLoader = 'lowcodefml'\nloaderVersion = '[40,)'\nlicense = 'MIT'\nmods = [{ modId = 'mr_fall', version = '1.0' }]\n"),
            ("META-INF/neoforge.mods.toml", "modLoader = 'javafml'\nloaderVersion = '[1,)'\nlicense = 'MIT'\nmods = [{ modId = 'mr_fall', version = '1.0' }]\n"),
            ("pack.mcmeta", r#"{"pack":{"description":"d","min_format":48,"max_format":107}}"#),
            ("data/fall/function/load.mcfunction", "say hi\n"),
        ] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let mc = crate::meta::pack_minecraft(&jar).unwrap();
        assert_eq!(mc, "1.21");
        let copy = t.0.join("copy.jar");
        crate::intake::read_as(&jar, &crate::intake::Files::read(&jar).unwrap(), &copy, "mr_fall", &mc).unwrap();
        assert_eq!(horizon_port_pack::jar::read(&copy).unwrap().minecraft, "1.21");
        let mut zc = crate::archive::open(&copy).unwrap();
        assert!(crate::archive::read(&mut zc, "data/fall/function/load.mcfunction", &mut horizon_port_pack::entry::Budget::archive(), 1 << 20).is_ok());
    }
}

#[cfg(test)]
mod namespace_tests {
    #[test]
    fn every_other_data_namespace_is_claimed() {
        let t = super::Scratch::new("datans").unwrap();
        for f in ["data/fall/function/a.mcfunction", "data/minecraft/tags/function/load.json", "data/c/tags/item/x.json", "data/mr_fall/x.json"] {
            std::fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join(f), "x").unwrap();
        }
        std::fs::create_dir_all(t.0.join("data/empty")).unwrap();
        assert_eq!(super::data_namespaces(&t.0, &["mr_fall"]), ["fall"]);
    }

    #[test]
    fn own_asset_namespaces_and_non_vanilla_minecraft_folders_leave_outside() {
        let t = super::Scratch::new("reclaim").unwrap();
        let mut outside: Vec<String> = ["assets/pfmono/sounds/a.ogg", "assets/minecraft/config/blockmaps/entity/cow.json", "assets/minecraft/textures/x.png", "assets/othermod/lang/en_us.json", "data/other/recipe/r.json", "assets/minecraft/sounds/groups/wood.json", "assets/minecraft/sounds/dig.ogg", "assets/minecraft/models/entity/pf/rope.json", "assets/minecraft/models/block/x.json", "data/minecraft/pf/kind/y.json", "data/minecraft/recipe/z.json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        for f in &outside {
            std::fs::create_dir_all(t.0.join("outside").join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join("outside").join(f), "x").unwrap();
        }
        let known: std::collections::BTreeSet<String> = ["othermod".to_owned()].into();
        let keep: std::collections::BTreeSet<String> =
            ["pfmono", "othermod", "stranger"].iter().filter(|ns| super::own_namespace(ns, &["pf"], &known, &Default::default())).map(|s| s.to_string()).collect();
        assert_eq!(keep, ["pfmono".to_owned()].into(), "othermod is a known mod's, stranger is not named");
        assert!(super::own_namespace("stranger", &["pf"], &known, &["stranger".to_owned()].into()), "a namespace the classes name is the mod's");
        let (ns, notes) = super::reclaim_outside(&t.0, &mut outside, "pf", "pf", &keep, false).unwrap();
        assert_eq!(ns, ["pfmono"]);
        assert_eq!(
            outside,
            ["assets/minecraft/textures/x.png", "assets/othermod/lang/en_us.json", "data/other/recipe/r.json", "assets/minecraft/sounds/dig.ogg", "assets/minecraft/models/block/x.json", "data/minecraft/recipe/z.json"]
        );
        for f in ["assets/pf/sounds/groups/wood.json", "assets/pf/models/entity/pf/rope.json", "data/pf/pf/kind/y.json"] {
            assert!(t.0.join(f).is_file(), "{f}: a file only the mod's own reloader reads");
        }
        assert!(t.0.join("outside/assets/othermod/lang/en_us.json").is_file());
        assert!(t.0.join("assets/pfmono/sounds/a.ogg").is_file() && t.0.join("assets/pf/config/blockmaps/entity/cow.json").is_file());
        assert!(!t.0.join("outside/assets/pfmono").exists() && !t.0.join("outside/assets/minecraft/config").exists());
        assert_eq!(notes.len(), 5, "{notes:?}");
    }

    #[test]
    fn an_empty_tag_file_becomes_a_tag_without_values() {
        let t = super::Scratch::new("emptytag").unwrap();
        let mut outside = vec!["data/fall/tags/block/none.json".to_owned(), "data/fall/tags/block/bad.json".to_owned(), "data/minecraft/tags/block/x.json".to_owned()];
        for (f, text) in outside.iter().zip(["", "{", ""]) {
            std::fs::create_dir_all(t.0.join("outside").join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join("outside").join(f), text).unwrap();
        }
        let (_, notes) = super::reclaim_outside(&t.0, &mut outside, "m", "m", &Default::default(), true).unwrap();
        let tag: serde_json::Value = serde_json::from_slice(&std::fs::read(t.0.join("data/fall/tags/block/none.json")).unwrap()).unwrap();
        assert_eq!(tag, serde_json::json!({"values": []}));
        assert_eq!(outside, ["data/fall/tags/block/bad.json", "data/minecraft/tags/block/x.json"]);
        assert!(notes.len() == 1 && !t.0.join("outside/data/fall/tags/block/none.json").exists(), "{notes:?}");
    }

    #[test]
    fn a_mod_without_code_declares_no_items() {
        let t = super::Scratch::new("undeclare").unwrap();
        let files = ["data/pf/horizon/item/hat.json", "assets/pf/items/hat.json", "assets/pf/items/cap.json", "assets/pf/models/item/hat.json", "data/pf/recipe/items/a.json"];
        for f in files {
            std::fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join(f), "{}").unwrap();
        }
        let (mut ports, mut summary) = (vec!["1 item".to_owned(), "2 recipes".to_owned()], "1 item, 2 recipes port.".to_owned());
        let note = super::undeclare(&t.0, &files[2..].iter().map(|f| f.to_string()).collect::<Vec<_>>(), &mut ports, &mut summary);
        assert!(note.unwrap().starts_with("1 models"));
        assert_eq!(files.map(|f| t.0.join(f).exists()), [false, false, true, true, true]);
        assert_eq!((ports, summary.as_str()), (vec!["2 recipes".to_owned()], "2 recipes port."));
    }

    #[test]
    fn a_merged_packs_own_data_leaves_the_minecraft_namespace() {
        let t = super::Scratch::new("ownmc").unwrap();
        for f in ["data/minecraft/pf/provider/box.json", "data/minecraft/tags/item/a.json"] {
            std::fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join(f), "{}").unwrap();
        }
        let notes = super::own_minecraft_data(&t.0, "addon").unwrap();
        assert!(notes.len() == 1 && notes[0].starts_with("`data/minecraft/pf/` to `data/addon/pf/` (1 files)"), "{notes:?}");
        assert!(t.0.join("data/addon/pf/provider/box.json").is_file() && t.0.join("data/minecraft/tags/item/a.json").is_file());
        assert!(!t.0.join("data/minecraft/pf").exists());
    }

    #[test]
    fn a_class_names_a_namespace_by_constant_or_id() {
        assert!(super::names_namespace(b"\x01\x00\x0aborderless\x01", "borderless"));
        assert!(super::names_namespace(b"\x00\x10borderless:icon", "borderless"));
        assert!(!super::names_namespace(b"\x00\x0eborderlesswind", "borderless"));
    }

    #[test]
    fn resources_outside_vanilla_folders_are_read_ones() {
        let t = super::Scratch::new("readres").unwrap();
        for f in ["assets/pf/config/blockmap.json", "assets/pf/lang/en_us.json", "assets/pf/sounds.json", "assets/pf/config/x.ogg", "assets/other/config/y.json"] {
            std::fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            std::fs::write(t.0.join(f), "{}").unwrap();
        }
        assert_eq!(super::read_resources(&t.0, &["pf".into()]), ["assets/pf/config/blockmap.json"]);
    }
}

#[cfg(test)]
mod admits_tests {
    use super::{admits, other_loader_packages, version_hint};

    #[test]
    fn a_single_jar_takes_the_version_its_name_or_version_names() {
        assert_eq!(version_hint("noanimaltemptdelay-1.21.11-1.2.jar 1.2", ">=1.21.9 <1.22").as_deref(), Some("1.21.11"));
        assert_eq!(version_hint("mod.jar 3.0.1+1.21.9", ">=1.20.5 <1.22").as_deref(), Some("1.21.9"));
        assert_eq!(version_hint("mod-1.20.1.jar", ">=1.21"), None, "a name outside the range is ignored");
        assert_eq!(version_hint("mod.jar 2.1", "~1.21"), None);
    }

    #[test]
    fn other_loaders_packages_are_found() {
        let names: Vec<String> = [
            "a/m/ModFabric.class",
            "a/m_common_fabric/mixin/G.class",
            "a/m_common_forge/mixin/G.class",
            "a/m_common_neoforge/util/R.class",
            "a/lib/neoforge/services/H.class",
            "a/lib/neoforge/services/deep/I.class",
            "a/lib/fabric/services/H.class",
        ]
        .map(String::from)
        .into();
        assert_eq!(other_loader_packages(&names, "fabric"), ["a.lib.neoforge", "a.m_common_forge", "a.m_common_neoforge"]);
        assert_eq!(other_loader_packages(&names, "neoforge"), ["a.lib.fabric", "a.m_common_fabric", "a.m_common_forge"]);
    }

    #[test]
    fn declared_ranges_admit_the_pack_version() {
        for d in ["", "*", ">=1.21.6", "~1.21", "~1.21.11", "1.21.x", ">=1.21.9 <1.22", "[1.21.11,1.22)", "[1.21.11,26.3]", ">=1.21.11- <1.21.12-", "=1.21.11"] {
            assert!(admits(d, "1.21.11"), "{d}");
        }
        for d in ["1.21.10", "=1.21.9", "<1.21.11", "[1.20,1.21)", "~1.20", "1.20.x"] {
            assert!(!admits(d, "1.21.11"), "{d}");
        }
    }
}

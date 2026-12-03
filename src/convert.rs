//! One mod (a jar, a jar renamed to .zip, or a data/resource pack zip) into one crate.
use crate::{
    archive, decompile,
    generate::{self, Content, Plan},
    hooks, meta,
    porting::{self, Logic, Row},
    scan,
};
use horizon_port_pack::{carry, check, jar};
use std::{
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
fn prepare(dir: &Path, force: bool) -> Result<(), String> {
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
        if src.exists() {
            let backup = (1..)
                .map(|n| dir.join(format!("src.orig-{n}")))
                .find(|p| !p.exists())
                .unwrap();
            fs::rename(&src, &backup).map_err(|e| format!("{}: {e}", src.display()))?;
            eprintln!("kept the previous src/ as {}", backup.display());
        }
    }
    fs::create_dir_all(dir.join("src")).map_err(|e| format!("{}: {e}", dir.display()))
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

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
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
pub fn convert(jar: &Path, source: Option<&Path>, opts: &Options) -> Result<Row, String> {
    let info = jar::read(jar)?;
    let id = mod_id(jar)?;
    let dir = opts.out.join(&id);
    let work = Scratch::new("work")?;
    let check = check::check(jar, &work.0)?;
    let meta = meta::read(jar);
    let catalog = hooks::catalog();
    let refs = scan::scan(jar, &catalog)?;
    prepare(&dir, opts.force)?;

    let carried = work.0.join("carry");
    let mut copied = 0;
    for part in ["assets", "data"] {
        if carried.join(part).is_dir() {
            copied += decompile::copy_tree(&carried.join(part), &dir.join(part))?;
        }
    }
    let mut outside = Vec::new();
    let outside_dir = work.0.join("outside");
    if outside_dir.is_dir() {
        decompile::copy_tree(&outside_dir, &dir.join("outside"))?;
        files_under(&outside_dir, &outside_dir, &mut outside);
    }
    // The carry's manifest lists the namespaces besides the id that the content uses.
    let namespaces = fs::read_to_string(carried.join("horizon-mod.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("namespaces")?.as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let plan = Plan {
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
        content: Content::read(&dir, &id),
        neoforge: refs
            .neoforge
            .iter()
            .map(|n| (n.clone(), hooks::answer(&catalog, n)))
            .collect(),
        fabric: refs
            .fabric
            .iter()
            .map(|c| (c.clone(), hooks::fabric(c)))
            .collect(),
    };

    let mut logic = Logic::default();
    if let Some(source) = source {
        let root = if source.is_dir() {
            source.to_owned()
        } else {
            let to = dir.join("java-source");
            let _ = fs::remove_dir_all(&to);
            archive::unpack(source, &to)?;
            to
        };
        logic.from = format!("your source in `{}` (file by file)", root.display());
        logic.files = sorted_files(&root, ".java");
    } else if opts.decompile && !refs.classes.is_empty() {
        let notice = decompile::notice(&plan.name, &plan.license, &plan.url);
        eprintln!("NOTICE ({id}): {notice}");
        let vineflower = decompile::vineflower(opts.vineflower.as_deref())?;
        let to = dir.join("decompiled");
        let _ = fs::remove_dir_all(&to);
        decompile::decompile(jar, &to, &vineflower)?;
        logic.from = "`decompiled/` (Vineflower output; see the notice above)".into();
        logic.files = sorted_files(&to, ".java")
            .into_iter()
            .map(|f| format!("decompiled/{f}"))
            .collect();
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

    write(&dir.join("Cargo.toml"), &generate::cargo_toml(&plan))?;
    let manifest = generate::manifest(&plan);
    horizon_mod_package::manifest::Manifest::parse(&manifest)
        .map_err(|e| format!("generated manifest: {e}"))?;
    write(&dir.join("horizon-mod.toml"), &manifest)?;
    write(&dir.join("src/lib.rs"), &generate::lib_rs(&plan))?;
    write(&dir.join("src/content.rs"), &generate::content_rs(&plan))?;
    write(&dir.join(".gitignore"), generate::gitignore())?;
    write(
        &dir.join("PORTING.md"),
        &porting::porting_md(&plan, &check, &logic, &outside),
    )?;
    let covered = plan
        .neoforge
        .values()
        .filter(|a| !matches!(a.coverage, "missing" | "no hook"))
        .count()
        + plan.fabric.values().filter(|h| !h.is_empty()).count();
    Ok(Row {
        id,
        version: plan.version.clone(),
        code: check.code.behaviour() || !refs.neoforge.is_empty() || !refs.fabric.is_empty(),
        carried: copied,
        apis: plan.neoforge.len() + plan.fabric.len(),
        covered,
        layer: 0,
    })
}

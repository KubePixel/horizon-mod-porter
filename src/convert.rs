//! One mod (a jar, a jar renamed to .zip, or a data/resource pack zip) into one crate.
use crate::{
    analyze, archive, blocks, decompile, extras,
    generate::{self, Content, Plan},
    hooks, meta,
    porting::{self, Findings, Logic, Row},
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
    /// Download the mod's official source (GitHub, open licence) and use it as `--source`.
    pub fetch_source: bool,
    /// With `fetch_source`: accept a licence that is unknown or custom (never All Rights Reserved).
    pub allow_licence: bool,
    /// Do not apply Parchment names and javadoc to decompiled code.
    pub no_parchment: bool,
    /// Do not remap SRG / intermediary jars to Mojang names.
    pub no_remap: bool,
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
pub fn convert(jar_in: &Path, source: Option<&Path>, opts: &Options) -> Result<Row, String> {
    let info = jar::read(jar_in)?;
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
    let check = check::check(jar, &work.0)?;
    let meta = meta::read(jar);
    let catalog = hooks::catalog();
    let refs = scan::scan(jar, &catalog)?;
    let analysis = analyze::read(jar)?;
    let jar_names = archive::names(&archive::open(jar)?)?;
    if let Some((short, all)) = decompile::obfuscated(&jar_names) {
        notes.push(format!("The jar looks obfuscated (ProGuard-style short class names: {short} of {all} classes): names in decompiled code are meaningless (a, b, method_1...); it is decompiled anyway."));
    }
    prepare(&dir, opts.force)?;
    let gi = opts.out.join(".gitignore");
    write(&gi, &generate::out_gitignore(&fs::read_to_string(&gi).unwrap_or_default()))?;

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

    let lang = Content::read(&dir, &id).lang_keys;
    findings.block_notes = blocks::refine(&dir, &analysis);
    findings.tab = extras::creative_tab(&dir, &id, &info.name, &lang, &analysis);
    findings.menus = extras::menus(&dir, &id, &analysis);
    let mut own_ns = namespaces.clone();
    own_ns.push(id.clone());
    own_ns.push(info.mod_id.clone());
    let (own_types, foreign_types) = extras::recipe_types(&dir, &own_ns);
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
    let config = (!analysis.config_classes.is_empty()).then(|| generate::ConfigSkeleton {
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
    findings.config = config.as_ref().map(|c| {
        format!(
            "`src/config.rs`: skeleton for `{}` ({} config, kind from the class constants; {} option names from lang keys). Register it with the commented `register_configs` stub; parse with `toml` / `serde_json` (add them to Cargo.toml).",
            c.file,
            c.kind,
            c.options.len()
        )
    });
    findings.nested = extras::nested_jars(&jar_names);

    let plan = Plan {
        recipe_types: findings.recipe_own.keys().cloned().collect(),
        config,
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
        logic.from = format!("your source in `{}` (file by file)", root.display());
        logic.files = sorted_files(&root, ".java");
        if let Some((_, f)) = &fetched {
            logic.from = format!("the official source in `source/` ({}, {}, licence {})", f.repo, f.git_ref, f.licence);
        }
    } else if opts.decompile && !refs.classes.is_empty() {
        let notice = decompile::notice(&plan.name, &plan.license, &plan.url);
        eprintln!("NOTICE ({id}): {notice}");
        let vineflower = decompile::vineflower(opts.vineflower.as_deref())?;
        let to = dir.join("decompiled");
        let _ = fs::remove_dir_all(&to);
        decompile::decompile(jar, &to, &vineflower)?;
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
        // Libraries packed inside (jar-in-jar) go to their own subfolder each.
        let mut zip = archive::open(jar)?;
        let mut budget = horizon_port_pack::entry::Budget::archive();
        for nested in &findings.nested {
            let bytes = archive::read(&mut zip, nested, &mut budget, archive::MAX_JAR)?;
            let stem = nested.rsplit('/').next().unwrap_or(nested).trim_end_matches(".jar");
            let tmp = work.0.join(format!("nested-{stem}.jar"));
            fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
            let folder: String = stem
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' })
                .collect();
            decompile::decompile(&tmp, &to.join(&folder), &vineflower)?;
            if let Some((idx, _)) = &parchment {
                crate::parchment::apply_dir(idx, &to.join(&folder))?;
            }
        }
        findings.nested_decompiled = !findings.nested.is_empty();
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

    logic.notes = notes;
    write(&dir.join("Cargo.toml"), &generate::cargo_toml(&plan))?;
    let manifest = generate::manifest(&plan);
    horizon_mod_package::manifest::Manifest::parse(&manifest)
        .map_err(|e| format!("generated manifest: {e}"))?;
    write(&dir.join("horizon-mod.toml"), &manifest)?;
    write(&dir.join("src/lib.rs"), &generate::lib_rs(&plan))?;
    write(&dir.join("src/content.rs"), &generate::content_rs(&plan))?;
    if let Some(c) = &plan.config {
        write(
            &dir.join("src/config.rs"),
            &format!(
                "//! The original config skeleton (generated by horizon-mod-porter).\npub const DEFAULT_TOML: &str = {};\n",
                generate::quote(&c.toml())
            ),
        )?;
    }
    write(&dir.join(".gitignore"), generate::gitignore())?;
    let horizon = crate::settings::Settings::resolve(&dir, &Default::default()).horizon();
    // Against a local Horizon checkout the crate itself builds against it too (not just the runner).
    if let crate::kit::Horizon::Path(src) = &horizon {
        fs::create_dir_all(dir.join(".cargo")).map_err(|e| e.to_string())?;
        write(&dir.join(".cargo/config.toml"), &generate::cargo_patch_config(src))?;
    }
    crate::kit::write_runner(&dir, &id, &plan.version, &horizon)?;
    write(
        &dir.join("PORTING.md"),
        &porting::porting_md(&plan, &check, &logic, &outside, &findings),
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

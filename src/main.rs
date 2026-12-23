use horizon_mod_porter::{DISCLAIMER, Options, input};
use std::path::PathBuf;

const HELP: &str = "horizon-mod-porter: convert a NeoForge or Fabric mod into a Horizon native Rust mod crate

USAGE:
    horizon-mod-porter convert <mod.jar|mods.zip|pack.mrpack> [options]
    horizon-mod-porter report  <mod.jar|mods.zip|pack.mrpack> [--fetch]
    horizon-mod-porter translate <out/modid> [--force] [--include-skipped] [--check] [--map <java-map.tsv>]
    horizon-mod-porter translate <out/modid> --drop   remove src/ported/, `mod ported;` and the `ported` feature
    horizon-mod-porter api <query> [--horizon-src <dir>]
    horizon-mod-porter decompile <mod.jar> --out <dir> [--vineflower <jar>]
    horizon-mod-porter surface <library package> <crate or jar>... [--out <file.tsv>]
    horizon-mod-porter mixin-census <jars-dir> --out <file-prefix>
    horizon-mod-porter mixin-census --missing <jar|crate>   its Mixin members with no row in mixin-targets.tsv
    horizon-mod-porter mixin-names --canonical 1.21.1 --versions <v,v,...> --out <dir>

`api` is the FIRST lookup when porting: the signature, doc comment and file:line of a hook, host method,
Part method, struct or enum, read from the CURRENT Horizon checkout (HORIZON_SRC, or ../horizon-src), e.g.
`api animate_tick`, `api BlockPart::use_on`, `api LevelRef`, `api addHitEffects` (a NeoForge name). It prefers
the compiled `mod_api_generated.rs` (exact trait methods and event structs) when newer than the sources.

What an input is comes from its contents, not its extension: a jar renamed to .zip converts
exactly like the jar. A zip of jars or a modpack converts each mod into <out>/<mod id>/ plus a
summary <out>/PORTING.md; a zip with data/ or assets/ at its root converts as a data-only mod.

OPTIONS:
    --out <dir>          where the crates go, one per mod as <dir>/<mod id>/ (default: out)
    --source <dir|zip>   your own Java source of the mod (for a zip of mods: one subfolder per mod id)
    --force              regenerate an existing crate (its src/ is kept as src.orig-N/)
    --decompile          decompile the classes into <out>/<mod id>/decompiled/ with Vineflower
                         (downloaded once from Maven Central, hash-checked); skipped when --source is
                         given. You are responsible for having the right to use decompiled code.
    --vineflower <jar>   use this Vineflower jar instead of downloading one
    --no-parchment       do not apply Parchment parameter names and javadoc to decompiled Mojang-named code
                         (the nearest Parchment release for the jar's Minecraft version is downloaded, CC0)
    --dep <jar|crate>    (repeatable) a dependency whose byte-identical files (`assets/<dep>/...`) the mod does not carry again
                         (in a zip or pack, the jars of the mod's dependencies are used without this)
    --no-remap           do not remap Forge/NeoForge 1.17-1.20.4 (SRG) and Fabric/Quilt (intermediary) jars to
                         Mojang names; by default the jar is remapped first into <out>/.remapped/<mod id>.jar
                         (mappings and remapper jars are downloaded, hash-checked and cached; needs Java)
    --loader <fabric|neoforge|forge>
                         read a multi-loader jar (several loaders' metadata in one) as that loader's mod, with only
                         its Mixins (a zip or pack uses the loader most of its mods run on)
    --library            generate the library crate shape (a `standalone` default feature gates the entry point) and the
                         library verdict, whatever the input; a zip or pack finds its libraries by itself (a mod with no
                         blocks or items that another mod of the input depends on)
    --fetch-source       download the mod's official source when its metadata (or Modrinth) names a GitHub
                         repository and the licence is open (MIT, Apache, GPL family, MPL, BSD...) into
                         <out>/<mod id>/source/ and port from it (preferred over --decompile); never without this flag
    --allow-licence      with --fetch-source: also fetch under a licence that is unknown or custom (never
                         All Rights Reserved); read the licence first
    --decompile-only     only (re)write <out>/<mod id>/decompiled/ (as --decompile makes it); src/ and the rest of
                         an existing crate stay untouched (no --force needed)
    --translate          after --decompile: pre-translate the Java into <out>/<mod id>/src/ported/ (see `translate`;
                         only the classes that translate fully when under half the methods translate mechanically,
                         PORTING.md says so; with --check they are type-checked too, which needs cargo)
    --fetch              download jars a modpack lists but does not contain (Modrinth, by hash)
    -h, --help           this text
    -V, --version        the porter's version and the Horizon commit it was built for
";

fn translate(dir: &std::path::Path, opts: &horizon_mod_porter::translate::Opts, maps: &[PathBuf]) -> Result<(), String> {
    let t = std::time::Instant::now();
    let s = horizon_mod_porter::translate::run_with(dir, opts, maps)?;
    for b in horizon_mod_porter::convert::drop_same_backups(dir) {
        eprintln!("{}: same as what replaced it, not kept", b.display());
    }
    horizon_mod_porter::convert::stamp_src(dir)?;
    println!(
        "{}: {} classes ({} skipped, {} todo! left out), {} methods ({} mechanical), {} statements ({} mechanical), {} mapped calls, {} todo!, {:.1}s -> src/ported/, TRANSLATION.md",
        dir.display(),
        s.classes,
        s.skipped,
        s.skipped_todos,
        s.methods,
        s.mech_methods,
        s.stats.stmts,
        s.stats.stmts_ok,
        s.stats.mapped.values().sum::<usize>(),
        s.stats.todo_total(),
        t.elapsed().as_secs_f64()
    );
    if s.dropped_low {
        println!("under half the methods are mechanical: src/ported/ keeps only the {} classes that translate fully (TRANSLATION.md names them; `translate --force` brings the rest back)", s.kept.len());
    }
    if let Some(c) = &s.check {
        println!(
            "check: {} rustc errors, {} rounds, {} statements and {} methods quarantined, {} errors left",
            c.errors_before, c.rounds, c.quarantined_statements, c.quarantined_methods, c.remaining
        );
        if c.remaining > 0 {
            println!("check: errors left, src/ported/ and `mod ported;` left out of the crate (TRANSLATION.md says how to get them back)");
        }
    }
    Ok(())
}

/// `api <query> [--horizon-src DIR]`: signatures from the current Horizon checkout.
fn api(args: Vec<String>) -> Result<(), String> {
    let (mut query, mut over) = (None, horizon_mod_porter::settings::Overrides::default());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--horizon-src" => over.horizon_src = Some(it.next().ok_or("--horizon-src needs a folder")?.into()),
            f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
            _ if query.is_none() => query = Some(a),
            _ => return Err(format!("unexpected argument {a}: one query, e.g. `api LevelRef::block_state`")),
        }
    }
    let query = query.ok_or("what? e.g. `api animate_tick`, `api BlockPart::use_on`, `api LevelRef`, `api addHitEffects`")?;
    let s = horizon_mod_porter::settings::Settings::resolve(std::path::Path::new("."), &over);
    let src = s.horizon_src.ok_or("no Horizon checkout: pass --horizon-src, set HORIZON_SRC, or put a horizon-src beside the project")?;
    // The kit's shared target folder holds the compiled API (host methods of `LevelRef`...) when the checkout has no build of its own.
    let extra = [s.target_dir.clone(), "out/.target".into(), ".target".into()];
    print!("{}", horizon_mod_porter::api::run_in(&src, &query, &extra)?);
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn all_args_have(flags: &[&str]) -> bool {
    std::env::args().skip(1).any(|a| flags.contains(&a.as_str()))
}

fn run() -> Result<(), String> {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let accept = all.iter().any(|a| a == "--accept-terms");
    let mut args = all.into_iter().filter(|a| a != "--accept-terms");
    let command = args.next().unwrap_or_default();
    // Help and version before anything else: neither reads the terms nor touches the network.
    if command.is_empty() || command == "help" || all_args_have(&["-h", "--help"]) {
        print!("{HELP}{}\n{DISCLAIMER}\n", horizon_mod_porter::kitcli::HELP);
        return Ok(());
    }
    if all_args_have(&["-V", "--version"]) {
        println!("horizon-mod-porter {} (Horizon {})", env!("CARGO_PKG_VERSION"), include_str!("horizon_rev.txt").trim());
        return Ok(());
    }
    if command == "api" {
        return api(args.collect());
    }
    // The terms, then the required Mixin share: only once a command's arguments parsed, never on a parse error.
    let gate = || -> Result<(), String> {
        horizon_mod_porter::terms::ensure(accept)?;
        if command != "mixin-share" {
            horizon_mod_porter::mixin_share::pending(&horizon_mod_porter::mixin_share::table())?;
        }
        Ok(())
    };
    if command == "mixin-share" {
        let (mut table, mut out, mut send) = (horizon_mod_porter::mixin_share::table(), PathBuf::from("mixin-share.tsv"), false);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--table" => table = PathBuf::from(args.next().ok_or("--table needs a file")?),
                "--out" => out = PathBuf::from(args.next().ok_or("--out needs a file")?),
                "--send" => send = true,
                f => return Err(format!("unknown option {f} (see --help)")),
            }
        }
        gate()?;
        println!("{}", horizon_mod_porter::mixin_share::run(&table, &out, send)?);
        return Ok(());
    }
    if command == "mixin-names" {
        let (mut canonical, mut versions, mut out) = ("1.21.1".to_owned(), vec![], None);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--canonical" => canonical = args.next().ok_or("--canonical needs a Minecraft version")?,
                "--versions" => versions = args.next().ok_or("--versions needs a comma list")?.split(',').map(str::to_owned).collect(),
                "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a folder")?)),
                f => return Err(format!("unknown option {f} (see --help)")),
            }
        }
        let out = out.ok_or("--out <dir> is required")?;
        gate()?;
        println!("{}", horizon_mod_porter::mixin_names::run(&canonical, &versions, &out)?);
        return Ok(());
    }
    if command == "decompile" {
        let (mut jar, mut out, mut vineflower) = (None, None, None);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a folder")?)),
                "--vineflower" => vineflower = Some(PathBuf::from(args.next().ok_or("--vineflower needs a jar")?)),
                f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
                _ if jar.is_none() => jar = Some(PathBuf::from(a)),
                _ => return Err(format!("unexpected argument {a} (see --help)")),
            }
        }
        let jar = jar.ok_or("which jar? (decompile <mod.jar> --out <dir>)")?;
        let out = out.ok_or("--out <dir> is required")?;
        gate()?;
        println!("{}", horizon_mod_porter::decompile::run(&jar, &out, vineflower.as_deref())?);
        return Ok(());
    }
    if command == "surface" {
        let (mut package, mut crates, mut out) = (None, vec![], None);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a file")?)),
                f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
                _ if package.is_none() => package = Some(a),
                _ => crates.push(PathBuf::from(a)),
            }
        }
        let package = package.ok_or("which library package? (surface fuzs.puzzleslib out/<dependent>...)")?;
        if crates.is_empty() {
            return Err("which dependents? (surface <package> out/<dependent>...)".into());
        }
        gate()?;
        let table = horizon_mod_porter::surface::run(&package, &crates)?;
        match out {
            Some(f) => std::fs::write(&f, &table).map_err(|e| format!("{}: {e}", f.display()))?,
            None => print!("{table}"),
        }
        return Ok(());
    }
    if command == "mixin-census" {
        let (mut dir, mut out, mut missing) = (None, None, false);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--missing" => missing = true,
                "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a file prefix")?)),
                f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
                _ if dir.is_none() => dir = Some(PathBuf::from(a)),
                _ => return Err(format!("unexpected argument {a} (see --help)")),
            }
        }
        let dir = dir.ok_or("which folder of jars? (mixin-census <jars-dir> --out <prefix>, or --missing <jar|crate>)")?;
        if missing {
            gate()?;
            println!("{}", horizon_mod_porter::mixin_census::missing(&dir)?);
            return Ok(());
        }
        let out = out.ok_or("--out <file-prefix> is required")?;
        gate()?;
        println!("{}", horizon_mod_porter::mixin_census::run(&dir, &out)?);
        return Ok(());
    }
    if command == "pin" {
        gate()?;
        for l in horizon_mod_porter::kitcli::pin(&args.collect::<Vec<_>>())? {
            println!("{l}");
        }
        return Ok(());
    }
    if matches!(command.as_str(), "build" | "server" | "client" | "verify" | "package" | "warm" | "build-pack" | "pack-check" | "verify-pack" | "server-pack" | "client-pack") {
        return match horizon_mod_porter::kitcli::run(&command, args.collect(), &gate)? {
            0 => Ok(()),
            n => std::process::exit(n),
        };
    }
    if command == "translate" {
        let (mut dir, mut opts, mut maps, mut check_only, mut drop) = (None, horizon_mod_porter::translate::Opts::default(), vec![], false, false);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--force" => opts.force = true,
                "--include-skipped" => opts.include_skipped = true,
                // client classes are always translated now; the flag stays accepted
                "--include-client" => {}
                "--check" => opts.check = true,
                "--check-only" => check_only = true,
                "--drop" => drop = true,
                "--map" => maps.push(PathBuf::from(args.next().ok_or("--map needs a file")?)),
                f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
                _ => dir = Some(PathBuf::from(a)),
            }
        }
        let dir = dir.ok_or("which crate? (translate <out/modid>)")?;
        gate()?;
        if drop {
            let had = horizon_mod_porter::translate::drop_translation(&dir)?;
            println!("{}: {}", dir.display(), if had { "src/ported/, `mod ported;` and the `ported` feature removed" } else { "no translation in the crate" });
            return Ok(());
        }
        if check_only {
            // the check loop on a crate that is already translated (the tool's own, or an older one's)
            let (c, dropped) = horizon_mod_porter::translate::check::only(&dir)?;
            if !dropped.is_empty() {
                println!("{}", horizon_mod_porter::translate::check::dropped_note(&dropped));
            }
            println!("check: {} rustc errors, {} rounds, {} statements and {} methods quarantined, {} errors left", c.errors_before, c.rounds, c.quarantined_statements, c.quarantined_methods, c.remaining);
            return Ok(());
        }
        return translate(&dir, &opts, &maps);
    }
    let (mut translate_after, mut translate_check, mut decompile_only) = (false, false, false);
    let mut opts = Options {
        out: PathBuf::from("out"),
        ..Options::default()
    };
    let mut input = None;
    while let Some(a) = args.next() {
        let mut value = |flag: &str| {
            args.next()
                .map(PathBuf::from)
                .ok_or(format!("{flag} needs a value"))
        };
        match a.as_str() {
            "--out" => opts.out = value("--out")?,
            "--source" => opts.source = Some(value("--source")?),
            "--vineflower" => opts.vineflower = Some(value("--vineflower")?),
            "--force" => opts.force = true,
            "--decompile" => opts.decompile = true,
            "--decompile-only" => decompile_only = true,
            "--fetch" => opts.fetch = true,
            "--translate" => translate_after = true,
            "--check" => translate_check = true,
            "--fetch-source" => opts.fetch_source = true,
            "--allow-licence" | "--allow-license" => opts.allow_licence = true,
            "--no-parchment" => opts.no_parchment = true,
            "--no-remap" => opts.no_remap = true,
            "--loader" => opts.pack_loader = Some(value("--loader")?.to_string_lossy().into_owned()),
            "--library" => opts.library = true,
            "--dep" => opts.dep_sources.push(value("--dep")?),
            f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => return Err(format!("unexpected argument {a} (see --help)")),
        }
    }
    if !matches!(command.as_str(), "convert" | "report") {
        return Err(format!("unknown command {command} (see --help)"));
    }
    let input = input.ok_or("which mod? (see --help)")?;
    gate()?;
    eprintln!("{DISCLAIMER}");
    match command.as_str() {
        "convert" if decompile_only => {
            for d in input::decompile_only(&input, &opts)? {
                println!("decompiled -> {}", d.display());
            }
            Ok(())
        }
        "convert" => {
            let done = input::convert(&input, &opts)?;
            for r in &done.rows {
                println!(
                    "{}: {} -> {}",
                    r.id,
                    if r.code {
                        "code (port the logic, see PORTING.md)"
                    } else {
                        "data-only"
                    },
                    opts.out.join(&r.id).display()
                );
            }
            if let Some(s) = done.summary {
                println!("summary: {}", s.display());
            }
            if translate_after {
                for r in done.rows.iter().filter(|r| r.code) {
                    let dir = opts.out.join(&r.id);
                    if dir.join("decompiled").is_dir() {
                        translate(&dir, &horizon_mod_porter::translate::Opts { force: opts.force, drop_when_low: true, check: translate_check, ..Default::default() }, &[])?;
                    } else {
                        eprintln!("{}: no decompiled/ (add --decompile), nothing to translate", r.id);
                    }
                }
            }
            Ok(())
        }
        "report" => {
            // The same conversion into a scratch folder; only the reports are printed.
            let scratch = horizon_mod_porter::convert::Scratch::new("report")?;
            let opts = Options {
                out: scratch.0.clone(),
                force: true,
                decompile: false,
                fetch_source: false,
                source: None,
                ..opts
            };
            let done = input::convert(&input, &opts)?;
            if let Some(s) = &done.summary {
                println!("{}", std::fs::read_to_string(s).map_err(|e| e.to_string())?);
            }
            for r in &done.rows {
                let p = opts.out.join(&r.id).join("PORTING.md");
                println!(
                    "{}",
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?
                );
            }
            Ok(())
        }
        other => Err(format!("unknown command {other} (see --help)")),
    }
}

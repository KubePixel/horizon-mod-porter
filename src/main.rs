use horizon_mod_porter::{DISCLAIMER, Options, input};
use std::path::PathBuf;

const HELP: &str = "horizon-mod-porter: convert a NeoForge or Fabric mod into a Horizon native Rust mod crate

USAGE:
    horizon-mod-porter convert <mod.jar|mods.zip|pack.mrpack> [options]
    horizon-mod-porter report  <mod.jar|mods.zip|pack.mrpack> [--fetch]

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
    --fetch              download jars a modpack lists but does not contain (Modrinth, by hash)
    -h, --help           this text
";

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    if matches!(command.as_str(), "" | "-h" | "--help" | "help") {
        print!("{HELP}{}\n{DISCLAIMER}\n", horizon_mod_porter::kitcli::HELP);
        return Ok(());
    }
    if matches!(command.as_str(), "build" | "server" | "client" | "verify" | "package") {
        return match horizon_mod_porter::kitcli::run(&command, args.collect())? {
            0 => Ok(()),
            n => std::process::exit(n),
        };
    }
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
            "--fetch" => opts.fetch = true,
            f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => return Err(format!("unexpected argument {a} (see --help)")),
        }
    }
    let input = input.ok_or("which mod? (see --help)")?;
    eprintln!("{DISCLAIMER}");
    match command.as_str() {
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
            Ok(())
        }
        "report" => {
            // The same conversion into a scratch folder; only the reports are printed.
            let scratch = horizon_mod_porter::convert::Scratch::new("report")?;
            let opts = Options {
                out: scratch.0.clone(),
                force: true,
                decompile: false,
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

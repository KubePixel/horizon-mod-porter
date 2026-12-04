//! The `build`, `server`, `client` and `verify` subcommands: they act on a converted crate folder.
use crate::{
    drive::{self, Profile},
    logscan, script,
    settings::{Overrides, Project, Settings},
    texcheck, verify,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub const HELP: &str = "
BUILD, RUN AND VERIFY a converted crate (<crate> is out/<mod id>):
    horizon-mod-porter build  <crate> [--release|--fast]     crate tests' dependencies and the runner, package in <crate>/target/kit/run/
    horizon-mod-porter server <crate> [script]        packaged dedicated server in <crate>/target/kit/test/server, console script
    horizon-mod-porter client <crate> [script] [--shots dir]   real client offscreen via horizon-ctl, screenshots checked
    horizon-mod-porter package <crate> [--pin COMMIT]         the mod's .hmod in <crate>/target/horizon-mod/ (what users install), validated
    horizon-mod-porter verify <crate> [--debug|--fast] [--no-client] [--skip-tests] [--ignore TEXT]   writes <crate>/VERIFY.md

    --resources <dir>    prepared Horizon resources (or HORIZON_RESOURCES, or `resources` in horizon-porter.toml)
    --horizon-src <dir>  a Horizon checkout to build against (or HORIZON_SRC; default: a horizon-src beside the project)
    --horizon-ctl <exe>  horizon-ctl (or HORIZON_CTL; default: <horizon-src>/target/{fast,release,debug})

Scripts: one step per line, `#` comments; `@wait N` seconds; `@shot NAME` (client); `@expect TEXT` (server: the
previous command's answer must contain TEXT); anything else is a server console command or a horizon-ctl command.
";

#[derive(Default)]
struct Args {
    dir: Option<PathBuf>,
    profile: Option<Profile>,
    script: Option<PathBuf>,
    shots: Option<PathBuf>,
    over: Overrides,
    verify: verify::Options,
    pin: Option<String>,
}

fn parse(args: Vec<String>) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.into_iter();
    while let Some(x) = it.next() {
        let mut val = |f: &str| it.next().ok_or(format!("{f} needs a value"));
        match x.as_str() {
            "--release" => a.profile = Some(Profile::Release),
            "--fast" => a.profile = Some(Profile::Fast),
            "--debug" => a.profile = Some(Profile::Debug),
            "--script" => a.script = Some(val("--script")?.into()),
            "--shots" => a.shots = Some(val("--shots")?.into()),
            "--resources" => a.over.resources = Some(val("--resources")?.into()),
            "--horizon-src" => a.over.horizon_src = Some(val("--horizon-src")?.into()),
            "--horizon-ctl" => a.over.horizon_ctl = Some(val("--horizon-ctl")?.into()),
            "--ignore" => a.verify.ignore.push(val("--ignore")?),
            "--pin" => a.pin = Some(val("--pin")?),
            "--no-client" => a.verify.no_client = true,
            "--skip-tests" => a.verify.skip_tests = true,
            f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
            _ if a.dir.is_none() => a.dir = Some(x.into()),
            _ if a.script.is_none() => a.script = Some(x.into()),
            _ => return Err(format!("unexpected argument {x}")),
        }
    }
    Ok(a)
}

fn steps(a: &Args, default: &str) -> Result<Vec<script::Step>, String> {
    match &a.script {
        Some(f) => script::parse(&fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?),
        None => script::parse(default),
    }
}

/// Runs a kit command; Ok(exit code).
pub fn run(command: &str, args: Vec<String>) -> Result<i32, String> {
    let mut a = parse(args)?;
    let dir = a.dir.take().ok_or("which crate? give the folder `convert` wrote (out/<mod id>)")?;
    let p = Project::open(&dir)?;
    let s = Settings::resolve(&dir, &a.over);
    let started = Instant::now();
    match command {
        "build" => {
            drive::build(&p, &s, a.profile.unwrap_or(Profile::Debug))?;
            println!("built in {:.0}s: {}", started.elapsed().as_secs_f64(), p.exe().display());
            println!("package: {} (Jugar.bat, Servidor.bat, LEEME.txt)", p.run().display());
            Ok(0)
        }
        "server" => {
            let run = drive::run_server(&p, &s, &steps(&a, "")?, Duration::from_secs(300))?;
            for r in &run.results {
                println!(">>> {}", r.cmd);
                r.lines.iter().for_each(|l| println!("{l}"));
            }
            let mut bad = 0;
            for f in &run.failures {
                eprintln!("FAIL: {f}");
                bad += 1;
            }
            for f in logscan::scan(&run.log, std::slice::from_ref(&p.id), &[]) {
                eprintln!("FAIL [{}]: {}", f.kind.word(), f.line);
                bad += 1;
            }
            if !run.clean_exit || !run.crash_reports.is_empty() {
                eprintln!("FAIL: the server did not stop cleanly (crash reports: {:?})", run.crash_reports);
                bad += 1;
            }
            println!("server: boot {:.1}s, total {:.1}s, log {}", run.boot.unwrap_or_default().as_secs_f64(), run.total.as_secs_f64(), p.test().join("server.log").display());
            Ok(i32::from(bad > 0))
        }
        "client" => {
            let shots = a.shots.clone().unwrap_or_else(|| p.dir.join("verify/screenshots"));
            let st = steps(&a, "@wait 2\n@shot start\n")?;
            let run = drive::run_client(&p, &s, &st, &shots)?;
            run.replies.iter().for_each(|l| println!("{l}"));
            let mut bad = 0;
            for l in run.replies.iter().filter(|l| verify::looks_failed(l)) {
                eprintln!("FAIL: {l}");
                bad += 1;
            }
            for f in &run.shots {
                let r = png_region(f)?;
                println!("{}: {}", f.display(), if r.flagged { "MISSING TEXTURE" } else { "ok" });
                if r.flagged {
                    eprintln!("FAIL: missing texture in {} (magenta {} px, {} checker edges)", f.display(), r.magenta, r.checker_edges);
                    bad += 1;
                }
            }
            for f in logscan::scan(&run.log, std::slice::from_ref(&p.id), &[]) {
                eprintln!("FAIL [{}]: {}", f.kind.word(), f.line);
                bad += 1;
            }
            println!("client: boot {:.1}s, total {:.1}s, log {}", run.boot.as_secs_f64(), run.total.as_secs_f64(), p.test().join("client.log").display());
            Ok(i32::from(bad > 0))
        }
        "package" => {
            let f = pack(&p, a.pin.as_deref())?;
            println!("packed and validated {}", f.display());
            Ok(0)
        }
        "verify" => {
            a.verify.profile = a.profile;
            let checks = verify::run(&p, &s, &a.verify)?;
            let md = verify::report(&p, &checks, started.elapsed());
            let f = p.dir.join("VERIFY.md");
            fs::write(&f, &md).map_err(|e| format!("{}: {e}", f.display()))?;
            for c in &checks {
                println!("{:8} {:<48} {:>7.1}s", format!("{:?}", c.status).to_uppercase(), c.name, c.secs);
            }
            println!("written {}", f.display());
            Ok(i32::from(checks.iter().any(|c| c.status == verify::Status::Fail)))
        }
        _ => Err(format!("unknown command {command}")),
    }
}

/// The mod's `.hmod` at `<crate>/target/horizon-mod/<id>.hmod`, packed and read back with
/// horizon-mod-package's own checks (manifest, native pins, content files, dependencies).
/// `pin` replaces the `[native] horizon` commit (for a local Horizon build); the files are then
/// also unpacked to `<crate>/target/horizon-mod/staged/<id>/`, a project folder for
/// `horizon-launcher native-build`.
pub fn pack(p: &Project, pin: Option<&str>) -> Result<PathBuf, String> {
    use horizon_mod_package::{Content, Package};
    let package = Package::read(&p.dir)?;
    Content::read(&p.dir, &package.manifest).map_err(|e| format!("content: {e}"))?;
    let mut files = package.directory_files(&p.dir)?;
    let mut text = String::from_utf8(files.remove("horizon-mod.toml").ok_or("no manifest")?).map_err(|e| e.to_string())?;
    if let Some(pin) = pin {
        if pin.len() != 40 || !pin.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(format!("--pin needs a 40-character lowercase commit, got {pin:?}"));
        }
        text = text.replace(crate::hooks::rev(), pin);
    }
    // The launcher builds an installed mod against the SDK it downloads and refuses a git
    // dependency (`E_SDK_SOURCE`), so the packed copy points horizon-mod-api at the SDK.
    if let Some(cargo) = files.get_mut("Cargo.toml") {
        *cargo = sdk_api_dependency(&String::from_utf8_lossy(cargo)).into_bytes();
    }
    let list: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let bytes = Package::write_files(&text, &list)?;
    let dir = p.dir.join("target/horizon-mod");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.hmod", package.manifest.id));
    fs::write(&file, &bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let back = Package::read_stream(std::io::Cursor::new(&bytes))
        .map_err(|e| format!("the packed .hmod does not read back: {e}"))?;
    if back.manifest.native.is_none() {
        return Err("the packed .hmod lost its [native] table".into());
    }
    if pin.is_some() {
        let stage = dir.join("staged").join(&package.manifest.id);
        let _ = fs::remove_dir_all(&stage);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(rel) = f.enclosed_name() else { continue };
            let to = stage.join(rel);
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            let mut out = fs::File::create(&to).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(file)
}

fn png_region(f: &std::path::Path) -> Result<texcheck::Report, String> {
    texcheck::analyze_png(f, None)
}

/// `Cargo.toml` with its `horizon-mod-api` dependency on the launcher's SDK path.
fn sdk_api_dependency(cargo: &str) -> String {
    let mut out: String = cargo
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("horizon-mod-api =") {
                r#"horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }"#
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    out.push('\n');
    out
}

#[cfg(test)]
mod sdk_dependency_tests {
    #[test]
    fn the_packed_manifest_uses_the_sdk_path() {
        let c = "[dependencies]\n# horizon-mod-api = { path = \"../x\" }\nhorizon-mod-api = { git = \"https://github.com/KubePixel/horizon\", rev = \"abc\" }\nserde = \"1\"\n";
        let out = super::sdk_api_dependency(c);
        assert!(out.contains(r#"horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }"#));
        assert!(!out.contains("git = "));
        assert!(out.contains("# horizon-mod-api = { path = \"../x\" }") && out.contains("serde = \"1\""));
    }
}



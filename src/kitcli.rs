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
    time::Instant,
};

pub const HELP: &str = "
BUILD, RUN AND VERIFY a converted crate (<crate> is out/<mod id>):
    horizon-mod-porter warm   [<crate>] [--release|--fast]   pre-build Horizon (the runner's dependencies) once for every mod
    horizon-mod-porter build  <crate> [--release|--fast] [--align-deps] [--verbose]   crate tests' dependencies and the runner, package in <crate>/target/kit/run/
    horizon-mod-porter server <crate> [script] [--bots N]   packaged dedicated server in <crate>/target/kit/test/server, console script
                                                              (--bots N = a first `@bots N`; server.log is written live)
    horizon-mod-porter client <crate> [script] [--shots dir]   real client offscreen via horizon-ctl, screenshots checked
                                                              (`server` and `client` build first when a source is newer than the last build)
    horizon-mod-porter build-pack <crate>... [--out DIR] [--release|--fast] [--force]   several crates in ONE runner and server/client (default DIR: pack/);
                                                              runs pack-check first, packages each crate, unpacks it to <DIR>/target/kit/run/horizon-native-mods/<id>/
    horizon-mod-porter pack-check <crate>...                  conflicts before building: same recipe type/serializer, block/item/entity id, data file, packer-refused names;
                                                              shared namespaces as information (no game needed; exit 1 on conflicts)
    horizon-mod-porter verify-pack <library> <dependent>... [--out DIR] [--no-client] [--release|--fast]   a library with its dependents:
                                                              build-pack into DIR (default <library>/target/kit/with-dependents), then every
                                                              scenarios/*.server and *.client of each listed crate on that pack; writes DIR/VERIFY.md
    horizon-mod-porter server-pack <DIR> [script] [--bots N]  `server` over a built pack (log in <DIR>/target/kit/test/server.log)
    horizon-mod-porter client-pack <DIR> [script] [--shots dir]   `client` over a built pack
    horizon-mod-porter pin <COMMIT> <crate>...                moves crates to another Horizon commit (Cargo.toml and the [native] pins)
    horizon-mod-porter package <crate> [--pin COMMIT]         the mod's .hmod in <crate>/target/horizon-mod/ (what users install), validated;
                                                              decompiled/, src/ported/, target/, verify/, scenarios/ are never packed
    horizon-mod-porter verify <crate> [--release|--fast] [--no-client] [--skip-tests] [--ignore TEXT] [--align-deps] [--verbose]   writes <crate>/VERIFY.md
                                                              (builds the DEBUG profile like `build`; --release is opt-in and cold ~15 min)

    --resources <dir>    prepared Horizon resources (or HORIZON_RESOURCES, or `resources` in horizon-porter.toml)
    --horizon-src <dir>  a Horizon checkout to build against (or HORIZON_SRC; default: a horizon-src beside the project)
    --horizon-ctl <exe>  horizon-ctl (or HORIZON_CTL; default: <horizon-src>/target/{fast,release,debug})
    --horizon-bots <exe> horizon-bots (or HORIZON_BOTS; default: the `porter-bots` binary `build` leaves in the shared target
                         folder when a Horizon checkout is used, else <horizon-src>/target/*/horizon-bots, else the PATH)
    --ignore TEXT        (server, client, verify and the -pack runs) a log line containing TEXT is not reported; repeatable
    --ignore-file FILE   one such TEXT per line, `#` comments
    --boot-timeout SECS  server boot timeout of `server` and `verify` (or HORIZON_PORTER_BOOT_TIMEOUT; default 300 s plus 1 s per 50 content files)
    --target-dir <dir>   the ONE cargo target folder of every mod's runner (or HORIZON_PORTER_TARGET, or `target_dir`
                         in horizon-porter.toml; default <out>/.target beside the crates), so Horizon compiles once.
                         The first build is ~6-15 min, later ones 20-45 s. Do not edit the crate while it builds
                         (cargo restarts the runner build), and do not build two mods at once (they share the folder's lock).

Scripts (a file after the crate, or --script FILE; a relative path is tried under the crate first): one step per line,
`#` comments. Anything that is not an `@` directive is a command: a server console command (no slash) on a server
script, a horizon-ctl command on a client script.
  both:    @wait SECONDS         @config FOLDER   the run's config/ is <crate>/scenarios/FOLDER/, not scenarios/config/
  server:  @expect TEXT          TEXT in the output since the previous COMMAND (@wait does not move the window; several
                                 @expect after one command see the same output)
           @reject TEXT          TEXT nowhere in the log so far          @reject-since TEXT   not in the output since the previous command
           @restart              stop and start again (persistence; bots are disconnected)
           @bots N [--goto X,Y,Z|--behaviour NAME ...]   start N Horizon bots (horizon-bots --accept-server-mods) and wait until they joined
           @count TYPE X1 Y1 Z1 X2 Y2 Z2 [>=N|<=N|=N]   entities of TYPE (minecraft:zombie, zombie or #tag) in the box: prints
                                 `COUNT type=... box=... n=3`, fails when the check does not hold (a spawn proof is one scenario)
           setup, applied before the first step wherever they stand:
           @world normal|flat   @difficulty peaceful|easy|normal|hard   @seed N   @time day|noon|sunset|night|midnight|sunrise|TICKS
           @gamerule NAME VALUE (old names doMobSpawning, doDaylightCycle, doWeatherCycle are mapped)   @property KEY VALUE (server.properties)
  client:  @shot NAME   @key KEY   @click X Y (GUI pixels at the current GUI scale: 1280x720 = scale 3 = 426x240 GUI px)
           @click-ui X Y (screen pixels, divided by the GUI scale)   @look-block X Y Z (aim at the block centre, re-aimed)
           @stage [Y] or @world flat (a stone stage at Y, default 200; clients cannot make a flat world)
           @expect TEXT          TEXT in the reply of the previous command (wait, sleep and @shot do not count as one)
           @expect-heard SOUND   the client heard SOUND (`ns:id`, or a prefix ending in `*`) by the end of the run (its `status`
                                 `heard` map); a hostile `summon` refused in the peaceful test world fails with the hint to set a difficulty
           (after `xp`, and before a `select` that follows a `give`, the script waits until the client shows the change), and every horizon-ctl command: give, setblock, fill, tp, look, look-at, time,
           summon, effect, enchant, container, command/chat TEXT, interact, use-item, place, break, select, drop, goto, move,
           key, mouse, click-slot, open-inventory, menu, screen, ui, click, type, entities, blocks, block, find-block,
           inventory, messages, state, looking-at, light, wait TICKS, sleep SECONDS ... (docs/porting/cli-contract.md has the list).
`fill` and `blocks` over more than 32768 blocks are split by the kit. A native mod's `log::info!` lines (target mod_<id>)
reach server.log and the scenario output (forwarded from the server's logs/latest.log).
Spawn proof, one server scenario: `@world normal`, `@difficulty hard`, `@gamerule doMobSpawning true`, `@time midnight`,
`@bots 1 --goto 0.5,80,0.5`, `@wait 60`, `@count minecraft:zombie -40 60 -40 40 100 40 >=1`.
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
    /// `server --bots N`: the same as a first `@bots N` step.
    bots: Option<u32>,
    /// `build-pack --out DIR`.
    out: Option<PathBuf>,
    /// `build-pack --force`: build despite conflicts.
    force: bool,
    /// `build` / `verify --align-deps`: move path dependencies (ported libraries) to the crate's Horizon rev.
    align_deps: bool,
    /// `build` / `verify --verbose`: also the `note:` lines that need no action (a path dependency on another rev the checkout unifies).
    verbose: bool,
    /// Further positional arguments (the crates of `build-pack` / `pack-check`).
    rest: Vec<PathBuf>,
}

/// The profile `verify` builds: the same default as `build` (debug); `--release` is opt-in.
pub fn verify_profile(chosen: Option<Profile>) -> Profile {
    chosen.unwrap_or(Profile::Debug)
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
            "--horizon-bots" => a.over.horizon_bots = Some(val("--horizon-bots")?.into()),
            "--bots" => a.bots = Some(val("--bots")?.parse::<u32>().ok().filter(|n| (1..=64).contains(n)).ok_or("--bots needs a count 1..64")?),
            "--target-dir" => a.over.target_dir = Some(val("--target-dir")?.into()),
            "--boot-timeout" => a.verify.boot_timeout = Some(val("--boot-timeout")?.parse::<u64>().ok().filter(|n| *n > 0).ok_or("--boot-timeout needs seconds")?),
            "--ignore" => a.verify.ignore.push(val("--ignore")?),
            "--ignore-file" => {
                let f = val("--ignore-file")?;
                let t = fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
                a.verify.ignore.extend(t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_owned));
            }
            "--out" => a.out = Some(val("--out")?.into()),
            "--force" => a.force = true,
            "--align-deps" => a.align_deps = true,
            "--verbose" => a.verbose = true,
            "--pin" => a.pin = Some(val("--pin")?),
            "--no-client" => a.verify.no_client = true,
            "--skip-tests" => a.verify.skip_tests = true,
            f if f.starts_with('-') => return Err(format!("unknown option {f} (see --help)")),
            _ if a.dir.is_none() => a.dir = Some(x.into()),
            _ if a.script.is_none() => a.script = Some(x.into()),
            _ => a.rest.push(x.into()),
        }
    }
    Ok(a)
}

/// A scenario path: relative paths are tried under the crate folder first, then as given.
pub fn resolve_script(crate_dir: &std::path::Path, f: &std::path::Path) -> PathBuf {
    let under = crate_dir.join(f);
    if f.is_relative() && under.is_file() { under } else { f.to_owned() }
}

fn steps(a: &Args, crate_dir: &std::path::Path, default: &str) -> Result<Vec<script::Step>, String> {
    let mut v = match &a.script {
        Some(f) => {
            let f = resolve_script(crate_dir, f);
            script::parse(&fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?)?
        }
        None => script::parse(default)?,
    };
    if let Some(n) = a.bots {
        v.insert(0, script::Step::Bots(n, vec![]));
    }
    Ok(v)
}

/// `pin COMMIT <crate>...`: a line per crate.
pub fn pin(args: &[String]) -> Result<Vec<String>, String> {
    let (rev, crates) = args.split_first().filter(|(_, c)| !c.is_empty()).ok_or("pin needs a commit and the crates")?;
    if rev.len() != 40 || !rev.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
        return Err(format!("pin needs a 40-character lowercase commit, got {rev:?}"));
    }
    crates.iter().map(|c| crate::kit::move_pin(std::path::Path::new(c), rev)).collect()
}

/// Runs a kit command; Ok(exit code). `gate` (the terms and the Mixin share) runs once the arguments parsed.
pub fn run(command: &str, args: Vec<String>, gate: &dyn Fn() -> Result<(), String>) -> Result<i32, String> {
    let mut a = parse(args)?;
    if matches!(command, "build-pack" | "pack-check") {
        gate()?;
        return run_pack(command, a, Instant::now());
    }
    if command == "verify-pack" {
        gate()?;
        return verify_pack(a, Instant::now());
    }
    if let Some(x) = a.rest.first() {
        return Err(format!("unexpected argument {}", x.display()));
    }
    // `server-pack` / `client-pack`: the same drivers over a pack folder (the synthetic project `pack`).
    let in_pack = command.ends_with("-pack");
    let command = command.strip_suffix("-pack").unwrap_or(command);
    let dir = match a.dir.take() {
        Some(d) => d,
        None if command == "warm" => first_crate(std::path::Path::new("out")).ok_or("which crate? give any folder `convert` wrote (out/<mod id>); none found under out/")?,
        None => return Err("which crate? give the folder `convert` wrote (out/<mod id>)".into()),
    };
    gate()?;
    let p = if in_pack { crate::pack::project(&dir) } else { Project::open(&dir)? };
    let ids = if in_pack { crate::pack::ids(&p) } else { vec![p.id.clone()] };
    let s = Settings::resolve(&dir, &a.over);
    let started = Instant::now();
    if matches!(command, "build" | "verify") && !in_pack {
        for l in crate::kit::dep_revs(&p.dir, a.align_deps, match s.horizon() { crate::kit::Horizon::Path(src) => Some(src), crate::kit::Horizon::Git => None }.as_deref(), a.verbose)? {
            eprintln!("{l}");
        }
    }
    if matches!(command, "server" | "client") && !in_pack {
        drive::build_if_stale(&p, &s, a.profile)?;
    }
    match command {
        "warm" => {
            let profile = verify_profile(a.profile);
            drive::warm(&p, &s, profile)?;
            println!("warmed {} in {:.0}s: Horizon's {} build is in {} (build any mod next: only the mod compiles)", p.id, started.elapsed().as_secs_f64(), profile.dir(), s.target_dir.display());
            Ok(0)
        }
        "build" => {
            drive::build(&p, &s, a.profile.unwrap_or(Profile::Debug))?;
            println!("built in {:.0}s: {}", started.elapsed().as_secs_f64(), p.exe().display());
            println!("package: {} (Jugar.bat, Servidor.bat, LEEME.txt)", p.run().display());
            Ok(0)
        }
        "server" => {
            let mut st = steps(&a, &p.dir, "")?;
            if in_pack {
                script::default_property(&mut st, "pause-when-empty-seconds", "-1");
            }
            let run = drive::run_server(&p, &s, &st, drive::boot_timeout(&p.dir, a.verify.boot_timeout))?;
            for r in &run.results {
                println!(">>> {}", r.cmd);
                r.lines.iter().for_each(|l| println!("{l}"));
            }
            let mut bad = 0;
            for f in &run.failures {
                eprintln!("FAIL: {f}");
                bad += 1;
            }
            bad += report_findings(logscan::scan_for(&run.log, &ids, &script::ignore_with(&st, &a.verify.ignore), in_pack));
            if !run.clean_exit || !run.crash_reports.is_empty() {
                eprintln!("FAIL: the server did not stop cleanly (crash reports: {:?})", run.crash_reports);
                bad += 1;
            }
            println!("server: boot {:.1}s, total {:.1}s, log {}", run.boot.unwrap_or_default().as_secs_f64(), run.total.as_secs_f64(), p.test().join("server.log").display());
            Ok(i32::from(bad > 0))
        }
        "client" => {
            let shots = a.shots.clone().unwrap_or_else(|| p.dir.join("verify/screenshots"));
            let st = steps(&a, &p.dir, "@wait 2\n@shot start\n")?;
            let run = drive::run_client(&p, &s, &st, &shots)?;
            run.answers.iter().for_each(|l| println!("{l}"));
            println!("gui scale at the start {} (window {}x{}): @click and click-at take GUI pixels, @click-ui screen pixels", run.gui_scale, run.window.0, run.window.1);
            let mut bad = 0;
            for l in script::failed_replies(&run.answers).iter().chain(&run.failures) {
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
            bad += report_findings(logscan::scan_for(&run.log, &ids, &script::ignore_with(&st, &a.verify.ignore), in_pack));
            println!("client: boot {:.1}s, total {:.1}s, log {}", run.boot.as_secs_f64(), run.total.as_secs_f64(), p.test().join("client.log").display());
            Ok(i32::from(bad > 0))
        }
        "package" => {
            // Information only: a licence never stops packing.
            let licence = fs::read_to_string(p.dir.join("horizon-mod.toml"))
                .ok()
                .and_then(|t| t.parse::<toml::Table>().ok())
                .map(|t| {
                    let from = t.get("ported_from").and_then(|f| f.get("license")).and_then(|v| v.as_str());
                    from.or_else(|| t.get("license").and_then(|v| v.as_str())).unwrap_or_default().to_owned()
                })
                .unwrap_or_default();
            if let Some(w) = crate::official::distribution_warning(&licence) {
                eprintln!("{w}");
            }
            let f = pack(&p, a.pin.as_deref())?;
            println!("packed and validated {}", f.display());
            Ok(0)
        }
        "verify" => {
            a.verify.profile = Some(verify_profile(a.profile));
            let checks = verify::run(&p, &s, &a.verify)?;
            let f = p.dir.join("VERIFY.md");
            let md = verify::keep_manual(&fs::read_to_string(&f).unwrap_or_default(), verify::report(&p, &checks, started.elapsed()));
            // The previous run's evidence (often the vanilla baseline a port is compared with) stays readable.
            let _ = fs::rename(&f, p.dir.join("VERIFY.prev.md"));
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

/// Prints findings (`FAIL` for real problems, `WARN` for known data warnings of a pack run); returns the number of failures.
fn report_findings(findings: Vec<logscan::Finding>) -> i32 {
    let mut bad = 0;
    for f in findings {
        if f.kind == logscan::Kind::Warning {
            eprintln!("WARN [data]: {}", f.line);
        } else {
            eprintln!("FAIL [{}]: {}", f.kind.word(), f.line);
            bad += 1;
        }
    }
    bad
}

/// `build-pack` and `pack-check`: several crates at once.
fn run_pack(command: &str, a: Args, started: Instant) -> Result<i32, String> {
    let crates: Vec<PathBuf> = a.dir.into_iter().chain(a.script).chain(a.rest).collect();
    if crates.is_empty() {
        return Err(format!("which crates? ({command} <crate>... : folders `convert` wrote)"));
    }
    if command == "pack-check" {
        let r = crate::packcheck::check(&crates)?;
        crate::packcheck::print(&r);
        return Ok(i32::from(!r.conflicts.is_empty()));
    }
    let out = a.out.unwrap_or_else(|| "pack".into());
    let s = Settings::resolve(&out, &a.over);
    let (exe, left) = crate::pack::build(&crates, &out, &s, a.profile.unwrap_or(Profile::Debug), a.force)?;
    println!("built {} mods in {:.0}s: {}", crates.len() - left.len(), started.elapsed().as_secs_f64(), exe.display());
    println!("run with `horizon-mod-porter server-pack {}` / `client-pack`, or {} (Servidor.bat, Jugar.bat)", out.display(), crate::pack::project(&out).run().display());
    if !left.is_empty() {
        eprintln!("FAIL: left out of the pack: {}", crate::pack::left_out(&left));
    }
    Ok(i32::from(!left.is_empty()))
}

/// The scenarios of `crates` in the order given, `(crate id, scenario file)`, servers before clients per crate.
fn pack_scenarios(crates: &[PathBuf], client: bool) -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    for c in crates {
        let id = c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for ext in ["server", "client"].into_iter().filter(|e| client || *e == "server") {
            let mut v: Vec<PathBuf> = fs::read_dir(c.join("scenarios")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == ext)).collect();
            v.sort();
            out.extend(v.into_iter().map(|p| (id.clone(), p)));
        }
    }
    out
}

/// `verify-pack <library> <dependent>...`: one pack of the listed crates, then each crate's own scenarios on it.
fn verify_pack(a: Args, started: Instant) -> Result<i32, String> {
    let crates: Vec<PathBuf> = a.dir.into_iter().chain(a.script).chain(a.rest).collect();
    let first = crates.first().ok_or("which crates? (verify-pack <library> <dependent>...)")?;
    let out = a.out.unwrap_or_else(|| first.join("target/kit/with-dependents"));
    let s = Settings::resolve(&out, &a.over);
    let (_, left) = crate::pack::build(&crates, &out, &s, a.profile.unwrap_or(Profile::Debug), a.force)?;
    let p = crate::pack::project(&out);
    let ids = crate::pack::ids(&p);
    // Every crate's scenario configs (`@config` folders too) and game-folder files, in list order (a later crate's file wins).
    let staged = out.join("scenarios");
    let _ = fs::remove_dir_all(&staged);
    for c in &crates {
        for sub in fs::read_dir(c.join("scenarios")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
            crate::decompile::copy_tree(&sub.path(), &staged.join(sub.file_name()))?;
        }
    }
    let row = |id: &str, name: &str, status: &str, secs: f64, why: &str| format!("| {id} | {name} | {status} | {secs:.0} s | {} |", why.replace('|', "\\|").replace('\n', " ").chars().take(300).collect::<String>());
    let mut rows: Vec<String> = left.iter().map(|(id, why)| row(id, "left out of the pack", "FAIL", 0.0, why)).collect();
    for (id, file) in pack_scenarios(&crates, !a.verify.no_client).into_iter().filter(|(id, _)| !left.iter().any(|l| l.0 == *id)) {
        let t = Instant::now();
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut st = script::parse(&fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?)?;
        let mut fails: Vec<String> = vec![];
        let result = if name.ends_with(".server") {
            script::default_property(&mut st, "pause-when-empty-seconds", "-1");
            drive::run_server(&p, &s, &st, drive::boot_timeout(&p.dir, a.verify.boot_timeout)).map(|run| {
                fails.extend(run.failures.iter().cloned());
                if !run.clean_exit || !run.crash_reports.is_empty() {
                    fails.push(format!("the server did not stop cleanly (crash reports: {:?})", run.crash_reports));
                }
                run.log
            })
        } else {
            let shots = out.join("verify/screenshots").join(format!("{id}-{}", name.trim_end_matches(".client")));
            drive::run_client(&p, &s, &st, &shots).map(|run| {
                fails.extend(script::failed_replies(&run.answers));
                fails.extend(run.failures.iter().cloned());
                fails.extend(run.shots.iter().filter(|f| png_region(f).is_ok_and(|r| r.flagged)).map(|f| format!("missing texture in {}", f.display())));
                run.log
            })
        };
        match result {
            Ok(log) => fails.extend(logscan::scan_for(&log, &ids, &script::ignore_with(&st, &a.verify.ignore), true).into_iter().filter(|f| f.kind != logscan::Kind::Warning).map(|f| f.line)),
            Err(e) => fails.push(e),
        }
        let status = if fails.is_empty() { "PASS" } else { "FAIL" };
        println!("{status:5} {id}/{name} {:.0}s", t.elapsed().as_secs_f64());
        fails.iter().take(5).for_each(|f| eprintln!("  {f}"));
        rows.push(row(&id, &format!("`{name}`"), status, t.elapsed().as_secs_f64(), fails.first().map_or("", String::as_str)));
    }
    let failed = rows.iter().filter(|r| r.contains("| FAIL |")).count();
    let md = format!(
        "# verify-pack\n\nverify-pack: {} ({} of {} scenarios failed), {:.0} s. Pack of {} in `{}`.\n\n| crate | scenario | status | time | first failure |\n|---|---|---|---|---|\n{}\n",
        if failed == 0 { "PASS" } else { "FAIL" },
        failed,
        rows.len(),
        started.elapsed().as_secs_f64(),
        crates.iter().map(|c| format!("`{}`", c.display())).collect::<Vec<_>>().join(", "),
        out.display(),
        rows.join("\n")
    );
    let f = out.join("VERIFY.md");
    let md = verify::keep_manual(&fs::read_to_string(&f).unwrap_or_default(), md);
    fs::write(&f, md).map_err(|e| format!("{}: {e}", f.display()))?;
    println!("written {}", f.display());
    Ok(i32::from(failed > 0 || rows.is_empty()))
}

/// The first converted crate (a folder with `horizon-mod.toml`) under `out`, for `warm` without an argument.
fn first_crate(out: &std::path::Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(out).ok()?.flatten().map(|e| e.path()).filter(|p| p.join("horizon-mod.toml").is_file()).collect();
    v.sort();
    v.into_iter().next()
}

/// Top-level folders of a crate that belong to the porting kit, never to the package.
const KIT_DIRS: &[&str] = &["decompiled", "target", "verify", "scenarios", ".git", ".horizon", ".cargo", "java-source", "source", "remapped"];

/// Top-level folders a package never holds either: tests, demo crates and examples (the packer refuses their `.rs`/`.toml`).
const NON_PACKAGE_DIRS: &[&str] = &["tests", "demo", "examples"];

/// Copies the crate to `to` without the kit folders (`decompiled/`, `target/`, `verify/`, `scenarios/`...),
/// top-level `tests/`, `demo/`, `examples/`, any nested `target/` outside `assets/` and `data/` (a demo crate's build folder made packing take minutes),
/// `src/ported/` and `src/ported.orig-*/`, so packing never sees or includes them.
pub fn stage_for_package(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
            let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let top = !rel.contains('/');
            if path.is_dir() {
                let content = rel.starts_with("assets/") || rel.starts_with("data/");
                if (top && (KIT_DIRS.contains(&name.as_str()) || NON_PACKAGE_DIRS.contains(&name.as_str())))
                    || (name == "target" && !content)
                    || rel == "src/ported" || rel.starts_with("src/ported.orig-") {
                    continue;
                }
                walk(root, &path, to)?;
            } else {
                let dest = to.join(&rel);
                fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                fs::copy(&path, &dest).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        Ok(())
    }
    walk(from, from, to)
}

/// The mod's `.hmod` at `<crate>/target/horizon-mod/<id>.hmod`, packed and read back with
/// horizon-mod-package's own checks (manifest, native pins, content files, dependencies).
/// `pin` replaces the `[native] horizon` commit (for a local Horizon build); the files are then
/// also unpacked to `<crate>/target/horizon-mod/staged/<id>/`, a project folder for
/// `horizon-launcher native-build`.
pub fn pack(p: &Project, pin: Option<&str>) -> Result<PathBuf, String> {
    // Pack a copy without the kit folders: decompiled code never ends up in a `.hmod`, and the
    // package reader never trips over files that are not the mod's.
    let stage = p.dir.join("target/horizon-mod/pack-stage");
    let _ = fs::remove_dir_all(&stage);
    crate::kit::sync_native_pins(&p.dir)?;
    stage_for_package(&p.dir, &stage)?;
    let packed = pack_from(p, &stage, pin);
    let _ = fs::remove_dir_all(&stage);
    packed
}

fn pack_from(p: &Project, root: &std::path::Path, pin: Option<&str>) -> Result<PathBuf, String> {
    use horizon_mod_package::{Content, Package};
    let package = Package::read(root)?;
    Content::read(root, &package.manifest).map_err(|e| format!("content: {e}"))?;
    let mut files = package.directory_files(root)?;
    let mut text = String::from_utf8(files.remove("horizon-mod.toml").ok_or("no manifest")?).map_err(|e| e.to_string())?;
    if let Some(pin) = pin {
        if pin.len() != 40 || !pin.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(format!("--pin needs a 40-character lowercase commit, got {pin:?}"));
        }
        // The `[native] horizon` line, whatever commit convert pinned (the compiled-in one or a checkout's HEAD).
        text = crate::kit::pin_native(&text, pin, horizon_mod_package::mixins_tool::REV);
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
mod kit_tests {
    use super::*;

    #[test]
    fn verify_pack_runs_each_crates_scenarios_in_list_order() {
        let t = crate::convert::Scratch::new("vpack").unwrap();
        for (c, files) in [("lib", vec!["b.server", "a.client", "a.server"]), ("dep", vec!["x.server", "notes.md"])] {
            fs::create_dir_all(t.0.join(c).join("scenarios")).unwrap();
            for f in files {
                fs::write(t.0.join(c).join("scenarios").join(f), "").unwrap();
            }
        }
        let names = |client| pack_scenarios(&[t.0.join("lib"), t.0.join("dep")], client).into_iter().map(|(c, f)| format!("{c}/{}", f.file_name().unwrap().to_string_lossy())).collect::<Vec<_>>();
        assert_eq!(names(true), ["lib/a.server", "lib/b.server", "lib/a.client", "dep/x.server"]);
        assert_eq!(names(false), ["lib/a.server", "lib/b.server", "dep/x.server"]);
    }

    #[test]
    fn staging_leaves_out_the_kit_folders() {
        let t = crate::convert::Scratch::new("stage").unwrap();
        let (from, to) = (t.0.join("tm"), t.0.join("stage"));
        for f in ["src/lib.rs", "src/ported/a.rs", "src/ported.orig-1/a.rs", "decompiled/META-INF/x.toml", "target/kit/y.rs", "verify/screenshots/a.png", "scenarios/u0.server", "data/tm/horizon/block/a.json", "assets/tm/verify/keep.json", "horizon-mod.toml", "tests/consumer.rs", "demo/.cargo/config.toml", "demo/target/debug/x.o", "examples/a.rs", "sub/target/y", "data/tm/target/keep.json"] {
            fs::create_dir_all(from.join(f).parent().unwrap()).unwrap();
            fs::write(from.join(f), "x").unwrap();
        }
        stage_for_package(&from, &to).unwrap();
        for kept in ["src/lib.rs", "data/tm/horizon/block/a.json", "assets/tm/verify/keep.json", "horizon-mod.toml", "data/tm/target/keep.json"] {
            assert!(to.join(kept).is_file(), "{kept} missing");
        }
        for gone in ["src/ported", "src/ported.orig-1", "decompiled", "target", "verify", "scenarios", "tests", "demo", "examples", "sub/target"] {
            assert!(!to.join(gone).exists(), "{gone} was copied");
        }
    }

    #[test]
    fn server_bots_flag_is_a_first_bots_step() {
        let a = parse(["out/tm", "s.server", "--bots", "2", "--horizon-bots", "x.exe"].map(String::from).to_vec()).unwrap();
        let t = crate::convert::Scratch::new("botsflag").unwrap();
        fs::write(t.0.join("s.server"), "say hi\n").unwrap();
        let st = steps(&Args { script: Some(t.0.join("s.server")), ..a }, &t.0, "").unwrap();
        assert_eq!(st[0], script::Step::Bots(2, vec![]));
        assert_eq!(st[1], script::Step::Cmd("say hi".into()));
        assert!(parse(vec!["--bots".into(), "0".into()]).is_err());
        assert!(parse(vec!["--verbose".into()]).unwrap().verbose);
    }

    #[test]
    fn verify_builds_debug_like_build_and_scripts_resolve_under_the_crate() {
        assert_eq!(verify_profile(None), Profile::Debug);
        assert_eq!(verify_profile(Some(Profile::Release)), Profile::Release);
        let t = crate::convert::Scratch::new("res").unwrap();
        fs::create_dir_all(t.0.join("scenarios")).unwrap();
        fs::write(t.0.join("scenarios/u0.server"), "say x").unwrap();
        assert_eq!(resolve_script(&t.0, std::path::Path::new("scenarios/u0.server")), t.0.join("scenarios/u0.server"));
        assert_eq!(resolve_script(&t.0, std::path::Path::new("nope.server")), PathBuf::from("nope.server"));
    }
}

#[cfg(test)]
mod sdk_dependency_tests {
    #[test]
    fn the_packed_manifest_uses_the_sdk_path() {
        let c = "[dependencies]\n# horizon-mod-api = { path = \"../x\" }\nhorizon-mod-api = { git = \"https://github.com/KubePixel/kuberizon\", rev = \"abc\" }\nserde = \"1\"\n";
        let out = super::sdk_api_dependency(c);
        assert!(out.contains(r#"horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }"#));
        assert!(!out.contains("git = "));
        assert!(out.contains("# horizon-mod-api = { path = \"../x\" }") && out.contains("serde = \"1\""));
    }
}



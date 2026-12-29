//! Building the crate tests and the runner, and driving the packaged dedicated server and the real
//! client (through `horizon-ctl`) against a test folder next to the converted crate.
use crate::{
    kit::{self, Horizon},
    script::{self, Step, Sync},
    settings::{Project, Settings},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

const REPO: &str = "https://github.com/KubePixel/kuberizon";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Profile {
    Debug,
    Release,
    /// Horizon's `fast` profile: optimized, quick to link.
    Fast,
}

impl Profile {
    pub fn dir(self) -> &'static str {
        match self {
            Profile::Debug => "debug",
            Profile::Release => "release",
            Profile::Fast => "fast",
        }
    }
    fn args(self) -> Vec<&'static str> {
        match self {
            Profile::Debug => vec![],
            Profile::Release => vec!["--release"],
            Profile::Fast => vec!["--profile", "fast"],
        }
    }
}

fn read_lines_lossy(path: &Path) -> Vec<String> {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn tail(lines: &[String], n: usize) -> String {
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Runs `cmd` with output into `log`; Ok(()) when it exits 0 within `timeout`.
fn run_logged(cmd: Command, log: &Path, timeout: Duration) -> Result<(), String> {
    run_logged_with(cmd, log, timeout, |_| {})
}

/// [`run_logged`], with `spawned` called on the child as soon as it runs.
fn run_logged_with(mut cmd: Command, log: &Path, timeout: Duration, spawned: impl Fn(&Child)) -> Result<(), String> {
    fs::create_dir_all(log.parent().unwrap()).map_err(|e| e.to_string())?;
    let out = fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("cannot start {:?}: {e}", cmd.get_program()))?;
    spawned(&child);
    let start = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) if s.success() => return Ok(()),
            Some(s) => {
                return Err(format!("exit {s}; last lines of {}:\n{}", log.display(), tail(&read_lines_lossy(log), 25)));
            }
            None if start.elapsed() > timeout => {
                let _ = child.kill();
                return Err(format!("timed out after {timeout:?}; see {}", log.display()));
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// A build failure another agent's use of the shared target folder causes, not the code.
#[derive(Debug, PartialEq)]
enum Shared {
    /// `LNK1207`: a PDB left by another toolchain or an interrupted link; the linker asks to delete it and rebuild.
    StalePdb(PathBuf),
    /// An executable cargo must replace is running (another agent's `porter-bots.exe`).
    Locked(String),
}

/// Which of the two shared-folder failures a cargo log shows; None when it holds any other error (a compile error, a failed test).
fn shared_failure(log: &[String]) -> Option<Shared> {
    const PART_OF_IT: [&str; 5] = ["error: linking with", "error: could not compile", "error: aborting due to", "error: failed to remove file", "error: failed to link or copy"];
    if log.iter().any(|l| l.starts_with("error") && !PART_OF_IT.iter().any(|p| l.starts_with(p))) {
        return None;
    }
    // The path between the quotes around `ext`, whatever language the linker speaks.
    let quoted = |l: &str, ext: &str| {
        let end = l.to_ascii_lowercase().find(ext)? + ext.len();
        let start = l[..end].rfind(['\'', '"', '`'])? + 1;
        Some(l[start..end].to_owned())
    };
    if let Some(pdb) = log.iter().filter(|l| l.contains("LNK1207")).find_map(|l| quoted(l, ".pdb")) {
        return Some(Shared::StalePdb(pdb.into()));
    }
    let denied = log.iter().any(|l| l.contains("(os error 5)") || l.contains("(os error 32)"));
    log.iter().filter(|l| l.contains("LNK1104") || denied && l.starts_with("error: failed to")).find_map(|l| quoted(l, ".exe")).map(Shared::Locked)
}

/// Retries of a build that fails on the shared target folder: a deleted stale PDB is soon rebuilt, a locked executable stays
/// so while another agent's scenario runs (15 min, `LOCK_WAIT` between two).
const PDB_RETRIES: usize = 6;
const LOCK_RETRIES: usize = 45;
const LOCK_WAIT: Duration = Duration::from_secs(20);

/// `run_logged` for cargo in the shared target folder `target`: a stale PDB is deleted and a locked executable waited for
/// (`wait` each time), then the command runs again, a bounded number of times. Any other failure is returned at once.
fn run_cargo(cmd: impl Fn() -> Command, log: &Path, timeout: Duration, target: &Path, wait: Duration) -> Result<(), String> {
    let mut tries = 0;
    loop {
        let Err(e) = run_logged(cmd(), log, timeout) else { return Ok(()) };
        let Some(cause) = shared_failure(&read_lines_lossy(log)) else { return Err(e) };
        let (what, retries) = match &cause {
            Shared::StalePdb(p) => (format!("stale PDB in the shared target folder (LNK1207): {}", p.display()), PDB_RETRIES),
            Shared::Locked(exe) => (format!("{exe} is locked: another run is using it in the shared target folder"), LOCK_RETRIES),
        };
        if tries >= retries {
            return Err(format!("{what}; still so after {retries} retries, not an error of this crate: run again later\n{e}"));
        }
        tries += 1;
        match cause {
            Shared::StalePdb(p) => {
                if !p.starts_with(target) || p.components().any(|c| c == std::path::Component::ParentDir) {
                    return Err(format!("{what}: outside {}, delete it by hand\n{e}", target.display()));
                }
                eprintln!("{what}: deleting it and building again (retry {tries} of {retries})");
                if fs::remove_file(&p).is_err() {
                    std::thread::sleep(wait);
                }
            }
            Shared::Locked(_) => {
                eprintln!("{what}: trying again in {} s (retry {tries} of {retries})", wait.as_secs());
                std::thread::sleep(wait);
            }
        }
    }
}

/// `--config` arguments that point the pinned git dependency at a local Horizon checkout.
pub fn patch_args(h: &Horizon) -> Vec<String> {
    match h {
        Horizon::Git => vec![],
        Horizon::Path(src) => [REPO, kit::OLD_REPO]
            .into_iter()
            .flat_map(|repo| {
                ["--config".to_owned(), format!("patch.\"{repo}\".horizon-mod-api.path=\"{}/crates/horizon-mod-api\"", kit::toml_path(src))]
            })
            .collect(),
    }
}

/// `cargo test` in the converted crate.
pub fn crate_tests(p: &Project, s: &Settings) -> Result<(), String> {
    // The runner's features for optional library dependencies, so `if_installed!` code is tested as it runs.
    let features = kit::linked_features(&p.dir);
    let cmd = || {
        let mut c = Command::new("cargo");
        // The shared target folder: Horizon is already compiled there (a second target costs a cold ~4 min build).
        c.arg("test").args(patch_args(&s.horizon())).env("CARGO_TARGET_DIR", &s.target_dir).current_dir(&p.dir);
        if !features.is_empty() {
            c.arg("--features").arg(features.join(","));
        }
        c
    };
    run_cargo(cmd, &p.test().join("cargo-test.log"), Duration::from_secs(3600), &s.target_dir, LOCK_WAIT)
}

/// Builds the runner crate (rewriting its generated files first) and returns the executable.
/// Every mod's runner builds in the one shared `s.target_dir`, so Horizon compiles once.
pub fn build_runner(p: &Project, s: &Settings, profile: Profile) -> Result<PathBuf, String> {
    let horizon = s.horizon();
    kit::write_runner(&p.dir, &p.id, &p.version, &horizon)?;
    cargo_build_runner(p, s, profile)
}

/// `cargo build` of the runner already written in `<p>/target/kit/runner` (also the pack's).
pub fn cargo_build_runner(p: &Project, s: &Settings, profile: Profile) -> Result<PathBuf, String> {
    let target = &s.target_dir;
    let cmd = || {
        let mut c = Command::new("cargo");
        // a pack hears of every crate that does not compile at once
        c.args(["build", "--keep-going"])
            .args(profile.args())
            .arg("--manifest-path")
            .arg(kit::kit_dir(&p.dir).join("runner/Cargo.toml"))
            .env("CARGO_TARGET_DIR", target);
        c
    };
    eprintln!("building the runner ({} profile) in {} (first build ~6-15 min, later 20-45 s); log: {}", profile.dir(), target.display(), p.test().join("build-runner.log").display());
    run_cargo(cmd, &p.test().join("build-runner.log"), Duration::from_secs(7200), target, LOCK_WAIT)?;
    // `client` needs horizon-ctl: a bin of horizon-client-lib, already compiled here, so this costs one link.
    if s.ctl().is_err() && matches!(s.horizon(), kit::Horizon::Path(_)) {
        let mut c = cmd();
        c.args(["-p", "horizon-client-lib", "--bin", "horizon-ctl"]);
        run_logged(c, &p.test().join("build-ctl.log"), Duration::from_secs(3600))?;
    }
    let exe = target.join(profile.dir()).join(format!("{}-runner{}", p.id, std::env::consts::EXE_SUFFIX));
    exe.is_file().then_some(exe.clone()).ok_or(format!("{} was not produced", exe.display()))
}

/// Pre-builds the runner's dependencies (Horizon itself) in the shared target folder, without
/// the mod crate, so the first real `build` of every mod only compiles the mod.
pub fn warm(p: &Project, s: &Settings, profile: Profile) -> Result<(), String> {
    let horizon = s.horizon();
    kit::write_runner(&p.dir, &p.id, &p.version, &horizon)?;
    let mut c = Command::new("cargo");
    c.arg("build")
        .args(profile.args())
        .arg("--manifest-path")
        .arg(kit::kit_dir(&p.dir).join("runner/Cargo.toml"))
        .args(["-p", "horizon-client", "-p", "horizon-mod-host", "-p", "horizon-mod-api", "-p", "horizon-mod-package"])
        .env("CARGO_TARGET_DIR", &s.target_dir);
    run_logged(c, &p.test().join("warm.log"), Duration::from_secs(7200))
}

/// Runner plus package under `<crate>/run/`.
pub fn build(p: &Project, s: &Settings, profile: Profile) -> Result<(), String> {
    kit::sync_native_pins(&p.dir)?;
    let stamp = built_stamp(p);
    let started = std::time::SystemTime::now();
    let exe = build_runner(p, s, profile)?;
    let _lock = run_lock(p)?;
    kit::assemble(&p.dir, &p.run(), &p.id, &p.name, &exe, s.resources.as_deref())?;
    // Dated at the build's start, so a file edited while it ran counts as newer.
    let io = |e: std::io::Error| format!("{}: {e}", stamp.display());
    fs::write(&stamp, profile.dir()).map_err(io)?;
    fs::File::options().write(true).open(&stamp).and_then(|f| f.set_modified(started)).map_err(io)
}

/// The last finished build's profile, dated at its start.
fn built_stamp(p: &Project) -> PathBuf {
    kit::kit_dir(&p.dir).join("built")
}

/// Why the packaged build is not of the sources as they are now: none finished, or a file of the crate (or of a ported
/// library it links) is newer. `None`: up to date.
/// shortcut: a Horizon checkout that moved on is not seen (its commits would rebuild it all); `build` follows it.
pub fn stale(p: &Project) -> Option<String> {
    let Some(built) = fs::metadata(built_stamp(p)).and_then(|m| m.modified()).ok().filter(|_| p.exe().is_file()) else {
        return Some("no finished build".into());
    };
    fn newer(f: &Path, built: std::time::SystemTime) -> Option<PathBuf> {
        let m = fs::metadata(f).ok()?;
        if m.is_dir() {
            return fs::read_dir(f).ok()?.flatten().find_map(|e| newer(&e.path(), built));
        }
        m.modified().is_ok_and(|t| t > built).then(|| f.to_owned())
    }
    std::iter::once(p.dir.clone())
        .chain(kit::linked_libraries(&p.dir).into_iter().map(|l| l.dir))
        .flat_map(|d| ["src", "assets", "data", "Cargo.toml", "horizon-mod.toml", "build.rs"].map(|f| d.join(f)))
        .find_map(|f| newer(&f, built))
        .map(|f| format!("{} is newer", f.display()))
}

/// `client` / `server`: builds first when the packaged build is stale, in `chosen` or else the last build's profile.
pub fn build_if_stale(p: &Project, s: &Settings, chosen: Option<Profile>) -> Result<(), String> {
    let Some(why) = stale(p) else { return Ok(()) };
    let last = match fs::read_to_string(built_stamp(p)).unwrap_or_default().as_str() {
        "release" => Profile::Release,
        "fast" => Profile::Fast,
        _ => Profile::Debug,
    };
    eprintln!("building first: {why} (the packaged build would be stale)");
    build(p, s, chosen.unwrap_or(last))
}

// ---------------------------------------------------------------------------------------- server

#[derive(Debug, Default)]
pub struct CmdResult {
    pub cmd: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ServerRun {
    pub log: Vec<String>,
    pub results: Vec<CmdResult>,
    pub boot: Option<Duration>,
    pub clean_exit: bool,
    pub crash_reports: Vec<String>,
    /// Failed `@expect` and `@reject` steps.
    pub failures: Vec<String>,
    pub total: Duration,
}

// The whitelist is off (a bot or a second client could never join otherwise) and creative flight is forced (bots fly).
const PROPERTIES: &str = "difficulty=peaceful\ngamemode=creative\nforce-gamemode=true\nallow-flight=true\nwhite-list=false\nenforce-whitelist=false\n\
    level-type=minecraft\\:flat\ngenerate-structures=false\nonline-mode=false\n\
    spawn-protection=0\nview-distance=6\nsimulation-distance=6\nserver-port=25590\nquery.port=25590\nenable-status=true\n";

/// `PROPERTIES` with the setup directives' keys replaced (or added).
fn properties(setup: &script::Setup) -> String {
    let mut lines: Vec<String> = PROPERTIES.lines().map(str::to_owned).collect();
    for (k, v) in &setup.props {
        let line = format!("{k}={v}");
        match lines.iter_mut().find(|l| l.split('=').next() == Some(k.as_str())) {
            Some(l) => *l = line,
            None => lines.push(line),
        }
    }
    lines.join("\n") + "\n"
}

/// Held while a server or client runs in the crate's test folder, or its package is replaced: a second run there would wipe
/// the first one's world, so it waits. The system frees the lock of a run that died.
fn run_lock(p: &Project) -> Result<fs::File, String> {
    fs::create_dir_all(p.test()).map_err(|e| e.to_string())?;
    let path = p.test().join("run.lock");
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    let f = open_lock(&path)?;
    match f.try_lock() {
        Ok(()) => return Ok(f),
        Err(fs::TryLockError::WouldBlock) => {}
        Err(fs::TryLockError::Error(e)) => return Err(io(e)),
    }
    eprintln!("another run of this crate is using {}: waiting for it to end", p.test().display());
    f.lock().map_err(io)?;
    Ok(f)
}

fn open_lock(path: &Path) -> Result<fs::File, String> {
    fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Held while a game client runs: one client per machine (window, graphics memory, ports), so a client run of
/// another crate or another agent waits for it instead of starting a second window.
fn client_lock() -> Result<fs::File, String> {
    let dir = crate::decompile::cache_dir().ok_or("no cache folder (set LOCALAPPDATA, XDG_CACHE_HOME or HOME)")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    queue_lock(&dir, Duration::from_secs(2))
}

/// `client-run.lock` in `dir`, in order of arrival: each run holds a lock on a ticket file of its own, named by its start time,
/// and only the one with no live ticket before it tries (every `poll`).
fn queue_lock(dir: &Path, poll: Duration) -> Result<fs::File, String> {
    let path = dir.join("client-run.lock");
    let f = open_lock(&path)?;
    let (ticket, name) = take_ticket(dir)?;
    let started = Instant::now();
    let mut said = None;
    let got = loop {
        let (before, waiting) = queue_position(dir, &name);
        if before == 0 {
            match f.try_lock() {
                Ok(()) => break Ok(f),
                Err(fs::TryLockError::WouldBlock) => {}
                Err(fs::TryLockError::Error(e)) => break Err(format!("{}: {e}", path.display())),
            }
        }
        if said.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(60)) {
            eprintln!(
                "another game client is running on this machine: queue position {} of {waiting} waiting, {:.0} min waited so far ({})",
                before + 1,
                started.elapsed().as_secs_f64() / 60.0,
                path.display()
            );
            said = Some(Instant::now());
        }
        std::thread::sleep(poll);
    };
    drop(ticket);
    let _ = fs::remove_file(dir.join(name));
    if said.is_some() {
        eprintln!("the game client is free after {:.0} s of waiting", started.elapsed().as_secs_f64());
    }
    got
}

const TICKET: &str = "client-wait-";

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// A new ticket in `dir`, locked while its owner lives, and its file name (they sort by start time).
fn take_ticket(dir: &Path) -> Result<(fs::File, String), String> {
    let mut ms = now_ms();
    loop {
        let name = format!("{TICKET}{ms:020}-{}.lock", std::process::id());
        match fs::OpenOptions::new().create_new(true).write(true).open(dir.join(&name)) {
            Ok(f) => {
                f.lock().map_err(|e| format!("{name}: {e}"))?;
                return Ok((f, name));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => ms += 1,
            Err(e) => return Err(format!("{}: {e}", dir.join(name).display())),
        }
    }
}

/// How many live tickets of `dir` come before `me`, and how many live ones there are. A ticket nobody holds is of a run that
/// died: not counted, and deleted once it is a minute old (a younger one may be between its creation and its lock).
fn queue_position(dir: &Path, me: &str) -> (usize, usize) {
    let names = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    let live: Vec<String> = names
        .filter(|n| {
            let Some(ms) = n.strip_prefix(TICKET).filter(|r| r.ends_with(".lock")).and_then(|r| r.split('-').next()?.parse::<u128>().ok()) else { return false };
            let held = n == me || fs::File::open(dir.join(n)).is_ok_and(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)));
            if !held && ms + 60_000 < now_ms() {
                let _ = fs::remove_file(dir.join(n));
            }
            held
        })
        .collect();
    (live.iter().filter(|n| n.as_str() < me).count(), live.len())
}

/// A port no one listens on now (the OS picks it). shortcut: another process may take it before the server binds, rare enough for test runs.
fn free_port() -> Result<String, String> {
    let l = std::net::TcpListener::bind("0.0.0.0:0").map_err(|e| format!("no free port: {e}"))?;
    Ok(l.local_addr().map_err(|e| e.to_string())?.port().to_string())
}

/// `text` (server.properties) with `server-port` and `query.port` set to `port`.
fn with_port(text: &str, port: &str) -> String {
    let mut lines: Vec<String> = text.lines().filter(|l| !l.starts_with("server-port=") && !l.starts_with("query.port=")).map(str::to_owned).collect();
    lines.push(format!("server-port={port}"));
    lines.push(format!("query.port={port}"));
    lines.join("\n") + "\n"
}

/// Why a server did not come up: the reason, the lines that look like the cause, the last 40 log lines.
pub fn boot_failure(reason: &str, log: &[String], log_file: &Path) -> String {
    // The loader's own "content not loaded: <file>: <why>" lines first (a bad content value), then flagged lines.
    let root = |l: &String| {
        let l = l.to_ascii_lowercase();
        l.contains("horizon:") && ["not loaded", "unknown field", "invalid", "expected", "failed"].iter().any(|w| l.contains(w))
    };
    let mut causes: Vec<String> = log.iter().filter(|l| root(l)).map(|l| format!("  {l}")).collect();
    causes.extend(crate::logscan::scan(log, &[], &[]).into_iter().map(|f| format!("  {}", f.line)));
    causes.dedup();
    causes.truncate(6);
    let mut out = reason.to_owned();
    if !causes.is_empty() {
        out += &format!("\nlikely cause (first error lines):\n{}", causes.join("\n"));
    }
    out + &format!("\nlast 40 lines of the server log ({}):\n{}", log_file.display(), tail(log, 40))
}

/// None when `text` is in `log[from..]`; else why not, with the last lines of that output.
pub fn expect_failure(log: &[String], from: usize, after: Option<&str>, text: &str) -> Option<String> {
    let window = &log[from.min(log.len())..];
    if window.iter().any(|l| l.contains(text)) {
        return None;
    }
    let what = after.map_or("the start of the script".to_owned(), |c| format!("`{c}`"));
    let last = if window.is_empty() {
        "  (no output)".to_owned()
    } else {
        window[window.len().saturating_sub(8)..].iter().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n")
    };
    Some(format!("@expect {text:?}: not in the output since {what} (one command's output only; re-run the command for each @expect on a later burst). Last lines of that output:\n{last}"))
}

/// Forwards the lines of `r` to `tx` and, when `log` is given, appends each to that file as it arrives
/// (so `server.log` can be read while the scenario still runs).
fn pipe_lines<R: std::io::Read + Send + 'static>(r: R, tx: mpsc::Sender<String>, log: Option<fs::File>, dup: ModDup) {
    std::thread::spawn(move || {
        let mut log = log;
        for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&l).trim_end().to_owned();
            if !dup.first(&line, 1) {
                continue;
            }
            if let Some(f) = log.as_mut() {
                let _ = writeln!(f, "{line}");
            }
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}

/// A native mod's line can come twice, from the console and from `logs/latest.log`: per line, how many
/// more came from the console (+) than from the file (-), so each record is forwarded once whichever
/// source sees it first, and a line the mod really logs twice still comes twice.
#[derive(Clone, Default)]
struct ModDup(Arc<Mutex<std::collections::HashMap<String, i64>>>);

impl ModDup {
    /// `side` is 1 for the console, -1 for the log file; false when the other side already forwarded `line`.
    fn first(&self, line: &str, side: i64) -> bool {
        if !is_mod_line(line) {
            return true;
        }
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let bal = m.entry(line.trim_end().to_owned()).or_default();
        let dup = *bal * side < 0;
        *bal += side;
        !dup
    }
}

/// Records of native mods (target `mod_<id>`, `log::info!`) go to `logs/latest.log`, and to the console
/// only in newer Horizon builds; this thread follows that file and forwards those lines like console
/// output (once: see [`ModDup`]). Stops after one last pass once `stop` is set.
fn tail_mod_log(path: PathBuf, tx: mpsc::Sender<String>, log: Option<fs::File>, stop: Arc<AtomicBool>, seen: Arc<AtomicBool>, dup: ModDup) {
    std::thread::spawn(move || {
        let (mut pos, mut log) = (0u64, log);
        loop {
            let last = stop.load(Ordering::SeqCst);
            // Reading a big log every 25 ms would cost: look at the size first.
            let grown = fs::metadata(&path).is_ok_and(|m| m.len() != pos);
            if let Some(bytes) = grown.then(|| fs::read(&path).ok()).flatten() {
                if (bytes.len() as u64) < pos {
                    pos = 0;
                }
                let new = &bytes[pos as usize..];
                let end = new.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
                for l in String::from_utf8_lossy(&new[..end]).lines() {
                    if is_mod_line(l) {
                        seen.store(true, Ordering::SeqCst);
                        if !dup.first(l, -1) {
                            continue;
                        }
                        if let Some(f) = log.as_mut() {
                            let _ = writeln!(f, "{l}");
                        }
                        if tx.send(l.trim_end().to_owned()).is_err() {
                            return;
                        }
                    }
                }
                pos += end as u64;
            }
            if last {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    });
}

/// `[12:00:00] [Server thread/INFO]: [mod_x] text`: a record of a native mod's crate.
pub fn is_mod_line(l: &str) -> bool {
    l.split_once("]: ").is_some_and(|(head, msg)| head.starts_with('[') && head.contains('/') && msg.starts_with("[mod_"))
}

fn append_file(path: &Path) -> Option<fs::File> {
    fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Collects lines into `log` until `pred` matches one (Ok(true)), the child's output ends
/// (Ok(false) after `quiet`) or `timeout` passes.
fn drain(rx: &Receiver<String>, log: &mut Vec<String>, timeout: Duration, pred: impl Fn(&str) -> bool) -> bool {
    let end = Instant::now() + timeout;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left.min(Duration::from_millis(500))) {
            Ok(l) => {
                let hit = pred(&l);
                log.push(l);
                if hit {
                    return true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
    false
}

fn wait_exit(child: &mut Child, timeout: Duration) -> Option<bool> {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if let Ok(Some(s)) = child.try_wait() {
            return Some(s.success());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

struct Live {
    child: Child,
    stdin: std::process::ChildStdin,
    rx: Receiver<String>,
    /// Horizon bots started by `@bots`; killed before the server stops.
    bots: Vec<Child>,
    /// Stops the `logs/latest.log` follower; set once the server exited.
    stop: Arc<AtomicBool>,
    /// A line of a mod's own log was seen (commands then wait a moment for the file-borne lines).
    mod_lines: Arc<AtomicBool>,
}

/// Boot timeout: `--boot-timeout` / `HORIZON_PORTER_BOOT_TIMEOUT` (seconds), else 300 s plus 1 s per 50 content files
/// (a cold boot hashes every file: ~27k files took longer than 300 s).
pub fn boot_timeout(dir: &Path, chosen: Option<u64>) -> Duration {
    let chosen = chosen.or_else(|| std::env::var("HORIZON_PORTER_BOOT_TIMEOUT").ok()?.trim().parse().ok());
    Duration::from_secs(chosen.unwrap_or_else(|| 300 + content_files(dir) / 50))
}

/// Content files of a crate (`assets/`, `data/`), or of every mod of a pack folder (no `horizon-mod.toml`; its
/// unpacked mods are `target/kit/run/horizon-native-mods/<id>/`).
fn content_files(dir: &Path) -> u64 {
    let own = count_files(&dir.join("assets")) + count_files(&dir.join("data"));
    if dir.join("horizon-mod.toml").is_file() {
        return own;
    }
    let mods = dir.join("target/kit/run/horizon-native-mods");
    own + fs::read_dir(mods).map_or(0, |r| r.flatten().map(|e| count_files(&e.path().join("assets")) + count_files(&e.path().join("data"))).sum())
}

fn count_files(d: &Path) -> u64 {
    fs::read_dir(d).map_or(0, |r| r.flatten().map(|e| if e.path().is_dir() { count_files(&e.path()) } else { 1 }).sum())
}

fn start_server(p: &Project, resources: &Path, dir: &Path, home: &Path, boot_timeout: Duration, log: &mut Vec<String>) -> Result<(Live, Duration), String> {
    let start = Instant::now();
    // The previous run's log file would be read as this run's.
    let _ = fs::remove_file(dir.join("logs/latest.log"));
    let mut child = Command::new(p.exe())
        .arg("--resources")
        .arg(resources)
        .args(["--dedicated", "--nogui"])
        .current_dir(dir)
        .env("HORIZON_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", p.exe().display()))?;
    let (tx, rx) = mpsc::channel();
    let log_file = p.test().join("server.log");
    let (stop, mod_lines) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let dup = ModDup::default();
    pipe_lines(child.stdout.take().unwrap(), tx.clone(), append_file(&log_file), dup.clone());
    pipe_lines(child.stderr.take().unwrap(), tx.clone(), append_file(&log_file), dup.clone());
    tail_mod_log(dir.join("logs/latest.log"), tx, append_file(&log_file), stop.clone(), mod_lines.clone(), dup);
    let stdin = child.stdin.take().unwrap();
    let mut live = Live { child, stdin, rx, bots: vec![], stop, mod_lines };
    let (deadline, mut crashed) = (start + boot_timeout, None::<Instant>);
    let reason = loop {
        if let Ok(l) = live.rx.recv_timeout(Duration::from_millis(250)) {
            let done = l.contains("Done (");
            if crashed.is_none() && crate::logscan::scan(std::slice::from_ref(&l), &[], &[]).iter().any(|f| f.kind == crate::logscan::Kind::Crash) {
                crashed = Some(Instant::now());
            }
            log.push(l);
            if done {
                return Ok((live, start.elapsed()));
            }
        }
        if let Ok(Some(st)) = live.child.try_wait() {
            while let Ok(l) = live.rx.try_recv() {
                log.push(l);
            }
            if log.iter().any(|l| l.contains("Done (")) {
                return Ok((live, start.elapsed()));
            }
            break format!("the server exited ({st}) after {:.0}s, before it printed `Done (`", start.elapsed().as_secs_f64());
        }
        if crashed.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            break "the server crashed during start and did not exit".to_owned();
        }
        if Instant::now() > deadline {
            break format!("the server did not print `Done (` within {boot_timeout:?}: BOOT TIMEOUT is the cause, not a mod fault (raise it with --boot-timeout SECS or HORIZON_PORTER_BOOT_TIMEOUT)");
        }
    };
    let _ = live.child.kill();
    live.stop.store(true, Ordering::SeqCst);
    Err(boot_failure(&reason, log, &p.test().join("server.log")))
}

/// How long a server may save its world after `stop`: with other builds and games running, 60 s were too few.
const STOP_WAIT: Duration = Duration::from_secs(300);

/// Sends `stop` and waits up to `limit` for the process; true when it exited with success.
fn stop_server(mut live: Live, log: &mut Vec<String>, limit: Duration) -> bool {
    for b in &mut live.bots {
        let _ = b.kill();
        let _ = b.wait();
    }
    let _ = writeln!(live.stdin, "stop");
    let _ = live.stdin.flush();
    let done = wait_exit(&mut live.child, limit);
    if done.is_none() {
        let _ = live.child.kill();
    }
    live.stop.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(l) = live.rx.try_recv() {
        log.push(l);
    }
    if done.is_none() {
        log.push(format!("horizon-mod-porter: the server was still running {} s after `stop` and was killed", limit.as_secs()));
        eprintln!("{}", log[log.len() - 1]);
    }
    done == Some(true)
}

/// Sends one console command and waits for its answer (a `say` marker comes after everything it
/// printed); returns where its output starts in `log`.
fn console(live: &mut Live, log: &mut Vec<String>, n: &mut usize, c: &str) -> Result<usize, String> {
    *n += 1;
    let (marker, from) = (format!("@@done{n}"), log.len());
    writeln!(live.stdin, "{c}\nsay {marker}").and_then(|_| live.stdin.flush()).map_err(|e| format!("server stdin: {e}"))?;
    drain(&live.rx, log, Duration::from_secs(20), |l| l.contains(&marker) && !l.contains("say "));
    if live.mod_lines.load(Ordering::SeqCst) {
        // A mod's own log lines come through its log file a few milliseconds after the console.
        drain(&live.rx, log, Duration::from_millis(150), |_| false);
    }
    Ok(from)
}

/// Whether the only answer in a command's `lines` is vanilla's `argument.pos.unloaded`.
fn not_loaded_yet(lines: &[String]) -> bool {
    let mut answers = lines.iter().filter(|l| l.contains("System chat: ")).peekable();
    answers.peek().is_some() && answers.all(|l| l.ends_with("System chat: That position is not loaded"))
}

/// The `horizon-bots` arguments for `@bots n extra...`: the server's address, the mod-list echo the
/// kit's mod needs, a long run (the kit kills the bots), a report, and `stand` unless a behaviour is asked for.
/// The UUIDs in `lines` written as NBT int arrays (`data get entity .. UUID` answers `[I; a, b, c, d]`).
pub fn uuids_in(lines: &[String]) -> Vec<String> {
    let mut out = vec![];
    for l in lines {
        for part in l.split("[I;").skip(1) {
            let ints: Vec<i32> = part.split(']').next().unwrap_or("").split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if let [a, b, c, d] = ints[..] {
                let v = (u128::from(a as u32) << 96) | (u128::from(b as u32) << 64) | (u128::from(c as u32) << 32) | u128::from(d as u32);
                let h = format!("{v:032x}");
                out.push(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]));
            }
        }
    }
    out
}

/// `@interact` targets (`script::INTERACT_TARGET` pairs) as horizon-bots' `--interact UUID,..`: a selector (`@e[..]`) is
/// resolved through `resolve` (the lines a `execute as SEL run data get entity @s UUID` printed); UUIDs and names pass.
pub fn resolve_interact(extra: &[String], mut resolve: impl FnMut(&str) -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
    let (mut out, mut targets) = (vec![], vec![]);
    let mut it = extra.iter();
    while let Some(a) = it.next() {
        if a != script::INTERACT_TARGET {
            out.push(a.clone());
            continue;
        }
        let t = it.next().ok_or("@interact without a target")?;
        if t.starts_with('@') {
            let found = uuids_in(&resolve(&format!("execute as {t} run data get entity @s UUID"))?);
            if found.is_empty() {
                return Err(format!("@interact {t}: the selector matched no entity"));
            }
            targets.extend(found);
        } else {
            targets.push(t.clone());
        }
    }
    if !targets.is_empty() {
        out.extend(["--interact".to_owned(), targets.join(",")]);
    }
    Ok(out)
}

pub fn bots_args(port: &str, n: u32, extra: &[String], report: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["--server".to_owned(), format!("127.0.0.1:{port}"), "--bots".into(), n.to_string(), "--accept-server-mods".into(), "--seconds".into(), "3600".into(), "--report".into(), report.to_string_lossy().into_owned()].into();
    if !extra.iter().any(|x| x == "--behaviour") {
        a.extend(["--behaviour".into(), if extra.iter().any(|x| x == "--goto") { "goto" } else { "stand" }.into()]);
    }
    a.extend(extra.iter().cloned());
    a
}

/// This crate's own copy of the bots' executable, to run in place of `exe`: cargo cannot replace a running one, so bots in the
/// shared target folder fail the build of another crate there.
fn own_bots(p: &Project, exe: &Path) -> Result<PathBuf, String> {
    let copy = p.test().join(exe.file_name().unwrap_or_default());
    let err = |e| format!("{} -> {}: {e}", exe.display(), copy.display());
    // The scenario's earlier bots may be running from this copy, and a running executable cannot be written.
    // Another run's build, or a virus scan, may hold either file for a moment.
    let mut tries = 0;
    loop {
        let done = fs::read(exe).and_then(|new| if fs::read(&copy).ok() == Some(new) { Ok(()) } else { fs::copy(exe, &copy).map(drop) });
        match done {
            Ok(()) => return Ok(copy),
            Err(e) if tries == 20 || e.kind() == std::io::ErrorKind::NotFound => return Err(err(e)),
            Err(_) => tries += 1,
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Starts `n` bots against the running server and waits until the server logged their joins
/// (a bot that exits early is started again, up to 3 tries).
fn start_bots(p: &Project, s: &Settings, live: &mut Live, log: &mut Vec<String>, port: &str, n: u32, extra: &[String]) -> Result<(), String> {
    let exe = own_bots(p, &s.bots()?)?;
    let (report, out) = (p.test().join("bots.json"), p.test().join("bots.log"));
    let mut why = String::new();
    for attempt in 1..=3 {
        let from = log.len();
        let f = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let mut child = Command::new(&exe)
            .args(bots_args(port, n, extra, &report))
            .stdin(Stdio::null())
            .stdout(f.try_clone().map_err(|e| e.to_string())?)
            .stderr(f)
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
        let end = Instant::now() + Duration::from_secs(45);
        let joined = |log: &[String]| log[from..].iter().filter(|l| l.contains("joined the game")).count() as u32;
        let ok = loop {
            drain(&live.rx, log, Duration::from_millis(300), |_| false);
            if joined(log) >= n {
                break true;
            }
            if let Ok(Some(st)) = child.try_wait() {
                why = format!("the bots exited ({st}) before joining");
                break false;
            }
            if Instant::now() > end {
                why = format!("{} of {n} bots joined within 45 s", joined(log));
                let _ = child.kill();
                break false;
            }
        };
        if ok {
            live.bots.push(child);
            return Ok(());
        }
        let _ = child.wait();
        eprintln!("bots: attempt {attempt} failed ({why})");
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(format!("@bots {n}: {why}; bots output ({}):\n{}", out.display(), tail(&read_lines_lossy(&out), 15)))
}

/// Mod config files a scenario needs live in the crate (`scenarios/config/`), so a fresh kit has them too:
/// copied into the game folder's `config/` of every server and client run; `scenarios/gamedir/**` goes to the
/// game folder's root (any other file a mod reads beside `config/`). `config/` starts empty each run, so a file an
/// earlier run wrote (defaults, a `.bak` of a corrected file) never changes the next one. So do the mods' own folders
/// (`Registrar::register_setting`'s values, a mod's storage). A scenario's `@config FOLDER` takes `scenarios/FOLDER/` instead.
fn scenario_config(p: &Project, steps: &[Step], game_dir: &Path) -> Result<(), String> {
    let chosen = steps.iter().rev().find_map(|s| if let Step::Config(f) = s { Some(f.as_str()) } else { None });
    let cfg = p.dir.join("scenarios").join(chosen.unwrap_or("config"));
    if chosen.is_some() && !cfg.is_dir() {
        return Err(format!("@config: no folder {}", cfg.display()));
    }
    let _ = fs::remove_dir_all(game_dir.join("config"));
    let _ = fs::remove_dir_all(game_dir.join("horizon-mods/.horizon-mod-data"));
    // a client's options are per run too: one run's `options-set resourcePacks ...` blacked out the next one
    // (`horizon-mods.txt` has the keys of the mods' own mappings)
    ["options.txt", "horizon-mods.txt"].iter().for_each(|f| drop(fs::remove_file(game_dir.join(f))));
    if cfg.is_dir() {
        crate::decompile::copy_tree(&cfg, &game_dir.join("config"))?;
    }
    let root = p.dir.join("scenarios/gamedir");
    if root.is_dir() {
        crate::decompile::copy_tree(&root, game_dir)?;
    }
    Ok(())
}

/// Empties the kit's client folder but for the game's caches and its player: worlds, packs and files an earlier run or
/// its mod left would show in this one.
fn fresh_client(cwd: &Path) -> Result<(), String> {
    const KEPT: [&str; 5] = [".horizon-cache", "horizon-graphics.txt", "horizon-player.txt", "horizon-mods", "logs"];
    for e in fs::read_dir(cwd).map_err(|e| format!("{}: {e}", cwd.display()))?.flatten() {
        if KEPT.iter().any(|k| e.file_name() == *k) {
            continue;
        }
        let path = e.path();
        let gone = if e.file_type().is_ok_and(|t| t.is_dir()) { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        gone.map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Turns the tutorial off in a client's `options.txt`, unless the scenario's own says otherwise: its toast (`Move with W, A, S
/// and D`) covers a corner of every screenshot.
fn no_tutorial(game_dir: &Path) -> Result<(), String> {
    let file = game_dir.join("options.txt");
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|l| l.starts_with("tutorialStep:")) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    fs::write(&file, text + "tutorialStep:none\n").map_err(|e| format!("{}: {e}", file.display()))
}

/// Starts the packaged dedicated server in `<crate>/test/server`, runs `steps`, stops it.
/// `server.log` is written as lines arrive, so it can be read (or waited on) while the scenario runs.
pub fn run_server(p: &Project, s: &Settings, steps: &[Step], boot_timeout: Duration) -> Result<ServerRun, String> {
    let (setup, steps) = script::split_setup(steps);
    let steps = &steps[..];
    let resources = s.need_resources()?;
    if !p.exe().is_file() {
        return Err(format!("{} is missing: run `horizon-mod-porter build {}` first", p.exe().display(), p.dir.display()));
    }
    let _lock = run_lock(p)?;
    let (dir, home) = (p.test().join("server"), p.test().join("home"));
    let _ = fs::remove_dir_all(dir.join("world"));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    // The test folder accepts the EULA so the server can start; the user-facing package never does.
    fs::write(dir.join("eula.txt"), "eula=true\n").map_err(|e| e.to_string())?;
    scenario_config(p, steps, &dir)?;
    // Directives rewrite the properties; without them a hand-edited file is kept. Without an `@property server-port`
    // each run takes a free port, so servers of parallel ports do not fight over one.
    let port = match setup.props.iter().rev().find(|(k, _)| k == "server-port") {
        Some((_, v)) => v.clone(),
        None => free_port()?,
    };
    let file = dir.join("server.properties");
    let text = match fs::read_to_string(&file) {
        Ok(t) if setup.props.is_empty() => t,
        _ => properties(&setup),
    };
    fs::write(&file, with_port(&text, &port)).map_err(|e| e.to_string())?;
    let crash_dir = dir.join("crash-reports");
    let before = fs::read_dir(&crash_dir).map(|d| d.count()).unwrap_or(0);
    let start = Instant::now();
    let mut run = ServerRun::default();
    fs::write(p.test().join("server.log"), "").map_err(|e| e.to_string())?;
    let (mut live, boot) = start_server(p, resources, &dir, &home, boot_timeout, &mut run.log)?;
    run.boot = Some(boot);
    run.clean_exit = true;
    let mut n = 0;
    for c in &setup.commands {
        let from = console(&mut live, &mut run.log, &mut n, c)?;
        if let Some(bad) = run.log[from..].iter().find(|l| crate::verify::looks_failed(l) && !l.contains("@@done")) {
            run.failures.push(format!("setup `{c}` failed: {bad}"));
        }
    }
    // `@expect` looks at the output since the previous command (`@wait` does not move the window).
    let (mut window, mut after) = (0usize, None::<String>);
    for step in steps {
        match step {
            Step::Wait(sec) => {
                drain(&live.rx, &mut run.log, Duration::from_secs_f64(*sec), |_| false);
            }
            Step::Expect(text, secs) => {
                // a late answer (a mod's log line, /locate, place structure) is waited for, up to the line's or the command's time
                if !run.log[window.min(run.log.len())..].iter().any(|l| l.contains(text.as_str())) {
                    let from = run.log.len();
                    let limit = secs.unwrap_or_else(|| script::expect_wait(after.as_deref()));
                    drain(&live.rx, &mut run.log, Duration::from_secs_f64(limit), |l| l.contains(text.as_str()));
                    if let Some(last) = run.results.last_mut().filter(|r| Some(&r.cmd) == after.as_ref()) {
                        last.lines.extend(run.log[from..].iter().filter(|l| !l.contains("@@done")).cloned());
                    }
                }
                run.failures.extend(expect_failure(&run.log, window, after.as_deref(), text));
            }
            Step::RejectSince(text) => {
                if let Some(l) = run.log[window.min(run.log.len())..].iter().find(|l| l.contains(text.as_str()) && !crate::logscan::is_default_ignored(l)) {
                    run.failures.push(format!("@reject-since {text:?}: found `{l}` in the output since {}", after.as_deref().unwrap_or("the start")));
                }
            }
            Step::AllowError(_) | Step::Config(_) => {}
            Step::Reject(text) => {
                if let Some(l) = run.log.iter().find(|l| l.contains(text.as_str()) && !crate::logscan::is_default_ignored(l)) {
                    run.failures.push(format!("@reject {text:?}: found `{l}`"));
                }
            }
            Step::Restart => {
                (window, after) = (run.log.len(), Some("@restart".to_owned()));
                if !live.bots.is_empty() {
                    run.log.push("@restart: the bots were disconnected; start them again with @bots".into());
                }
                run.clean_exit &= stop_server(live, &mut run.log, STOP_WAIT);
                (live, _) = start_server(p, resources, &dir, &home, boot_timeout, &mut run.log)?;
            }
            Step::Bots(count, extra) => {
                let resolved = resolve_interact(extra, |c| {
                    let from = console(&mut live, &mut run.log, &mut n, c)?;
                    Ok(run.log[from..].to_vec())
                });
                let extra = match resolved {
                    Ok(x) => x,
                    Err(e) => {
                        run.failures.push(e);
                        break;
                    }
                };
                let from = run.log.len();
                (window, after) = (from, Some(format!("@bots {count}")));
                match start_bots(p, s, &mut live, &mut run.log, &port, *count, &extra) {
                    Ok(()) => {
                        let lines = run.log[from..].iter().filter(|l| l.contains("joined the game")).cloned().collect();
                        run.results.push(CmdResult { cmd: format!("@bots {count}"), lines });
                    }
                    Err(e) => {
                        run.failures.push(e);
                        break;
                    }
                }
            }
            Step::Count(c) => {
                let from = console(&mut live, &mut run.log, &mut n, &script::count_command(c))?;
                (window, after) = (from, Some(format!("@count {}", c.what)));
                let mut lines: Vec<String> = run.log[from..].iter().filter(|l| !l.contains("@@done")).cloned().collect();
                match script::parse_count_answer(&lines) {
                    Some(k) => {
                        let (a, b) = (c.a, c.b);
                        let line = format!("COUNT type={} box={},{},{}..{},{},{} n={k}", c.what, a[0], a[1], a[2], b[0], b[1], b[2]);
                        run.log.push(line.clone());
                        lines.push(line);
                        if let Some((op, want)) = &c.check {
                            let ok = match op.as_str() {
                                ">=" => k >= *want,
                                "<=" => k <= *want,
                                _ => k == *want,
                            };
                            if !ok {
                                run.failures.push(format!("@count {}: counted {k}, wanted {op}{want}", c.what));
                            }
                        }
                    }
                    None => run.failures.push(format!("@count {}: the server did not answer with a count (is the type right?): {}", c.what, lines.join(" | "))),
                }
                run.results.push(CmdResult { cmd: format!("@count {}", c.what), lines });
            }
            Step::Shot(_) | Step::Click(..) | Step::Hover(..) | Step::Shots(..) | Step::Key(_) | Step::ClickUi(..) | Step::LookBlock(..) | Step::Stage(_) | Step::OpenModConfig(_) | Step::Gamemode(_) | Step::ExpectHeard(_) => {
                return Err("@shot, @click, @click-ui, @key, @look-block, @stage, @gamemode, @expect-heard and @open-mod-config are for client scripts (a server's players: `gamemode survival Bot0`)".into());
            }
            Step::World(_) | Step::Difficulty(_) | Step::Gamerule(..) | Step::Time(_) | Step::Seed(_) | Step::Property(..) => unreachable!("split_setup took them"),
            Step::Cmd(c) => {
                let c = &match script::at_located(c, &run.log) {
                    Ok(c) => c,
                    Err(e) => {
                        run.failures.push(e);
                        continue;
                    }
                };
                let mut from = console(&mut live, &mut run.log, &mut n, c)?;
                // A slow machine may still be loading the chunks round the spawn: such a command did nothing, so say it again.
                for _ in 0..40 {
                    if !not_loaded_yet(&run.log[from..]) {
                        break;
                    }
                    drain(&live.rx, &mut run.log, Duration::from_millis(500), |_| false);
                    from = console(&mut live, &mut run.log, &mut n, c)?;
                }
                (window, after) = (from, Some(c.clone()));
                let lines: Vec<String> = run.log[from..].iter().filter(|l| !l.contains("@@done")).cloned().collect();
                let refused = script::peaceful_refusal(&lines);
                run.results.push(CmdResult { cmd: c.clone(), lines });
                // the rest of the scenario would only wait for mobs that never came
                if let Some(r) = refused {
                    run.failures.push(r);
                    break;
                }
            }
        }
    }
    run.clean_exit &= stop_server(live, &mut run.log, STOP_WAIT);
    run.total = start.elapsed();
    let after: Vec<String> = fs::read_dir(&crash_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().display().to_string())
        .collect();
    if after.len() > before {
        run.crash_reports = after;
    }
    Ok(run)
}

// ---------------------------------------------------------------------------------------- client

#[derive(Debug, Default)]
pub struct ClientRun {
    /// Output of the scripted commands, one entry per line.
    pub replies: Vec<String>,
    /// `command -> reply` per script line when the replies line up with the script (else the bare replies).
    pub answers: Vec<String>,
    pub log: Vec<String>,
    pub shots: Vec<PathBuf>,
    pub boot: Duration,
    pub total: Duration,
    /// The GUI scale `@click-ui` divided by (and the window it was worked out from).
    pub gui_scale: u32,
    pub window: (u32, u32),
    /// Failed `@expect` and `@expect-heard` steps, and a hostile `summon` refused under peaceful.
    pub failures: Vec<String>,
}

/// `width` and `height` of a `screenshot` reply (`{"height":720,"ok":true,"width":1280}`).
pub fn window_of_reply(lines: &[String]) -> Option<(u32, u32)> {
    lines.iter().find_map(|l| {
        let v: serde_json::Value = serde_json::from_str(l.trim()).ok()?;
        Some((u32::try_from(v["width"].as_u64()?).ok()?, u32::try_from(v["height"].as_u64()?).ok()?))
    })
}

/// The window the offscreen client opens (1280x720 unless `HORIZON_PORTER_WINDOW=WxH`) and the GUI
/// scale Minecraft picks for it (or `HORIZON_PORTER_GUI_SCALE`).
pub fn window_and_scale(probed: Option<(u32, u32)>) -> ((u32, u32), u32) {
    let env = |k: &str| std::env::var(k).ok();
    let window = env("HORIZON_PORTER_WINDOW")
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?))))
        .or(probed)
        .unwrap_or((1280, 720));
    let scale = env("HORIZON_PORTER_GUI_SCALE").and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| script::auto_gui_scale(window.0, window.1));
    (window, scale)
}

fn ctl(ctl_exe: &Path, socket: &Path, cwd: &Path, home: &Path, args: &[&str], timeout: Duration) -> Result<Vec<String>, String> {
    // `script --keep-going` exits 1 when a step failed; its replies say which.
    let tolerate = args.contains(&"--keep-going");
    let log = socket.with_extension("ctl.out");
    let mut c = Command::new(ctl_exe);
    c.arg("--socket").arg(socket).args(args).current_dir(cwd).env("HORIZON_HOME", home).env("HORIZON_NO_AUDIO", "1");
    // `launch` starts the game: it must not outlive a killed porter (it keeps `logs/.lock`, which blocks the next run).
    let launch = args.contains(&"launch");
    match run_logged_with(c, &log, timeout, |child| if launch { die_with_porter(child) }) {
        Err(e) if !(tolerate && e.starts_with("exit ")) => {
            return Err(format!("horizon-ctl {}: {e}", args.first().unwrap_or(&"")));
        }
        _ => {}
    }
    Ok(read_lines_lossy(&log))
}

/// Ends `child` and all it starts when this process ends, killed or not.
#[cfg(windows)]
fn die_with_porter(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // SAFETY: plain Win32 calls on a live child handle and a zeroed plain-data struct of the size given. The job handle is
    // left open on purpose: Windows closes it when this process ends, which is what ends the job's processes.
    let ok = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        !job.is_null()
            && SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32) != 0
            && AssignProcessToJobObject(job, child.as_raw_handle().cast()) != 0
    };
    if !ok {
        eprintln!("the game client is not tied to this process ({}): stop it by hand if you kill this run", std::io::Error::last_os_error());
    }
}

/// shortcut: Windows only, a killed porter leaves its game running elsewhere; do it when someone ports on Linux.
#[cfg(not(windows))]
fn die_with_porter(_: &Child) {}

/// The `"online"` count of the last progress line horizon-bots printed (`{"attacks":0,...,"online":1,...}`).
fn bots_online(lines: &[String]) -> usize {
    lines.iter().rev().find_map(|l| l.split("\"online\":").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).unwrap_or(0)
}

/// Starts `n` bots against the client's LAN port and waits until its log shows them joined (45 s).
#[allow(clippy::too_many_arguments)]
fn start_client_bots(s: &Settings, p: &Project, ctl_exe: &Path, socket: &Path, cwd: &Path, home: &Path, port: &str, n: u32, extra: &[String]) -> Result<Child, String> {
    let joined = || ctl(ctl_exe, socket, cwd, home, &["logs", "--lines", "20000"], Duration::from_secs(60)).map(|l| l.iter().filter(|x| x.contains("joined the game")).count()).unwrap_or(0);
    let before = joined();
    let (report, out) = (p.test().join("bots.json"), p.test().join("bots.log"));
    let f = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut child = Command::new(own_bots(p, &s.bots()?)?)
        .args(bots_args(port, n, extra, &report))
        .stdin(Stdio::null())
        .stdout(f.try_clone().map_err(|e| e.to_string())?)
        .stderr(f)
        .spawn()
        .map_err(|e| format!("cannot start the bots: {e}"))?;
    let end = Instant::now() + Duration::from_secs(45);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_secs(1));
        // the bots' own report counts too: the client's log can miss a join line (comicsbubbleschat: "online":1, no line)
        if joined() >= before + n as usize || bots_online(&read_lines_lossy(&out)) >= n as usize {
            return Ok(child);
        }
        if let Ok(Some(st)) = child.try_wait() {
            return Err(format!("the bots exited ({st}); {}", tail(&read_lines_lossy(&out), 10)));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(format!("not all {n} bots joined within 45 s; {}", tail(&read_lines_lossy(&out), 10)))
}

/// Quits a game that a run left with an error: it would hold its log and the next run's client.
struct QuitOnDrop<'a> {
    ctl_exe: &'a Path,
    socket: &'a Path,
    cwd: &'a Path,
    home: &'a Path,
}

impl Drop for QuitOnDrop<'_> {
    fn drop(&mut self) {
        // a game that has exited took its socket with it
        if self.socket.exists() {
            let _ = ctl(self.ctl_exe, self.socket, self.cwd, self.home, &["quit"], Duration::from_secs(60));
        }
    }
}

/// Launches the real client offscreen in a fresh creative world, runs `steps` through
/// `horizon-ctl script`, saves screenshots into `shots`, and returns the client log.
pub fn run_client(p: &Project, s: &Settings, steps: &[Step], shots: &Path) -> Result<ClientRun, String> {
    let resources = s.need_resources()?;
    let ctl_exe = s.ctl()?;
    if !p.exe().is_file() {
        return Err(format!("{} is missing: run `horizon-mod-porter build {}` first", p.exe().display(), p.dir.display()));
    }
    // `@bots` splits a client script (and `@open-mod-config`, which needs the game's answers between its commands).
    let split = |x: &Step| matches!(x, Step::Bots(..) | Step::OpenModConfig(_));
    // a step no client script takes is told before the game starts
    for part in steps.split(split) {
        script::ctl_script_scaled(part, shots, 1)?;
    }
    let _lock = run_lock(p)?;
    let _client = client_lock()?;
    let (cwd, home) = (p.test().join("client"), p.test().join("home"));
    let world = "porter-test";
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    fresh_client(&cwd)?;
    scenario_config(p, steps, &cwd)?;
    no_tutorial(&cwd)?;
    fs::create_dir_all(shots).map_err(|e| e.to_string())?;
    let shots = kit::canon(shots).map_err(|e| e.to_string())?;
    // Unix-domain socket paths are short: keep it in the test folder, or the temp folder when that is deep.
    // A name of its own per run: a game that is still exiting deletes its socket file, which must not be the next run's.
    let run_id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 1_000_000).unwrap_or(0);
    let mut socket = kit::canon(&p.test()).map_err(|e| e.to_string())?.join(format!("c-{run_id}.sock"));
    if socket.as_os_str().len() > 90 {
        socket = std::env::temp_dir().join(format!("porter-{}-{run_id}.sock", std::process::id()));
    }
    let _ = fs::remove_file(&socket);
    let script_file = kit::canon(&p.test()).map_err(|e| e.to_string())?.join("client-script.txt");
    let start = Instant::now();
    let res = resources.to_string_lossy().into_owned();
    let exe = kit::canon(&p.exe()).map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    let t = Duration::from_secs(420);
    // A game of the previous run that is still exiting holds the log lock: this one would then log to stderr only.
    // Every client run (client, verify, verify-pack, scenarios) comes here: never start one whose log would be lost.
    if !wait_log_lock(&home, Duration::from_secs(300)) {
        return Err(format!(
            "a previous game still holds {} after 5 min: not starting a client whose log would be lost (it would log to its terminal only); stop that game and run again",
            home.join("logs/.lock").display()
        ));
    }
    let _quit = QuitOnDrop { ctl_exe: &ctl_exe, socket: &socket, cwd: &cwd, home: &home };
    let launch = ctl(&ctl_exe, &socket, &cwd, &home, &["--timeout", "300", "launch", "--game", &exe, "--wait", "--world", world, "--creative", "--offscreen", "--resources", &res], t)?;
    let boot = start.elapsed();
    // The window's real size (a screenshot's reply says it) gives the GUI scale `@click-ui` divides by.
    let probe = shots.join(".window-probe.png");
    let probed = ctl(&ctl_exe, &socket, &cwd, &home, &["screenshot", &probe.to_string_lossy().replace('\\', "/")], Duration::from_secs(60)).ok().and_then(|l| window_of_reply(&l));
    let _ = fs::remove_file(&probe);
    let (window, gui_scale) = window_and_scale(probed);
    let mut run = ClientRun { boot, log: launch, gui_scale, window, ..ClientRun::default() };
    let call = |a: &[&str]| ctl(&ctl_exe, &socket, &cwd, &home, a, Duration::from_secs(60));
    // A part's lines, waiting where the client must first show what a `give` or an `xp` did.
    let play = |text: &str, run: &mut ClientRun| -> Result<(), String> {
        let sf = script_file.to_string_lossy().into_owned();
        let mut before = BTreeMap::new();
        for (part, sync) in script::sync_points(text) {
            let mut last = String::new();
            if !part.is_empty() {
                fs::write(&script_file, &part).map_err(|e| e.to_string())?;
                match ctl(&ctl_exe, &socket, &cwd, &home, &["--timeout", "300", "script", &sf, "--keep-going"], Duration::from_secs(3600)) {
                    Ok(r) => {
                        last = r.last().cloned().unwrap_or_default();
                        run.answers.extend(pair_replies(&part, &r));
                        run.replies.extend(r);
                    }
                    Err(e) => {
                        run.answers.push(format!("script failed: {e}"));
                        run.replies.push(format!("script failed: {e}"));
                    }
                }
            }
            if let Some(Sync::Middle(x, y)) = sync {
                let ui = call(&["ui"])?.join(" ");
                let reply = match script::middle_click(&ui, x, y) {
                    Some(c) => call(&c.split(' ').collect::<Vec<_>>()).map_or_else(|e| format!("failed: {e}"), |l| l.join(" ")),
                    None => "failed: no enabled widget or slot of `ui` is there (in the world: `mouse middle click`)".into(),
                };
                run.answers.push(format!("click-at {x} {y} middle -> {reply}"));
                run.replies.push(reply);
                continue;
            }
            if let Some(Sync::Shots(name, n, ticks)) = &sync {
                let reply = match take_shots(name, *n, *ticks, window, &cwd.join("exports").join(name), &shots, call) {
                    Ok(files) => {
                        run.shots.extend(files);
                        format!("{n} pictures")
                    }
                    Err(e) => format!("failed: {e}"),
                };
                run.answers.push(format!("@shots {name} {n} {ticks} -> {reply}"));
                run.replies.push(reply);
                continue;
            }
            if let Some(Err(e)) = sync.map(|s| settle(&s, &mut before, &last, call, SETTLE)) {
                run.answers.push(e.clone());
                run.replies.push(e);
            }
        }
        Ok(())
    };
    // Before the split: a GUI scale set in one part holds in the next.
    let steps = &script::gui_clicks(steps, gui_scale)[..];
    let bot_steps: Vec<&Step> = steps.iter().filter(|x| split(x)).collect();
    // `@bots`: the world is opened to LAN (`publish`) once, then the bots join it between two parts of the script.
    let (mut bots, mut lan): (Vec<Child>, Option<String>) = (vec![], None);
    for (i, part) in steps.split(split).enumerate() {
        let mut ctl_script = script::ctl_script_scaled(part, &shots, gui_scale)?;
        let next = bot_steps.get(i);
        if let Some(Step::OpenModConfig(id)) = next {
            let name = shown_name(p, id);
            play(&ctl_script, &mut run)?;
            let lines = open_mod_config(id, &name, call);
            run.answers.extend(lines.iter().cloned());
            run.replies.extend(lines);
            continue;
        }
        if matches!(next, Some(Step::Bots(..))) && lan.is_none() {
            let port = free_port()?;
            // the stage's fills (first in part 0) must be done before the world opens to LAN, or the bots' join can be missed
            let staged = part.iter().any(|x| matches!(x, Step::Stage(_)) || matches!(x, Step::World(w) if w == "flat"));
            ctl_script += &format!("{}command publish false {port}\nwait 20\n", if staged { "wait 20\n" } else { "" });
            lan = Some(port);
        }
        play(&ctl_script, &mut run)?;
        if let (Some(Step::Bots(n, extra)), Some(port)) = (next, &lan) {
            let extra = resolve_interact(extra, |c| ctl(&ctl_exe, &socket, &cwd, &home, &["command", c], Duration::from_secs(60)));
            match extra.and_then(|extra| start_client_bots(s, p, &ctl_exe, &socket, &cwd, &home, port, *n, &extra)) {
                Ok(c) => {
                    run.replies.push(format!("@bots {n}: joined"));
                    run.answers.push(format!("@bots {n}: joined"));
                    bots.push(c);
                }
                Err(e) => {
                    run.replies.push(format!("@bots {n} failed: {e}"));
                    run.answers.push(format!("@bots {n} failed: {e}"));
                }
            }
        }
    }
    for b in &mut bots {
        let _ = b.kill();
        let _ = b.wait();
    }
    let launch_lines = run.log.len();
    if let Ok(l) = ctl(&ctl_exe, &socket, &cwd, &home, &["logs", "--lines", "20000"], Duration::from_secs(60)) {
        run.log.extend(l);
    }
    let _ = ctl(&ctl_exe, &socket, &cwd, &home, &["quit"], Duration::from_secs(60));
    // `quit` answers before the game has exited; the game removes its socket when it is gone. Wait for that, so the
    // next run (and the machine-wide client lock) does not meet a game still running or a locked runner exe.
    let gone = Instant::now();
    while socket.exists() && gone.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(250));
    }
    if socket.exists() {
        eprintln!("the game client did not exit within 60 s of `quit` ({} still exists)", socket.display());
    }
    // The whole file once the game is gone: `logs` above can miss the scenario's last lines (and the exit's).
    wait_log_lock(&home, Duration::from_secs(30));
    run.log.truncate(launch_lines);
    let latest = home.join("logs/latest.log");
    run.failures.extend(take_own_log(&mut run.log, &run.replies, &read_lines_lossy(&latest), &socket, &latest));
    run.total = start.elapsed();
    for step in steps {
        if let Step::Shot(n) = step {
            let f = shots.join(format!("{n}.png"));
            if f.is_file() {
                run.shots.push(f);
            }
        }
    }
    run.failures.extend(script::heard_failures(steps, &run.replies));
    run.failures.extend(script::client_expect_failures(&run.answers));
    run.failures.extend(script::peaceful_refusal(&run.replies));
    let _ = fs::write(p.test().join("client.log"), run.log.join("\n"));
    // Kept beside the log: the replies are the run's evidence, and the mod's own `log` lines (`[mod_<id>]`) are easy to miss in it.
    let _ = fs::write(p.test().join("client-replies.txt"), run.answers.join("\n"));
    let _ = fs::write(p.test().join("client-mod.log"), mod_lines(&run.log).join("\n"));
    Ok(run)
}

/// `n` pictures `ticks` apart as `<shots>/<name>-<i>.png`: the game's export on a fixed clock, which draws on while a file is
/// written (a `screenshot` stops the game for as long as its PNG takes). `folder`: where the export goes.
fn take_shots(name: &str, n: u32, ticks: u32, window: (u32, u32), folder: &Path, shots: &Path, call: impl Fn(&[&str]) -> Result<Vec<String>, String>) -> Result<Vec<PathBuf>, String> {
    let _ = fs::remove_dir_all(folder);
    let (size, fps, frames) = (format!("{}x{}", window.0, window.1), format!("20/{ticks}"), n.to_string());
    let started = call(&["export", "start", name, "--size", &size, "--fps", &fps, "--frames", &frames, "--hud", "--no-settle"])?.join(" ");
    if !started.contains("\"ok\":true") {
        return Err(started);
    }
    let end = Instant::now() + Duration::from_secs(120);
    while !call(&["export", "status"])?.join(" ").contains("\"active\":false") {
        if Instant::now() > end {
            return Err(format!("the export of {name} is not done after 2 min"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let mut files: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "png")).collect();
    files.sort();
    if files.len() != n as usize {
        return Err(format!("{} pictures in {}, not {n}", files.len(), folder.display()));
    }
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let to = shots.join(format!("{name}-{}.png", i + 1));
            fs::copy(f, &to).map_err(|e| format!("{}: {e}", to.display()))?;
            Ok(to)
        })
        .collect()
}

/// How long the client may take to show what a `give` or an `xp` did.
const SETTLE: Duration = Duration::from_secs(30);

/// Waits until the client shows what `sync` names; `last` is the last reply (the `xp`'s, with the server's new level).
fn settle(sync: &Sync, before: &mut BTreeMap<String, i64>, last: &str, call: impl Fn(&[&str]) -> Result<Vec<String>, String>, max: Duration) -> Result<(), String> {
    let json = |l: &str| serde_json::from_str::<serde_json::Value>(l.trim()).ok();
    let ask = |c: &str| call(&[c])?.iter().find_map(|l| json(l)).ok_or(format!("{c} failed: no reply"));
    let counts = || -> Result<BTreeMap<String, i64>, String> {
        Ok(ask("inventory")?["counts"].as_object().into_iter().flatten().filter_map(|(k, n)| Some((k.clone(), n.as_i64()?))).collect())
    };
    let end = Instant::now() + max;
    let pause = || std::thread::sleep(Duration::from_millis(100));
    match sync {
        Sync::Middle(..) | Sync::Shots(..) => {}
        Sync::Before => *before = counts()?,
        Sync::Given(items) => loop {
            let now = counts()?;
            let has = |m: &BTreeMap<String, i64>, k: &str| m.get(k).copied().unwrap_or(0);
            if items.iter().all(|(k, n)| has(&now, k) >= has(before, k) + n) {
                break;
            }
            if Instant::now() >= end {
                // a stack that only partly fitted can still be selected
                let absent: Vec<&str> = items.keys().filter(|k| has(&now, k) == 0).map(String::as_str).collect();
                if absent.is_empty() {
                    break;
                }
                return Err(format!("give {} failed: not in the client's inventory after {} s (inventory full, or the server or a mod took it)", absent.join(", "), max.as_secs()));
            }
            pause();
        },
        Sync::Level => {
            let Some(want) = json(last).and_then(|v| v["level"].as_i64()) else { return Ok(()) };
            loop {
                let now = ask("state")?["player"]["xp"]["level"].as_i64();
                if now == Some(want) {
                    break;
                }
                if Instant::now() >= end {
                    return Err(format!("xp failed: the server set level {want}, the client still shows {} after {} s", now.map_or("none".into(), |n| n.to_string()), max.as_secs()));
                }
                pause();
            }
        }
    }
    Ok(())
}

/// The name the Mods screen shows for `id`: this crate's, or that of a mod in the pack; else a guess from the id.
fn shown_name(p: &Project, id: &str) -> String {
    let in_pack = || Project::open(&p.run().join("horizon-native-mods").join(id)).ok().map(|m| m.name);
    let own = (id == p.id && !p.name.is_empty()).then(|| p.name.clone());
    own.or_else(in_pack).unwrap_or_else(|| id.replace(['_', '-'], " "))
}

/// `@open-mod-config ID`: Options > Mods, the search box (found through `ui`) given `name`, so the lone match is
/// selected, then its Config button. One `<command> -> <reply>` line per step; a step that cannot run says `failed`.
fn open_mod_config(id: &str, name: &str, call: impl Fn(&[&str]) -> Result<Vec<String>, String>) -> Vec<String> {
    let mut out = vec![];
    let mut step = |args: &[&str]| {
        let r = call(args).map(|l| l.join(" ")).unwrap_or_else(|e| format!("failed: {e}"));
        // `ui`'s whole reply (every label) is no evidence and could trip the failure words.
        let shown = if args == ["ui"] && r.starts_with('{') { format!("{} bytes of widgets", r.len()) } else { r.clone() };
        out.push(format!("@open-mod-config {id}: {} -> {shown}", args.join(" ")));
        r
    };
    step(&["options", "mods"]);
    let ui = step(&["ui"]);
    let field = serde_json::from_str::<serde_json::Value>(&ui).ok().and_then(|v| {
        v["widgets"].as_array()?.iter().find(|w| w["kind"] == "field").and_then(|w| w["id"].as_str().map(str::to_owned))
    });
    let Some(field) = field else {
        out.push(format!("@open-mod-config {id}: failed: the Mods screen shows no search field"));
        return out;
    };
    step(&["click", &field]);
    step(&["type", name]);
    step(&["click-button", "Config"]);
    out
}

/// Waits up to `max` until no game holds `<home>/logs/.lock` (the game keeps it until its process ends); true when free.
fn wait_log_lock(home: &Path, max: Duration) -> bool {
    let Ok(f) = fs::OpenOptions::new().write(true).open(home.join("logs/.lock")) else {
        return true;
    };
    let end = Instant::now() + max;
    loop {
        match f.try_lock() {
            Ok(()) => return true,
            Err(fs::TryLockError::WouldBlock) if Instant::now() < end => std::thread::sleep(Duration::from_millis(250)),
            Err(_) => return false,
        }
    }
}

/// Appends this run's `latest.log` to `log` (the launch lines); a failure line instead when the file is another run's or the
/// game said it could not take the log (`another game is writing ...`): its mod lines are lost, and quoting another run's
/// log as this run's evidence misleads (smoothjoin's VERIFY quoted the smoke run's).
fn take_own_log(log: &mut Vec<String>, replies: &[String], latest: &[String], socket: &Path, file: &Path) -> Vec<String> {
    let mut out = vec![];
    match own_log(latest, socket) {
        Some(own) => log.extend(own),
        None => out.push(format!("this run's log is missing: {} is another run's (the game could not take the log lock); run again", file.display())),
    }
    if let Some(l) = log.iter().chain(replies).find(|l| l.contains("another game is writing")) {
        out.push(format!("this run's log is missing: {}", l.trim()));
    }
    out
}

/// `latest.log` when it is this run's (it names the run's control socket), else None: a game that could not take the
/// log lock leaves the previous run's file there.
fn own_log(lines: &[String], socket: &Path) -> Option<Vec<String>> {
    let name = socket.file_name()?.to_string_lossy();
    lines.iter().any(|l| l.contains("control socket") && l.contains(name.as_ref())).then(|| lines.to_vec())
}

/// The lines a native mod logged (`[mod_<id>] ...`).
pub fn mod_lines(log: &[String]) -> Vec<String> {
    log.iter().filter(|l| l.contains("[mod_")).cloned().collect()
}

/// `command -> reply` for each line of a horizon-ctl script, when there is one reply per line (or per line
/// other than `sleep`); otherwise the replies as they came.
pub fn pair_replies(script: &str, replies: &[String]) -> Vec<String> {
    let all: Vec<&str> = script.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let expect = |l: &str| l.starts_with(script::CLIENT_EXPECT);
    let silent = |l: &str| expect(l) || l.starts_with("sleep ");
    for skip in [&expect as &dyn Fn(&str) -> bool, &silent] {
        if all.iter().filter(|l| !skip(l)).count() == replies.len() {
            let mut r = replies.iter();
            return all
                .iter()
                .filter_map(|l| if skip(l) { expect(l).then(|| l.to_string()) } else { r.next().map(|r| format!("{l} -> {r}")) })
                .collect();
        }
    }
    // the lines do not pair: the `@expect`s then read the last reply
    replies.iter().cloned().chain(all.into_iter().filter(|l| expect(l)).map(str::to_owned)).collect()
}

#[cfg(test)]
mod boot_timeout_tests {
    use super::*;
    #[test]
    fn interact_selectors_become_uuids() {
        let extra: Vec<String> = ["--goto", "0,80,0", script::INTERACT_TARGET, "@e[type=villager]", script::INTERACT_TARGET, "Steve", "--interact-after", "2"].map(String::from).to_vec();
        let answer = vec!["[12:00:00] [Server thread/INFO]: Villager has the following entity data: [I; 1, -2, 3, -4]".to_owned()];
        let mut asked = vec![];
        let out = resolve_interact(&extra, |c| {
            asked.push(c.to_owned());
            Ok(answer.clone())
        })
        .unwrap();
        assert_eq!(asked, ["execute as @e[type=villager] run data get entity @s UUID"]);
        assert_eq!(out, ["--goto", "0,80,0", "--interact-after", "2", "--interact", "00000001-ffff-fffe-0000-0003fffffffc,Steve"]);
        assert!(resolve_interact(&extra, |_| Ok(vec![])).unwrap_err().contains("matched no entity"));
    }

    #[test]
    fn a_mod_in_a_pack_is_searched_by_its_shown_name() {
        let t = crate::convert::Scratch::new("shown").unwrap();
        let p = crate::pack::project(&t.0);
        let of = p.run().join("horizon-native-mods/obe");
        fs::create_dir_all(&of).unwrap();
        fs::write(of.join("horizon-mod.toml"), "id = \"obe\"\nname = \"Optimized Things\"\n").unwrap();
        assert_eq!(shown_name(&p, "obe"), "Optimized Things");
        assert_eq!(shown_name(&p, "not_there"), "not there");
        assert_eq!(shown_name(&p, "pack"), "Pack");
    }

    #[test]
    fn open_mod_config_searches_the_mods_screen_then_presses_config() {
        let asked = std::cell::RefCell::new(vec![]);
        let out = open_mod_config("tm", "Test Mod", |a| {
            asked.borrow_mut().push(a.join(" "));
            Ok(vec![match a[0] {
                "ui" => r#"{"screen":"options","widgets":[{"id":"a-to-z","kind":"button"},{"id":"field-0","kind":"field"}]}"#.to_owned(),
                _ => r#"{"ok":true}"#.to_owned(),
            }])
        });
        assert_eq!(*asked.borrow(), ["options mods", "ui", "click field-0", "type Test Mod", "click-button Config"]);
        assert_eq!(out.len(), 5);
        assert!(out[4].starts_with("@open-mod-config tm: click-button Config -> {"), "{out:?}");
        let out = open_mod_config("tm", "Test Mod", |_| Ok(vec![r#"{"widgets":[]}"#.to_owned()]));
        assert!(out.last().unwrap().contains("failed: the Mods screen shows no search field") && crate::verify::looks_failed(out.last().unwrap()));
    }

    #[test]
    fn shots_are_the_frames_of_an_export() {
        let t = crate::convert::Scratch::new("shots").unwrap();
        let (folder, shots) = (t.0.join("exports/swing"), t.0.join("shots"));
        fs::create_dir_all(&shots).unwrap();
        let polls = std::cell::Cell::new(0);
        let call = |a: &[&str]| {
            if a[1] == "start" {
                assert_eq!(a[2..9], ["swing", "--size", "1280x720", "--fps", "20/2", "--frames", "3"]);
                fs::create_dir_all(&folder).unwrap();
                return Ok(vec![r#"{"active":true,"ok":true}"#.to_owned()]);
            }
            polls.set(polls.get() + 1);
            if polls.get() == 2 {
                (0..3).for_each(|i| fs::write(folder.join(format!("{i:08}.png")), i.to_string()).unwrap());
                return Ok(vec![r#"{"active":false,"ok":true,"state":"idle"}"#.to_owned()]);
            }
            Ok(vec![r#"{"active":true,"ok":true}"#.to_owned()])
        };
        let files = take_shots("swing", 3, 2, (1280, 720), &folder, &shots, call).unwrap();
        assert_eq!(files.iter().map(|f| f.strip_prefix(&shots).unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["swing-1.png", "swing-2.png", "swing-3.png"]);
        assert_eq!(fs::read_to_string(&files[2]).unwrap(), "2");
        let refused = |_: &[&str]| Ok(vec![r#"{"error":"export needs a world in play"}"#.to_owned()]);
        assert!(take_shots("swing", 3, 2, (1280, 720), &folder, &shots, refused).unwrap_err().contains("in play"));
    }

    #[test]
    fn a_give_or_xp_waits_until_the_client_shows_it() {
        let asked = std::cell::Cell::new(0);
        // the client shows the change on the third read
        let call = |a: &[&str]| {
            asked.set(asked.get() + 1);
            let seen = asked.get() > 3;
            Ok(vec![match a[0] {
                "inventory" => format!(r#"{{"counts":{{"minecraft:stone":{}}}}}"#, if seen { 9 } else { 1 }),
                _ => format!(r#"{{"player":{{"xp":{{"level":{}}}}}}}"#, if seen { 5 } else { 0 }),
            }])
        };
        let mut before = BTreeMap::new();
        settle(&Sync::Before, &mut before, "", call, SETTLE).unwrap();
        assert_eq!(before["minecraft:stone"], 1);
        let given = |k: &str| Sync::Given([(k.to_owned(), 8)].into());
        settle(&given("minecraft:stone"), &mut before, "", call, SETTLE).unwrap();
        assert_eq!(asked.get(), 4, "one read before, two late, one with the stack");
        asked.set(0);
        settle(&Sync::Level, &mut before, r#"{"level":5,"ok":true}"#, call, SETTLE).unwrap();
        assert_eq!(asked.get(), 4);
        // never: bounded, and a failure the run reports
        for (sync, last, want) in [(given("a:b"), "", "give a:b failed: not in the client's inventory"), (Sync::Level, r#"{"level":7,"ok":true}"#, "the server set level 7, the client still shows 5")] {
            let e = settle(&sync, &mut before, last, call, Duration::ZERO).unwrap_err();
            assert!(e.contains(want) && crate::verify::looks_failed(&e), "{e}");
        }
        settle(&Sync::Level, &mut before, r#"{"error":"bad"}"#, call, Duration::ZERO).unwrap();
    }

    #[test]
    fn a_build_is_stale_when_a_source_is_newer_than_its_start() {
        let t = crate::convert::Scratch::new("stale").unwrap();
        let (me, lib) = (t.0.join("m"), t.0.join("lib"));
        for d in [&me, &lib] {
            fs::create_dir_all(d.join("src")).unwrap();
            fs::write(d.join("src/lib.rs"), "").unwrap();
            fs::write(d.join("horizon-mod.toml"), format!("id = \"{}\"\nversion = \"1.0\"\n[dependencies]\nlib = \"*\"\n", d.file_name().unwrap().to_string_lossy())).unwrap();
        }
        fs::write(lib.join("Cargo.toml"), "[package]\nname = \"mod-lib\"\n").unwrap();
        fs::write(me.join("Cargo.toml"), "[package]\nname = \"mod-m\"\n[dependencies]\nlib = { path = \"../lib\", package = \"mod-lib\", default-features = false }\n").unwrap();
        let p = Project::open(&me).unwrap();
        assert_eq!(stale(&p).as_deref(), Some("no finished build"));
        fs::create_dir_all(p.run()).unwrap();
        fs::write(p.exe(), "").unwrap();
        fs::write(built_stamp(&p), "debug").unwrap();
        let date = |f: &Path, secs: i64| {
            let now = std::time::SystemTime::now();
            let at = if secs < 0 { now - Duration::from_secs(secs.unsigned_abs()) } else { now + Duration::from_secs(secs as u64) };
            fs::File::options().write(true).open(f).unwrap().set_modified(at).unwrap();
        };
        date(&built_stamp(&p), 60);
        assert_eq!(stale(&p), None);
        for f in [me.join("src/lib.rs"), lib.join("src/lib.rs")] {
            date(&f, 120);
            assert!(stale(&p).is_some_and(|w| w.contains("lib.rs is newer")), "{}", f.display());
            date(&f, -60);
        }
        assert_eq!(stale(&p), None);
    }

    #[test]
    fn the_client_log_is_this_runs_file_after_the_game_released_it() {
        let lines = |s: &str| s.lines().map(str::to_owned).collect::<Vec<_>>();
        let sock = Path::new("E:/x/test/c-42.sock");
        let own = lines("[1] Horizon: control socket E:\\x\\test\\c-42.sock\n[2] [mod_m] scenario line");
        assert_eq!(own_log(&own, sock).unwrap().len(), 2);
        assert!(own_log(&lines("[1] Horizon: control socket E:\\x\\test\\c-41.sock"), sock).is_none(), "the previous run's file");
        let mut log = vec!["launched".to_owned()];
        assert!(take_own_log(&mut log, &[], &lines("[1] Horizon: control socket E:\\x\\test\\c-41.sock"), sock, Path::new("latest.log"))[0].contains("another run's"));
        assert_eq!(log, ["launched"], "another run's lines are not quoted");
        let mut log = vec!["Horizon: another game is writing logs/latest.log; this one logs to the terminal only".to_owned()];
        assert_eq!(take_own_log(&mut log, &[], &own, sock, Path::new("latest.log")).len(), 1);
        let dir = std::env::temp_dir().join(format!("porter-loglock-{}", std::process::id()));
        fs::create_dir_all(dir.join("logs")).unwrap();
        let held = fs::File::create(dir.join("logs/.lock")).unwrap();
        held.lock().unwrap();
        assert!(!wait_log_lock(&dir, Duration::from_millis(300)), "a running game holds it");
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        assert!(wait_log_lock(&dir, Duration::from_secs(10)));
        t.join().unwrap();
        assert!(wait_log_lock(&dir.join("none"), Duration::ZERO), "no log folder yet");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_replies_pair_with_their_commands() {
        let r = vec!["{\"ok\":true,\"ticks\":3}".to_owned(), "{\"chat\":[\"x\"]}".to_owned()];
        assert_eq!(pair_replies("wait 3\nsleep 1\ncommand say x\n", &r), ["wait 3 -> {\"ok\":true,\"ticks\":3}", "command say x -> {\"chat\":[\"x\"]}"]);
        assert_eq!(pair_replies("wait 3\n", &r), r);
        assert_eq!(mod_lines(&["[a] [mod_x] hi".into(), "other".into()]), ["[a] [mod_x] hi"]);
    }

    /// Run by the next test as the porter that gets killed: ties a long-lived child to itself and prints its id.
    #[cfg(windows)]
    #[test]
    #[allow(clippy::zombie_processes)] // the job object ends it: that is the test
    #[ignore = "helper process of a_killed_porter_takes_its_game_with_it"]
    fn helper_starts_a_tied_child() {
        let Some(out) = std::env::var_os("PORTER_TIED_CHILD") else { return };
        let child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        die_with_porter(&child);
        fs::write(out, child.id().to_string()).unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    #[cfg(windows)]
    #[test]
    fn a_killed_porter_takes_its_game_with_it() {
        let t = crate::convert::Scratch::new("tied").unwrap();
        let out = t.0.join("pid");
        let mut porter = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "helper_starts_a_tied_child"])
            .env("PORTER_TIED_CHILD", &out)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        let wait = |ok: &dyn Fn() -> bool| {
            while !ok() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            ok()
        };
        let pid = || fs::read_to_string(&out).unwrap_or_default();
        let started = wait(&|| !pid().is_empty());
        let alive = || {
            let l = Command::new("tasklist").args(["/NH", "/FI", &format!("PID eq {}", pid())]).output().unwrap();
            String::from_utf8_lossy(&l.stdout).to_ascii_lowercase().contains("ping")
        };
        let ran = started && alive();
        porter.kill().unwrap();
        porter.wait().unwrap();
        assert!(ran, "the helper's child never ran");
        assert!(wait(&|| !alive()), "the child outlived the killed process");
    }

    #[test]
    fn the_client_goes_to_the_first_in_line_and_a_dead_waiter_holds_nobody() {
        let t = crate::convert::Scratch::new("queue").unwrap();
        // a run that died: its ticket, first in line, is held by nobody
        let dead = t.0.join(format!("{TICKET}{:020}-1.lock", 5));
        fs::write(&dead, "").unwrap();
        let running = queue_lock(&t.0, Duration::from_millis(1)).unwrap();
        assert!(!dead.exists());
        let order = Mutex::new(vec![]);
        std::thread::scope(|s| {
            for (n, poll) in [(1, 40), (2, 1), (3, 1)] {
                let (dir, order) = (&t.0, &order);
                s.spawn(move || {
                    let held = queue_lock(dir, Duration::from_millis(poll)).unwrap();
                    order.lock().unwrap().push(n);
                    drop(held);
                });
                // the next one arrives when this one has its ticket
                while queue_position(&t.0, "").1 < n {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            drop(running);
        });
        assert_eq!(*order.lock().unwrap(), [1, 2, 3], "the slowest to look came first");
        assert_eq!(queue_position(&t.0, ""), (0, 0));
    }

    #[test]
    fn only_a_command_refused_for_an_unloaded_place_is_said_again() {
        let line = |s: &str| format!("[03:20:19] [Server thread/INFO]: System chat: {s}");
        let (late, unloaded) = ("[03:20:19] [Server thread/WARN]: Can't keep up!".to_owned(), line("That position is not loaded"));
        assert!(not_loaded_yet(&[late.clone(), unloaded.clone()]));
        assert!(!not_loaded_yet(&[late]));
        assert!(!not_loaded_yet(&[line("Changed the block at 1, 2, 3"), unloaded]));
    }

    #[test]
    fn a_second_run_of_a_crate_waits_for_the_first() {
        let t = crate::convert::Scratch::new("runlock").unwrap();
        fs::write(t.0.join("horizon-mod.toml"), "id = \"m\"\nversion = \"1\"\nname = \"M\"\n").unwrap();
        let p = Project::open(&t.0).unwrap();
        let first = run_lock(&p).unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            let second = s.spawn(|| {
                let _held = run_lock(&p).unwrap();
                assert!(done.load(Ordering::SeqCst), "it did not wait");
            });
            std::thread::sleep(Duration::from_millis(100));
            done.store(true, Ordering::SeqCst);
            drop(first);
            second.join().unwrap();
        });
    }

    #[test]
    fn a_client_shows_no_tutorial_unless_the_scenario_asks() {
        let t = crate::convert::Scratch::new("tutorial").unwrap();
        let options = t.0.join("options.txt");
        for (own, want) in [(None, "tutorialStep:none\n"), (Some("fov:90"), "fov:90\ntutorialStep:none\n"), (Some("tutorialStep:movement\n"), "tutorialStep:movement\n")] {
            if let Some(own) = own {
                fs::write(&options, own).unwrap();
            }
            no_tutorial(&t.0).unwrap();
            assert_eq!(fs::read_to_string(&options).unwrap(), want);
        }
    }

    #[test]
    fn a_client_run_starts_without_what_earlier_ones_left() {
        let t = crate::convert::Scratch::new("fresh").unwrap();
        for f in ["saves/other/level.dat", "resourcepacks/x.rpo", ".horizon-cache/a", "horizon-player.txt", "servers.dat"] {
            fs::create_dir_all(t.0.join(f).parent().unwrap()).unwrap();
            fs::write(t.0.join(f), "x").unwrap();
        }
        fresh_client(&t.0).unwrap();
        let mut left: Vec<_> = fs::read_dir(&t.0).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, [".horizon-cache", "horizon-player.txt"]);
    }

    #[test]
    fn scenario_config_reaches_any_game_folder() {
        let t = crate::convert::Scratch::new("scfg").unwrap();
        fs::create_dir_all(t.0.join("scenarios/config")).unwrap();
        fs::write(t.0.join("scenarios/config/m-test.json"), "{}").unwrap();
        let p = Project { dir: t.0.clone(), id: "m".into(), name: "M".into(), version: "1".into() };
        fs::create_dir_all(t.0.join("scenarios/gamedir/mods-data")).unwrap();
        fs::write(t.0.join("scenarios/gamedir/mods-data/a.txt"), "x").unwrap();
        fs::create_dir_all(t.0.join("target/kit/test/client/config")).unwrap();
        fs::write(t.0.join("target/kit/test/client/config/m-test.json.bak"), "stale").unwrap();
        fs::write(t.0.join("target/kit/test/client/options.txt"), "resourcePacks:[\"file/x\"]").unwrap();
        fs::write(t.0.join("target/kit/test/client/horizon-mods.txt"), "key.x.sort:key.keyboard.r").unwrap();
        let setting = t.0.join("target/kit/test/client/horizon-mods/.horizon-mod-data/m/on");
        fs::create_dir_all(setting.parent().unwrap()).unwrap();
        fs::write(&setting, "true").unwrap();
        scenario_config(&p, &[], &t.0.join("target/kit/test/client")).unwrap();
        assert!(!setting.exists(), "a setting an earlier run changed is its default again");
        assert!(t.0.join("target/kit/test/client/config/m-test.json").is_file());
        assert!(!t.0.join("target/kit/test/client/config/m-test.json.bak").exists(), "an earlier run's file is gone");
        assert!(t.0.join("target/kit/test/client/mods-data/a.txt").is_file());
        assert!(!t.0.join("target/kit/test/client/options.txt").exists(), "an earlier run's options are gone");
        assert!(!t.0.join("target/kit/test/client/horizon-mods.txt").exists(), "and the keys it gave a mod's mappings");
        fs::write(t.0.join("scenarios/gamedir/options.txt"), "fov:90").unwrap();
        scenario_config(&p, &[], &t.0.join("target/kit/test/client")).unwrap();
        assert_eq!(fs::read_to_string(t.0.join("target/kit/test/client/options.txt")).unwrap(), "fov:90", "scenarios/gamedir/options.txt is the run's start");
        // a scenario with a config of its own
        let off = script::parse("@config config-off\n").unwrap();
        assert!(scenario_config(&p, &off, &t.0.join("target/kit/test/client")).unwrap_err().contains("config-off"));
        fs::create_dir_all(t.0.join("scenarios/config-off")).unwrap();
        fs::write(t.0.join("scenarios/config-off/m-test.json"), "off").unwrap();
        scenario_config(&p, &off, &t.0.join("target/kit/test/client")).unwrap();
        assert_eq!(fs::read_to_string(t.0.join("target/kit/test/client/config/m-test.json")).unwrap(), "off");
    }

    #[test]
    fn boot_timeout_scales_with_files_and_can_be_chosen() {
        let t = crate::convert::Scratch::new("boot").unwrap();
        assert_eq!(boot_timeout(&t.0, None), Duration::from_secs(300));
        fs::create_dir_all(t.0.join("assets/a")).unwrap();
        for i in 0..100 {
            fs::write(t.0.join(format!("assets/a/{i}.json")), "{}").unwrap();
        }
        assert_eq!(boot_timeout(&t.0, None), Duration::from_secs(302));
        assert_eq!(boot_timeout(&t.0, Some(900)), Duration::from_secs(900));
    }

    #[test]
    fn a_pack_folder_counts_every_mods_files() {
        let t = crate::convert::Scratch::new("bootpack").unwrap();
        for m in ["a", "b"] {
            let d = t.0.join(format!("target/kit/run/horizon-native-mods/{m}/data/{m}"));
            fs::create_dir_all(&d).unwrap();
            for i in 0..500 {
                fs::write(d.join(format!("{i}.json")), "{}").unwrap();
            }
        }
        assert_eq!(boot_timeout(&t.0, None), Duration::from_secs(320));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    const LOCKED: &str = "   Compiling a-runner v0.1.0 (E:\\a)\nerror: failed to remove file `E:/build/t\\debug\\porter-bots.exe`\n\nCaused by:\n  Acceso denegado. (os error 5)\nwarning: build failed, waiting for other jobs to finish...";

    #[test]
    fn shared_folder_failures_are_told_from_compile_errors() {
        let of = |t: &str| shared_failure(&t.lines().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(of(LOCKED), Some(Shared::Locked("E:/build/t\\debug\\porter-bots.exe".into())));
        let pdb = "error: linking with `link.exe` failed: exit code: 1207\n  = note: LINK : fatal error LNK1207: formato de PDB incompatible en 'E:\\build\\t\\debug\\deps\\mod_a.pdb'; elimine y recompile\nerror: could not compile `mod-a` (lib test) due to 1 previous error";
        assert_eq!(of(pdb), Some(Shared::StalePdb("E:\\build\\t\\debug\\deps\\mod_a.pdb".into())));
        assert_eq!(of("error: linking with `link.exe` failed: exit code: 1104\n  = note: LINK : fatal error LNK1104: cannot open file 'E:\\t\\porter_bots.exe'"), Some(Shared::Locked("E:\\t\\porter_bots.exe".into())));
        for real in ["error[E0308]: mismatched types", "error: expected `;`, found `}`", "error: test failed, to rerun pass `--lib`"] {
            assert_eq!(of(&format!("{real}\n{LOCKED}")), None, "{real}");
            assert_eq!(of(real), None);
        }
        assert_eq!(of("error: linking with `link.exe` failed: exit code: 1120\n  = note: a.o : error LNK2019: unresolved external symbol x"), None);
    }

    #[test]
    fn bots_run_from_the_crates_own_copy() {
        let t = crate::convert::Scratch::new("ownbots").unwrap();
        let p = Project { dir: t.0.clone(), id: "m".into(), name: "M".into(), version: "1".into() };
        fs::create_dir_all(p.test()).unwrap();
        let shared = t.0.join("porter-bots.exe");
        for build in ["old", "new"] {
            fs::write(&shared, build).unwrap();
            let own = own_bots(&p, &shared).unwrap();
            assert!(own.starts_with(p.test()));
            assert_eq!(fs::read_to_string(own).unwrap(), build);
        }
        // A second `@bots` in one scenario: the copy is in use and cannot be written, and is the same build.
        let copy = p.test().join("porter-bots.exe");
        let mut perm = fs::metadata(&copy).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&copy, perm.clone()).unwrap();
        assert_eq!(own_bots(&p, &shared).unwrap(), copy);
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        fs::set_permissions(&copy, perm).unwrap();
        // Another run holds the shared one for a moment.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            fs::write(&shared, "newer").unwrap();
            let held = fs::OpenOptions::new().read(true).share_mode(0).open(&shared).unwrap();
            let run = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                drop(held);
            });
            assert_eq!(fs::read_to_string(own_bots(&p, &shared).unwrap()).unwrap(), "newer");
            run.join().unwrap();
        }
    }

    #[test]
    fn a_shared_folder_failure_is_retried_a_bounded_number_of_times() {
        let t = crate::convert::Scratch::new("retry").unwrap();
        let (log, runs) = (t.0.join("out.log"), std::cell::Cell::new(0));
        // Prints `text` and exits 1, except on run `ok_at`.
        let run = |text: &str, ok_at: usize| {
            fs::write(t.0.join("fail.txt"), text).unwrap();
            runs.set(0);
            let cmd = || {
                runs.set(runs.get() + 1);
                let code = if runs.get() == ok_at { 0 } else { 1 };
                let mut c = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
                if cfg!(windows) { c.args(["/C", &format!("type fail.txt & exit {code}")]) } else { c.args(["-c", &format!("cat fail.txt; exit {code}")]) };
                c.current_dir(&t.0);
                c
            };
            (run_cargo(cmd, &log, Duration::from_secs(60), &t.0, Duration::ZERO), runs.get())
        };
        assert_eq!(run(LOCKED, 3), (Ok(()), 3));
        let (r, n) = run(LOCKED, 0);
        assert_eq!(n, LOCK_RETRIES + 1);
        assert!(r.unwrap_err().starts_with("E:/build/t\\debug\\porter-bots.exe is locked"));
        assert_eq!(run("error[E0308]: mismatched types", 0).1, 1, "a compile error is not retried");
        let pdb = t.0.join("old.pdb");
        fs::write(&pdb, "").unwrap();
        assert_eq!(run(&format!("LINK : fatal error LNK1207: incompatible PDB format in '{}'; delete and rebuild", pdb.display()), 2), (Ok(()), 2));
        assert!(!pdb.exists(), "the stale PDB is deleted");
        let (r, n) = run("LINK : fatal error LNK1207: incompatible PDB format in 'Z:\\other\\x.pdb'; delete and rebuild", 0);
        assert!(n == 1 && r.unwrap_err().contains("delete it by hand"), "nothing outside the target folder is touched");
    }

    #[test]
    fn expect_sees_only_its_window_and_says_what_it_saw() {
        let log = lines(&["old: Dump End", "cmd output A", "cmd output B"]);
        assert!(expect_failure(&log, 1, Some("dump"), "output B").is_none());
        let why = expect_failure(&log, 1, Some("dump"), "Dump End").unwrap();
        assert!(why.contains("since `dump`") && why.contains("cmd output B") && !why.contains("old:"), "{why}");
        assert!(expect_failure(&log, 3, None, "x").unwrap().contains("(no output)"));
    }

    #[test]
    fn a_boot_failure_names_the_cause_and_the_last_40_lines() {
        let mut log = lines(&["noise first"]);
        log.push("Horizon: mod tm content not loaded: data/tm/horizon/block/a.json: unknown field `sounds`".into());
        log.push("[10:00:01] [Server thread/ERROR]: consequence".into());
        log.extend((0..60).map(|i| format!("line {i}")));
        let m = boot_failure("the server exited (exit code: 1) after 8s, before it printed `Done (`", &log, Path::new("server.log"));
        assert!(m.contains("exited") && m.contains("likely cause") && m.contains("unknown field `sounds`"));
        assert!(m.find("unknown field `sounds`") < m.find("consequence"), "{m}");
        assert!(m.contains("line 59") && !m.contains("noise first") && !m.contains("line 10\n"), "{m}");
    }

    #[test]
    fn each_run_sets_its_port_once() {
        let text = with_port(&properties(&script::Setup::default()), "31337");
        assert_eq!(text.matches("server-port=").count(), 1);
        assert!(text.contains("server-port=31337\nquery.port=31337\n"));
        assert_ne!(free_port().unwrap(), "0");
    }

    #[test]
    fn directives_change_the_default_properties() {
        let (setup, _) = script::split_setup(&script::parse("@world normal\n@difficulty hard\n@property spawn-animals true\n").unwrap());
        let text = properties(&setup);
        assert!(text.contains("level-type=minecraft\\:normal") && !text.contains("flat"));
        assert!(text.contains("difficulty=hard") && !text.contains("peaceful"));
        assert!(text.contains("spawn-animals=true") && text.contains("online-mode=false"));
    }

    #[test]
    fn the_window_comes_from_the_screenshot_reply_and_sets_the_gui_scale() {
        let reply = vec![r#"{"height":1080,"ok":true,"width":1920}"#.to_owned()];
        assert_eq!(window_of_reply(&reply), Some((1920, 1080)));
        assert_eq!(window_of_reply(&["nope".into()]), None);
        assert_eq!(window_and_scale(Some((1920, 1080))).1, 4);
        assert_eq!(window_and_scale(None), ((1280, 720), 3));
    }

    #[test]
    fn bots_get_the_servers_address_the_mod_echo_and_a_default_behaviour() {
        let r = Path::new("bots.json");
        let a = bots_args("25590", 2, &[], r);
        assert_eq!(&a[..6], ["--server", "127.0.0.1:25590", "--bots", "2", "--accept-server-mods", "--seconds"]);
        assert!(a.windows(2).any(|w| w == ["--behaviour", "stand"]) && a.windows(2).any(|w| w == ["--report", "bots.json"]));
        let g = bots_args("1", 1, &["--goto".into(), "1,2,3".into()], r);
        assert!(g.windows(2).any(|w| w == ["--behaviour", "goto"]) && g.windows(2).any(|w| w == ["--goto", "1,2,3"]));
        let b = bots_args("1", 1, &["--behaviour".into(), "walk".into()], r);
        assert_eq!(b.iter().filter(|x| *x == "--behaviour").count(), 1);
    }

    #[test]
    fn the_kit_server_has_no_whitelist_and_lets_bots_fly() {
        let text = properties(&script::Setup::default());
        for l in ["white-list=false", "enforce-whitelist=false", "force-gamemode=true", "allow-flight=true"] {
            assert!(text.lines().any(|x| x == l), "{l}: {text}");
        }
        let (setup, _) = script::split_setup(&script::parse("@property white-list true\n").unwrap());
        let text = properties(&setup);
        assert!(text.lines().any(|x| x == "white-list=true") && !text.contains("white-list=false"));
    }

    #[test]
    fn a_mods_log_lines_are_told_from_horizons_own() {
        assert!(is_mod_line("[01:34:34] [Server thread/INFO]: [mod_torchmaster] Torches in dimension"));
        assert!(!is_mod_line("[01:34:34] [Server thread/INFO]: Done (3.1s)! For help, type \"help\""));
        assert!(!is_mod_line("[01:34:34] [Server thread/INFO]: <Bot0> [mod_x] chat"));
        assert!(!is_mod_line("[mod_x] no header"));
    }

    #[test]
    fn the_bots_online_count_is_read_from_their_last_progress_line() {
        let l = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(bots_online(&l(&["starting", r#"{"attacks":0,"online":0,"t":1}"#, r#"{"attacks":0,"chunks":473,"online":1,"pulled_back":0}"#])), 1);
        assert_eq!(bots_online(&l(&["starting"])), 0);
    }

    #[test]
    fn a_mod_line_from_the_console_and_the_log_file_is_forwarded_once() {
        let (d, a, b) = (ModDup::default(), "[01:00:00] [Server thread/INFO]: [mod_x] a", "[01:00:00] [Server thread/INFO]: [mod_x] b");
        // console first, then the file: once; then the mod logs it again: once more
        assert!(d.first(a, 1) && !d.first(a, -1) && d.first(a, 1) && !d.first(a, -1));
        // only the file (an older Horizon): every record, repeats included
        assert!(d.first(b, -1) && d.first(b, -1) && !d.first(b, 1) && !d.first(b, 1) && d.first(b, 1));
        assert!(d.first("[01:00:00] [Server thread/INFO]: Done", 1) && d.first("[01:00:00] [Server thread/INFO]: Done", 1));
    }

    #[test]
    fn a_server_that_outlives_its_stop_is_named_in_the_log() {
        let stopped = |limit| {
            let mut c = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
            c.args(if cfg!(windows) { ["/C", "ping -n 3 127.0.0.1 >nul"] } else { ["-c", "sleep 2"] });
            let mut child = c.stdin(Stdio::piped()).spawn().unwrap();
            let (stdin, (_tx, rx)) = (child.stdin.take().unwrap(), mpsc::channel());
            let mut log = vec![];
            (stop_server(Live { child, stdin, rx, bots: vec![], stop: Default::default(), mod_lines: Default::default() }, &mut log, limit), log)
        };
        assert_eq!(stopped(Duration::from_secs(60)), (true, vec![]));
        let (ok, log) = stopped(Duration::ZERO);
        assert!(!ok && log[0].contains("still running 0 s after `stop`"), "{log:?}");
    }

    #[test]
    fn server_log_is_written_while_lines_arrive_and_mod_lines_follow_the_log_file() {
        let t = crate::convert::Scratch::new("livelog").unwrap();
        let (log, file) = (t.0.join("server.log"), t.0.join("latest.log"));
        let (tx, rx) = mpsc::channel();
        let (stop, seen) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        tail_mod_log(file.clone(), tx.clone(), append_file(&log), stop.clone(), seen.clone(), ModDup::default());
        // a child process that prints a line and then waits: its line must be in the file before it ends
        let mut child = if cfg!(windows) {
            Command::new("cmd").args(["/C", "echo hello & ping -n 4 127.0.0.1 >nul"]).stdout(Stdio::piped()).spawn().unwrap()
        } else {
            Command::new("sh").args(["-c", "echo hello; sleep 3"]).stdout(Stdio::piped()).spawn().unwrap()
        };
        pipe_lines(child.stdout.take().unwrap(), tx, append_file(&log), ModDup::default());
        assert!(rx.recv_timeout(Duration::from_secs(10)).unwrap().starts_with("hello"));
        std::thread::sleep(Duration::from_millis(100));
        assert!(fs::read_to_string(&log).unwrap().starts_with("hello"), "the log must be live while the child still runs");
        assert!(child.try_wait().unwrap().is_none());
        fs::write(&file, "[01:00:00] [Server thread/INFO]: Starting\n[01:00:01] [Server thread/INFO]: [mod_tm] hi from the mod\n[01:00:02] [Server thread/INFO]: [mod_tm] partial").unwrap();
        let l = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(l.contains("[mod_tm] hi from the mod") && seen.load(Ordering::SeqCst), "{l}");
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "a line without its newline is not forwarded yet");
        stop.store(true, Ordering::SeqCst);
        let _ = child.kill();
        assert!(fs::read_to_string(&log).unwrap().contains("[mod_tm] hi from the mod"));
    }
}

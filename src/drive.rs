//! Building the crate tests and the runner, and driving the packaged dedicated server and the real
//! client (through `horizon-ctl`) against a test folder next to the converted crate.
use crate::{
    kit::{self, Horizon},
    script::{self, Step},
    settings::{Project, Settings},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

const REPO: &str = "https://github.com/KubePixel/horizon";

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
fn run_logged(mut cmd: Command, log: &Path, timeout: Duration) -> Result<(), String> {
    fs::create_dir_all(log.parent().unwrap()).map_err(|e| e.to_string())?;
    let out = fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("cannot start {:?}: {e}", cmd.get_program()))?;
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

/// `--config` arguments that point the pinned git dependency at a local Horizon checkout.
pub fn patch_args(h: &Horizon) -> Vec<String> {
    match h {
        Horizon::Git => vec![],
        Horizon::Path(src) => vec![
            "--config".into(),
            format!(
                "patch.\"{REPO}\".horizon-mod-api.path=\"{}/crates/horizon-mod-api\"",
                kit::toml_path(src)
            ),
        ],
    }
}

/// `cargo test` in the converted crate.
pub fn crate_tests(p: &Project, s: &Settings) -> Result<(), String> {
    let mut c = Command::new("cargo");
    c.arg("test").args(patch_args(&s.horizon())).current_dir(&p.dir);
    run_logged(c, &p.test().join("cargo-test.log"), Duration::from_secs(3600))
}

/// Builds the runner crate (rewriting its generated files first) and returns the executable.
pub fn build_runner(p: &Project, s: &Settings, profile: Profile) -> Result<PathBuf, String> {
    let horizon = s.horizon();
    kit::write_runner(&p.dir, &p.id, &p.version, &horizon)?;
    // A checkout's own target folder already holds Horizon's dependencies, built with the same profiles.
    let target = match &horizon {
        Horizon::Path(src) => src.join("target"),
        Horizon::Git => kit::kit_dir(&p.dir).join("runner/target"),
    };
    let mut c = Command::new("cargo");
    c.arg("build")
        .args(profile.args())
        .arg("--manifest-path")
        .arg(kit::kit_dir(&p.dir).join("runner/Cargo.toml"))
        .env("CARGO_TARGET_DIR", &target);
    run_logged(c, &p.test().join("build-runner.log"), Duration::from_secs(7200))?;
    let exe = target.join(profile.dir()).join(format!("{}-runner{}", p.id, std::env::consts::EXE_SUFFIX));
    exe.is_file().then_some(exe.clone()).ok_or(format!("{} was not produced", exe.display()))
}

/// Runner plus package under `<crate>/run/`.
pub fn build(p: &Project, s: &Settings, profile: Profile) -> Result<(), String> {
    let exe = build_runner(p, s, profile)?;
    kit::assemble(&p.dir, &p.run(), &p.id, &p.name, &exe, s.resources.as_deref())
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

const PROPERTIES: &str = "difficulty=peaceful\ngamemode=creative\nlevel-type=minecraft\\:flat\ngenerate-structures=false\nonline-mode=false\n\
    spawn-protection=0\nview-distance=6\nsimulation-distance=6\nserver-port=25590\nquery.port=25590\nenable-status=true\n";

fn pipe_lines<R: std::io::Read + Send + 'static>(r: R, tx: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
            if tx.send(String::from_utf8_lossy(&l).trim_end().to_owned()).is_err() {
                break;
            }
        }
    });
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
}

fn start_server(p: &Project, resources: &Path, dir: &Path, home: &Path, boot_timeout: Duration, log: &mut Vec<String>) -> Result<(Live, Duration), String> {
    let start = Instant::now();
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
    pipe_lines(child.stdout.take().unwrap(), tx.clone());
    pipe_lines(child.stderr.take().unwrap(), tx);
    let stdin = child.stdin.take().unwrap();
    let mut live = Live { child, stdin, rx };
    if !drain(&live.rx, log, boot_timeout, |l| l.contains("Done (")) {
        let _ = live.child.kill();
        let _ = fs::write(p.test().join("server.log"), log.join("\n"));
        return Err(format!(
            "the server did not print `Done (` within {boot_timeout:?}; log: {}\n{}",
            p.test().join("server.log").display(),
            tail(log, 20)
        ));
    }
    Ok((live, start.elapsed()))
}

/// Sends `stop` and waits for the process; true when it exited with success.
fn stop_server(mut live: Live, log: &mut Vec<String>) -> bool {
    let _ = writeln!(live.stdin, "stop");
    let _ = live.stdin.flush();
    let ok = wait_exit(&mut live.child, Duration::from_secs(60)).unwrap_or_else(|| {
        let _ = live.child.kill();
        false
    });
    while let Ok(l) = live.rx.try_recv() {
        log.push(l);
    }
    ok
}

/// Starts the packaged dedicated server in `<crate>/test/server`, runs `steps`, stops it.
pub fn run_server(p: &Project, s: &Settings, steps: &[Step], boot_timeout: Duration) -> Result<ServerRun, String> {
    let resources = s.need_resources()?;
    if !p.exe().is_file() {
        return Err(format!("{} is missing: run `horizon-mod-porter build {}` first", p.exe().display(), p.dir.display()));
    }
    let (dir, home) = (p.test().join("server"), p.test().join("home"));
    let _ = fs::remove_dir_all(dir.join("world"));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    // The test folder accepts the EULA so the server can start; the user-facing package never does.
    fs::write(dir.join("eula.txt"), "eula=true\n").map_err(|e| e.to_string())?;
    if !dir.join("server.properties").exists() {
        fs::write(dir.join("server.properties"), PROPERTIES).map_err(|e| e.to_string())?;
    }
    let crash_dir = dir.join("crash-reports");
    let before = fs::read_dir(&crash_dir).map(|d| d.count()).unwrap_or(0);
    let start = Instant::now();
    let mut run = ServerRun::default();
    let (mut live, boot) = start_server(p, resources, &dir, &home, boot_timeout, &mut run.log)?;
    run.boot = Some(boot);
    run.clean_exit = true;
    let mut n = 0;
    let mut since_expect = run.log.len();
    for step in steps {
        match step {
            Step::Wait(sec) => {
                drain(&live.rx, &mut run.log, Duration::from_secs_f64(*sec), |_| false);
            }
            Step::Expect(text) => {
                if !run.log[since_expect..].iter().any(|l| l.contains(text.as_str())) {
                    run.failures.push(format!("@expect {text:?}: not in the log since the previous @expect"));
                }
                since_expect = run.log.len();
            }
            Step::Reject(text) => {
                if let Some(l) = run.log.iter().find(|l| l.contains(text.as_str())) {
                    run.failures.push(format!("@reject {text:?}: found `{l}`"));
                }
            }
            Step::Restart => {
                run.clean_exit &= stop_server(live, &mut run.log);
                (live, _) = start_server(p, resources, &dir, &home, boot_timeout, &mut run.log)?;
                since_expect = run.log.len();
            }
            Step::Shot(_) | Step::Click(..) | Step::Key(_) => return Err("@shot, @click and @key are for client scripts".into()),
            Step::Cmd(c) => {
                n += 1;
                let marker = format!("@@done{n}");
                let from = run.log.len();
                writeln!(live.stdin, "{c}\nsay {marker}").and_then(|_| live.stdin.flush()).map_err(|e| format!("server stdin: {e}"))?;
                // The marker answers after everything the command printed.
                drain(&live.rx, &mut run.log, Duration::from_secs(20), |l| l.contains(&marker) && !l.contains("say "));
                let lines = run.log[from..].iter().filter(|l| !l.contains("@@done")).cloned().collect();
                run.results.push(CmdResult { cmd: c.clone(), lines });
            }
        }
    }
    run.clean_exit &= stop_server(live, &mut run.log);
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
    fs::write(p.test().join("server.log"), run.log.join("\n")).map_err(|e| e.to_string())?;
    Ok(run)
}

// ---------------------------------------------------------------------------------------- client

#[derive(Debug, Default)]
pub struct ClientRun {
    /// Output of the scripted commands, one entry per line.
    pub replies: Vec<String>,
    pub log: Vec<String>,
    pub shots: Vec<PathBuf>,
    pub boot: Duration,
    pub total: Duration,
}

fn ctl(ctl_exe: &Path, socket: &Path, cwd: &Path, home: &Path, args: &[&str], timeout: Duration) -> Result<Vec<String>, String> {
    // `script --keep-going` exits 1 when a step failed; its replies say which.
    let tolerate = args.contains(&"--keep-going");
    let log = socket.with_extension("ctl.out");
    let mut c = Command::new(ctl_exe);
    c.arg("--socket").arg(socket).args(args).current_dir(cwd).env("HORIZON_HOME", home).env("HORIZON_NO_AUDIO", "1");
    match run_logged(c, &log, timeout) {
        Err(e) if !(tolerate && e.starts_with("exit ")) => {
            return Err(format!("horizon-ctl {}: {e}", args.first().unwrap_or(&"")));
        }
        _ => {}
    }
    Ok(read_lines_lossy(&log))
}

/// Launches the real client offscreen in a fresh creative world, runs `steps` through
/// `horizon-ctl script`, saves screenshots into `shots`, and returns the client log.
pub fn run_client(p: &Project, s: &Settings, steps: &[Step], shots: &Path) -> Result<ClientRun, String> {
    let resources = s.need_resources()?;
    let ctl_exe = s.ctl()?;
    if !p.exe().is_file() {
        return Err(format!("{} is missing: run `horizon-mod-porter build {}` first", p.exe().display(), p.dir.display()));
    }
    let (cwd, home) = (p.test().join("client"), p.test().join("home"));
    let world = "porter-test";
    let _ = fs::remove_dir_all(cwd.join("saves").join(world));
    fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;
    fs::create_dir_all(shots).map_err(|e| e.to_string())?;
    let shots = kit::canon(shots).map_err(|e| e.to_string())?;
    // Unix-domain socket paths are short: keep it in the test folder, or the temp folder when that is deep.
    let mut socket = kit::canon(&p.test()).map_err(|e| e.to_string())?.join("c.sock");
    if socket.as_os_str().len() > 90 {
        socket = std::env::temp_dir().join(format!("porter-{}.sock", std::process::id()));
    }
    let _ = fs::remove_file(&socket);
    let ctl_script = script::ctl_script(steps, &shots)?;
    let script_file = kit::canon(&p.test()).map_err(|e| e.to_string())?.join("client-script.txt");
    fs::write(&script_file, &ctl_script).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let res = resources.to_string_lossy().into_owned();
    let exe = kit::canon(&p.exe()).map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    let t = Duration::from_secs(420);
    let launch = ctl(&ctl_exe, &socket, &cwd, &home, &["--timeout", "300", "launch", "--game", &exe, "--wait", "--world", world, "--creative", "--offscreen", "--resources", &res], t)?;
    let boot = start.elapsed();
    let mut run = ClientRun { boot, log: launch, ..ClientRun::default() };
    let sf = script_file.to_string_lossy().into_owned();
    let replies = ctl(&ctl_exe, &socket, &cwd, &home, &["--timeout", "300", "script", &sf, "--keep-going"], Duration::from_secs(3600));
    match &replies {
        Ok(r) => run.replies = r.clone(),
        Err(e) => run.replies = vec![format!("script failed: {e}")],
    }
    if let Ok(l) = ctl(&ctl_exe, &socket, &cwd, &home, &["logs", "--lines", "20000"], Duration::from_secs(60)) {
        run.log.extend(l);
    }
    let _ = ctl(&ctl_exe, &socket, &cwd, &home, &["quit"], Duration::from_secs(60));
    run.total = start.elapsed();
    for step in steps {
        if let Step::Shot(n) = step {
            let f = shots.join(format!("{n}.png"));
            if f.is_file() {
                run.shots.push(f);
            }
        }
    }
    let _ = fs::write(p.test().join("client.log"), run.log.join("\n"));
    Ok(run)
}

//! `verify`: crate tests, build, static content checks, a generated server scenario and a client
//! smoke run with the missing-texture check; the evidence goes to VERIFY.md.
use crate::{
    drive::{self, Profile},
    generate::Content,
    logscan,
    scenario::{self, Subject},
    script,
    settings::{Project, Settings},
    texcheck::{self, Rect},
};
use std::{
    fs,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Pass,
    Fail,
    Skipped,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub status: Status,
    pub evidence: String,
    pub secs: f64,
}

#[derive(Debug, Default, Clone)]
pub struct Options {
    pub profile: Option<Profile>,
    pub no_client: bool,
    pub skip_tests: bool,
    pub ignore: Vec<String>,
    /// Boot timeout in seconds (None: scaled by the content file count).
    pub boot_timeout: Option<u64>,
}

fn check(name: &str, ok: bool, evidence: impl Into<String>, t: Instant) -> Check {
    Check {
        name: name.into(),
        status: if ok { Status::Pass } else { Status::Fail },
        evidence: evidence.into(),
        secs: t.elapsed().as_secs_f64(),
    }
}

fn skipped(name: &str, why: &str) -> Check {
    Check { name: name.into(), status: Status::Skipped, evidence: why.into(), secs: 0.0 }
}

fn some(v: &[String], n: usize) -> String {
    let mut s = v.iter().take(n).map(|x| format!("- `{}`", x.replace('`', "'"))).collect::<Vec<_>>().join("\n");
    if v.len() > n {
        s += &format!("\n- ... and {} more", v.len() - n);
    }
    s
}

/// The client did not run the command: `{"error":"no world open; ..."}`, whatever its words.
pub fn refused(reply: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(reply.trim()).is_ok_and(|v| v["error"].is_string())
}

/// A console or horizon-ctl answer that says the command did not work.
pub fn looks_failed(line: &str) -> bool {
    // A JSON reply says itself: `ok:false` fails; `ok:true` fails only through its `chat` lines (a command error is
    // answered as chat). `options-get` echoes keys such as `key.keyboard.unknown`, which are no failure.
    if refused(line) {
        return true;
    }
    if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(line.trim()) {
        if let Some(ok) = o.get("ok").and_then(|v| v.as_bool()) {
            let mut chat = String::new();
            if let Some(c) = o.get("chat") {
                strings(c, &mut chat);
            }
            return !ok || keyword_failed(&without_kit_chat(&chat));
        }
        // `logs` answers the log's tail (`path`, `text`): error-like words in it are the log's, not the command's.
        if o.len() == 2 && o.contains_key("path") && o.get("text").is_some_and(|t| t.is_string()) {
            return false;
        }
        // No `ok`: only the values speak (`status` has a `decode_errors` key, which is no failure).
        let mut text = String::new();
        strings(&serde_json::Value::Object(o), &mut text);
        return keyword_failed(&without_kit_chat(&text));
    }
    keyword_failed(line)
}

/// Chat the kit itself causes: `@stage`'s air fill answers "No blocks were filled" (`commands.fill.failed`) when
/// the space is already empty, and `messages` replays it with the scenario's own chat.
const KIT_CHAT: &[&str] = &["No blocks were filled", "commands.fill.failed"];

/// `text` (one string per line) without the kit's own chat lines.
fn without_kit_chat(text: &str) -> String {
    text.lines().filter(|l| !KIT_CHAT.contains(&l.trim())).collect::<Vec<_>>().join("\n")
}

/// Every string value in `v`, one per line.
fn strings(v: &serde_json::Value, out: &mut String) {
    match v {
        serde_json::Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

fn keyword_failed(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    ["unknown", "could not", "couldn't", "can't", "cannot", "invalid", "incorrect", "expected", "failed", "error", "no such", "not found", "\"ok\":false", "\"ok\": false"]
        .iter()
        .any(|w| l.contains(w))
}

/// The hotbar of a screenshot: its bottom strip, middle half.
pub fn hotbar(w: u32, h: u32) -> Rect {
    Rect { x: w / 4, y: h - h / 8, w: w / 2, h: h / 8 }
}

/// The world view of a screenshot: everything above the hotbar.
pub fn world_view(w: u32, h: u32) -> Rect {
    Rect { x: 0, y: 0, w, h: h - h / 8 }
}

pub fn run(p: &Project, s: &Settings, o: &Options) -> Result<Vec<Check>, String> {
    fs::create_dir_all(p.test()).map_err(|e| e.to_string())?;
    let content = Content::read(&p.dir, &p.id);
    let givable = scenario::givable(&p.dir, &content);
    let sc = scenario::generate(&content, &givable);
    let mut ns: Vec<String> = vec![p.id.clone()];
    ns.extend(content.blocks.iter().chain(&content.items).filter_map(|i| i.split_once(':').map(|x| x.0.to_owned())));
    ns.sort();
    ns.dedup();
    let mut checks = Vec::new();

    let t = Instant::now();
    if o.skip_tests {
        checks.push(skipped("crate tests", "--skip-tests"));
    } else {
        let r = drive::crate_tests(p, s);
        checks.push(check("crate tests", r.is_ok(), r.err().unwrap_or_else(|| "`cargo test` passed (log: target/kit/test/cargo-test.log)".to_string()), t));
    }

    let t = Instant::now();
    let profile = o.profile.unwrap_or(Profile::Debug);
    eprintln!("verify: building the {} profile (like `build`; pass --release for release, cold ~15 min)", profile.dir());
    let built = drive::build(p, s, profile);
    let ok = built.is_ok();
    checks.push(check("build runner and package", ok, built.err().unwrap_or_else(|| format!("{} profile; package in `target/kit/run/`", profile.dir())), t));
    if !ok {
        return Ok(checks);
    }

    let t = Instant::now();
    let (known, unexplained) = scenario::known_missing(&p.dir);
    let (mut problems, from_dep) = scenario::static_problems(&p.dir, &content, &ns, &known);
    problems.extend(unexplained);
    checks.push(check(
        "assets: lang keys, models, textures",
        problems.is_empty(),
        if problems.is_empty() {
            let listed: String = known.iter().map(|(what, why)| format!("\n- `{what}`: {why}")).collect();
            let but = if known.is_empty() { String::new() } else { format!(", but for those `{}` explains:{listed}", scenario::KNOWN_MISSING) };
            format!("{} blocks and {} items: lang keys present, every model and texture reference resolves{but}", content.blocks.len(), content.items.len())
        } else {
            some(&problems, 30)
        },
        t,
    ));

    for (dep, lines) in &from_dep {
        checks.push(Check {
            name: format!("assets: missing from an unported dependency: {dep}"),
            status: Status::Skipped,
            evidence: format!("not this mod's own assets: port or install `{dep}` (or build the pack with it) to resolve them
{}", some(lines, 10)),
            secs: 0.0,
        });
    }

    if let Err(e) = s.need_resources() {
        checks.push(Check { name: "game runs".into(), status: Status::Fail, evidence: e, secs: 0.0 });
        return Ok(checks);
    }

    // ---- server
    let t = Instant::now();
    fs::create_dir_all(p.test().join("scenarios")).map_err(|e| e.to_string())?;
    fs::write(p.test().join("scenarios/smoke-server.txt"), &sc.server).map_err(|e| e.to_string())?;
    fs::write(p.test().join("scenarios/smoke-client.txt"), &sc.client).map_err(|e| e.to_string())?;
    match drive::run_server(p, s, &script::parse(&sc.server)?, drive::boot_timeout(&p.dir, o.boot_timeout)) {
        Err(e) => checks.push(check("server boots with the mod", false, e, t)),
        Ok(run) => {
            checks.push(check("server boots with the mod", true, format!("`Done` after {:.1}s", run.boot.unwrap_or_default().as_secs_f64()), t));
            let bad: Vec<String> = run
                .results
                .iter()
                .filter(|r| r.lines.iter().any(|l| looks_failed(l)))
                .map(|r| format!("{} -> {}", r.cmd, r.lines.join(" | ")))
                .collect();
            checks.push(check(
                "every block placeable (setblock)",
                bad.is_empty() && run.results.len() == sc.blocks.len(),
                if bad.is_empty() { format!("{} of {} setblock commands answered without error", run.results.len(), sc.blocks.len()) } else { some(&bad, 20) },
                t,
            ));
            let finds = logscan::scan(&run.log, &ns, &o.ignore);
            let lines: Vec<String> = finds.iter().map(|f| format!("[{}] {}", f.kind.word(), f.line)).collect();
            checks.push(check(
                "server log: recipes, tags, models, mod errors",
                finds.is_empty(),
                if finds.is_empty() { format!("{} log lines, none flagged (log: target/kit/test/server.log)", run.log.len()) } else { some(&lines, 25) },
                t,
            ));
            checks.push(check(
                "server stops cleanly",
                run.clean_exit && run.crash_reports.is_empty(),
                if run.clean_exit && run.crash_reports.is_empty() { format!("exit 0 after `stop`; total {:.1}s", run.total.as_secs_f64()) } else { format!("exit clean: {}; crash reports: {:?}", run.clean_exit, run.crash_reports) },
                t,
            ));
        }
    }

    // ---- client
    if o.no_client {
        checks.push(skipped("client smoke", "--no-client"));
        // The crate's `.server` scenarios still run (user_scenarios leaves the `.client` ones out).
        checks.extend(user_scenarios(p, s, &ns, o));
        return Ok(checks);
    }
    let t = Instant::now();
    let shots_dir = p.dir.join("verify/screenshots");
    let _ = fs::remove_dir_all(&shots_dir);
    let steps = script::parse(&sc.client)?;
    match drive::run_client(p, s, &steps, &shots_dir) {
        Err(e) => checks.push(check("client boots and runs the scenario", false, e, t)),
        Ok(run) => {
            let failed: Vec<String> = script::failed_replies(&run.answers);
            checks.push(check(
                "client boots and runs the scenario",
                failed.is_empty() && run.shots.len() == sc.shots.len(),
                if failed.is_empty() && run.shots.len() == sc.shots.len() {
                    format!("world ready after {:.1}s; {}; every command answered", run.boot.as_secs_f64(), smoke_shots(run.shots.len()))
                } else {
                    format!("{} of {} screenshots; failed replies:\n{}", run.shots.len(), sc.shots.len(), some(&failed, 20))
                },
                t,
            ));
            let mut bad = Vec::new();
            for shot in &sc.shots {
                let f = shots_dir.join(format!("{}.png", shot.name));
                let region = |w, h| match shot.subject {
                    Subject::Block(_) => world_view(w, h),
                    Subject::Items(_) => hotbar(w, h),
                };
                match png_size(&f).and_then(|(w, h)| texcheck::analyze_png(&f, Some(region(w, h)))) {
                    Ok(r) if r.flagged => bad.push(format!("{}: {:?} (magenta {} px, {} checker edges; verify/screenshots/{}.png)", shot.name, shot.subject, r.magenta, r.checker_edges, shot.name)),
                    Ok(_) => {}
                    Err(e) => bad.push(format!("{}: {e}", shot.name)),
                }
            }
            checks.push(check(
                "no missing textures in screenshots",
                bad.is_empty(),
                if bad.is_empty() { format!("{} checked for the magenta/black checkerboard", smoke_shots(sc.shots.len())) } else { some(&bad, 25) },
                t,
            ));
            let finds = logscan::scan(&run.log, &ns, &o.ignore);
            let lines: Vec<String> = finds.iter().map(|f| format!("[{}] {}", f.kind.word(), f.line)).collect();
            checks.push(check(
                "client log: models, textures, lang, errors",
                finds.is_empty(),
                if finds.is_empty() { format!("{} log lines, none flagged (log: target/kit/test/client.log)", run.log.len()) } else { some(&lines, 25) },
                t,
            ));
        }
    }
    checks.extend(user_scenarios(p, s, &ns, o));
    Ok(checks)
}

/// The smoke run's screenshots (one per block and item it shows), told apart from the scenarios' own, which
/// their checks count: "0 screenshots" read as if the scenarios had taken none.
fn smoke_shots(n: usize) -> String {
    match n {
        0 => "the smoke run takes no screenshots (no blocks or items to show; the scenarios' own are counted under each)".into(),
        n => format!("{n} smoke-run screenshots in `verify/screenshots/` (the scenarios' own are counted under each)"),
    }
}

/// Every `<crate>/scenarios/*.server` and `*.client` the porters wrote, one check each.
fn user_scenarios(p: &Project, s: &Settings, ns: &[String], o: &Options) -> Vec<Check> {
    let mut files: Vec<_> = fs::read_dir(p.dir.join("scenarios"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|x| x == "server" || (x == "client" && !o.no_client)))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let t = Instant::now();
        let name = format!("scenario {}", f.file_name().unwrap().to_string_lossy());
        let steps = match fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|x| script::parse(&x)) {
            Ok(x) => x,
            Err(e) => {
                out.push(check(&name, false, e, t));
                continue;
            }
        };
        let (ok, evidence) = if f.extension().is_some_and(|x| x == "server") {
            match drive::run_server(p, s, &steps, drive::boot_timeout(&p.dir, o.boot_timeout)) {
                Err(e) => (false, e),
                Ok(run) => {
                    let mut bad = run.failures.clone();
                    bad.extend(logscan::scan(&run.log, ns, &script::ignore_with(&steps, &o.ignore)).iter().map(|f| format!("[{}] {}", f.kind.word(), f.line)));
                    if !run.clean_exit || !run.crash_reports.is_empty() {
                        bad.push("the server did not stop cleanly".into());
                    }
                    let answers: Vec<String> = run.results.iter().map(|r| format!("{} -> {}", r.cmd, r.lines.join(" | "))).collect();
                    if bad.is_empty() { (true, format!("{} commands; answers:
{}", run.results.len(), some(&answers, 200))) } else { (false, some(&bad, 25)) }
                }
            }
        } else {
            let dir = p.dir.join("verify/screenshots");
            match drive::run_client(p, s, &steps, &dir) {
                Err(e) => (false, e),
                Ok(run) => {
                    let mut bad: Vec<String> = script::failed_replies(&run.answers);
                    bad.extend(run.failures.iter().cloned());
                    for shot in &run.shots {
                        if let Ok(r) = texcheck::analyze_png(shot, None)
                            && r.flagged
                        {
                            bad.push(format!("missing texture in {}", shot.display()));
                        }
                    }
                    bad.extend(logscan::scan(&run.log, ns, &script::ignore_with(&steps, &o.ignore)).iter().map(|f| format!("[{}] {}", f.kind.word(), f.line)));
                    // The replies are evidence too (a `menu` JSON, a count): keep them as the server scenarios keep their answers.
                    let mods = drive::mod_lines(&run.log);
                    let mods = if mods.is_empty() { String::new() } else { format!("\nmod log (`target/kit/test/client-mod.log`):\n{}", some(&mods, 50)) };
                    if bad.is_empty() { (true, format!("{} screenshots in `verify/screenshots/`; replies (`target/kit/test/client-replies.txt`):\n{}{mods}", run.shots.len(), some(&run.answers, 200))) } else { (false, some(&bad, 25)) }
                }
            }
        };
        out.push(check(&name, ok, evidence, t));
    }
    out
}

fn png_size(path: &std::path::Path) -> Result<(u32, u32), String> {
    let d = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?));
    let i = d.read_info().map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((i.info().width, i.info().height))
}

pub fn report(p: &Project, checks: &[Check], total: Duration) -> String {
    let fails = checks.iter().filter(|c| c.status == Status::Fail).count();
    let mut out = format!(
        "# Verify {} {}\n\nResult: **{}** ({} checks, {} failed, {:.0}s)\n\n| Check | Result | Seconds |\n|---|---|---|\n",
        p.name,
        p.version,
        if fails == 0 { "PASS" } else { "FAIL" },
        checks.len(),
        fails,
        total.as_secs_f64()
    );
    for c in checks {
        out += &format!("| {} | {} | {:.1} |\n", c.name, label(&c.status), c.secs);
    }
    out += "\n## Evidence\n";
    for c in checks {
        out += &format!("\n### {} ({})\n\n{}\n", c.name, label(&c.status), c.evidence);
    }
    out
}

/// The marker after which a VERIFY.md keeps what people and agents wrote by hand across runs.
pub const MANUAL: &str = "<!-- manual -->";

/// `new` plus everything from [`MANUAL`] on in the `old` VERIFY.md, when it has the marker.
pub fn keep_manual(old: &str, new: String) -> String {
    match old.find(MANUAL) {
        Some(at) => format!("{}\n{}", new.trim_end(), &old[at..]),
        None => new,
    }
}

fn label(s: &Status) -> &'static str {
    match s {
        Status::Pass => "pass",
        Status::Fail => "FAIL",
        Status::Skipped => "skipped",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_words_and_regions() {
        assert!(looks_failed("Unknown block type 'tm:x'"));
        assert!(looks_failed("{\"ok\":false}"));
        assert!(looks_failed(r#"{"error":"no world open; use: open WORLD [SEED] [creative]","line":17}"#));
        assert!(!looks_failed(r#"{"path":"C:/x/logs/latest.log","text":"[ERROR] Unknown block type\nfailed to load\n"}"#), "a `logs` reply");
        assert!(!looks_failed("{\"decode_errors\":0,\"state\":\"in game\"}"), "a key name is no failure");
        assert!(looks_failed("{\"state\":\"Unknown screen\"}"));
        assert!(!looks_failed("Changed the block at -11, -60, -11"));
        // options-get echoes `key.keyboard.unknown`; a chat error behind ok:true is still a failure
        assert!(!looks_failed(r#"{"ok":true,"options":{"key_x":{"value":"key.keyboard.unknown"}}}"#));
        assert!(looks_failed(r#"{"chat":["Expected literal ,"],"ok":true}"#));
        // `messages` replays the @stage fill's own "No blocks were filled": not the scenario's failure
        assert!(!looks_failed(r#"{"actionbar":"x","chat":["Teleported P","No blocks were filled"],"styled":[{"extra":[{"color":"red","translate":"commands.fill.failed"}],"text":""}]}"#));
        assert!(looks_failed(r#"{"chat":["No blocks were filled","Unknown item 'x:y'"]}"#));
        let h = hotbar(1280, 720);
        assert!(h.y >= 630 && h.x == 320);
        assert_eq!(world_view(1280, 720).h, 630);
    }

    #[test]
    fn the_smoke_runs_screenshots_are_not_the_scenarios() {
        assert!(!smoke_shots(0).starts_with('0') && smoke_shots(0).contains("scenarios' own"));
        assert!(smoke_shots(3).starts_with("3 smoke-run screenshots"));
    }

    #[test]
    fn hand_written_sections_after_the_marker_survive_a_run() {
        let old = "# Verify old\n\nResult: FAIL\n\n<!-- manual -->\n## Screenshots opened\n\n- lantern.png: lit\n";
        let kept = keep_manual(old, "# Verify new\n\nResult: PASS\n".into());
        assert_eq!(kept, "# Verify new\n\nResult: PASS\n<!-- manual -->\n## Screenshots opened\n\n- lantern.png: lit\n");
        assert_eq!(keep_manual("# no marker\n", "x".into()), "x");
    }

    #[test]
    fn report_lists_every_check() {
        let p = Project { dir: ".".into(), id: "tm".into(), name: "Tm".into(), version: "1".into() };
        let checks = vec![
            Check { name: "a".into(), status: Status::Pass, evidence: "fine".into(), secs: 1.0 },
            Check { name: "b".into(), status: Status::Fail, evidence: "- `bad`".into(), secs: 2.0 },
        ];
        let r = report(&p, &checks, Duration::from_secs(3));
        assert!(r.contains("**FAIL** (2 checks, 1 failed"));
        assert!(r.contains("| b | FAIL | 2.0 |"));
        assert!(r.contains("### a (pass)"));
    }
}

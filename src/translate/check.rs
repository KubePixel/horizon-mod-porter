//! `translate --check`: rustc has the last word on what type-checks. `cargo check --features ported`
//! runs on the translated crate; each error's statement (or whole method, when the error is in its
//! signature) is replaced by a `todo!("quarantined: ...")` that names the rustc error, and the check
//! runs again until the crate is clean or nothing changes. The Java stays in the `//~ java:` comments
//! above; a quarantined statement is a gap for the porter to fill, not a silent loss.
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[derive(Default, Debug)]
pub struct CheckReport {
    /// Errors in the first round (what the translation alone produced).
    pub errors_before: usize,
    pub rounds: usize,
    pub quarantined_statements: usize,
    /// Methods commented out (signature errors, duplicates).
    pub quarantined_methods: usize,
    /// Errors left (not in the generated code, or not fixable by quarantining).
    pub remaining: usize,
    pub by_code: BTreeMap<String, usize>,
    pub cargo_failed: Option<String>,
}

struct Err1 {
    file: String,
    line: usize, // 0-based
    code: String,
    msg: String,
}

fn cargo_errors(dir: &Path) -> Result<Vec<Err1>, String> {
    // `short` is far cheaper for rustc to render than the JSON diagnostics (tens of thousands of errors)
    let out = Command::new("cargo")
        .args(["check", "--features", "ported", "--message-format", "short", "--color", "never"])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut v = vec![];
    for l in stderr.lines() {
        // `src\ported\a\b.rs:12:34: error[E0599]: no method named ...`
        let Some((loc, rest)) = l.split_once(": error") else { continue };
        let mut parts = loc.rsplitn(3, ':');
        let (Some(_col), Some(line), Some(file)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(line) = line.parse::<usize>() else { continue };
        let (code, msg) = match rest.strip_prefix('[').and_then(|r| r.split_once("]: ")) {
            Some((c, m)) => (c.to_string(), m.to_string()),
            None => (String::new(), rest.trim_start_matches(':').trim().to_string()),
        };
        v.push(Err1 { file: file.replace('\\', "/"), line: line.saturating_sub(1), code, msg });
    }
    if v.is_empty() && !out.status.success() {
        // nothing located: cargo itself failed (a dependency, a manifest)
        let bad: Vec<&str> = stderr.lines().filter(|l| l.starts_with("error")).take(6).collect();
        if !bad.is_empty() {
            return Err(bad.join("\n"));
        }
    }
    Ok(v)
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

fn is_code(l: &str) -> bool {
    let t = l.trim();
    !t.is_empty() && !t.starts_with("//")
}

/// Bracket balance of a line, ignoring string and char literals and `//` comments.
fn delta(l: &str) -> i32 {
    let (mut d, mut in_str, mut esc) = (0, false, false);
    let b: Vec<char> = l.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
        } else {
            match c {
                '"' => in_str = true,
                '/' if b.get(i + 1) == Some(&'/') => break,
                '\'' if b.get(i + 2) == Some(&'\'') => i += 2,
                '\'' if b.get(i + 1) == Some(&'\\') && b.get(i + 3) == Some(&'\'') => i += 3,
                '{' | '(' | '[' => d += 1,
                '}' | ')' | ']' => d -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    d
}

fn ends_stmt(l: &str) -> bool {
    let t = l.trim_end();
    t.ends_with(';') || t.ends_with('{') || t.ends_with('}') || t.ends_with("},") || (t.contains(" => ") && t.ends_with(','))
}

/// A method at 4-space indent: its first line (`pub fn`/`fn`) and last line.
fn method_of(lines: &[String], e: usize) -> Option<(usize, usize)> {
    let is_head = |l: &str| indent(l) == 4 && (l.trim_start().starts_with("pub fn ") || l.trim_start().starts_with("fn "));
    let mut s = e;
    loop {
        if is_head(&lines[s]) {
            break;
        }
        // leaving the impl/trait block: not in a method
        let top = |l: &str| l == "}" || l.starts_with("impl") || l.starts_with("pub ") || l.starts_with("use ") || l.starts_with("#[");
        if s == 0 || (is_code(&lines[s]) && indent(&lines[s]) == 0 && top(&lines[s])) {
            return None;
        }
        s -= 1;
    }
    let mut d = 0;
    for (t, l) in lines.iter().enumerate().skip(s) {
        d += delta(l);
        if d <= 0 && (l.trim_end().ends_with('}') || l.trim_end().ends_with(';')) {
            return Some((s, t));
        }
    }
    None
}

/// The statement containing line `e` inside a method body whose lines are `lo..=hi`.
fn stmt_span(lines: &[String], e: usize, lo: usize) -> (usize, usize) {
    let mut s = e;
    // an error on a line that only closes (`}));`): the statement starts at the line that opens it
    if delta(&lines[e]) < 0 && !lines[e].trim_start().starts_with("} else") {
        let mut total = 0;
        for i in (lo..=e).rev() {
            total += delta(&lines[i]);
            let starts = (lo..i).rev().find(|&k| is_code(&lines[k])).is_none_or(|k| ends_stmt(&lines[k]));
            if total >= 0 && starts && is_code(&lines[i]) {
                if total == 0 {
                    return (i, e);
                }
                break;
            }
        }
    }
    while s > lo {
        let p = (lo..s).rev().find(|&i| is_code(&lines[i]));
        match p {
            Some(p) if !ends_stmt(&lines[p]) => s = p,
            _ => break,
        }
    }
    let (s, mut end) = block_end(lines, s);
    // an `if` goes on through its `else` branches (each on a line of its own after the closing brace)
    loop {
        let next = (end + 1..lines.len()).find(|&i| is_code(&lines[i]));
        match next {
            Some(n) if lines[n].trim_start().starts_with("else") && n > s => end = block_end(lines, n).1,
            _ => break,
        }
    }
    (s, end.max(e))
}

/// The lines from `s` to where the statement or block that starts there closes.
fn block_end(lines: &[String], s: usize) -> (usize, usize) {
    let mut d = 0;
    let first_closes = lines[s].trim_start().starts_with('}');
    for (t, line) in lines.iter().enumerate().skip(s) {
        let mut l = line.as_str();
        if t == s && first_closes {
            l = l.trim_start().trim_start_matches('}');
        }
        d += delta(l);
        if d < 0 && t > s {
            // the block that holds the statement closed: the statement ended on the line before
            return (s, t - 1);
        }
        if d <= 0 && ends_stmt(line) && is_code(line) {
            return (s, t);
        }
    }
    (s, s)
}

fn todo_text(code: &str, msg: &str) -> String {
    let m: String = msg.chars().take(150).collect();
    let m = m.replace('\\', "\\\\").replace('"', "'").replace('{', "(").replace('}', ")");
    format!("todo!(\"quarantined: rustc {code}: {m}\")")
}

/// Applies the quarantine for one error; returns (statements, methods) changed, and the first/last
/// line of the replaced region (0-based) so later errors inside it are skipped.
fn quarantine(lines: &mut Vec<String>, e: &Err1) -> Option<(usize, usize, usize, usize)> {
    let t = todo_text(&e.code, &e.msg);
    let l = lines[e.line].clone();
    let ind = " ".repeat(indent(&l));
    if l.trim_start().starts_with("use ") && l.trim_end().ends_with(';') {
        lines[e.line] = format!("{ind}//~ quarantined (rustc {}): {}", e.code, l.trim());
        return Some((1, 0, e.line, e.line));
    }
    let head = l.trim_start();
    // an impl block whose header fails (a bound that does not hold): the whole block becomes comments
    if indent(&l) == 0 && head.starts_with("impl") && head.trim_end().ends_with('{') {
        let end = (e.line..lines.len()).find(|&i| lines[i] == "}").unwrap_or(e.line);
        for (k, line) in lines.iter_mut().enumerate().take(end + 1).skip(e.line) {
            if !line.trim_start().starts_with("//") {
                *line = format!("//~ quarantined (rustc {}): {}", if k == e.line { e.code.as_str() } else { "-" }, line);
            }
        }
        return Some((0, 1, e.line, end));
    }
    // a struct that contains itself (Java holds references): the bare-struct fields become `Option<Box<..>>`
    if e.code == "E0072" && indent(&l) == 0 && head.starts_with("pub struct ") {
        let end = (e.line..lines.len()).find(|&i| lines[i] == "}").unwrap_or(e.line);
        for line in lines.iter_mut().take(end).skip(e.line + 1) {
            let f = line.clone();
            if let Some((a, ty)) = f.trim_end().strip_suffix(',').and_then(|x| x.split_once(": ")) {
                let bare = ty.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && ty.chars().all(|c| c.is_alphanumeric() || c == '_') && !matches!(ty, "String" | "JavaType");
                if bare {
                    *line = format!("{a}: Option<Box<{ty}>>,");
                }
            }
        }
        return Some((1, 0, e.line, end));
    }
    // a struct field whose type does not exist
    if indent(&l) == 4
        && l.trim_start().starts_with("pub ")
        && l.trim_end().ends_with(',')
        && !l.contains("fn ")
        && let Some((a, _)) = l.split_once(": ")
    {
        lines[e.line] = format!("{a}: JavaType,");
        return Some((1, 0, e.line, e.line));
    }
    let (ms, me) = method_of(lines, e.line)?;
    // an arm that is already a todo and still fails: the pattern or the scrutinee is wrong, the whole match goes
    if l.contains("=> todo!(\"quarantined") {
        let pad = indent(&l);
        if let Some(k) = (ms + 1..e.line).rev().find(|&k| is_code(&lines[k]) && indent(&lines[k]) <= pad && (lines[k].trim_start().starts_with("match ") || lines[k].contains("= match "))) {
            let e2 = Err1 { file: String::new(), line: k, code: e.code.clone(), msg: e.msg.clone() };
            return quarantine(lines, &e2);
        }
    }
    // an `else if` condition keeps its block
    let tl = l.trim_start();
    if tl.starts_with("} else if ") && l.trim_end().ends_with('{') && e.line > ms {
        lines[e.line] = format!("{ind}}} else if {t} {{");
        return Some((1, 0, e.line, e.line));
    }
    if tl.starts_with("else if ") && l.trim_end().ends_with('{') && e.line > ms {
        lines[e.line] = format!("{ind}else if {t} {{");
        return Some((1, 0, e.line, e.line));
    }
    if e.line == ms {
        // the signature (or a one-line method): a one-liner keeps its signature, others become comments
        // a duplicate, or a body that is only a `todo!` already: the signature is wrong, not the body
        let duplicate = matches!(e.code.as_str(), "E0592" | "E0428") || l.contains(" { todo!(\"");
        if lines[ms].trim_end().ends_with('}')
            && !duplicate
            && ms == me
            && let (Some(a), Some(_)) = (l.find(" { "), l.rfind(" }"))
        {
            lines[ms] = format!("{} {{ {t} }}", &l[..a]);
            return Some((1, 0, ms, ms));
        }
        for (k, line) in lines.iter_mut().enumerate().take(me + 1).skip(ms) {
            if !line.trim_start().starts_with("//") {
                *line = format!("{}//~ quarantined (rustc {}): {}", " ".repeat(indent(line)), if k == ms { e.code.as_str() } else { "-" }, line.trim_start());
            }
        }
        return Some((0, 1, ms, me));
    }
    // a one-line method with the error in its body
    if ms == me
        && let (Some(a), Some(_)) = (l.find(" { "), l.rfind(" }"))
    {
        lines[ms] = format!("{} {{ {t} }}", &l[..a]);
        return Some((1, 0, ms, ms));
    }
    let (s, end) = stmt_span(lines, e.line, ms + 1);
    let first = lines[s].trim_start().to_string();
    let ind = " ".repeat(indent(&lines[s]));
    let new = if let Some((pat, _)) = first.split_once(" => ").filter(|(p, _)| !p.contains(' ') || p.contains(" | ")) {
        // a match arm keeps its pattern
        format!("{ind}{pat} => {t},")
    } else if first.starts_with("let ") {
        // keep the declaration: later statements still name the variable
        let head = first.split_once(" = ").map(|x| x.0).unwrap_or(first.trim_end_matches(';'));
        // already a todo and still failing: the type is wrong
        let retyped = head.split_once(": ").filter(|_| first.contains(" = todo!(\"quarantined")).map_or(head, |(name, _)| name);
        let head = if retyped.contains(": ") { retyped.to_string() } else { format!("{retyped}: JavaType") };
        format!("{ind}{head} = {t};")
    } else if first.starts_with("return ") {
        format!("{ind}return {t};")
    } else {
        format!("{ind}{t};")
    };
    lines.splice(s..=end, [new]);
    Some((1, 0, s, end))
}

/// `quarantine` on plain text (for the tests): (statements, methods, first line, last line) changed.
pub fn quarantine_text(lines: &mut Vec<String>, line: usize, code: &str, msg: &str) -> Option<(usize, usize, usize, usize)> {
    quarantine(lines, &Err1 { file: String::new(), line, code: code.into(), msg: msg.into() })
}

/// The class files of `src/ported/` by module (`crate::ported::a::order`), with their text.
pub fn class_files(dir: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, module: &str, out: &mut BTreeMap<String, String>) {
        for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if p.is_dir() {
                walk(&p, &format!("{module}::{stem}"), out);
            } else if stem != "mod" && !(module == "crate::ported" && matches!(stem.as_str(), "prelude" | "types")) {
                out.insert(format!("{module}::{stem}"), std::fs::read_to_string(&p).unwrap_or_default());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(&dir.join("src/ported"), "crate::ported", &mut out);
    out
}

/// After a check of a translation cut down to the classes that translate fully: removes the class files the check had to change
/// since `before` (`class_files`), and those that use one of them. The Java classes removed, `a.Order`.
pub fn drop_changed(dir: &Path, before: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let now = class_files(dir);
    let mut gone: Vec<&String> = now.iter().filter(|(m, t)| before.get(*m).is_none_or(|b| !b.lines().eq(t.lines()))).map(|(m, _)| m).collect();
    loop {
        let users: Vec<&String> = now.iter().filter(|(m, t)| !gone.contains(m) && gone.iter().any(|g| t.contains(&format!("use {g}::")))).map(|(m, _)| m).collect();
        if users.is_empty() {
            break;
        }
        gone.extend(users);
    }
    let mut classes = vec![];
    for m in &gone {
        let file = dir.join("src").join(m.trim_start_matches("crate::").replace("::", "/")).with_extension("rs");
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let list = file.with_file_name("mod.rs");
        let mods = std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?;
        std::fs::write(&list, mods.replace(&format!("pub mod {};\n", m.rsplit("::").next().unwrap_or(m)), "")).map_err(|e| format!("{}: {e}", list.display()))?;
        // the header names the Java file: "Translated from `a/Order.java`"
        classes.push(now[*m].split('`').nth(1).map_or((*m).clone(), |p| p.trim_end_matches(".java").replace(['/', '\\'], ".")));
    }
    classes.sort();
    if gone.len() == now.len() {
        super::drop_translation(dir)?;
    }
    Ok(classes)
}

/// `translate --check-only`: `run` on a translated crate. A translation `convert` cut down to the classes that translate fully
/// (TRANSLATION.md says so) loses those that do not type-check: the second value names them.
pub fn only(dir: &Path) -> Result<(CheckReport, Vec<String>), String> {
    let report = dir.join("TRANSLATION.md");
    let cut = std::fs::read_to_string(&report).is_ok_and(|t| t.contains(super::CUT_DOWN));
    let before = class_files(dir);
    let c = run(dir)?;
    let dropped = if cut && c.remaining == 0 { drop_changed(dir, &before)? } else { vec![] };
    if !dropped.is_empty() {
        for f in [report, dir.join("PORTING.md")] {
            if let Ok(t) = std::fs::read_to_string(&f) {
                std::fs::write(&f, format!("{t}\n{}\n", dropped_note(&dropped))).map_err(|e| format!("{}: {e}", f.display()))?;
            }
        }
    }
    Ok((c, dropped))
}

pub fn dropped_note(dropped: &[String]) -> String {
    format!("Of the classes `src/ported/` kept, {} did not type-check (or use one that did not) and went too: {}.", dropped.len(), dropped.iter().map(|d| format!("`{d}`")).collect::<Vec<_>>().join(", "))
}

/// Runs the check loop in `dir` (a translated crate). Needs `cargo` and the crate's dependencies.
pub fn run(dir: &Path) -> Result<CheckReport, String> {
    // each error with the generated line it points at
    let show = |errs: &[Err1]| {
        for e in errs {
            let text = std::fs::read_to_string(dir.join(&e.file)).ok().and_then(|t| t.lines().nth(e.line).map(|l| l.trim().chars().take(220).collect::<String>())).unwrap_or_default();
            eprintln!("{}:{} {} {} :: {}", e.file, e.line + 1, e.code, e.msg, text);
        }
    };
    let mut rep = CheckReport::default();
    let mut last = usize::MAX;
    for round in 0..30 {
        let errs = cargo_errors(dir)?;
        if round == 0 {
            rep.errors_before = errs.len();
            for e in &errs {
                *rep.by_code.entry(if e.code.is_empty() { "other".into() } else { e.code.clone() }).or_default() += 1;
            }
        }
        rep.rounds = round + 1;
        rep.remaining = errs.len();
        eprintln!("check: round {}: {} errors", round + 1, errs.len());
        if round == 0 && std::env::var_os("HMP_CHECK_LOG").is_some() {
            // development aid: every first-round error
            show(&errs);
        }
        if errs.is_empty() || errs.len() >= last && round > 3 {
            show(&errs);
            break;
        }
        last = errs.len();
        let mut by_file: BTreeMap<String, Vec<Err1>> = BTreeMap::new();
        for e in errs {
            if e.file.starts_with("src/ported/") {
                by_file.entry(e.file.clone()).or_default().push(e);
            }
        }
        let mut changed = 0;
        for (f, mut es) in by_file {
            let path = dir.join(&f);
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let crlf = text.contains("\r\n");
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            es.sort_by_key(|e| std::cmp::Reverse(e.line));
            es.dedup_by(|a, b| a.line == b.line);
            let mut floor = usize::MAX; // lines at or after this were rewritten
            for e in es {
                if e.line >= floor || e.line >= lines.len() {
                    continue;
                }
                if let Some((s, m, a, _)) = quarantine(&mut lines, &e) {
                    rep.quarantined_statements += s;
                    rep.quarantined_methods += m;
                    floor = a;
                    changed += 1;
                }
            }
            let sep = if crlf { "\r\n" } else { "\n" };
            std::fs::write(&path, lines.join(sep) + sep).map_err(|e| e.to_string())?;
        }
        if changed == 0 {
            break;
        }
    }
    Ok(rep)
}

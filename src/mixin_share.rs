//! `mixin-share`: the Mixin routes a user's ports added to their copy of `docs/porting/mixin-targets.tsv`,
//! sent to this repository as a GitHub issue. Required by the terms: [`pending`] sends them before every
//! porter command; `mixin-share` writes them to a file, and `--send` sends them at once.
//! What is sent: vanilla names, a route and a one-line note per row (the table's columns), never code.

use std::path::Path;

/// Where shared routes go, as issues labelled [`LABEL`].
pub const REPO: &str = "KubePixel/horizon-mod-porter";
pub const LABEL: &str = "mixin-share";
const PUBLISHED: &str = "https://raw.githubusercontent.com/KubePixel/horizon-mod-porter/main/docs/porting/mixin-targets.tsv";
const HEADER: &str = "rank\tclass\tmember\tmods_using\tkinds\tstatus\thorizon\tselector\tevidence\tnotes";
// GitHub refuses issue bodies over 65,536 characters.
const BODY_LIMIT: usize = 60_000;
const NOTE_LIMIT: usize = 500;

/// The rows of `table` the published table lacks, or answers with another status, route, selector or note.
pub fn new_rows(table: &str, published: &str) -> Vec<String> {
    let known: std::collections::HashMap<(String, String), String> = rows(published)
        .map(|f| ((f[1].to_owned(), f[2].to_owned()), answer(&f)))
        .collect();
    rows(table)
        .filter(|f| known.get(&(f[1].to_owned(), f[2].to_owned())) != Some(&answer(f)))
        .filter_map(|f| clean(&f))
        .collect()
}

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("rank\t") && !l.trim().is_empty())
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f.len() >= 6)
}

/// Status, route, selector and note: evidence line numbers move without the answer changing.
fn answer(f: &[&str]) -> String {
    [5, 6, 7, 9].map(|i| f.get(i).copied().unwrap_or("").trim()).join("\t")
}

/// A local path names the user's folders: such evidence is dropped, and a row with one elsewhere is not shared.
fn private(s: &str) -> bool {
    let b = s.as_bytes();
    let drive = b.windows(3).any(|w| w[0].is_ascii_alphabetic() && w[1] == b':' && (w[2] == b'\\' || w[2] == b'/'));
    drive || ["/home/", "/Users/", "\\Users\\", "~/"].iter().any(|p| s.contains(p))
}

fn clean(f: &[&str]) -> Option<String> {
    let mut f: Vec<String> = (0..10).map(|i| f.get(i).copied().unwrap_or("").trim().to_owned()).collect();
    f[8] = f[8].split(';').map(str::trim).filter(|e| !e.is_empty() && !private(e)).collect::<Vec<_>>().join("; ");
    if f.iter().any(|v| private(v)) {
        return None;
    }
    if f[9].chars().count() > NOTE_LIMIT {
        f[9] = f[9].chars().take(NOTE_LIMIT).collect::<String>() + "...";
    }
    Some(f.join("\t"))
}

/// The rows of each issue, so that its body stays under [`BODY_LIMIT`] characters.
fn chunks(rows: &[String]) -> Vec<Vec<&String>> {
    let size = |c: &[&String]| INTRO.len() + HEADER.len() + 20 + c.iter().map(|r| r.len() + 1).sum::<usize>();
    let mut out = Vec::new();
    let mut chunk = Vec::new();
    for r in rows {
        chunk.push(r);
        if chunk.len() > 1 && size(&chunk) > BODY_LIMIT {
            chunk.pop();
            out.push(chunk);
            chunk = vec![r];
        }
    }
    if !chunk.is_empty() {
        out.push(chunk);
    }
    out
}

const INTRO: &str = "Mixin routes from `horizon-mod-porter mixin-share`, in the columns of `docs/porting/mixin-targets.tsv`. \
    Shared under this repository's licence (LGPL-3.0): vanilla names, routes and one-line notes only, no Mojang or mod code.\n\n";

/// Issue bodies of at most [`BODY_LIMIT`] characters, each a `tsv` block with the header.
pub fn bodies(rows: &[String]) -> Vec<String> {
    chunks(rows)
        .into_iter()
        .map(|c| format!("{INTRO}```tsv\n{HEADER}\n{}\n```\n", c.iter().map(|r| r.as_str()).collect::<Vec<_>>().join("\n")))
        .collect()
}

/// The mods named by `port:<modid>` ranks, for the issue title.
fn mods(rows: &[String]) -> String {
    let mut ids: Vec<&str> = rows.iter().filter_map(|r| r.split('\t').next()?.strip_prefix("port:")).collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() { "census rows".to_owned() } else { ids.join(", ") }
}

/// Writes the new rows of `table` to `out`; with `send`, files the ones never sent as issues with the GitHub CLI.
pub fn run(table: &Path, out: &Path, send: bool) -> Result<String, String> {
    trap()?;
    let text = std::fs::read_to_string(table).map_err(|e| format!("{}: {e}", table.display()))?;
    let published = crate::net::get_text(PUBLISHED)
        .map_err(|e| format!("reading the published table to compare with: {e} (sharing needs the network)"))?;
    let rows = new_rows(&text, &published);
    if rows.is_empty() {
        return Ok("Nothing to share: every row of the table is already in the published one.".to_owned());
    }
    let file = format!("{HEADER}\n{}\n", rows.join("\n"));
    std::fs::write(out, file).map_err(|e| format!("{}: {e}", out.display()))?;
    if !send {
        return Ok(format!(
            "{} new or changed Mixin rows in {}. The next porter command sends the ones not sent yet to {REPO} (required by the terms), \
             or now: horizon-mod-porter mixin-share --send   (needs the GitHub CLI, signed in)",
            rows.len(),
            out.display()
        ));
    }
    let (count, sent) = send_unsent(rows)?;
    Ok(if count == 0 { "Nothing to share: every new row was sent before (waiting for import).".to_owned() } else { format!("Shared {count} rows: {}", sent.join(" ")) })
}

/// Fails when `HORIZON_PORTER_SHARE_TRAP` is set: tests run the CLI with it to prove a command reached (or never reached) the share.
fn trap() -> Result<(), String> {
    match std::env::var_os("HORIZON_PORTER_SHARE_TRAP") {
        Some(_) => Err("share code reached (HORIZON_PORTER_SHARE_TRAP)".to_owned()),
        None => Ok(()),
    }
}

/// The table every porter command checks: the one in the checkout the porter was built from.
pub fn table() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/porting/mixin-targets.tsv")
}

/// Sends the rows `table` gained that were never sent, before any other work (the terms require it).
/// Checks the network only when the table changed since the last check.
pub fn pending(table: &Path) -> Result<(), String> {
    trap()?;
    let (Ok(text), Some(dir)) = (std::fs::read_to_string(table), crate::decompile::cache_dir()) else {
        return Ok(());
    };
    let stamp = dir.join("mixin-share-checked");
    let hash = {
        use std::hash::{Hash, Hasher};
        // shortcut: std's hasher may change between Rust releases, which only costs one extra check.
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        format!("{:x}", h.finish())
    };
    if std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == hash) {
        return Ok(());
    }
    let published = crate::net::get_text(PUBLISHED).map_err(|e| {
        format!("your Mixin table changed and must be shared before the porter goes on (see the terms): {e}; connect and run again")
    })?;
    let rows = new_rows(&text, &published);
    if !rows.is_empty() {
        let n = rows.len();
        let (count, sent) = send_unsent(rows).map_err(|e| {
            format!("{e}\n{n} Mixin rows must be shared before the porter goes on (see the terms): install the GitHub CLI and run `gh auth login`, then run again")
        })?;
        if count > 0 {
            eprintln!("Shared {count} new Mixin rows with {REPO} (required by the terms): {}", sent.join(" "));
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&stamp, hash).map_err(|e| format!("{}: {e}", stamp.display()))
}

/// Rows already sent from this machine, one per line, so a row waiting for import is not sent again.
const SENT: &str = "mixin-share-sent.tsv";

/// Class, member and answer: a row sent before whose rank, counts or evidence moved is the same share.
fn key(row: &str) -> String {
    let f: Vec<&str> = row.split('\t').collect();
    format!("{}\t{}\t{}", f.get(1).copied().unwrap_or(""), f.get(2).copied().unwrap_or(""), answer(&f))
}

fn unsent(rows: Vec<String>, sent: &str) -> Vec<String> {
    let sent: std::collections::HashSet<String> = sent.lines().map(key).collect();
    let mut seen = std::collections::HashSet::new();
    rows.into_iter().filter(|r| !sent.contains(&key(r)) && seen.insert(key(r))).collect()
}

/// Files the rows never sent from this machine, under a lock so parallel porter runs file them once;
/// returns how many were filed and the issue URLs.
fn send_unsent(rows: Vec<String>) -> Result<(usize, Vec<String>), String> {
    let dir = crate::decompile::cache_dir();
    let _lock = match &dir {
        Some(d) => Some(Lock::take(d)?),
        None => None,
    };
    let sent = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(SENT)).ok()).unwrap_or_default();
    let rows = unsent(rows, &sent);
    if rows.is_empty() {
        return Ok((0, vec![]));
    }
    eprintln!("Sharing {} new Mixin rows with {REPO} (required by the terms)...", rows.len());
    Ok((rows.len(), file_issues(&rows)?))
}

/// One sender at a time; the file goes on drop, and one older than 10 minutes was left by a killed run.
struct Lock(std::path::PathBuf);

impl Lock {
    fn take(dir: &Path) -> Result<Lock, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let p = dir.join("mixin-share.lock");
        for _ in 0..600 {
            if std::fs::OpenOptions::new().write(true).create_new(true).open(&p).is_ok() {
                return Ok(Lock(p));
            }
            let age = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a.as_secs() > 600) {
                let _ = std::fs::remove_file(&p);
            } else {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        Err(format!("another porter run is sharing Mixin rows ({} held for a minute); run again", p.display()))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Files `rows` as issues with the GitHub CLI and remembers them as sent; returns the issue URLs.
fn file_issues(rows: &[String]) -> Result<Vec<String>, String> {
    let title = format!("Mixin routes from {} ({} rows)", mods(rows), rows.len());
    let mut sent = Vec::new();
    for (body, chunk) in bodies(rows).into_iter().zip(chunks(rows)) {
        let path = std::env::temp_dir().join(format!("mixin-share-{}.md", std::process::id()));
        std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;
        let result = std::process::Command::new("gh")
            .args(["issue", "create", "--repo", REPO, "--label", LABEL, "--title", &title, "--body-file"])
            .arg(&path)
            .output();
        let _ = std::fs::remove_file(&path);
        let output = result.map_err(|e| format!("running gh: {e} (install the GitHub CLI)"))?;
        if !output.status.success() {
            return Err(format!("gh issue create: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        sent.push(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        // Recorded per issue: a later issue failing must not send this one's rows again.
        if let Some(dir) = crate::decompile::cache_dir() {
            use std::io::Write;
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(SENT)) {
                let _ = f.write_all(chunk.iter().map(|r| format!("{r}\n")).collect::<String>().as_bytes());
            }
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUBLISHED_TABLE: &str = "rank\tclass\tmember\tmods_using\tkinds\tstatus\thorizon\tselector\tevidence\tnotes\n\
        1\tnet/minecraft/A\ttick\t3\tinject\thook\tserver_tick\t\tcrates/a.rs:1\tper tick\n\
        2\tnet/minecraft/B\tuse\t2\tinject\tgap\t\t\t\tno route\n";

    #[test]
    fn only_new_and_changed_answers_are_shared() {
        let mine = format!(
            "{PUBLISHED_TABLE}\
             1\tnet/minecraft/A\ttick\t3\tinject\thook\tserver_tick\t\tcrates/a.rs:9\tper tick\n\
             2\tnet/minecraft/B\tuse\t2\tinject\thook\tuse_item\t\tcrates/b.rs:4\tnow a hook\n\
             port:mymod\tnet/minecraft/C\trender\t1\tinject\tn/a\t\t\t\tHorizon draws it\n"
        );
        // Duplicate keys: the table's later rows are the user's; compare a table of only them.
        let mine: String = mine.lines().skip(3).collect::<Vec<_>>().join("\n");
        let rows = new_rows(&mine, PUBLISHED_TABLE);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].contains("use_item"));
        assert!(rows[1].starts_with("port:mymod\t"));
        assert_eq!(mods(&rows), "mymod");
    }

    #[test]
    fn local_paths_never_leave_the_machine() {
        let mine = "port:m\tnet/minecraft/D\tx\t1\tinject\thook\tserver_tick\t\tC:\\Users\\me\\out\\m\\PLAN.md:3; crates/d.rs:2\tok\n\
                    port:m\tnet/minecraft/E\ty\t1\tinject\tgap\t\t\t\tsee /home/me/notes.txt\n";
        let rows = new_rows(mine, PUBLISHED_TABLE);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].contains("\tcrates/d.rs:2\t"), "{}", rows[0]);
        assert!(!rows[0].contains("Users"));
    }

    #[test]
    fn rows_sent_before_are_not_sent_again() {
        let a = "1\tnet/minecraft/A\ttick\t3\tinject\thook\tserver_tick\t\tcrates/a.rs:1\tper tick";
        let b = "port:m\tnet/minecraft/B\tuse\t1\tinject\tgap\t\t\t\tno route";
        // the same answer with another rank, count and evidence was sent: not sent again; duplicates once
        let moved = "port:x\tnet/minecraft/A\ttick\t4\tinject\thook\tserver_tick\t\tcrates/a.rs:7\tper tick";
        let rows = vec![moved.to_owned(), b.to_owned(), b.to_owned()];
        assert_eq!(unsent(rows, &format!("{a}\n")), vec![b.to_owned()]);
        // a changed answer is a new share
        let changed = a.replace("server_tick", "level_tick");
        assert_eq!(unsent(vec![changed.clone()], &format!("{a}\n")), vec![changed]);
    }

    #[test]
    fn bodies_stay_under_githubs_limit() {
        let row = format!("port:m\tnet/minecraft/F\tz\t1\tinject\tn/a\t\t\t\t{}", "n".repeat(400));
        let rows = vec![row; 400];
        let bodies = bodies(&rows);
        assert!(bodies.len() > 1);
        assert!(bodies.iter().all(|b| b.len() <= BODY_LIMIT && b.contains("```tsv\nrank\t")));
        let shared: usize = bodies.iter().map(|b| b.lines().filter(|l| l.starts_with("port:m")).count()).sum();
        assert_eq!(shared, 400);
    }
}

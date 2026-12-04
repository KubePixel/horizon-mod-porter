//! `--fetch-source`: the mod's official source, when its metadata names a repository and its
//! licence is open. The repository comes from the jar's metadata (`sourcesUrl`-like keys,
//! `displayURL`, `issueTrackerURL`, `contact.sources`) or from Modrinth (`source_url` of the
//! project found by the jar's hash); only GitHub repositories are fetched (the tag for the jar's
//! version when there is one, else the default branch with a warning, as a zip from github.com).
//! Nothing is fetched without the flag; an unknown or custom licence needs `--allow-licence`, and
//! "All Rights Reserved" is never fetched.
use crate::net;
use std::{path::Path, process::Command};

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Licence {
    /// An OSI-style open licence (MIT, Apache, GPL family, MPL, BSD...).
    Open(String),
    /// All Rights Reserved: never fetched.
    Reserved(String),
    /// Empty, custom or not recognised: needs `--allow-licence`.
    Unknown(String),
}

pub fn classify(s: &str) -> Licence {
    let l: String = s.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
    if l.contains("all rights reserved") || l.contains("proprietary") || l.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == "arr") {
        return Licence::Reserved(s.to_owned());
    }
    let open = l.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).any(|t| {
        t == "mit" || t == "isc" || t == "zlib" || t == "unlicense" || t == "epl" || t == "mpl" || t == "mozilla" || t == "apache"
            || t.starts_with("lgpl") || t.starts_with("gpl") || t.starts_with("agpl") || t.starts_with("bsd") || t == "0bsd"
    });
    if open && !l.contains("custom") {
        Licence::Open(s.to_owned())
    } else {
        Licence::Unknown(s.to_owned())
    }
}

/// The licence to judge: the stricter verdict of what the jar and Modrinth say.
pub fn judge(jar: &str, modrinth: &str) -> Licence {
    let all = [jar, modrinth].map(|s| (!s.trim().is_empty()).then(|| classify(s)));
    if let Some(Some(r)) = all.iter().find(|l| matches!(l, Some(Licence::Reserved(_)))) {
        return r.clone();
    }
    match (&all[0], &all[1]) {
        (Some(Licence::Open(a)), Some(Licence::Open(b))) if a != b => Licence::Open(format!("{a} (Modrinth: {b})")),
        (Some(l), _) | (None, Some(l)) => l.clone(),
        (None, None) => Licence::Unknown(String::new()),
    }
}

/// The one-line warning `package` prints when the mod's licence is not open: the `.hmod` carries
/// the mod's assets, so distributing it needs the author's permission. Never blocks packing.
pub fn distribution_warning(licence: &str) -> Option<String> {
    match classify(licence) {
        Licence::Open(_) => None,
        Licence::Reserved(l) | Licence::Unknown(l) => Some(format!(
            "warning: the mod's licence is {}: distributing this .hmod (it carries the mod's assets) needs the author's permission",
            if l.trim().is_empty() { "not stated".to_owned() } else { format!("{l:?}") }
        )),
    }
}

/// `owner/repo` of a GitHub URL (`.git`, `/issues`, `/tree/x` and a trailing slash dropped).
pub fn github_repo(url: &str) -> Option<(String, String)> {
    let rest = url.split("github.com/").nth(1).or_else(|| url.split("github.com:").nth(1))?;
    let mut it = rest.split(['/', '?', '#']);
    let (o, r) = (it.next()?, it.next()?);
    let r = r.trim_end_matches(".git");
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) && s != "." && s != "..";
    (ok(o) && ok(r)).then(|| (o.to_owned(), r.to_owned()))
}

/// The tag that names `version`: best match first (`v1.2.3`/`1.2.3`, then one that also names the
/// Minecraft version, then any that contains it as a whole token).
pub fn pick_tag(tags: &[String], version: &str, mc: &str) -> Option<String> {
    let mut vs = vec![version.to_owned()];
    if let Some((a, _)) = version.split_once('+') {
        vs.push(a.to_owned());
    }
    if !mc.is_empty() {
        for v in vs.clone() {
            for sep in ["-", "+", "_"] {
                if let Some(r) = v.strip_prefix(&format!("{mc}{sep}")) {
                    vs.push(r.to_owned());
                }
                if let Some(r) = v.strip_suffix(&format!("{sep}{mc}")) {
                    vs.push(r.to_owned());
                }
            }
        }
    }
    vs.retain(|v| !v.is_empty());
    let token = |t: &str, v: &str| {
        t.match_indices(v).any(|(i, _)| {
            let before = t[..i].chars().next_back();
            let after = t[i + v.len()..].chars();
            let after: Vec<char> = after.take(2).collect();
            !before.is_some_and(|c| c.is_ascii_digit() || c == '.')
                && !after.first().is_some_and(|c| c.is_ascii_digit())
                && !(after.first() == Some(&'.') && after.get(1).is_some_and(|c| c.is_ascii_digit()))
        })
    };
    let mut best: Option<((u8, usize), &String)> = None;
    for t in tags {
        for (rank_v, v) in vs.iter().enumerate() {
            if !token(t, v) {
                continue;
            }
            let exact = t == v || *t == format!("v{v}");
            let rank = if exact { 0 } else if !mc.is_empty() && t.contains(mc) { 1 } else { 2 } + rank_v as u8 * 3;
            if best.is_none_or(|(b, _)| (rank, t.len()) < b) {
                best = Some(((rank, t.len()), t));
            }
        }
    }
    best.map(|(_, t)| t.clone())
}

/// What the jar's hash says on Modrinth: (source_url, licence id), empty when unknown.
pub fn modrinth(jar: &Path) -> (String, String) {
    let Ok(bytes) = std::fs::read(jar) else { return Default::default() };
    let get = |url: &str| net::get_text(url).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let Some(v) = get(&format!("https://api.modrinth.com/v2/version_file/{}?algorithm=sha1", net::sha1(&bytes))) else {
        return Default::default();
    };
    let Some(p) = v["project_id"].as_str().and_then(|id| get(&format!("https://api.modrinth.com/v2/project/{id}"))) else {
        return Default::default();
    };
    (
        p["source_url"].as_str().unwrap_or_default().to_owned(),
        p["license"]["id"].as_str().unwrap_or_default().to_owned(),
    )
}

#[derive(Debug, Default, Clone)]
pub struct Fetched {
    pub repo: String,
    pub git_ref: String,
    pub licence: String,
    pub warnings: Vec<String>,
}

impl Fetched {
    pub fn notes(&self, dest: &Path) -> String {
        format!(
            "Official source fetched with `--fetch-source` into `{}`: repository {}, {}, licence {}.{}",
            dest.display(),
            self.repo,
            self.git_ref,
            self.licence,
            self.warnings.iter().map(|w| format!(" WARNING: {w}")).collect::<String>()
        )
    }
}

fn git(args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").args(args).output().map_err(|e| format!("running git: {e}"))?;
    if !o.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Fetches the source of the mod into `dest` (replaced).
/// `urls` are the repository candidates in order, `jar_licence` the jar's own licence string.
pub fn fetch(
    jar: &Path,
    urls: &[String],
    version: &str,
    mc: &str,
    jar_licence: &str,
    allow_unknown: bool,
    dest: &Path,
) -> Result<Fetched, String> {
    let (m_url, m_lic) = modrinth(jar);
    let repo = urls
        .iter()
        .map(String::as_str)
        .chain([m_url.as_str()])
        .find_map(github_repo)
        .ok_or("--fetch-source: the jar's metadata and Modrinth name no GitHub repository (only GitHub is supported); pass --source")?;
    let licence = judge(jar_licence, &m_lic);
    let shown = match &licence {
        Licence::Open(s) | Licence::Reserved(s) | Licence::Unknown(s) => if s.is_empty() { "not stated".to_owned() } else { s.clone() },
    };
    match &licence {
        Licence::Reserved(_) => return Err(format!("--fetch-source: the licence is {shown}: the source is not fetched")),
        Licence::Unknown(_) if !allow_unknown => {
            return Err(format!("--fetch-source: licence {shown} is unknown or custom: read it, then pass --allow-licence to fetch anyway"));
        }
        _ => {}
    }
    let url = format!("https://github.com/{}/{}", repo.0, repo.1);
    let mut warnings = vec![];
    if matches!(licence, Licence::Unknown(_)) {
        warnings.push(format!("licence {shown} was accepted with --allow-licence"));
    }
    let tags: Vec<String> = git(&["ls-remote", "--tags", "--refs", &url])?
        .lines()
        .filter_map(|l| l.split("refs/tags/").nth(1).map(str::to_owned))
        .collect();
    let (git_ref, archive) = match pick_tag(&tags, version, mc) {
        Some(t) => (format!("tag {t}"), format!("{url}/archive/refs/tags/{t}.zip")),
        None => {
            let head = git(&["ls-remote", "--symref", &url, "HEAD"])?;
            let branch = head
                .lines()
                .find_map(|l| l.strip_prefix("ref: refs/heads/"))
                .and_then(|l| l.split_whitespace().next())
                .ok_or("no default branch found")?
                .to_owned();
            warnings.push(format!("no tag matches version {version}: the default branch `{branch}` was fetched and may be a different Minecraft or mod version"));
            (format!("branch {branch}"), format!("{url}/archive/refs/heads/{branch}.zip"))
        }
    };
    let scratch = crate::convert::Scratch::new("source")?;
    let zip = scratch.0.join("source.zip");
    net::save(&zip, &net::get(&archive)?)?;
    let tmp = scratch.0.join("unpacked");
    crate::archive::unpack(&zip, &tmp)?;
    // GitHub's archive has one top folder: the source is its content.
    let top = std::fs::read_dir(&tmp)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect::<Vec<_>>();
    let root = match top.as_slice() {
        [one] if one.is_dir() => one.clone(),
        _ => tmp.clone(),
    };
    let _ = std::fs::remove_dir_all(dest);
    crate::decompile::copy_tree(&root, dest)?;
    Ok(Fetched { repo: url, git_ref, licence: shown, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licences_are_judged_by_their_words() {
        for open in ["MIT", "Apache-2.0", "LGPL-3.0-only", "GNU General Public License v3 (GPLv3)", "MPL-2.0", "BSD-3-Clause", "ISC"] {
            assert!(matches!(classify(open), Licence::Open(_)), "{open}");
        }
        for arr in ["All Rights Reserved", "ARR", "LicenseRef-All-Rights-Reserved", "Proprietary"] {
            assert!(matches!(classify(arr), Licence::Reserved(_)), "{arr}");
        }
        for odd in ["", "Custom license", "see LICENSE", "CC-BY-NC-4.0", "Permit"] {
            assert!(matches!(classify(odd), Licence::Unknown(_)), "{odd}");
        }
        assert!(matches!(judge("MIT", "LicenseRef-All-Rights-Reserved"), Licence::Reserved(_)));
        assert!(matches!(judge("", "MIT"), Licence::Open(_)));
    }

    #[test]
    fn packing_warns_unless_the_licence_is_open() {
        assert_eq!(distribution_warning("MIT"), None);
        assert!(distribution_warning("All Rights Reserved").unwrap().contains("author's permission"));
        assert!(distribution_warning("").unwrap().contains("not stated"));
        assert!(distribution_warning("Custom licence").is_some());
    }

    #[test]
    fn repo_urls() {
        let r = |u| github_repo(u);
        assert_eq!(r("https://github.com/o/r"), Some(("o".into(), "r".into())));
        assert_eq!(r("https://github.com/o/r.git/"), Some(("o".into(), "r".into())));
        assert_eq!(r("https://github.com/o/r/issues"), Some(("o".into(), "r".into())));
        assert_eq!(r("https://gitlab.com/o/r"), None);
        assert_eq!(r("https://github.com/o"), None);
    }

    #[test]
    fn tags_match_whole_version_tokens() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let tags = t(&["v1.2.30", "v1.2.3", "1.20.1-1.2.3", "mc1.20.1-1.2.30"]);
        assert_eq!(pick_tag(&tags, "1.2.3", "1.20.1").as_deref(), Some("v1.2.3"));
        assert_eq!(pick_tag(&t(&["1.20.1-4.0.0", "1.21.1-4.0.0"]), "4.0.0", "1.21.1").as_deref(), Some("1.21.1-4.0.0"));
        assert_eq!(pick_tag(&t(&["1.2.30"]), "1.2.3", ""), None);
        assert_eq!(pick_tag(&t(&["release-1.20.1-2.0"]), "1.20.1-2.0", "1.20.1").as_deref(), Some("release-1.20.1-2.0"));
    }
}

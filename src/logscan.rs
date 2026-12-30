//! What a game or server log says went wrong: crashes, error lines, and the content problems
//! (unresolved recipe tags, missing models and textures, refused mods) a port must not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Crash,
    Error,
    Content,
    /// A known data warning of a pack run (missing tag, unresolved ingredient...): reported, never fails the verdict.
    Warning,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Crash => "crash",
            Kind::Error => "error",
            Kind::Content => "content",
            Kind::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    pub line: String,
}

const CRASH: &[&str] = &["panicked at", "crash report saved", "exception in thread", "fatal", "stack overflow", "access violation"];
const CONTENT: &[&str] = &[
    "invalid ingredient",
    "unresolved tag",
    "missing block model",
    "using the missing",
    "missing model",
    "models incomplete",
    "missing texture",
    "missing translation",
    "unknown block",
    "unknown item",
    "not applied",
    "which every client must have",
    // The listener that made the call did nothing.
    "refused out-of-phase mod call",
];
/// Lines the vanilla data produces without a full pack; they count only when they name the mod.
const NOISY: &[&str] = &["couldn't load tag", "unresolved required"];

/// Log lines known to be harmless in the kit's default test server, in lower case; `--ignore` adds more.
/// The flat generator of the kit's `server.properties` logs the first one on every boot; the game logs the second,
/// as vanilla does, when the internet is out while it starts.
pub const DEFAULT_IGNORE: &[&str] = &["no key layers in maplike", "failed to request minecraft services public key"];

/// True for a line `DEFAULT_IGNORE` excuses: `@reject` skips these, so `@reject "ERROR"` does not trip on them.
pub fn is_default_ignored(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    DEFAULT_IGNORE.iter().any(|i| l.contains(i))
}

/// Content lines that are data problems of a mod pack (a mod not ported, a tag nobody fills), not a refused mod.
const DATA_WARNING: &[&str] = &[
    "invalid ingredient",
    "unresolved tag",
    "couldn't load tag",
    "unresolved required",
    "missing block model",
    "using the missing",
    "missing model",
    "models incomplete",
    "missing texture",
    "missing translation",
    "unknown block",
    "unknown item",
];

/// [`scan`]; for a pack run the known data warnings become [`Kind::Warning`], so only panics, refused or disabled mods and errors fail.
pub fn scan_for(lines: &[String], ids: &[String], ignore: &[String], pack: bool) -> Vec<Finding> {
    let mut v = scan(lines, ids, ignore);
    if pack {
        for f in &mut v {
            let l = f.line.to_ascii_lowercase();
            if f.kind == Kind::Content && DATA_WARNING.iter().any(|p| l.contains(p)) {
                f.kind = Kind::Warning;
            }
        }
    }
    v
}

/// A native mod's own INFO record (`[..] [Render thread/INFO]: [mod_x] ...`).
fn own_info(line: &str) -> bool {
    crate::drive::is_mod_line(line) && line.split_once("]: ").is_some_and(|(h, _)| h.ends_with("/INFO"))
}

/// A chat line (a command's answer on the server's console, a message on the client): its words are a player's or an item's.
fn is_chat(lower: &str) -> bool {
    lower.contains("/info]: system chat: ") || lower.contains("[chat] ")
}

/// Findings in `lines`; `ids` are the mod's namespaces, `ignore` substrings that excuse a line.
pub fn scan(lines: &[String], ids: &[String], ignore: &[String]) -> Vec<Finding> {
    let mut out = Vec::new();
    for line in lines {
        let l = line.to_ascii_lowercase();
        if DEFAULT_IGNORE.iter().any(|i| l.contains(i)) || ignore.iter().any(|i| l.contains(&i.to_ascii_lowercase())) {
            continue;
        }
        let names_mod = ids.iter().any(|i| l.contains(&format!("{}:", i.to_ascii_lowercase())));
        let kind = if !is_chat(&l) && (CRASH.iter().any(|p| l.contains(p)) || (l.contains("exception") && !l.contains("0 exceptions"))) {
            Some(Kind::Crash)
        } else if line.contains("/ERROR]") || line.starts_with("ERROR") || l.contains("] [error") {
            Some(Kind::Error)
        } else if own_info(line) {
            // the mod's own `log::info!` text ("render distance -> 2 (not applied: GAPS.md G1)") is the port talking, not the loader
            None
        } else if CONTENT.iter().any(|p| l.contains(p)) || (NOISY.iter().any(|p| l.contains(p)) && names_mod) {
            Some(Kind::Content)
        } else if (l.starts_with("horizon:") && (l.contains("disabled") || l.contains("content not loaded")))
            || ids.iter().any(|i| l.starts_with(&format!("horizon: {}:", i.to_ascii_lowercase())))
        {
            // "Horizon: <mod>: <what is wrong>" is how the mod loader reports a refused mod.
            Some(Kind::Error)
        } else {
            None
        };
        if let Some(kind) = kind {
            out.push(Finding { kind, line: line.trim_end().to_owned() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(l: &[&str], ids: &[&str]) -> Vec<Finding> {
        let l: Vec<String> = l.iter().map(|x| x.to_string()).collect();
        let ids: Vec<String> = ids.iter().map(|x| x.to_string()).collect();
        scan(&l, &ids, &[])
    }

    #[test]
    fn a_mods_own_info_lines_are_not_content_problems() {
        assert!(s(&["[04:24:53] [Render thread/INFO]: [mod_smoothjoin] render distance -> 2 (not applied: GAPS.md G1)"], &["smoothjoin"]).is_empty());
        assert_eq!(s(&["[04:24:53] [Render thread/WARN]: [mod_x] missing texture x:a"], &["x"]).len(), 1);
        assert_eq!(s(&["[04:24:53] [Render thread/INFO]: horizon: not applied x"], &["x"]).len(), 1);
    }

    #[test]
    fn a_chat_line_is_no_crash() {
        let book = "Bot0 has the following entity data: {pages:[\"a fatal flavour, without exception\"]}";
        assert!(s(&[&format!("[10:00:00] [Server thread/INFO]: System chat: {book}"), &format!("[10:00:00] [Render thread/INFO]: [CHAT] {book}")], &["m"]).is_empty());
        assert_eq!(s(&["[10:00:00] [Server thread/INFO]: System chat: Unknown item 'm:x'"], &["m"])[0].kind, Kind::Content, "a refused command still counts");
        assert_eq!(s(&["java.lang.IllegalStateException: x"], &["m"])[0].kind, Kind::Crash);
    }

    #[test]
    fn classifies_lines() {
        let f = s(
            &[
                "[18:22:19] [Server thread/INFO]: Done (3.1s)!",
                "[18:22:19] [Server thread/ERROR]: recipes: invalid ingredient (unresolved tag or malformed input): \"#c:gems\"",
                "thread 'main' panicked at src/x.rs:1",
                "Horizon: using the missing texture for tm:block/x: not found",
                "Horizon: torchmaster: a side = \"server\" mod carries data",
                "Horizon: damage tag minecraft:x has unresolved required entries",
                "Couldn't load tag tm:foo as it is missing",
            ],
            &["torchmaster", "tm"],
        );
        let kinds: Vec<Kind> = f.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![Kind::Error, Kind::Crash, Kind::Content, Kind::Error, Kind::Content]);
    }

    #[test]
    fn the_default_server_error_is_ignored_without_a_flag() {
        let l = vec!["[10:00:00] [Server thread/ERROR]: No key layers in MapLike[{}]".to_owned()];
        assert!(scan(&l, &[], &[]).is_empty());
        assert_eq!(scan(&["[x/ERROR]: other".to_owned()], &[], &[]).len(), 1);
    }

    #[test]
    fn reject_skips_the_default_ignored_line() {
        assert!(is_default_ignored("[x/ERROR]: No key layers in MapLike[{}]"));
        assert!(is_default_ignored("[Services keys/ERROR]: Horizon: Failed to request Minecraft Services public key"));
        assert!(!is_default_ignored("[x/ERROR]: other"));
    }

    #[test]
    fn pack_runs_demote_known_data_warnings_only() {
        let l: Vec<String> = [
            "recipes: invalid ingredient (unresolved tag or malformed input): \"#c:ingots/bronze\"",
            "Couldn't load tag c:tea as it is missing following references: create:tea",
            "thread 'main' panicked at x.rs:1",
            "Horizon: mod tm content not loaded: data/tm/x.json: bad",
            "Horizon: tm: disabled",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect();
        let ids = vec!["tm".to_owned(), "c".to_owned(), "create".to_owned()];
        let kinds = |pack| scan_for(&l, &ids, &[], pack).iter().map(|f| f.kind).collect::<Vec<_>>();
        assert_eq!(kinds(false), [Kind::Content, Kind::Content, Kind::Crash, Kind::Error, Kind::Error]);
        assert_eq!(kinds(true), [Kind::Warning, Kind::Warning, Kind::Crash, Kind::Error, Kind::Error]);
    }

    #[test]
    fn ignore_excuses_a_line() {
        let phase = "[Render thread/WARN]: Horizon: refused out-of-phase mod call: mod 'm' called 'config_files' during Setup phase";
        assert_eq!(scan(&[phase.to_owned()], &["m".into()], &[])[0].kind, Kind::Content);
        let l = vec!["Horizon: using the missing texture for a:b".to_owned()];
        assert!(scan(&l, &[], &["MISSING texture".into()]).is_empty());
    }
}

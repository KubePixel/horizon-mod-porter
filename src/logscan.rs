//! What a game or server log says went wrong: crashes, error lines, and the content problems
//! (unresolved recipe tags, missing models and textures, refused mods) a port must not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Crash,
    Error,
    Content,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Crash => "crash",
            Kind::Error => "error",
            Kind::Content => "content",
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
];
/// Lines the vanilla data produces without a full pack; they count only when they name the mod.
const NOISY: &[&str] = &["couldn't load tag", "unresolved required"];

/// Log lines known to be harmless in the kit's default test server, in lower case; `--ignore` adds more.
/// The flat generator of the kit's `server.properties` logs the first one on every boot.
pub const DEFAULT_IGNORE: &[&str] = &["no key layers in maplike"];

/// True for a line `DEFAULT_IGNORE` excuses: `@reject` skips these, so `@reject "ERROR"` does not trip on them.
pub fn is_default_ignored(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    DEFAULT_IGNORE.iter().any(|i| l.contains(i))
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
        let kind = if CRASH.iter().any(|p| l.contains(p)) || (l.contains("exception") && !l.contains("0 exceptions")) {
            Some(Kind::Crash)
        } else if line.contains("/ERROR]") || line.starts_with("ERROR") || l.contains("] [error") {
            Some(Kind::Error)
        } else if CONTENT.iter().any(|p| l.contains(p)) || (NOISY.iter().any(|p| l.contains(p)) && names_mod) {
            Some(Kind::Content)
        } else if ids.iter().any(|i| l.starts_with(&format!("horizon: {}:", i.to_ascii_lowercase()))) {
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
        assert!(!is_default_ignored("[x/ERROR]: other"));
    }

    #[test]
    fn ignore_excuses_a_line() {
        let l = vec!["Horizon: using the missing texture for a:b".to_owned()];
        assert!(scan(&l, &[], &["MISSING texture".into()]).is_empty());
    }
}

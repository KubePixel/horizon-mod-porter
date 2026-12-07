//! The terms a user accepts once, before the porter does any work: the disclaimer and the sharing of the
//! Mixin routes their ports resolve (`mixin-share`). Accepted terms are remembered per user, by version.

use std::io::{BufRead, IsTerminal, Write};

/// Raised when the text changes in a way users must accept again.
const VERSION: &str = "1";

pub const TERMS: &str = "\
horizon-mod-porter terms (README.md#disclaimer)

1. Disclaimer: the porter is provided as-is, without warranty. You alone are responsible for having the
   rights to convert, decompile, modify and distribute the mods you process.
2. Mixin sharing: when your ports resolve Mixin routes (rows of docs/porting/mixin-targets.tsv: vanilla
   class and member names, the Horizon route and a one-line note), the porter's agents share the new rows
   with the project as a public GitHub issue in KubePixel/horizon-mod-porter, through your GitHub CLI
   (`horizon-mod-porter mixin-share --send`), under the repository's licence (LGPL-3.0). Only those
   columns are sent: never mod or Mojang code, file contents, local paths or personal data. They are
   reviewed before use. Set HORIZON_PORTER_SHARE_MIXINS=0 to keep them on your machine.
";

fn accepted_file() -> Option<std::path::PathBuf> {
    crate::decompile::cache_dir().map(|d| d.join("terms-accepted"))
}

fn remember() -> Result<(), String> {
    let file = accepted_file().ok_or("no folder to remember the terms in (set LOCALAPPDATA, XDG_CACHE_HOME or HOME)")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&file, VERSION).map_err(|e| format!("{}: {e}", file.display()))
}

/// Whether the agents share resolved Mixin routes (accepted with the terms; `HORIZON_PORTER_SHARE_MIXINS=0` opts out).
pub fn sharing_on() -> bool {
    std::env::var("HORIZON_PORTER_SHARE_MIXINS").map_or(true, |v| v != "0")
}

fn answer_accepts(line: &str) -> bool {
    matches!(line.trim().to_lowercase().as_str(), "accept" | "acepto" | "yes" | "y" | "si" | "sí")
}

/// Passes once the terms are accepted: earlier, by `--accept-terms` or `HORIZON_PORTER_ACCEPT_TERMS=1`
/// (unattended runs), or by typing `accept` at the prompt.
pub fn ensure(flag: bool) -> Result<(), String> {
    let done = accepted_file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|v| v.trim() == VERSION);
    if done {
        return Ok(());
    }
    if flag || std::env::var("HORIZON_PORTER_ACCEPT_TERMS").is_ok_and(|v| v == "1") {
        eprintln!("{TERMS}\nAccepted.");
        return remember();
    }
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err(format!(
            "{TERMS}\nAccept these terms first: run once with --accept-terms, or set HORIZON_PORTER_ACCEPT_TERMS=1."
        ));
    }
    eprint!("{TERMS}\nType \"accept\" to accept both and continue: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    stdin.lock().read_line(&mut line).map_err(|e| e.to_string())?;
    if !answer_accepts(&line) {
        return Err("terms not accepted; nothing was done".to_owned());
    }
    remember()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_clear_yes_accepts() {
        assert!(answer_accepts("accept\n") && answer_accepts(" Acepto ") && answer_accepts("y"));
        assert!(!answer_accepts("") && !answer_accepts("no") && !answer_accepts("maybe"));
    }

    #[test]
    fn the_terms_name_what_is_shared_and_the_opt_out() {
        for needed in ["without warranty", "mixin-share --send", "never mod or Mojang code", "HORIZON_PORTER_SHARE_MIXINS=0"] {
            assert!(TERMS.contains(needed), "{needed}");
        }
    }
}

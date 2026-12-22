//! `src/config.rs`: the config classes of the Java as Rust, whatever share of the mod `translate` keeps.
//! Puzzles Lib's `@Config` classes (`puzzles::spec`).
use super::puzzles;
use std::collections::BTreeMap;

/// The config code of a mod.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ConfigSrc {
    /// Rust items for `src/config.rs`.
    pub code: String,
    /// `section.key = default` of the `ModConfigSpec` chains, for the skeleton's TOML.
    pub options: Vec<String>,
}

/// The config classes of the mod's own Java `texts`. `has(library)`: the crate depends on that library crate (else its code is
/// written as `//~ ` comments). `kind`: the config kind for a spec class whose name says none.
pub fn config_src(texts: &[String], _kind: &str, has: impl Fn(&str) -> bool) -> ConfigSrc {
    let mut out = ConfigSrc::default();
    let fcap = has("forgeconfigapiport");
    let holders: BTreeMap<String, String> = texts.iter().flat_map(|t| puzzles::holder_kinds(t)).collect();
    for t in texts {
        for class in classes(t) {
            if let Some(s) = puzzles::spec(t, class, holders.get(class).map(String::as_str), fcap).filter(|_| top_level(t, class)) {
                out.code += &format!("\n{s}");
            }
        }
    }
    out
}

/// `code` as `//~ ` lines under the dependency it waits for.
pub(super) fn commented(code: &str, dependency: &str) -> String {
    let lines: String = code.lines().map(|l| format!("//~ {l}\n")).collect();
    format!("//~ Add the `{dependency}` dependency (docs/porting/libraries.md) and un-comment:\n{lines}")
}

/// The names after `class ` in `src`, in order.
fn classes(src: &str) -> Vec<&str> {
    let ident = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    src.match_indices("class ")
        .filter(|(i, _)| src[..*i].chars().next_back().is_none_or(char::is_whitespace))
        .map(|(i, m)| &src[i + m.len()..])
        .map(|r| &r[..ident(r)])
        .filter(|n| n.starts_with(char::is_uppercase))
        .collect()
}

/// `class` is no member of another class of the file (a nested `ConfigCore` is a section of its outer spec).
fn top_level(src: &str, class: &str) -> bool {
    classes(src).first() == Some(&class)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_puzzles_spec_is_written_whatever_translate_keeps() {
        let t = texts(&["public class ServerConfig implements ConfigCore {\n   @Config\n   public boolean on = true;\n}", "class M { ConfigHolder H = ConfigHolder.builder(ID).common(ServerConfig.class); }"]);
        let s = config_src(&t, "Client", |l| l == "forgeconfigapiport").code;
        assert!(s.contains("pub fn server_config_spec()") && s.contains("ConfigKind::Common"), "{s}");
        assert_eq!(config_src(&texts(&["class A {}"]), "Client", |_| true), ConfigSrc::default());
    }
}

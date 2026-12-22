//! Puzzles Lib's `@Config` classes (`ConfigHolder.builder(id).server(ServerConfig.class)`, the class `implements ConfigCore`)
//! as the `forgeconfigapiport` spec the dependent ports write by hand (leavesbegone, nametagupgrade, deathfinder): keys are the
//! snake_case field names (or `@Config(name)`), each value is commented with its description and `Default Value: <d>`,
//! `@IntRange`/`@DoubleRange` become `define_in_range_*`, a nested `ConfigCore` field a `push`/`pop` section.

use super::config_src::{java_enum, pascal};
use std::collections::BTreeMap;

/// The text between the brace at `open` and its match (strings and chars skipped), and the index after it.
pub(super) fn braced(s: &str, open: usize) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    let (mut depth, mut i) = (0i32, open);
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'(' => depth += 1,
            b'}' | b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[open + 1..i], i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The body of `class <name>` in `src`.
pub(super) fn class_body<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let at = src.match_indices(&format!("class {name} ")).map(|(i, _)| i).next()?;
    let open = at + src[at..].find('{')?;
    braced(src, open).map(|(b, _)| b)
}

/// The members of a class body at its top level: annotations and declaration up to `;`, or up to a `{...}` body.
pub(super) fn members(body: &str) -> Vec<String> {
    let b = body.as_bytes();
    let (mut out, mut start, mut i) = (vec![], 0, 0);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' | b'(' => {
                // strings and annotation arguments (`description = {"a", "b"}`) are no member end
                let q = b[i];
                if q == b'(' {
                    i = braced(body, i).map_or(b.len(), |x| x.1);
                } else {
                    i += 1;
                    while i < b.len() && b[i] != q {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i += 1;
                }
                continue;
            }
            b'{' => {
                let end = braced(body, i).map_or(b.len(), |x| x.1);
                out.push(body[start..end].trim().to_owned());
                start = end;
                i = end;
                continue;
            }
            b';' => {
                out.push(body[start..i].trim().to_owned());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The string literals of `s` (escapes kept as written: they are Rust escapes too, `\uXXXX` aside).
pub(super) fn literals(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(a) = rest.find('"') {
        let tail = &rest[a + 1..];
        let mut end = 0;
        let b = tail.as_bytes();
        while end < b.len() && b[end] != b'"' {
            end += if b[end] == b'\\' { 2 } else { 1 };
        }
        out.push(unicode_escapes(&tail[..end.min(tail.len())]));
        rest = &tail[(end + 1).min(tail.len())..];
    }
    out
}

/// Java's `\u00a7` as Rust's `\u{00a7}`.
fn unicode_escapes(s: &str) -> String {
    let mut parts = s.split("\\u");
    let mut out = parts.next().unwrap_or("").to_owned();
    for p in parts {
        // `\\u` is a backslash and a `u`
        let escaped = out.len() - out.trim_end_matches('\\').len();
        match p.get(..4).filter(|h| escaped % 2 == 0 && h.chars().all(|c| c.is_ascii_hexdigit())) {
            Some(h) => out += &format!("\\u{{{h}}}{}", &p[4..]),
            None => out += &format!("\\u{p}"),
        }
    }
    out
}

/// The leading annotations of a member, by simple name with their arguments, and what follows them.
pub(super) fn annotations(member: &str) -> (Vec<(String, String)>, &str) {
    let mut anns = vec![];
    let mut rest = member;
    while let Some(r) = rest.trim_start().strip_prefix('@') {
        let name: String = r.chars().take_while(|c| c.is_alphanumeric() || *c == '.' || *c == '_').collect();
        let after = &r[name.len()..];
        let (args, next) = if after.starts_with('(') { braced(after, 0).map_or(("", after), |(a, e)| (a, &after[e..])) } else { ("", after) };
        anns.push((name.rsplit('.').next().unwrap_or(&name).to_owned(), args.to_owned()));
        rest = next;
    }
    (anns, rest)
}

/// `name = value` of an annotation's arguments (`min = 0`, `description = {"a", "b"}`).
pub(super) fn arg<'a>(args: &'a str, name: &str) -> Option<&'a str> {
    let at = args.match_indices(name).map(|(i, _)| i).find(|&i| {
        !args[..i].ends_with(|c: char| c.is_alphanumeric()) && args[i + name.len()..].trim_start().starts_with('=')
    })?;
    let v = args[at + name.len()..].trim_start()[1..].trim_start();
    super::config_src::args(v).into_iter().next()
}

pub(super) struct Field {
    pub key: String,
    pub value: String,
    pub line: String,
}

/// The fields of one `ConfigCore` class as spec lines, sections for nested `ConfigCore` classes of the same file and for each
/// `@Config(category)` (after the fields without one). The code of the enums they use goes to `enums`.
fn fields(texts: &[String], src: &str, body: &str, depth: usize, enums: &mut BTreeMap<String, String>, out: &mut Vec<Field>) {
    let mut groups: Vec<(Vec<String>, Vec<Field>)> = vec![(vec![], vec![])];
    for m in members(body) {
        if !m.contains("@Config") || m.contains(" static ") || m.starts_with("static ") {
            continue;
        }
        // annotations, then `public <type> <name> = <default>`
        let (anns, rest) = annotations(&m);
        let Some((decl, default)) = rest.split_once('=') else { continue };
        let words: Vec<&str> = decl.split_whitespace().filter(|w| !matches!(*w, "public" | "private" | "protected" | "final" | "transient" | "volatile")).collect();
        let [ty, name] = words[..] else { continue };
        let default = default.trim();
        let config = anns.iter().find(|a| a.0 == "Config").map_or("", |a| a.1.as_str());
        let key = arg(config, "name").and_then(|n| literals(n).into_iter().next()).unwrap_or_else(|| snake(name));
        let category = arg(config, "category").map(literals).unwrap_or_default();
        let at = groups.iter().position(|g| g.0 == category).unwrap_or_else(|| {
            groups.push((category.clone(), vec![]));
            groups.len() - 1
        });
        let out = &mut groups[at].1;
        let depth = depth + category.len();
        let indent = "    ".repeat(depth + 1);
        let nested = ty.rsplit('.').next().unwrap_or(ty);
        if let Some(inner) = class_body(src, nested).filter(|_| src.contains(&format!("class {nested} implements ConfigCore"))) {
            out.push(line(format!("{indent}b.push({key:?});\n")));
            fields(texts, src, inner, depth + 1, enums, out);
            out.push(line(format!("{indent}b.pop();\n")));
            continue;
        }
        let shown = default.rsplit('.').next().unwrap_or(default).trim_matches('"');
        let mut comments: Vec<String> = arg(config, "description").map(literals).unwrap_or_default();
        comments.push(format!("Default Value: {shown}"));
        let comments = comments.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ");
        let range = |n: &str| anns.iter().find(|a| a.0 == n).map(|a| (arg(&a.1, "min").map(str::to_owned), arg(&a.1, "max").map(str::to_owned)));
        let num = |v: &str| v.trim_end_matches(['F', 'f', 'D', 'd', 'L', 'l']).to_owned();
        let dbl = |v: &str| {
            let n = num(v);
            if n.contains(['.', 'e', 'E']) { n } else { format!("{n}.0") }
        };
        let mut note = "";
        let (value, define) = match ty {
            "boolean" => ("BooleanValue".to_owned(), format!("define_bool({key:?}, {default})")),
            "int" | "Integer" => match range("IntRange") {
                Some((min, max)) => (
                    "IntValue".to_owned(),
                    format!("define_in_range_int({key:?}, {}, {}, {})", num(default), min.as_deref().map_or("i32::MIN".into(), num), max.as_deref().map_or("i32::MAX".into(), num)),
                ),
                None => ("IntValue".to_owned(), format!("define_in_range_int({key:?}, {}, i32::MIN, i32::MAX)", num(default))),
            },
            "double" | "Double" | "float" | "Float" => {
                // shortcut: an open `@DoubleRange` side is f64::MIN/MAX here; check Puzzles' default bounds when one matters.
                let (min, max) = range("DoubleRange").unwrap_or_default();
                ("DoubleValue".to_owned(), format!("define_in_range_double({key:?}, {}, {}, {})", dbl(default), min.as_deref().map_or("f64::MIN".into(), dbl), max.as_deref().map_or("f64::MAX".into(), dbl)))
            }
            "long" | "Long" => ("LongValue".to_owned(), format!("define_in_range_long({key:?}, {}, i64::MIN, i64::MAX)", num(default))),
            "String" => ("ConfigValue<forgeconfigapiport::Value>".to_owned(), format!("define_value({key:?}, {default})")),
            _ => match java_enum(texts, nested, false).filter(|e| e.1.iter().any(|c| c == shown)) {
                Some((code, constants)) => {
                    let rust = pascal(nested);
                    enums.insert(rust.clone(), code);
                    let list: Vec<String> = constants.iter().map(|c| format!("({c:?}, {rust}::{})", pascal(c))).collect();
                    (format!("EnumValue<{rust}>"), format!("define_enum({key:?}, {rust}::{}, &[{}])", pascal(shown), list.join(", ")))
                }
                // a list, or an enum the mod does not declare: a plain value with the default's name
                None => {
                    note = " // a list or a foreign enum in Java: define_list / define_enum_with as deathfinder does";
                    ("ConfigValue<forgeconfigapiport::Value>".to_owned(), format!("define_value({key:?}, \"{shown}\")"))
                }
            },
        };
        let field = snake(name);
        out.push(Field { key: field.clone(), value, line: format!("{indent}let {field} = b.comments(&[{comments}]).{define};{note}\n") });
    }
    for (path, f) in groups {
        for (i, p) in path.iter().enumerate() {
            out.push(line(format!("{}b.push({p:?});\n", "    ".repeat(depth + i + 1))));
        }
        out.extend(f);
        for i in (0..path.len()).rev() {
            out.push(line(format!("{}b.pop();\n", "    ".repeat(depth + i + 1))));
        }
    }
}

/// A builder line that defines no value.
fn line(line: String) -> Field {
    Field { key: String::new(), value: String::new(), line }
}

/// The spec module text for Puzzles config class `class` in `src`, `None` when it is no `ConfigCore`. `kind` is the
/// holder's `server`/`client`/`common` when the mod names it; `live`: the crate depends on `forgeconfigapiport` (else the
/// text is `//~ ` comments). The code of the enums (declared anywhere in `texts`) goes to `enums`.
pub fn spec(texts: &[String], src: &str, class: &str, kind: Option<&str>, live: bool, enums: &mut BTreeMap<String, String>) -> Option<String> {
    if !src.contains(&format!("class {class} implements ConfigCore")) {
        return None;
    }
    let body = class_body(src, class)?;
    let mut f = vec![];
    fields(texts, src, body, 0, enums, &mut f);
    if f.iter().all(|x| x.key.is_empty()) {
        return None;
    }
    let kind = kind.map_or("Server".to_owned(), |k| format!("{}{}", k[..1].to_ascii_uppercase(), &k[1..]));
    Some(render(&f, class, &format!("/// Puzzles Lib's `@Config` fields of `{class}` as its `forgeconfigapiport` spec (the TOML Puzzles writes; libraries.md \"Puzzles Lib\"):\n"), &kind, live))
}

/// The struct of value handles and the function that builds it from `fields`' lines. `doc`: its first doc line; `live`: the
/// crate depends on `forgeconfigapiport` (else the text is `//~ ` comments).
pub(super) fn render(fields: &[Field], class: &str, doc: &str, kind: &str, live: bool) -> String {
    let ty = format!("{class}Spec");
    let func = format!("{}_spec", snake(class));
    let mut o = format!(
        "{doc}/// register with `event.configs.push({func}().1.register(MOD_ID, ConfigKind::{kind}, None))` in `register_configs` (keep the\n\
         /// pair in a `LazyLock`), `forgeconfigapiport::load_config` in `config_loading` and `config_reloading`.\n\
         pub struct {ty} {{\n"
    );
    let handles = || fields.iter().filter(|x| !x.key.is_empty());
    for x in handles() {
        o += &format!("    pub {}: forgeconfigapiport::{},\n", x.key, x.value);
    }
    o += &format!("}}\n\npub fn {func}() -> ({ty}, forgeconfigapiport::ModConfigSpec) {{\n    let mut b = forgeconfigapiport::Builder::new();\n");
    for x in fields {
        o += &x.line;
    }
    o += &format!("    ({ty} {{ {} }}, b.build())\n}}\n", handles().map(|x| x.key.as_str()).collect::<Vec<_>>().join(", "));
    if live { o } else { super::config_src::commented(&o, "forgeconfigapiport") }
}

/// `ConfigHolder.builder(id).server(X.class)` and the like in `src`: (class `X`, `server`).
pub fn holder_kinds(src: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for kind in ["server", "client", "common"] {
        for (i, _) in src.match_indices(&format!(".{kind}(")) {
            let rest = &src[i + kind.len() + 2..];
            if let Some(c) = rest.split(')').next().and_then(|a| a.trim().strip_suffix(".class")) {
                out.push((c.rsplit('.').next().unwrap_or(c).to_owned(), kind.to_owned()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    fn spec(src: &str, class: &str, kind: Option<&str>, live: bool) -> Option<String> {
        super::spec(&[src.to_owned()], src, class, kind, live, &mut Default::default())
    }

    const LEAVES: &str = "package fuzs.leavesbegone.config;\n\nimport fuzs.puzzleslib.api.config.v3.Config;\nimport fuzs.puzzleslib.api.config.v3.ConfigCore;\nimport fuzs.puzzleslib.api.config.v3.Config.IntRange;\n\npublic class ServerConfig implements ConfigCore {\n   @Config(description = \"Minimum ticks after which leaves will start to decay.\")\n   @IntRange(min = 0)\n   public int minimumDecayTicks = 5;\n   @Config(description = \"Leaves not attached to their own kind will decay.\")\n   public boolean ignoreOtherLeaveTypes = false;\n}\n";

    #[test]
    fn a_puzzles_config_class_becomes_its_forgeconfigapiport_spec() {
        let s = spec(LEAVES, "ServerConfig", Some("server"), true).unwrap();
        assert!(s.contains("pub minimum_decay_ticks: forgeconfigapiport::IntValue,"), "{s}");
        assert!(s.contains(r#"let minimum_decay_ticks = b.comments(&["Minimum ticks after which leaves will start to decay.", "Default Value: 5"]).define_in_range_int("minimum_decay_ticks", 5, 0, i32::MAX);"#), "{s}");
        assert!(s.contains(r#"let ignore_other_leave_types = b.comments(&["Leaves not attached to their own kind will decay.", "Default Value: false"]).define_bool("ignore_other_leave_types", false);"#), "{s}");
        assert!(s.contains("(ServerConfigSpec { minimum_decay_ticks, ignore_other_leave_types }, b.build())") && s.contains("ConfigKind::Server"), "{s}");
        assert!(spec(LEAVES, "ServerConfig", None, false).unwrap().lines().skip(1).all(|l| l.starts_with("//~ ")));
        assert_eq!(spec("class Other {}", "Other", None, true), None);
        assert_eq!(super::holder_kinds("CONFIG = ConfigHolder.builder(MOD_ID).server(ServerConfig.class).client(ClientConfig.class);"), [("ServerConfig".to_owned(), "server".to_owned()), ("ClientConfig".to_owned(), "client".to_owned())]);
    }

    #[test]
    fn nested_config_classes_are_sections_and_names_and_lists_are_kept() {
        let src = "public class ServerConfig implements ConfigCore {\n   @Config(name = \"death_message_components\")\n   public ServerConfig.ComponentsConfig components = new ServerConfig.ComponentsConfig();\n\n   public static class ComponentsConfig implements ConfigCore {\n      @Config(\n         description = {\n               \"Who may teleport.\",\n               \"Operators always.\"\n         }\n      )\n      public ServerConfig.TeleportRestriction allowTeleporting = ServerConfig.TeleportRestriction.OPERATORS_ONLY;\n      @Config(description = {\"Seconds.\", \"Set to -1 to remove time limit.\"})\n      @IntRange(min = -1)\n      public int teleportInterval = 300;\n   }\n\n   public enum TeleportRestriction {\n      NO_ONE,\n      OPERATORS_ONLY;\n   }\n}\n";
        let s = spec(src, "ServerConfig", None, true).unwrap();
        let push = s.find(r#"b.push("death_message_components");"#).expect(&s);
        let pop = s.find("b.pop();").expect(&s);
        let tp = s.find(r#"["Who may teleport.", "Operators always.", "Default Value: OPERATORS_ONLY"]"#).expect(&s);
        assert!(push < tp && tp < pop, "{s}");
        assert!(s.contains(r#"define_in_range_int("teleport_interval", 300, -1, i32::MAX)"#), "{s}");
        assert!(s.contains(r#".define_enum("allow_teleporting", TeleportRestriction::OperatorsOnly, &[("NO_ONE", TeleportRestriction::NoOne), ("OPERATORS_ONLY", TeleportRestriction::OperatorsOnly)]);"#), "{s}");
        assert!(s.contains("pub allow_teleporting: forgeconfigapiport::EnumValue<TeleportRestriction>,"), "{s}");
    }

    #[test]
    fn a_comma_inside_a_description_stays_and_categories_are_sections() {
        let src = "public class ServerConfig implements ConfigCore {\n   @Config(category = \"power\", description = \"Shelves, at most.\")\n   public int shelves = 15;\n   @Config(description = \"One, two.\", name = \"first\")\n   public boolean on = true;\n   @Config(category = \"power\")\n   public boolean lenient = true;\n}\n";
        let s = spec(src, "ServerConfig", None, true).unwrap();
        let want = "    let on = b.comments(&[\"One, two.\", \"Default Value: true\"]).define_bool(\"first\", true);\n    b.push(\"power\");\n        let shelves = b.comments(&[\"Shelves, at most.\", \"Default Value: 15\"]).define_in_range_int(\"shelves\", 15, i32::MIN, i32::MAX);\n        let lenient = b.comments(&[\"Default Value: true\"]).define_bool(\"lenient\", true);\n    b.pop();\n";
        assert!(s.contains(want), "{s}");
    }
}

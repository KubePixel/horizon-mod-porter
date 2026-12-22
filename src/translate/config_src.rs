//! `src/config.rs`: the config classes of the Java as Rust, whatever share of the mod `translate` keeps.
//! Puzzles Lib's `@Config` classes (`puzzles::spec`), `ModConfigSpec.Builder` chains (NeoForge, Forge Config API Port) as the
//! `forgeconfigapiport` builder calls.
use super::puzzles::{self, Field, braced, class_body, literals};
use std::collections::{BTreeMap, BTreeSet};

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
pub fn config_src(texts: &[String], kind: &str, has: impl Fn(&str) -> bool) -> ConfigSrc {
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
    chains(texts, kind, fcap, &mut out);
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

/// The arguments of a call, split at top-level commas.
fn args(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut out, mut start, mut i) = (vec![], 0, 0);
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' | b'{' => i = braced(s, i).map_or(b.len(), |x| x.1 - 1),
            b',' => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !s[start.min(s.len())..].trim().is_empty() {
        out.push(s[start..].trim());
    }
    out
}

/// A lone Java string literal, as its (Rust-escaped) text.
fn string(s: &str) -> Option<String> {
    let l = literals(s);
    (l.len() == 1 && s.starts_with('"') && s.len() > 1 && s.ends_with('"')).then(|| l[0].clone())
}

#[derive(Clone, Copy, PartialEq)]
enum Num {
    Int,
    Long,
    Float,
    Double,
}

/// A Java number literal (or `Integer.MAX_VALUE` and the like): its type and its Rust text in that type.
fn number(s: &str) -> Option<(Num, String)> {
    let (sign, v) = s.strip_prefix('-').map_or(("", s), |v| ("-", v.trim()));
    let constant = |t: Num, max: &str, min: &str| match (v.ends_with("MAX_VALUE"), sign) {
        (true, "") => Some((t, max.to_owned())),
        (true, _) => Some((t, if min.starts_with('f') { min.to_owned() } else { format!("-{max}") })),
        (false, "") if t == Num::Int || t == Num::Long => Some((t, min.to_owned())),
        _ => None,
    };
    match v {
        "Integer.MAX_VALUE" | "Integer.MIN_VALUE" => return constant(Num::Int, "i32::MAX", "i32::MIN"),
        "Long.MAX_VALUE" | "Long.MIN_VALUE" => return constant(Num::Long, "i64::MAX", "i64::MIN"),
        "Double.MAX_VALUE" => return constant(Num::Double, "f64::MAX", "f64::MIN"),
        "Float.MAX_VALUE" => return constant(Num::Float, "f32::MAX", "f32::MIN"),
        _ => {}
    }
    let hex = v.starts_with("0x") || v.starts_with("0X");
    let (ty, digits) = match v.chars().next_back()? {
        'L' | 'l' => (Num::Long, &v[..v.len() - 1]),
        'F' | 'f' if !hex => (Num::Float, &v[..v.len() - 1]),
        'D' | 'd' if !hex => (Num::Double, &v[..v.len() - 1]),
        _ if !hex && v.contains(['.', 'e', 'E']) => (Num::Double, v),
        _ => (Num::Int, v),
    };
    let clean = digits.replace('_', "");
    let ok = if hex { i64::from_str_radix(&clean[2..], 16).is_ok() } else { clean.starts_with(|c: char| c.is_ascii_digit() || c == '.') && clean.parse::<f64>().is_ok() };
    if !ok {
        return None;
    }
    let text = match ty {
        Num::Float | Num::Double if !clean.contains(['.', 'e', 'E']) => format!("{clean}.0"),
        Num::Float | Num::Double if clean.starts_with('.') => format!("0{clean}"),
        Num::Float | Num::Double if clean.ends_with('.') => format!("{clean}0"),
        // a hex int over 0x7FFFFFFF is negative in Java
        Num::Int if hex => i64::from_str_radix(&clean[2..], 16).ok().and_then(|n| u32::try_from(n).ok())?.cast_signed().to_string(),
        _ => clean,
    };
    Some((ty, format!("{sign}{text}")))
}

/// `v` as an `f64` expression with the value Java's widening gives.
fn double(v: &str) -> Option<String> {
    let (ty, t) = number(v)?;
    Some(match ty {
        Num::Double => t,
        Num::Float if t.starts_with("f32") => format!("f64::from({t})"),
        Num::Float => format!("f64::from({t}_f32)"),
        Num::Int | Num::Long if t.contains("::") => format!("{t} as f64"),
        Num::Int | Num::Long => format!("{t}.0"),
    })
}

// ---- ModConfigSpec.Builder

/// The builder variables of a class body: `Builder b` parameters and fields.
fn builders(body: &str) -> BTreeSet<&str> {
    body.match_indices("Builder ")
        .filter(|(i, _)| !body[..*i].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        .map(|(i, m)| &body[i + m.len()..])
        .map(|r| &r[..r.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(r.len())])
        .filter(|n| !n.is_empty())
        .collect()
}

struct Chains<'a> {
    /// Class name to its body without nested classes.
    bodies: BTreeMap<&'a str, String>,
    fields: Vec<Field>,
    options: Vec<String>,
    path: Vec<String>,
    names: BTreeSet<String>,
}

fn chains(texts: &[String], kind: &str, live: bool, out: &mut ConfigSrc) {
    let (mut order, mut bodies) = (vec![], BTreeMap::new());
    for t in texts.iter().filter(|t| t.contains("ModConfigSpec") || t.contains("ForgeConfigSpec")) {
        let names = classes(t);
        for class in &names {
            let Some(body) = class_body(t, class) else { continue };
            let mut own = body.to_owned();
            for inner in names.iter().filter(|n| *n != class) {
                if let Some(b) = class_body(body, inner).filter(|b| !b.is_empty()) {
                    own = own.replace(b, "");
                }
            }
            if !builders(&own).is_empty() {
                order.push(*class);
                bodies.insert(*class, own);
            }
        }
    }
    // A class another one constructs with its builder is a part of that one's spec.
    let part = |c: &str| bodies.iter().any(|(k, b)| *k != c && builders(b).iter().any(|v| b.contains(&format!("new {c}({v}"))));
    let roots: Vec<&str> = order.iter().copied().filter(|c| !part(c)).collect();
    for root in roots {
        let mut c = Chains { bodies: bodies.clone(), fields: vec![], options: vec![], path: vec![], names: BTreeSet::new() };
        c.class(root, 0);
        if c.options.is_empty() {
            continue;
        }
        let of = ["Client", "Server", "Common", "Startup"].into_iter().find(|k| root.contains(k)).unwrap_or(kind);
        let doc = format!("/// The `ModConfigSpec` `{root}` builds, as its `forgeconfigapiport` builder calls (check the kind and every `TODO(port)`):\n");
        out.code += &format!("\n{}", puzzles::render(&c.fields, root, &doc, of, live));
        out.options.extend(c.options);
    }
}

impl Chains<'_> {
    /// The builder calls of `class` in source order, those of the classes it constructs with its builder in their place.
    fn class(&mut self, class: &str, depth: usize) {
        let Some(body) = self.bodies.get(class).cloned() else { return };
        let vars: Vec<String> = builders(&body).into_iter().map(str::to_owned).collect();
        let b = body.as_bytes();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'"' && body[..i].chars().next_back() != Some('\'') {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                continue;
            }
            if !word(b[i]) {
                i += 1;
                continue;
            }
            let end = i + b[i..].iter().position(|c| !word(*c)).unwrap_or(b.len() - i);
            let name = &body[i..end];
            let rest = body[end..].trim_start();
            if vars.iter().any(|v| v == name) && rest.starts_with('.') {
                i = self.chain(&body, i, end);
                continue;
            }
            // `new CameraConfig(builder)`: its calls come here
            if depth < 8 && rest.starts_with('(') && body[..i].trim_end().ends_with("new") && self.bodies.contains_key(name) && name != class
                && braced(rest, 0).is_some_and(|(a, _)| args(a).iter().any(|a| vars.iter().any(|v| v == a)))
            {
                self.class(name, depth + 1);
            }
            i = end;
        }
    }

    /// One `builder.a(..).b(..)` chain whose head is `body[start..end]`; the index after it.
    fn chain(&mut self, body: &str, start: usize, end: usize) -> usize {
        let mut at = end;
        let mut calls: Vec<(&str, &str)> = vec![];
        loop {
            let ws = body[at..].len() - body[at..].trim_start().len();
            let Some(r) = body[at + ws..].strip_prefix('.') else { break };
            let r = r.trim_start();
            // `builder.<T>define(..)`
            let r = if r.starts_with('<') { r.find('>').map_or(r, |g| &r[g + 1..]) } else { r };
            let n = r.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(r.len());
            let from = body.len() - r.len() + n;
            if !body[from..].starts_with('(') {
                break;
            }
            let Some((a, next)) = braced(body, from) else { break };
            calls.push((&r[..n], a));
            at = next;
        }
        // `this.offsetX = builder...`
        let assigned = body[..start].trim_end().strip_suffix('=').map(|l| l.trim_end()).map(|l| l[l.rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |i| i + 1)..].to_owned());
        let mut line = String::new();
        for (name, a) in calls {
            let list = args(a);
            let first = list.first().copied().unwrap_or("");
            match name {
                "comment" => {
                    let l: Vec<String> = list.iter().filter_map(|a| string(a)).map(|c| format!("\"{c}\"")).collect();
                    if l.len() < list.len() {
                        self.todo("comment", "text built at run time");
                    }
                    if !l.is_empty() {
                        line += &format!(".comments(&[{}])", l.join(", "));
                    }
                }
                "translation" => match string(first) {
                    Some(k) => line += &format!(".translation(\"{k}\")"),
                    None => self.todo("translation", first),
                },
                "worldRestart" => line += ".world_restart()",
                "gameRestart" => line += ".game_restart()",
                "push" => match string(first) {
                    Some(k) => {
                        self.line(&format!("b{line}.push(\"{k}\");"));
                        self.path.push(k);
                        line.clear();
                    }
                    None => {
                        self.todo("push", first);
                        self.path.push("?".into());
                    }
                },
                "pop" => {
                    let n = first.parse::<usize>().unwrap_or(1);
                    self.path.truncate(self.path.len().saturating_sub(n));
                    self.line(&if n == 1 { "b.pop();".to_owned() } else { format!("b.pop_n({n});") });
                }
                "build" | "configure" => {}
                d if d.starts_with("define") => {
                    match string(first).and_then(|k| define(d, &k, &list).map(|x| (k, x))) {
                        Some((key, (ty, call, shown, note))) => {
                            let mut field = super::rust_ident(&super::snake(assigned.as_deref().unwrap_or(&key)).replace(['.', '-', ' '], "_"));
                            while !self.names.insert(field.clone()) {
                                field += "_";
                            }
                            let note = if note.is_empty() { String::new() } else { format!(" // TODO(port): {note}") };
                            self.fields.push(Field { key: field.clone(), value: ty.into(), line: format!("{}let {field} = b{line}.{call};{note}\n", self.indent()) });
                            self.options.push(format!("{} = {shown}", self.path.iter().chain([&key]).cloned().collect::<Vec<_>>().join(".")));
                        }
                        None => {
                            self.todo(d, first);
                            self.options.push(format!("{} = <see TODO(port) in config.rs>", self.path.iter().cloned().chain([string(first).unwrap_or_else(|| "?".into())]).collect::<Vec<_>>().join(".")));
                        }
                    }
                    line.clear();
                }
                _ => {}
            }
        }
        if !line.is_empty() {
            self.line(&format!("b{line};"));
        }
        at.max(end)
    }

    fn indent(&self) -> String {
        "    ".repeat(self.path.len() + 1)
    }

    fn line(&mut self, l: &str) {
        let line = format!("{}{l}\n", self.indent());
        self.fields.push(Field { key: String::new(), value: String::new(), line });
    }

    /// A call this reader cannot write: named for the port, the Java has the rest.
    fn todo(&mut self, call: &str, arg: &str) {
        let arg: String = arg.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
        self.line(&format!("// TODO(port): builder.{call}({arg} ..)"));
    }
}

/// A `define*` call: the handle type, the Rust call, the default shown in the skeleton and a note for the port.
fn define(name: &str, key: &str, a: &[&str]) -> Option<(&'static str, String, String, &'static str)> {
    let default = *a.get(1)?;
    let validated = if a.len() > 2 { "the Java checks the value: define_value_with" } else { "" };
    let element = |v: &str| string(v).map(|s| format!("\"{s}\".into()")).or_else(|| number(v).map(|_| double(v).filter(|_| v.contains('.')).unwrap_or_else(|| v.to_owned())).map(|n| format!("{n}.into()")));
    match name {
        "define" if matches!(default, "true" | "false") => Some(("BooleanValue", format!("define_bool(\"{key}\", {default})"), default.into(), "")),
        "define" => {
            let v = string(default).map(|s| format!("\"{s}\"")).or_else(|| {
                let (ty, t) = number(default)?;
                match ty {
                    Num::Int if !t.contains("::") => Some(format!("{t}_i32")),
                    Num::Long if !t.contains("::") => Some(format!("{t}_i64")),
                    Num::Int | Num::Long => Some(t),
                    _ => double(default),
                }
            })?;
            Some(("ConfigValue<forgeconfigapiport::Value>", format!("define_value(\"{key}\", {v})"), v.clone(), validated))
        }
        "defineInRange" if a.len() == 4 => {
            let n: Vec<(Num, String)> = a[1..].iter().map(|v| number(v)).collect::<Option<_>>()?;
            let (ty, f, v) = if n.iter().any(|x| matches!(x.0, Num::Float | Num::Double)) {
                ("DoubleValue", "double", a[1..].iter().map(|v| double(v)).collect::<Option<Vec<_>>>()?)
            } else if n.iter().any(|x| x.0 == Num::Long) {
                let long = |x: &(Num, String)| if x.0 == Num::Int && x.1.contains("::") { format!("i64::from({})", x.1) } else { x.1.clone() };
                ("LongValue", "long", n.iter().map(long).collect())
            } else {
                ("IntValue", "int", n.into_iter().map(|x| x.1).collect())
            };
            Some((ty, format!("define_in_range_{f}(\"{key}\", {})", v.join(", ")), a[1].trim_end_matches(['F', 'f', 'D', 'd', 'L', 'l']).into(), ""))
        }
        "defineEnum" => {
            let c = default.rsplit('.').next().filter(|c| default.contains('.') && c.chars().all(|c| c.is_alphanumeric() || c == '_'))?;
            Some(("ConfigValue<forgeconfigapiport::Value>", format!("define_value(\"{key}\", \"{c}\")"), format!("{c:?}"), "an enum: define_enum with its constants (adds the `Allowed Values` comment)"))
        }
        "defineList" | "defineListAllowEmpty" => {
            let v: Vec<String> = match default {
                "ArrayList::new" | "List::of" => vec![],
                _ => {
                    let open = default.find('(').filter(|_| ["Arrays.asList(", "List.of(", "Collections.emptyList(", "Lists.newArrayList(", "new ArrayList<>(", "ImmutableList.of("].iter().any(|p| default.starts_with(p)))?;
                    args(braced(default, open)?.0).into_iter().map(element).collect::<Option<_>>()?
                }
            };
            let shown = v.iter().map(|x| x.trim_end_matches(".into()")).collect::<Vec<_>>().join(", ");
            Some(("ConfigValue<Vec<forgeconfigapiport::Value>>", format!("define_list(\"{key}\", vec![{}], |_| true)", v.join(", ")), format!("[{shown}]"), "the Java checks each element"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_builder_chain_keeps_sections_keys_defaults_ranges_and_comments() {
        let t = texts(&[
            "import net.neoforged.neoforge.common.ModConfigSpec;\npublic class ClientConfig {\n   private final SoundConfig sound;\n   public ClientConfig(ModConfigSpec.Builder builder) {\n      this.sound = new SoundConfig(builder);\n      builder.push(\"view\");\n      this.tilt = builder.comment(\"Tilt.\").translation(\"m.tilt\")\n         .defineInRange(\"tilt\", 0.5F, -Double.MAX_VALUE, 2);\n      this.mode = builder.defineEnum(\"mode\", Mode.FAST, Mode.values());\n      for (Mode m : Mode.values()) {\n         this.per.put(m, builder.define(m.name(), true));\n      }\n      builder.pop();\n   }\n}",
            "import net.neoforged.neoforge.common.ModConfigSpec.Builder;\npublic class SoundConfig {\n   protected SoundConfig(Builder builder) {\n      builder.comment(\"Sound, \\u00a7bloud.\").push(\"sound\");\n      builder.push(\"a\");\n      this.aOn = builder.define(\"on\", false);\n      builder.pop();\n      this.on = builder.define(\"on\", true);\n      this.delay = builder.defineInRange(\"delay\", 40, 1, Integer.MAX_VALUE);\n      this.ids = builder.defineList(\"ids\", Arrays.asList(\"a:b\", \"a:c\"), o -> o instanceof String);\n      builder.pop();\n   }\n}",
        ]);
        let s = config_src(&t, "Common", |_| true);
        let want = r#"    b.comments(&["Sound, \u{00a7}bloud."]).push("sound");
        b.push("a");
            let a_on = b.define_bool("on", false);
        b.pop();
        let on = b.define_bool("on", true);
        let delay = b.define_in_range_int("delay", 40, 1, i32::MAX);
        let ids = b.define_list("ids", vec!["a:b".into(), "a:c".into()], |_| true); // TODO(port): the Java checks each element
    b.pop();
    b.push("view");
        let tilt = b.comments(&["Tilt."]).translation("m.tilt").define_in_range_double("tilt", f64::from(0.5_f32), f64::MIN, 2.0);
        let mode = b.define_value("mode", "FAST"); // TODO(port): an enum: define_enum with its constants (adds the `Allowed Values` comment)
        // TODO(port): builder.define(m.name() ..)
    b.pop();
"#;
        assert!(s.code.contains(want), "{}", s.code);
        assert_eq!(s.code.matches("pub fn ").count(), 1, "the part is in the root's spec");
        assert!(s.code.contains("pub tilt: forgeconfigapiport::DoubleValue,") && s.code.contains("ConfigKind::Client"), "{}", s.code);
        assert_eq!(s.options[..3], ["sound.a.on = false", "sound.on = true", "sound.delay = 40"]);
        assert!(config_src(&t, "Common", |_| false).code.lines().filter(|l| !l.is_empty()).all(|l| l.starts_with("//~ ")));
    }

    #[test]
    fn a_static_builder_is_read_too() {
        let t = texts(&["import net.neoforged.neoforge.common.ModConfigSpec;\npublic class Config {\n   private static final ModConfigSpec.Builder BUILDER = new ModConfigSpec.Builder();\n   public static final ModConfigSpec.IntValue N = BUILDER.comment(\"A\", \"B\").defineInRange(\"magicNumber\", 42, 0, Integer.MAX_VALUE);\n   static final ModConfigSpec SPEC = BUILDER.build();\n}"]);
        let s = config_src(&t, "Server", |_| true);
        assert!(s.code.contains(r#"let n = b.comments(&["A", "B"]).define_in_range_int("magicNumber", 42, 0, i32::MAX);"#) && s.code.contains("ConfigKind::Server"), "{}", s.code);
    }

    #[test]
    fn a_puzzles_spec_is_written_whatever_translate_keeps() {
        let t = texts(&["public class ServerConfig implements ConfigCore {\n   @Config\n   public boolean on = true;\n}", "class M { ConfigHolder H = ConfigHolder.builder(ID).common(ServerConfig.class); }"]);
        let s = config_src(&t, "Client", |l| l == "forgeconfigapiport").code;
        assert!(s.contains("pub fn server_config_spec()") && s.contains("ConfigKind::Common"), "{s}");
        assert_eq!(config_src(&texts(&["class A {}"]), "Client", |_| true), ConfigSrc::default());
    }
}

//! `src/config.rs`: the config classes of the Java as Rust, whatever share of the mod `translate` keeps.
//! Puzzles Lib's `@Config` classes (`puzzles::spec`), `ModConfigSpec.Builder` chains (NeoForge, Forge Config API Port) as the
//! `forgeconfigapiport` builder calls, YACL's `@SerialEntry` classes as the serde struct `yet_another_config_lib_v3` stores, and
//! Cloth Config's AutoConfig classes (`implements ConfigData`) as the serde struct, holder and screen of `cloth_config`.
use super::puzzles::{self, Field, arg, braced, class_body, literals, members};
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
    let mut enums = BTreeMap::new();
    for t in texts {
        for class in classes(t) {
            if let Some(s) = puzzles::spec(texts, t, class, holders.get(class).map(String::as_str), fcap, &mut enums).filter(|_| top_level(t, class)) {
                out.code += &format!("\n{s}");
            }
        }
    }
    let code: String = enums.into_values().collect();
    if !code.is_empty() {
        out.code += &if fcap { code } else { format!("\n{}", commented(code.trim_start(), "forgeconfigapiport")) };
    }
    chains(texts, kind, fcap, &mut out);
    let (live, cloth) = (has("yet_another_config_lib_v3"), has("cloth_config"));
    let mut enums = BTreeMap::new();
    for t in texts {
        for class in classes(t) {
            if let Some(s) = yacl(texts, t, class, &mut enums) {
                out.code += &format!("\n{}", if live { s } else { commented(&s, "yet_another_config_lib_v3` and `serde") });
            }
            if let Some(s) = auto_config(texts, t, class, &mut enums) {
                out.code += &format!("\n{}", if cloth { s } else { commented(&s, "cloth_config` and `serde") });
            }
        }
    }
    let enums: String = enums.into_values().collect();
    if !enums.is_empty() {
        out.code += &if live || cloth { enums } else { format!("\n{}", commented(enums.trim_start(), "serde")) };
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

/// The arguments of a call, split at top-level commas.
pub(super) fn args(s: &str) -> Vec<&str> {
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

// ---- YACL config v2

/// `java.awt.Color` in `v` as `getRGB()`: `new Color(..)` of literals, or the one 6- or 8-digit hex string of a helper call.
fn color(v: &str) -> Option<String> {
    let rgb = |a: u32, n: u32| format!("0x{:08X}_u32.cast_signed()", (a << 24) | (n & 0x00FF_FFFF));
    if let Some(open) = v.starts_with("new Color(").then_some(9) {
        let a = args(braced(v, open)?.0);
        let n: Vec<(Num, String)> = a.iter().filter(|x| !matches!(**x, "true" | "false")).map(|x| number(x)).collect::<Option<_>>()?;
        if n.iter().any(|x| x.0 == Num::Float) {
            let f = |i: usize| n.get(i).map_or("1.0", |x| x.1.as_str());
            return (n.len() >= 3).then(|| format!("yet_another_config_lib_v3::argb({}, {}, {}, {})", f(0), f(1), f(2), f(3)));
        }
        let i: Vec<u32> = n.iter().map(|x| x.1.parse::<i32>().ok().map(i32::cast_unsigned)).collect::<Option<_>>()?;
        return match i[..] {
            [n] => Some(rgb(if a.contains(&"true") { n >> 24 } else { 0xFF }, n)),
            [r, g, b] => Some(rgb(0xFF, (r & 0xFF) << 16 | (g & 0xFF) << 8 | (b & 0xFF))),
            [r, g, b, a] => Some(rgb(a & 0xFF, (r & 0xFF) << 16 | (g & 0xFF) << 8 | (b & 0xFF))),
            _ => None,
        };
    }
    let named = [("WHITE", 0xFF_FFFF), ("BLACK", 0), ("RED", 0xFF_0000), ("GREEN", 0x00_FF00), ("BLUE", 0x00_00FF), ("YELLOW", 0xFF_FF00), ("CYAN", 0x00_FFFF), ("MAGENTA", 0xFF_00FF), ("GRAY", 0x80_8080)];
    if let Some((_, n)) = v.strip_prefix("Color.").and_then(|c| named.iter().find(|x| x.0 == c.to_ascii_uppercase())) {
        return Some(rgb(0xFF, *n));
    }
    let l = literals(v);
    let hex = l.first().filter(|_| l.len() == 1)?.trim_start_matches('#');
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(rgb(0xFF, n)),
        8 => Some(rgb(n >> 24, n)),
        _ => None,
    }
}

fn camel(snake: &str) -> String {
    let mut up = false;
    snake.chars().filter_map(|c| if c == '_' { up = true; None } else { Some(if std::mem::take(&mut up) { c.to_ascii_uppercase() } else { c }) }).collect()
}

/// `enum <name> { A, B(..) }` of any text as a Rust enum (`serde`: by constant name), and its Java constants.
pub(super) fn java_enum(texts: &[String], name: &str, serde: bool) -> Option<(String, Vec<String>)> {
    let (t, at) = texts.iter().find_map(|t| t.match_indices(&format!("enum {name}")).map(|(i, m)| i + m.len()).find(|&e| t[e..].starts_with([' ', '{', '\n', '\r'])).map(|e| (t, e)))?;
    let (body, _) = braced(t, at + t[at..].find('{')?)?;
    let list = &body[..constants_end(body)];
    let derive = if serde { ", serde::Serialize, serde::Deserialize" } else { "" };
    let mut o = format!("\n#[derive(Clone, Copy, Debug, PartialEq, Eq{derive})]\npub enum {} {{\n", pascal(name));
    let mut ids = vec![];
    for c in args(list) {
        // annotations and constructor arguments aside
        let c = c.split_whitespace().find(|w| !w.starts_with('@')).unwrap_or("");
        let id: String = c.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if id.is_empty() {
            continue;
        }
        let r = pascal(&id);
        o += &if !serde || r == id { format!("    {r},\n") } else { format!("    #[serde(rename = \"{id}\")]\n    {r},\n") };
        ids.push(id);
    }
    (!ids.is_empty()).then(|| (o + "}\n", ids))
}

/// Where the constants of an enum body end: its first top-level `;`.
fn constants_end(body: &str) -> usize {
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b';' => return i,
            b'(' | b'{' => i = braced(body, i).map_or(b.len(), |x| x.1),
            _ => i += 1,
        }
    }
    b.len()
}

/// `OFF_HAND` or `offHand` as `OffHand`.
pub(super) fn pascal(s: &str) -> String {
    let c = camel(&super::snake(s).trim_start_matches('_').to_lowercase());
    let p = c[..1].to_ascii_uppercase() + &c[1..];
    if p == "Self" { "Self_".into() } else { p }
}

/// The type, and the default's Rust text, of a `@SerialEntry` field. An enum's code goes to `enums`.
fn value(texts: &[String], ty: &str, v: &str, enums: &mut BTreeMap<String, String>) -> Option<(String, String)> {
    let num = |t: &str| number(v).map(|(_, n)| (t.to_owned(), n));
    Some(match ty {
        "boolean" | "Boolean" => ("bool".into(), matches!(v, "true" | "false").then(|| v.to_owned())?),
        "int" | "Integer" => return num("i32"),
        "short" | "byte" => return num(if ty == "short" { "i16" } else { "i8" }),
        "long" | "Long" => return num("i64"),
        "float" | "Float" | "double" | "Double" => {
            let t = if ty.eq_ignore_ascii_case("float") { "f32" } else { "f64" };
            let (n, text) = number(v)?;
            (t.into(), match n {
                Num::Int | Num::Long => format!("{text}.0"),
                Num::Float if t == "f64" => double(v)?,
                _ => text,
            })
        }
        "String" => ("String".into(), format!("\"{}\".into()", string(v)?)),
        "Color" | "java.awt.Color" => ("i32".into(), color(v)?),
        _ if ty.contains('<') => {
            let inner = ["List<", "ArrayList<", "Set<", "LinkedHashSet<"].iter().find_map(|p| ty.strip_prefix(p))?.strip_suffix('>')?;
            let items = match v.find('(') {
                Some(open) if v.starts_with("new ") || ["List.of", "Arrays.asList", "Set.of", "Collections.emptyList"].contains(&&v[..open]) => args(braced(v, open)?.0),
                _ => return None,
            };
            // `new ArrayList<>(List.of(..))`
            let items = match items[..] {
                [one] if one.starts_with("List.of(") || one.starts_with("Arrays.asList(") => args(braced(one, one.find('(')?)?.0),
                _ => items,
            };
            let vals: Vec<(String, String)> = items.iter().map(|i| value(texts, inner, i, enums)).collect::<Option<_>>()?;
            let t = match (vals.first(), inner) {
                (Some(x), _) => x.0.clone(),
                (None, "String") => "String".into(),
                (None, "Integer") => "i32".into(),
                (None, "Float") => "f32".into(),
                (None, "Double") => "f64".into(),
                (None, "Boolean") => "bool".into(),
                _ => return None,
            };
            (format!("Vec<{t}>"), format!("vec![{}]", vals.into_iter().map(|x| x.1).collect::<Vec<_>>().join(", ")))
        }
        _ => {
            let name = ty.rsplit('.').next()?;
            let constant = v.rsplit('.').next().filter(|_| v.contains('.') && !v.contains('('))?;
            let rust = pascal(name);
            let (code, constants) = java_enum(texts, name, true)?;
            if !constants.iter().any(|c| c == constant) {
                return None;
            }
            enums.insert(rust.clone(), code);
            (rust.clone(), format!("{rust}::{}", pascal(constant)))
        }
    })
}

/// `class`'s `@SerialEntry` fields as the serde struct and handler of the `yet_another_config_lib_v3` crate.
fn yacl(texts: &[String], src: &str, class: &str, enums: &mut BTreeMap<String, String>) -> Option<String> {
    let body = class_body(src, class)?;
    let (mut decl, mut init, mut comments, mut nullable, mut optional) = (String::new(), String::new(), vec![], vec![], vec![]);
    for m in members(body).iter().filter(|m| m.starts_with('@') && m.contains("@SerialEntry")) {
        let (anns, rest) = puzzles::annotations(m);
        let Some(entry) = anns.iter().find(|a| a.0 == "SerialEntry") else { continue };
        let (left, v) = rest.split_once('=').map_or((rest.trim(), ""), |(l, v)| (l.trim(), v.trim()));
        let Some((ty, name)) = left.rsplit_once(char::is_whitespace) else { continue };
        let ty = ty.split_whitespace().filter(|w| !matches!(*w, "public" | "private" | "protected" | "static" | "final" | "volatile" | "transient")).collect::<Vec<_>>().join(" ");
        let serial = arg(&entry.1, "value").and_then(string).or_else(|| string(entry.1.trim())).filter(|s| !s.is_empty()).unwrap_or_else(|| name.to_owned());
        let Some((t, d)) = value(texts, &ty, v, enums) else {
            decl += &format!("    // TODO(port): `{ty} {name}` (JSON key \"{serial}\"): its type or default is not a literal\n");
            continue;
        };
        let field = super::rust_ident(super::snake(name).trim_start_matches('_'));
        if camel(field.trim_start_matches("r#")) != serial {
            decl += &format!("    #[serde(rename = \"{serial}\")]\n");
        }
        decl += &format!("    pub {field}: {t},\n");
        init += &format!("            {field}: {d},\n");
        if let Some(c) = arg(&entry.1, "comment").and_then(string).filter(|c| !c.is_empty()) {
            comments.push(format!("(\"{serial}\", \"{c}\")"));
        }
        if arg(&entry.1, "nullable") == Some("true") {
            nullable.push(format!("\"{serial}\""));
        }
        if arg(&entry.1, "required") == Some("false") {
            optional.push(format!("\"{serial}\""));
        }
    }
    if init.is_empty() {
        return None;
    }
    // The handler may sit in another class: `ConfigClassHandler.createBuilder(X.class)...setPath(dir.resolve("x.json5")).setJson5(true)`.
    let handler = texts.iter().find_map(|t| {
        let at = t.find(&format!("createBuilder({class}.class)"))?;
        Some(&t[at..at + t[at..].find(';').unwrap_or(t.len() - at)])
    });
    let call = |name: &str| handler.and_then(|h| braced(h, h.find(&format!(".{name}("))? + name.len() + 1)).map(|x| x.0);
    let file = call("setPath").and_then(|p| resolved(p).unwrap_or_else(|| literals(p).pop()));
    let json5 = call("setJson5") == Some("true");
    let todo = if file.is_some() { "" } else { " // TODO(port): the path is no literal in the Java" };
    let fns: String = [("comments", "(&'static str, &'static str)", comments), ("nullable", "&'static str", nullable), ("optional", "&'static str", optional)]
        .into_iter()
        .filter(|x| !x.2.is_empty())
        .map(|(n, t, v)| format!("    fn {n}() -> &'static [{t}] {{\n        &[{}]\n    }}\n", v.join(", ")))
        .collect();
    let fns = if fns.is_empty() { "{}".to_owned() } else { format!("{{\n{fns}}}") };
    let rust = pascal(class);
    let handler = format!("{}_HANDLER", super::snake(class).to_uppercase());
    Some(format!(
        "/// YACL's `@SerialEntry` fields of `{class}`, in file order (a `Color` is its `getRGB()` int, an enum its constant's name).\n\
         #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"camelCase\")]\npub struct {rust} {{\n{decl}}}\n\n\
         impl Default for {rust} {{\n    fn default() -> Self {{\n        {rust} {{\n{init}        }}\n    }}\n}}\n\n\
         impl yet_another_config_lib_v3::ConfigClass for {rust} {fns}\n\n\
         /// `{handler}.load(files)` once at startup, `.instance()` to read, `.save(files)` after a change (libraries.md \"YetAnotherConfigLib v3\").\n\
         pub static {handler}: yet_another_config_lib_v3::ConfigClassHandler<{rust}> = yet_another_config_lib_v3::ConfigClassHandler::new({:?}, {json5});{todo}\n",
        file.unwrap_or_else(|| format!("{}.json", super::snake(class)))
    ))
}

/// The path under `config/` that `dir.resolve("a").resolve("b.json")` names; `Some(None)` when a part is no literal,
/// `None` without a `resolve`.
fn resolved(path: &str) -> Option<Option<String>> {
    let parts: Vec<Option<String>> = path.match_indices(".resolve(").filter_map(|(i, m)| braced(path, i + m.len() - 1)).map(|(a, _)| string(a.trim())).collect();
    if parts.is_empty() {
        return None;
    }
    let parts: Option<Vec<String>> = parts.into_iter().map(|p| p.map(|p| p.trim_matches('/').to_owned())).collect();
    Some(parts.map(|p| p.join("/")).map(|p| p.strip_prefix("config/").unwrap_or(&p).to_owned()))
}

// ---- Cloth Config's AutoConfig

/// What the classes of one AutoConfig config become.
#[derive(Default)]
struct Auto {
    /// The serde structs, inner ones first.
    structs: Vec<(String, String)>,
    gui: String,
    comments: Vec<String>,
}

impl Auto {
    /// `class` (and the config objects it holds) as a serde struct. `path`: the key path of the object, `a.` or empty.
    fn class(&mut self, texts: &[String], class: &str, path: &str, enums: &mut BTreeMap<String, String>) -> bool {
        let Some(body) = texts.iter().find_map(|t| class_body(t, class)) else { return false };
        let (mut decl, mut init) = (String::new(), String::new());
        for m in members(body) {
            let (anns, rest) = puzzles::annotations(&m);
            let (left, v) = rest.split_once('=').map_or((rest.trim(), None), |(l, v)| (l.trim(), Some(v.trim())));
            let words: Vec<&str> = left.split_whitespace().collect();
            if left.contains(['(', '{']) || words.iter().any(|w| matches!(*w, "static" | "transient" | "class" | "enum" | "record" | "interface")) {
                continue;
            }
            let Some((name, ty)) = words.split_last() else { continue };
            let ty = ty.iter().filter(|w| !matches!(**w, "public" | "private" | "protected" | "final" | "volatile")).copied().collect::<Vec<_>>().join(" ");
            // a field without an initializer has Java's zero value
            let v = v.unwrap_or(match ty.as_str() {
                "boolean" => "false",
                "int" | "long" | "short" | "byte" | "float" | "double" => "0",
                _ => "null",
            });
            let (key, simple) = (format!("{path}{name}"), ty.rsplit('.').next().unwrap_or(&ty));
            let object = v.strip_prefix("new ").and_then(|n| n.strip_suffix("()")).is_some_and(|n| n.rsplit('.').next() == Some(simple)) && !ty.contains('<') && path.len() < 200;
            let rust = pascal(simple);
            let typed = if object && self.class(texts, simple, &format!("{key}."), enums) { Some((rust.clone(), format!("{rust}::default()"))) } else { value(texts, &ty, v, enums) };
            let Some((t, d)) = typed else {
                decl += &format!("    // TODO(port): `{ty} {name}`: its type or default is not a literal\n");
                continue;
            };
            let field = super::rust_ident(super::snake(name).trim_start_matches('_'));
            if camel(field.trim_start_matches("r#")) != *name {
                decl += &format!("    #[serde(rename = \"{name}\")]\n");
            }
            decl += &format!("    pub {field}: {t},\n");
            init += &format!("            {field}: {d},\n");
            if enums.contains_key(&t) && let Some((_, constants)) = java_enum(texts, simple, true) {
                self.gui += &format!("    Gui::Enum(\"{key}\", &{constants:?}),\n");
            }
            for (ann, a) in &anns {
                let int = |n: &str| arg(a, n).and_then(number).map(|x| x.1);
                let text = || arg(a, "value").and_then(string).or_else(|| string(a.trim())).unwrap_or_default();
                self.gui += &match ann.as_str() {
                    "Tooltip" => format!("    Gui::Tooltip(\"{key}\", {}),\n", int("count").unwrap_or_else(|| "1".into())),
                    "Excluded" => format!("    Gui::Excluded(\"{key}\"),\n"),
                    "BoundedDiscrete" => format!("    Gui::BoundedDiscrete(\"{key}\", {}, {}),\n", int("min").unwrap_or_else(|| "0".into()), int("max").unwrap_or_else(|| "0".into())),
                    "ColorPicker" => format!("    Gui::ColorPicker(\"{key}\", {}),\n", arg(a, "allowAlpha") == Some("true")),
                    "Category" => format!("    Gui::Category(\"{key}\", \"{}\"),\n", text()),
                    "TransitiveObject" => format!("    Gui::TransitiveObject(\"{key}\"),\n"),
                    "Comment" => {
                        self.comments.push(format!("(\"{key}\", \"{}\")", text()));
                        continue;
                    }
                    _ => continue,
                };
            }
        }
        let rust = pascal(class);
        if init.is_empty() {
            return false;
        }
        if !self.structs.iter().any(|s| s.0 == rust) {
            let code = format!(
                "#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]\n#[serde(rename_all = \"camelCase\", default)]\npub struct {rust} {{\n{decl}}}\n\n\
                 impl Default for {rust} {{\n    fn default() -> Self {{\n        {rust} {{\n{init}        }}\n    }}\n}}\n\n"
            );
            self.structs.push((rust, code));
        }
        true
    }
}

/// An AutoConfig class (`@Config(name = "x") class C implements ConfigData`) as the serde struct, holder and screen of the
/// `cloth_config` crate.
fn auto_config(texts: &[String], src: &str, class: &str, enums: &mut BTreeMap<String, String>) -> Option<String> {
    let at = src.find(&format!("class {class} implements ConfigData"))?;
    let name = src[..at].rfind("@Config(").and_then(|i| braced(src, i + "@Config".len())).and_then(|(a, _)| arg(a, "name").and_then(string));
    let mut auto = Auto::default();
    if !auto.class(texts, class, "", enums) {
        return None;
    }
    let register = texts.iter().find_map(|t| {
        let at = t.find(&format!("AutoConfig.register({class}.class"))?;
        Some(&t[at..at + t[at..].find(';').unwrap_or(t.len() - at)])
    });
    let serializer = ["Gson", "Jankson", "Toml4j"].into_iter().find(|s| register.is_some_and(|r| r.contains(&format!("{s}ConfigSerializer")) && !r.contains("KToml") && !r.contains("Partitioning")));
    let todo = match (&name, serializer) {
        (None, _) => " // TODO(port): the name is no literal in the Java",
        (_, None) => " // TODO(port): the serializer the Java registers it with",
        _ => "",
    };
    let (rust, upper) = (pascal(class), super::snake(class).to_uppercase());
    let comments = if auto.comments.is_empty() {
        "{}".to_owned()
    } else {
        format!("{{\n    fn comments() -> &'static [(&'static str, &'static str)] {{\n        &[{}]\n    }}\n}}", auto.comments.join(", "))
    };
    Some(format!(
        "/// Cloth Config's AutoConfig class `{class}` (`validatePostLoad`, if the Java has one, goes in the `ConfigData` impl).\n\
         {structs}impl cloth_config::ConfigData for {rust} {comments}\n\n\
         /// `AutoConfig.register`: `{upper}_HOLDER.get_config(host.config_files())` (libraries.md \"Cloth Config\").\n\
         pub static {upper}_HOLDER: cloth_config::ConfigHolder<{rust}> = cloth_config::ConfigHolder::new({name:?}, cloth_config::Serializer::{serializer});{todo}\n\n\
         /// Its screen, for the `config_screen` hook through a `cloth_config::screen::Slot`.\n\
         pub fn {fun}_screen() -> cloth_config::screen::ConfigScreen {{\n    use cloth_config::gui::Gui;\n    const GUI: &[Gui] = &[\n{gui}    ];\n    cloth_config::gui::get_config_screen(&{upper}_HOLDER, GUI)\n}}\n",
        structs = auto.structs.iter().map(|s| s.1.as_str()).collect::<String>(),
        name = name.unwrap_or_default(),
        serializer = serializer.unwrap_or("Gson"),
        fun = super::snake(class),
        gui = auto.gui.lines().map(|l| format!("    {l}\n")).collect::<String>(),
    ))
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
    fn a_serial_entry_class_becomes_a_serde_struct() {
        let t = texts(&[
            "public class HudConfig {\n   @SerialEntry\n   public static float size = 1.2F;\n   @AutoGen(category = \"a\", group = \"b\")\n   @SerialEntry(comment = \"Tint.\", required = false)\n   private Color tint = new Color(255, 0, 16, 127);\n   @SerialEntry\n   public Color line = Helper.parse(\"14181c\");\n   @SerialEntry\n   private String __comment_x = \"why\";\n   @SerialEntry\n   public HudConfig.Side side = HudConfig.Side.TOP_LEFT;\n   @SerialEntry\n   public List<String> names = new ArrayList<>(List.of(\"a\"));\n   @SerialEntry\n   public Other other = Other.make();\n   public int own = 3;\n   public enum Side {\n      TOP_LEFT(\"tl\"),\n      NONE;\n   }\n}",
            "public class Handler {\n   static final ConfigClassHandler<HudConfig> H = ConfigClassHandler.createBuilder(HudConfig.class).serializer(c -> GsonConfigSerializerBuilder.create(c).setPath(dir().resolve(\"hud.json5\")).setJson5(true).build()).build();\n}",
        ]);
        let s = config_src(&t, "Client", |_| true).code;
        for want in [
            "    pub size: f32,\n",
            "    pub tint: i32,\n",
            "            size: 1.2,\n            tint: 0x7FFF0010_u32.cast_signed(),\n            line: 0xFF14181C_u32.cast_signed(),\n",
            "    #[serde(rename = \"__comment_x\")]\n    pub comment_x: String,\n",
            "            side: Side::TopLeft,\n            names: vec![\"a\".into()],\n",
            "    // TODO(port): `Other other` (JSON key \"other\")",
            "    #[serde(rename = \"TOP_LEFT\")]\n    TopLeft,\n    #[serde(rename = \"NONE\")]\n    None,\n",
            "&[(\"tint\", \"Tint.\")]",
            "fn optional() -> &'static [&'static str] {\n        &[\"tint\"]",
            "pub static HUD_CONFIG_HANDLER: yet_another_config_lib_v3::ConfigClassHandler<HudConfig> = yet_another_config_lib_v3::ConfigClassHandler::new(\"hud.json5\", true);\n",
        ] {
            assert!(s.contains(want), "{want}\n{s}");
        }
        assert!(!s.contains("own"), "{s}");
    }

    #[test]
    fn a_resolved_path_keeps_its_folders_and_a_built_one_is_a_todo() {
        assert_eq!(resolved(r#"dir().resolve("config/").resolve("m").resolve("hud.json")"#), Some(Some("m/hud.json".into())));
        assert_eq!(resolved(r#"dir().resolve("m/" + this.id() + ".json")"#), Some(None));
        assert_eq!(resolved(r#"new File(dir(), "hud.json")"#), None);
    }

    #[test]
    fn an_auto_config_class_becomes_its_struct_holder_and_screen() {
        let t = texts(&[
            "@Config(name = \"lamp\")\npublic class LampConfig implements ConfigData {\n   @Excluded\n   private static final transient boolean DEV = Loader.dev();\n   @Tooltip(count = 3)\n   private float glow = 8.0F;\n   @BoundedDiscrete(min = 1L, max = 32L)\n   @Category(\"far\")\n   @Comment(\"Blocks, at most.\")\n   public int maxRange = 16;\n   public boolean on;\n   public Shade shade = Shade.WARM;\n   @CollapsibleObject\n   public LampConfig.Inner inner = new LampConfig.Inner();\n   public Map<String, Integer> odd = new HashMap<>();\n   public float getGlow() {\n      return this.glow;\n   }\n   public static class Inner {\n      @Tooltip\n      public String label = \"a\";\n   }\n   public enum Shade {\n      WARM,\n      COLD;\n   }\n}",
            "class M { void init() { AutoConfig.register(LampConfig.class, JanksonConfigSerializer::new); } }",
        ]);
        let s = config_src(&t, "Client", |l| l == "cloth_config").code;
        for want in [
            "#[serde(rename_all = \"camelCase\", default)]\npub struct LampConfig {\n    pub glow: f32,\n    pub max_range: i32,\n    pub on: bool,\n    pub shade: Shade,\n    pub inner: Inner,\n    // TODO(port): `Map<String, Integer> odd`",
            "            glow: 8.0,\n            max_range: 16,\n            on: false,\n            shade: Shade::Warm,\n            inner: Inner::default(),\n",
            "pub struct Inner {\n    pub label: String,\n}",
            "&[(\"maxRange\", \"Blocks, at most.\")]",
            "ConfigHolder::new(\"lamp\", cloth_config::Serializer::Jankson);\n",
            "        Gui::Tooltip(\"glow\", 3),\n        Gui::BoundedDiscrete(\"maxRange\", 1, 32),\n        Gui::Category(\"maxRange\", \"far\"),\n        Gui::Enum(\"shade\", &[\"WARM\", \"COLD\"]),\n        Gui::Tooltip(\"inner.label\", 1),\n",
            "#[serde(rename = \"WARM\")]\n    Warm,",
        ] {
            assert!(s.contains(want), "{want}\n{s}");
        }
        assert!(!s.contains("DEV") && !s.contains("getGlow"), "{s}");
        assert!(config_src(&t, "Client", |_| false).code.lines().filter(|l| !l.is_empty()).all(|l| l.starts_with("//~ ")));
    }

    #[test]
    fn a_puzzles_spec_is_written_whatever_translate_keeps() {
        let t = texts(&["public class ServerConfig implements ConfigCore {\n   @Config\n   public boolean on = true;\n}", "class M { ConfigHolder H = ConfigHolder.builder(ID).common(ServerConfig.class); }"]);
        let s = config_src(&t, "Client", |l| l == "forgeconfigapiport").code;
        assert!(s.contains("pub fn server_config_spec()") && s.contains("ConfigKind::Common"), "{s}");
        assert_eq!(config_src(&texts(&["class A {}"]), "Client", |_| true), ConfigSrc::default());
    }
}

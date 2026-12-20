//! The data-driven Java to Horizon mapping (`docs/porting/java-map.tsv`) and the Java type model.
use std::collections::HashMap;

const SEED: &str = include_str!("../../docs/porting/java-map.tsv");
/// Rows imported from Hopper (MIT, see THIRD-PARTY-NOTICES.md), verified against the Horizon fork; loaded before the seed so ours win.
const HOPPER: &str = include_str!("../../docs/porting/java-map.hopper.tsv");
/// Hopper hints whose name or arguments could not be checked.
const HOPPER_UNVERIFIED: &str = include_str!("../../docs/porting/java-map.hopper.unverified.tsv");
/// Guesses not checked against the Horizon API: used only as a hint in the todo text.
const UNVERIFIED: &str = include_str!("../../docs/porting/java-map.unverified.tsv");
const BLOCK_CLASSES: &str = include_str!("../../docs/porting/block-classes.tsv");

/// The generated block tag Horizon keeps for a vanilla block class (`CropBlock` -> `horizon:class/crop`).
pub fn block_class_tag(class: &str) -> Option<&'static str> {
    BLOCK_CLASSES.lines().filter(|l| !l.starts_with('#')).find_map(|l| l.trim_end().split_once('\t').filter(|(c, _)| *c == class).map(|(_, t)| t))
}

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub arity: Option<usize>,
    pub template: String,
    pub ret: String,
    pub note: String,
}

/// A Java type as written: simple name, type arguments, array depth.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JType {
    pub name: String,
    pub args: Vec<JType>,
    pub dims: usize,
}

impl JType {
    pub fn named(n: &str) -> JType {
        JType { name: n.to_string(), ..Default::default() }
    }
    pub fn is_unknown(&self) -> bool {
        self.name.is_empty() || self.name == "var"
    }
    pub fn is_string(&self) -> bool {
        self.dims == 0 && matches!(self.name.as_str(), "String" | "CharSequence")
    }
    /// Numeric promotion rank: byte..double.
    pub fn rank(&self) -> Option<u8> {
        if self.dims > 0 {
            return None;
        }
        Some(match self.name.as_str() {
            "byte" | "Byte" => 1,
            "short" | "Short" | "char" | "Character" => 2,
            "int" | "Integer" => 3,
            "long" | "Long" => 4,
            "float" | "Float" => 5,
            "double" | "Double" => 6,
            _ => return None,
        })
    }
}

#[derive(Default)]
pub struct JavaMap {
    types: HashMap<String, Row>,
    supers: HashMap<String, String>,
    calls: HashMap<(String, String), Vec<Row>>,
    by_name: HashMap<String, Vec<(String, Row)>>,
    fields: HashMap<(String, String), Row>,
    /// Unverified guesses (`java-map.unverified.tsv`): never applied, only shown in the todo text.
    hints: HashMap<(String, String), Vec<Row>>,
    pub rows: usize,
}

impl JavaMap {
    /// The seed table, then each extra file (later rows override earlier ones).
    pub fn load(extra: &[String]) -> JavaMap {
        let mut m = JavaMap::default();
        m.add(HOPPER);
        m.add(SEED);
        m.add_hints(UNVERIFIED);
        m.add_hints(HOPPER_UNVERIFIED);
        for t in extra {
            m.add(t);
        }
        m
    }

    /// Rows of an unverified table: `call` rows only, kept as hints.
    pub fn add_hints(&mut self, text: &str) {
        for line in text.lines().map(|l| l.trim_end_matches('\r')) {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let g = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            if f[0] == "call" {
                self.hints.entry((g(1), g(2))).or_default().push(Row { arity: g(3).parse().ok(), template: g(4), ret: g(5), note: g(6) });
            }
        }
    }

    /// An unverified row for `owner.name` (through its supertypes) with this arity.
    pub fn hint(&self, owner: &str, name: &str, argc: usize) -> Option<&Row> {
        self.chain(owner).into_iter().find_map(|o| self.hints.get(&(o, name.to_string())).and_then(|rows| rows.iter().find(|r| r.arity == Some(argc) || r.arity.is_none())))
    }

    pub fn add(&mut self, text: &str) {
        for line in text.lines().map(|l| l.trim_end_matches('\r')) {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let g = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            let row = Row { arity: g(3).parse().ok(), template: g(4), ret: g(5), note: g(6) };
            let (owner, name) = (g(1), g(2));
            self.rows += 1;
            match f[0] {
                "type" => {
                    self.types.insert(owner, row);
                }
                "super" => {
                    self.supers.insert(owner, name);
                }
                "field" => {
                    self.fields.insert((owner, name), row);
                }
                "call" => {
                    let v = self.calls.entry((owner.clone(), name.clone())).or_default();
                    v.retain(|r| r.arity != row.arity);
                    v.push(row.clone());
                    let b = self.by_name.entry(name).or_default();
                    b.retain(|(o, r)| !(o == &owner && r.arity == row.arity));
                    b.push((owner, row));
                }
                _ => {}
            }
        }
    }

    /// Every `call` row of method `name` (owner, row, verified), verified rows first: `api`'s Java-name aliases.
    pub fn rows_named(&self, name: &str) -> Vec<(String, Row, bool)> {
        let mut v: Vec<(String, Row, bool)> = self.by_name.get(name).into_iter().flatten().map(|(o, r)| (o.clone(), r.clone(), true)).collect();
        v.extend(self.hints.iter().filter(|((_, n), _)| n == name).flat_map(|((o, _), rows)| rows.iter().map(|r| (o.clone(), r.clone(), false))));
        v
    }

    pub fn has_type(&self, name: &str) -> bool {
        self.types.contains_key(name)
    }

    pub fn is_primitive(name: &str) -> bool {
        matches!(name, "int" | "long" | "short" | "byte" | "float" | "double" | "boolean" | "char" | "void")
    }

    /// `owner` followed by its supertypes.
    fn chain(&self, owner: &str) -> Vec<String> {
        let mut v = vec![owner.to_string()];
        while let Some(s) = self.supers.get(v.last().unwrap()) {
            if v.contains(s) {
                break;
            }
            v.push(s.clone());
        }
        // every class is an Object: `Vec3.equals` is Object's `$0 == $1`
        if !owner.is_empty() && !v.iter().any(|o| o == "Object") {
            v.push("Object".into());
        }
        v
    }

    #[allow(clippy::collapsible_if)]
    pub fn call(&self, owner: &str, name: &str, argc: usize) -> Option<&Row> {
        for o in self.chain(owner) {
            if let Some(rows) = self.calls.get(&(o, name.to_string())) {
                if let Some(r) = rows.iter().find(|r| r.arity == Some(argc)).or_else(|| rows.iter().find(|r| r.arity.is_none())) {
                    return Some(r);
                }
            }
        }
        None
    }

    /// Like `call`, and the type whose row it is (`Entity` for `Player.blockPosition`).
    pub fn call_owner(&self, owner: &str, name: &str, argc: usize) -> Option<(String, &Row)> {
        for o in self.chain(owner) {
            if let Some(rows) = self.calls.get(&(o.clone(), name.to_string()))
                && let Some(r) = rows.iter().find(|r| r.arity == Some(argc)).or_else(|| rows.iter().find(|r| r.arity.is_none()))
            {
                return Some((o, r));
            }
        }
        None
    }

    pub fn field(&self, owner: &str, name: &str) -> Option<&Row> {
        self.chain(owner).iter().find_map(|o| self.fields.get(&(o.clone(), name.to_string())))
    }

    /// A guess for a call whose receiver type is unknown: the rows of that name and arity.
    pub fn guess(&self, name: &str, argc: usize) -> Option<(&str, &Row)> {
        let v = self.by_name.get(name)?;
        v.iter().find(|(_, r)| r.arity == Some(argc) || r.arity.is_none()).map(|(o, r)| (o.as_str(), r))
    }

    /// The Rust form of a Java type; `ext` is told every external type left as a `JavaType` alias.
    pub fn rust_type(&self, t: &JType, is_mod: &dyn Fn(&str) -> Option<(String, bool)>, ext: &mut dyn FnMut(&str)) -> String {
        let base = match t.name.as_str() {
            "int" => "i32".to_string(),
            "long" => "i64".into(),
            "short" => "i16".into(),
            "byte" => "i8".into(),
            "float" => "f32".into(),
            "double" => "f64".into(),
            "boolean" => "bool".into(),
            "char" => "char".into(),
            "void" => "()".into(),
            "" | "var" | "?" => "JavaType".into(),
            n => {
                if let Some(r) = self.types.get(n).filter(|r| !r.template.is_empty()) {
                    let mut s = r.template.clone();
                    for i in (1..=4).rev() {
                        let a = t.args.get(i - 1).map_or("JavaType".to_string(), |a| self.rust_type(a, is_mod, ext));
                        s = s.replace(&format!("${i}"), &a);
                    }
                    s
                } else if let Some((mut s, is_trait)) = is_mod(n) {
                    if !t.args.is_empty() {
                        let a: Vec<String> = t.args.iter().map(|a| self.rust_type(a, is_mod, ext)).collect();
                        s = format!("{s}<{}>", a.join(", "));
                    }
                    if is_trait { format!("Box<dyn {s}>") } else { s }
                } else if is_type_param(n) {
                    n.to_string()
                } else {
                    ext(n);
                    alias_name(n)
                }
            }
        };
        (0..t.dims).fold(base, |acc, _| format!("Vec<{acc}>"))
    }
}

/// Names an alias must not take (they are Rust prelude items).
pub const RESERVED: &[&str] = &["Option", "Vec", "Box", "String", "Result", "Default", "Clone", "Copy", "Send", "Sync", "Some", "None", "Ok", "Err", "Self", "Fn", "FnMut", "FnOnce", "Drop", "Iterator", "JavaType", "Debug", "Eq", "PartialEq", "Ord", "From", "Into"];

pub fn alias_name(n: &str) -> String {
    if RESERVED.contains(&n) { format!("Java{n}") } else { n.to_string() }
}

/// Generic type parameters are single capitals, optionally followed by a digit (`T`, `K`, `T2`).
fn is_type_param(n: &str) -> bool {
    let mut c = n.chars();
    matches!((c.next(), c.next(), c.next()), (Some(a), None, _) if a.is_ascii_uppercase())
        || matches!((n.chars().next(), n.chars().nth(1), n.len()), (Some(a), Some(b), 2) if a.is_ascii_uppercase() && b.is_ascii_digit())
}

/// Fills `$0..$9` and `$*` in one pass (an argument may itself contain `$1`: it is not substituted
/// again); `args[0]` is the receiver (empty for a static call).
pub fn fill(template: &str, args: &[String]) -> String {
    let all = args.iter().skip(1).cloned().collect::<Vec<_>>().join(", ");
    let mut out = String::with_capacity(template.len() + all.len());
    let mut it = template.chars().peekable();
    while let Some(c) = it.next() {
        if c == '$' {
            match it.peek() {
                Some('*') => {
                    it.next();
                    out.push_str(&all);
                    continue;
                }
                Some(d) if d.is_ascii_digit() => {
                    let i = d.to_digit(10).unwrap() as usize;
                    it.next();
                    let a = args.get(i).map_or("", |a| a.as_str());
                    // an argument that is not alone between `(`/`,` and `)`/`,` keeps its own precedence: `Math.abs(a - b)` is `(a - b).abs()`
                    let before = out.trim_end().chars().last();
                    let after = it.clone().find(|c| *c != ' ');
                    let alone = matches!(before, None | Some('(' | ',' | '[' | '{')) && matches!(after, None | Some(')' | ',' | ']' | '}'));
                    out.push_str(&if alone { a.to_string() } else { super::expr::atom(a) });
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<(String, bool)> {
        None
    }

    #[test]
    fn types_map() {
        let m = JavaMap::load(&[]);
        let list = JType { name: "List".into(), args: vec![JType::named("Integer")], dims: 0 };
        let mut ext = vec![];
        assert_eq!(m.rust_type(&list, &none, &mut |n| ext.push(n.to_string())), "Vec<i32>");
        let arr = JType { name: "double".into(), args: vec![], dims: 2 };
        assert_eq!(m.rust_type(&arr, &none, &mut |_| {}), "Vec<Vec<f64>>");
        let map = JType { name: "Map".into(), args: vec![JType::named("String"), JType::named("Foo")], dims: 0 };
        assert_eq!(m.rust_type(&map, &none, &mut |n| ext.push(n.to_string())), "std::collections::HashMap<String, Foo>");
        assert_eq!(ext, ["Foo"]);
        assert_eq!(m.rust_type(&JType::named("BlockPos"), &none, &mut |_| {}), "[i32; 3]");
    }

    #[test]
    fn calls_resolve_through_supertypes_and_arity() {
        let m = JavaMap::load(&[]);
        assert!(m.call("ServerLevel", "getBlockState", 1).is_some());
        assert!(m.call("ServerLevel", "getBlockState", 2).is_none());
        assert_eq!(m.call("ArrayList", "size", 0).unwrap().template, "$0.len() as i32");
        assert_eq!(fill("$0.insert($1, $2)", &["m".into(), "k".into(), "v".into()]), "m.insert(k, v)");
        assert_eq!(fill("format!($*)", &["".into(), "a".into(), "b".into()]), "format!(a, b)");
        assert_eq!(fill("$1.abs()", &["".into(), "a - b".into()]), "(a - b).abs()");
        assert_eq!(fill("($1 as f64).powf($2 as f64)", &["".into(), "1.0 - s".into(), "p".into()]), "((1.0 - s) as f64).powf(p as f64)");
        assert_eq!(fill("$1.max($2)", &["".into(), "x".into(), "y + 1".into()]), "x.max(y + 1)");
    }

    #[test]
    fn later_rows_override() {
        let m = JavaMap::load(&["call\tString\tlength\t0\t$0.chars().count() as i32\tint\t".to_string()]);
        assert_eq!(m.call("String", "length", 0).unwrap().template, "$0.chars().count() as i32");
    }
}

#[cfg(test)]
mod hopper_tests {
    use super::*;

    #[test]
    fn our_rows_beat_hopper_and_hopper_fills_gaps() {
        let m = JavaMap::load(&[]);
        // a row of ours that Hopper also maps (differently): ours stays
        assert_eq!(m.call("Player", "isCreative", 0).unwrap().template, "$0.is_creative(host)");
        assert!(m.rows > 700, "hopper rows are loaded: {}", m.rows);
    }
}

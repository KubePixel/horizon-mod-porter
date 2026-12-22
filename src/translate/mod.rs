//! `horizon-mod-porter translate <out/modid>`: an annotated pre-translation of the decompiled Java
//! into Rust modules under `<crate>/src/ported/`, behind the cargo feature `ported`, plus
//! `TRANSLATION.md` (totals, the ranked gap list, a per-class status table for the planner).
//!
//! The Java is parsed with tree-sitter-java; types and calls are mapped through the data table
//! `docs/porting/java-map.tsv`. Every Java statement stays next to its translation as a `//~ java:`
//! comment. The output holds decompiled code: it stays in the user's out dir.
pub mod expr;
pub mod map;
pub mod check;
pub mod puzzles;

use expr::{Ctx, Stats, kids, rstr};
use map::{JType, JavaMap};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser};

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do",
    "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

pub fn rust_ident(s: &str) -> String {
    if KEYWORDS.contains(&s) { format!("{s}_") } else { s.to_string() }
}

pub fn snake(s: &str) -> String {
    let s = &s.replace('$', "_");
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &ch) in c.iter().enumerate() {
        if ch.is_uppercase() {
            let prev_lower = i > 0 && (c[i - 1].is_lowercase() || c[i - 1].is_ascii_digit());
            let acronym_end = i > 0 && c[i - 1].is_uppercase() && c.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev_lower || acronym_end {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Class,
    Interface,
    Enum,
    Record,
}

#[derive(Clone)]
pub struct FieldInfo {
    pub ty: JType,
    pub is_static: bool,
    pub konst: bool,
}

#[derive(Clone)]
pub struct MethodInfo {
    pub arity: usize,
    pub ret: JType,
    pub is_static: bool,
    /// Declared parameter types (to wrap a lambda where a `Box<dyn Fn>` is wanted).
    pub ptypes: Vec<JType>,
    pub rust: String,
}

#[derive(Clone)]
pub struct ClassInfo {
    pub name: String,
    pub rust: String,
    /// `crate::ported::a::b::module`
    pub module: String,
    pub fqn: String,
    pub kind: Kind,
    pub superclass: Option<String>,
    pub ifaces: Vec<String>,
    pub super_idx: Option<usize>,
    /// Translated interfaces implemented (or extended) directly.
    pub iface_idx: Vec<usize>,
    /// The enclosing type, for the statics a nested class sees by simple name.
    pub outer_idx: Option<usize>,
    pub is_abstract: bool,
    /// Number of type parameters.
    pub ngen: usize,
    pub root_super: Option<String>,
    pub fields: HashMap<String, FieldInfo>,
    pub methods: HashMap<String, Vec<MethodInfo>>,
    pub ctors: Vec<(usize, String)>,
    /// Parameter types of the declared constructors, in declaration order.
    pub ctor_ptypes: Vec<Vec<JType>>,
    pub variants: Vec<String>,
}

/// A member found by walking superclasses (`hops` = how many `super_` embeddings deep) then interfaces.
pub struct Hit<'a, T> {
    pub owner: usize,
    pub hops: usize,
    pub item: &'a T,
}

impl ClassInfo {
    pub fn static_owner(&self) -> String {
        if self.kind == Kind::Interface { format!("{}Statics", self.rust) } else { self.rust.clone() }
    }
    /// The accessor method of an enum's field (the value differs per constant): `shape()`, or
    /// `shape_field()` when a method of that name exists.
    pub fn accessor(&self, field: &str) -> String {
        let r = rust_ident(&snake(field));
        if self.methods.values().flatten().any(|m| m.rust == r && m.arity == 0) { format!("{r}_field") } else { r }
    }
    pub fn find_field<'a>(&'a self, idx: &'a Index, name: &str) -> Option<&'a FieldInfo> {
        idx.lookup_field(idx.class_idx(self)?, name).map(|h| h.item)
    }
    pub fn ctor_name(&self, argc: usize) -> String {
        self.ctors.iter().find(|(a, _)| *a == argc).map_or_else(|| "new".to_string(), |(_, n)| n.clone())
    }
}

#[derive(Default)]
pub struct FileCtx {
    pub package: String,
    pub imports: HashMap<String, String>,
    pub wildcards: Vec<String>,
    /// Every import as written (for the skip routes).
    pub all_imports: Vec<String>,
    /// `import static Owner.member;` as (owner fqn, Some(member)) or (owner fqn, None) for `.*`.
    pub static_imports: Vec<(String, Option<String>)>,
    pub local: std::cell::RefCell<HashMap<String, usize>>,
}

/// A method in the host-threading graph: its (name, arity), whether it uses `host`, the methods it calls.
pub type HostNode = ((String, usize), bool, Vec<(String, usize)>);

#[derive(Default)]
pub struct Index {
    pub classes: Vec<ClassInfo>,
    /// Why a class is skipped (library, tutorial, datagen, compat); skipped classes resolve like external types.
    pub skip: Vec<Option<String>>,
    /// (name, arity) of the methods that take the hook's `host` as first parameter: those that use it, and those that call one.
    pub host_methods: HashSet<(String, usize)>,
    /// Per method (name, arity): uses `host` directly, the own-class methods it calls. Filled by emission.
    pub host_graph: std::cell::RefCell<Vec<HostNode>>,
    /// Listeners registered by method reference (`X.EVENT.register(Handler::onUse)`): (class simple name, method) -> (event, hook).
    pub listener_refs: HashMap<(String, String), Vec<(String, String)>>,
    by_fqn: HashMap<String, usize>,
    by_simple: HashMap<String, Vec<usize>>,
}

impl Index {
    /// The index of a class (by its fully qualified name).
    pub fn class_idx(&self, c: &ClassInfo) -> Option<usize> {
        self.by_fqn.get(&c.fqn).copied()
    }
    pub fn by_fqn(&self, fqn: &str) -> Option<usize> {
        self.by_fqn.get(fqn).copied().filter(|i| self.skip.get(*i).is_none_or(|s| s.is_none()))
    }
    fn walk<'a, T>(&'a self, cls: usize, hops: usize, seen: &mut Vec<usize>, get: &dyn Fn(&'a ClassInfo) -> Option<&'a T>) -> Option<Hit<'a, T>> {
        if seen.contains(&cls) {
            return None;
        }
        seen.push(cls);
        let c = &self.classes[cls];
        if let Some(item) = get(c) {
            return Some(Hit { owner: cls, hops, item });
        }
        if let Some(s) = c.super_idx
            && let Some(h) = self.walk(s, hops + 1, seen, get)
        {
            return Some(h);
        }
        c.iface_idx.iter().find_map(|&i| self.walk(i, hops, seen, get))
    }
    pub fn lookup_field(&self, cls: usize, name: &str) -> Option<Hit<'_, FieldInfo>> {
        self.walk(cls, 0, &mut vec![], &|c| c.fields.get(name))
    }
    pub fn lookup_method(&self, cls: usize, name: &str, argc: usize) -> Option<Hit<'_, MethodInfo>> {
        self.walk(cls, 0, &mut vec![], &|c| c.methods.get(name).and_then(|v| v.iter().find(|m| m.arity == argc)))
    }
    /// Every translated interface a class implements, through superclasses and super-interfaces.
    pub fn iface_closure(&self, cls: usize, through_super: bool) -> Vec<usize> {
        let mut out = vec![];
        let mut stack = vec![cls];
        let mut seen = vec![];
        while let Some(c) = stack.pop() {
            if seen.contains(&c) {
                continue;
            }
            seen.push(c);
            let ci = &self.classes[c];
            if c != cls && ci.kind == Kind::Interface {
                out.push(c);
            }
            if through_super {
                stack.extend(ci.super_idx);
            }
            stack.extend(ci.iface_idx.iter().copied());
        }
        out
    }
    pub fn resolve(&self, simple: &str, f: &FileCtx) -> Option<usize> {
        self.resolve_any(simple, f).filter(|i| self.skip.get(*i).is_none_or(|s| s.is_none()))
    }
    fn resolve_any(&self, simple: &str, f: &FileCtx) -> Option<usize> {
        if let Some(i) = f.local.borrow().get(simple) {
            return Some(*i);
        }
        if let Some(fqn) = f.imports.get(simple) {
            return self.by_fqn.get(fqn).copied();
        }
        if let Some(i) = self.by_fqn.get(&format!("{}.{simple}", f.package)) {
            return Some(*i);
        }
        for w in &f.wildcards {
            if let Some(i) = self.by_fqn.get(&format!("{w}.{simple}")) {
                return Some(*i);
            }
        }
        match self.by_simple.get(simple) {
            Some(v) if v.len() == 1 && simple.len() > 1 => Some(v[0]),
            _ => None,
        }
    }
}

struct Parsed {
    src: String,
    tree: tree_sitter::Tree,
    file: FileCtx,
    path: String,
    stem: String,
    pkg_path: Vec<String>,
}

/// One declared type: node, Java name, Rust name, enclosing type's fqn.
struct Decl<'t> {
    node: Node<'t>,
    name: String,
    rust: String,
    fqn: String,
}

fn text<'a>(src: &'a str, n: Node) -> &'a str {
    n.utf8_text(src.as_bytes()).unwrap_or("")
}

fn is_type_decl(k: &str) -> bool {
    matches!(k, "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration")
}

fn collect_decls<'t>(src: &str, pkg: &str, parent: Option<(&str, &str)>, n: Node<'t>, out: &mut Vec<Decl<'t>>) {
    for c in kids(n) {
        if is_type_decl(c.kind()) {
            let name = c.child_by_field_name("name").map(|x| text(src, x).to_string()).unwrap_or_default();
            let (rust, fqn) = match parent {
                Some((pr, pf)) => (format!("{pr}{name}"), format!("{pf}.{name}")),
                None => (if map::RESERVED.contains(&name.as_str()) { format!("Java{name}") } else { name.clone() }, if pkg.is_empty() { name.clone() } else { format!("{pkg}.{name}") }),
            };
            let idx = out.len();
            out.push(Decl { node: c, name, rust: rust.clone(), fqn: fqn.clone() });
            if let Some(body) = c.child_by_field_name("body") {
                // nested types live in the body (an enum's in its declarations part)
                let mut inner = vec![];
                collect_decls(src, pkg, Some((&rust, &fqn)), body, &mut inner);
                for k in kids(body).into_iter().filter(|k| k.kind() == "enum_body_declarations") {
                    collect_decls(src, pkg, Some((&rust, &fqn)), k, &mut inner);
                }
                out.extend(inner);
            }
            let _ = idx;
        }
    }
}

fn members<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let Some(body) = n.child_by_field_name("body") else { return vec![] };
    let mut v = vec![];
    for c in kids(body) {
        if c.kind() == "enum_body_declarations" {
            v.extend(kids(c));
        } else {
            v.push(c);
        }
    }
    v
}

fn mods<'a>(src: &'a str, n: Node) -> &'a str {
    kids(n).into_iter().find(|c| c.kind() == "modifiers").map_or("", |m| text(src, m))
}

fn has_word(s: &str, w: &str) -> bool {
    s.split(|c: char| !c.is_alphanumeric() && c != '@').any(|x| x == w)
}

fn type_params(src: &str, n: Node) -> Vec<String> {
    n.child_by_field_name("type_parameters")
        .map(|tp| kids(tp).into_iter().filter_map(|p| kids(p).first().map(|f| text(src, *f).to_string())).collect())
        .unwrap_or_default()
}

/// The declared parameter types of a method or constructor.
fn param_types(src: &str, m: Node) -> Vec<JType> {
    let Some(ps) = m.child_by_field_name("parameters") else { return vec![] };
    kids(ps).into_iter().map(|p| p.child_by_field_name("type").map(|t| Ctx::jtype_free(src, t)).unwrap_or_default()).collect()
}

/// A method that can `return null;` returns an `Option` here.
fn nullable_ret(src: &str, m: Node, ret: JType) -> JType {
    let Some(body) = m.child_by_field_name("body") else { return ret };
    if ret.is_unknown() || ret.name == "void" || ret.name == "Optional" || JavaMap::is_primitive(&ret.name) || !text(src, body).contains("return null") {
        return ret;
    }
    JType { name: "Optional".into(), args: vec![ret], dims: 0 }
}

/// Java types that are a function (`Function`, `Supplier`...): their Rust form is a `Box<dyn Fn>`.
pub fn is_fn_type(t: &JType) -> bool {
    t.dims == 0 && matches!(t.name.as_str(), "Function" | "BiFunction" | "Supplier" | "Consumer" | "BiConsumer" | "Predicate" | "BiPredicate" | "Runnable" | "UnaryOperator" | "BinaryOperator" | "Callable")
}

fn simple_of(s: &str) -> String {
    s.split('<').next().unwrap_or(s).rsplit('.').next().unwrap_or(s).trim().to_string()
}

#[allow(clippy::collapsible_if)]
fn pass1(p: &Parsed, decls: &[Decl], index: &mut Index, pkg_dirs: &HashSet<String>) {
    let src = &p.src;
    let stem = if pkg_dirs.contains(&format!("{}/{}", p.pkg_path.join("/"), p.stem)) { format!("{}_class", p.stem) } else { p.stem.clone() };
    let module = format!("crate::ported::{}{}{}", p.pkg_path.iter().map(|s| format!("{s}::")).collect::<String>(), "", stem);
    let jt = |n: Node| -> JType { Ctx::jtype_free(src, n) };
    for d in decls {
        let n = d.node;
        let kind = match n.kind() {
            "interface_declaration" => Kind::Interface,
            "enum_declaration" => Kind::Enum,
            "record_declaration" => Kind::Record,
            _ => Kind::Class,
        };
        let mut ci = ClassInfo {
            name: d.name.clone(),
            rust: d.rust.clone(),
            module: module.clone(),
            fqn: d.fqn.clone(),
            kind,
            superclass: n.child_by_field_name("superclass").and_then(|s| kids(s).first().map(|t| simple_of(text(src, *t)))),
            ifaces: vec![],
            super_idx: None,
            iface_idx: vec![],
            outer_idx: None,
            is_abstract: has_word(mods(src, n), "abstract"),
            ngen: type_params(src, n).len(),
            root_super: None,
            fields: HashMap::new(),
            methods: HashMap::new(),
            ctors: vec![],
            ctor_ptypes: vec![],
            variants: vec![],
        };
        for k in kids(n) {
            if matches!(k.kind(), "super_interfaces" | "extends_interfaces") {
                ci.ifaces.extend(text(src, k).trim_start_matches("implements").trim_start_matches("extends").split(',').map(simple_of).filter(|s| !s.is_empty()));
            }
        }
        if kind == Kind::Interface && ci.superclass.is_none() {
            // `interface A extends B` is parsed as extends_interfaces
        }
        for m in members(n) {
            match m.kind() {
                "enum_constant" => {
                    if let Some(nm) = m.child_by_field_name("name") {
                        ci.variants.push(text(src, nm).to_string());
                    }
                }
                "field_declaration" | "constant_declaration" => {
                    let md = mods(src, m);
                    let is_static = has_word(md, "static") || kind == Kind::Interface;
                    let is_final = has_word(md, "final") || kind == Kind::Interface;
                    let ty = jt(m.child_by_field_name("type").unwrap());
                    for dc in kids(m).into_iter().filter(|c| c.kind() == "variable_declarator") {
                        let nm = text(src, dc.child_by_field_name("name").unwrap()).to_string();
                        let konst = is_static
                            && is_final
                            && dc.child_by_field_name("value").is_some_and(|v| {
                                matches!(v.kind(), "decimal_integer_literal" | "hex_integer_literal" | "decimal_floating_point_literal" | "true" | "false" | "character_literal")
                            })
                            && ty.dims == 0;
                        ci.fields.insert(nm, FieldInfo { ty: ty.clone(), is_static, konst });
                    }
                }
                "method_declaration" => {
                    let nm = text(src, m.child_by_field_name("name").unwrap()).to_string();
                    let arity = m.child_by_field_name("parameters").map_or(0, |p| kids(p).len());
                    let mut ret = m.child_by_field_name("type").map(&jt).unwrap_or_default();
                    ret.dims += m.child_by_field_name("dimensions").map_or(0, |d| text(src, d).matches('[').count());
                    ret = nullable_ret(src, m, ret);
                    let ptypes = param_types(src, m);
                    let is_static = has_word(mods(src, m), "static");
                    let v = ci.methods.entry(nm.clone()).or_default();
                    let mut rust = rust_ident(&snake(&nm));
                    if !v.is_empty() {
                        rust = format!("{rust}_{arity}");
                        while v.iter().any(|o| o.rust == rust) {
                            rust.push('_');
                        }
                    }
                    v.push(MethodInfo { arity, ret, is_static, ptypes, rust });
                }
                "constructor_declaration" => {
                    let arity = m.child_by_field_name("parameters").map_or(0, |p| kids(p).len());
                    ci.ctor_ptypes.push(param_types(src, m));
                    let name = if ci.ctors.is_empty() { "new".to_string() } else { format!("new_{arity}") };
                    let mut name = name;
                    while ci.ctors.iter().any(|(_, o)| *o == name) {
                        name.push('_');
                    }
                    ci.ctors.push((arity, name));
                }
                _ => {}
            }
        }
        if kind == Kind::Record {
            if let Some(ps) = n.child_by_field_name("parameters") {
                let comps = kids(ps);
                for c in &comps {
                    let (Some(nmn), Some(tn)) = (c.child_by_field_name("name"), c.child_by_field_name("type")) else { continue };
                    let nm = text(src, nmn).to_string();
                    let ty = jt(tn);
                    ci.methods.entry(nm.clone()).or_default().push(MethodInfo { arity: 0, ret: ty.clone(), is_static: false, ptypes: vec![], rust: rust_ident(&snake(&nm)) });
                    ci.fields.insert(nm, FieldInfo { ty, is_static: false, konst: false });
                }
                if ci.ctors.iter().all(|(a, _)| *a != comps.len()) {
                    ci.ctors.insert(0, (comps.len(), "new".into()));
                }
            }
        }
        if ci.ctors.is_empty() && kind == Kind::Class {
            ci.ctors.push((0, "new".into()));
        }
        index.by_fqn.entry(ci.fqn.clone()).or_insert(index.classes.len());
        index.by_simple.entry(ci.name.clone()).or_default().push(index.classes.len());
        index.classes.push(ci);
    }
}

impl Ctx<'_> {
    /// Type extraction without a context (pass 1 has none yet).
    pub fn jtype_free(src: &str, n: Node) -> JType {
        let t = |x: Node| text(src, x);
        match n.kind() {
            "type_identifier" | "integral_type" | "floating_point_type" | "boolean_type" | "void_type" => JType::named(t(n)),
            "generic_type" => {
                let k = kids(n);
                let mut r = k.first().map(|f| Self::jtype_free(src, *f)).unwrap_or_default();
                if let Some(a) = k.iter().find(|c| c.kind() == "type_arguments") {
                    r.args = kids(*a).into_iter().map(|x| Self::jtype_free(src, x)).collect();
                }
                r
            }
            "scoped_type_identifier" => kids(n).last().map(|l| Self::jtype_free(src, *l)).unwrap_or_default(),
            "array_type" => {
                let mut r = n.child_by_field_name("element").map(|e| Self::jtype_free(src, e)).unwrap_or_default();
                r.dims += n.child_by_field_name("dimensions").map_or(1, |d| t(d).matches('[').count());
                r
            }
            "annotated_type" => kids(n).last().map(|l| Self::jtype_free(src, *l)).unwrap_or_default(),
            "wildcard" => JType::named("?"),
            _ => JType::default(),
        }
    }
}

/// The mod's own package root: the most common three-segment package prefix.
fn own_root(parsed: &[Parsed]) -> String {
    let mut n: HashMap<String, usize> = HashMap::new();
    for p in parsed.iter().filter(|p| !p.path.starts_with(PACKED)) {
        let seg: Vec<&str> = p.file.package.split('.').collect();
        *n.entry(seg[..seg.len().min(3)].join(".")).or_default() += 1;
    }
    n.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|x| x.0).unwrap_or_default()
}

/// Where `convert --decompile` puts the jars packed inside the mod (relative to `decompiled/`).
const PACKED: &str = "_jars/";

/// Imports that are part of the platform and say nothing about a third-party library.
const PLATFORM_ROOTS: &[&str] = &["net.minecraft.", "net.neoforged.", "net.minecraftforge.", "net.fabricmc.", "java.", "javax.", "com.mojang.", "org.slf4j.", "org.apache.", "com.google.", "it.unimi.", "io.netty.", "org.jetbrains.", "org.lwjgl.", "org.joml.", "com.electronwill.", "org.jspecify."];

/// Whether a field of this Rust type has a `Default` (the translated struct's `Default` builds from them).
fn default_ty(t: &str) -> bool {
    let type_param = t.len() <= 2 && t.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    !(type_param || t.starts_with("Box<") || t.starts_with("mod_api::") && t != "mod_api::Vec3" || t.starts_with("&"))
}

/// Whether translated code names the hook's `host` (comment lines do not count).
pub fn mentions_host(code: &str) -> bool {
    code.lines().filter(|l| !l.trim_start().starts_with("//")).any(|l| {
        l.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == "host")
    })
}

/// The `skip` route of a file: library and tutorial code, datagen, tests, compat modules for other mods.
/// `extra` are package prefixes from `translate-skip.txt`.
fn skip_reason(f: &FileCtx, own_root: &str, superclass: Option<&str>, ifaces: &[String], extra: &[String], other_loaders: &[&str]) -> Option<String> {
    let pkg = f.package.as_str();
    if let Some(x) = extra.iter().find(|x| pkg == x.as_str() || pkg.starts_with(&format!("{x}."))) {
        return Some(format!("listed in translate-skip.txt ({x})"));
    }
    // A multi-loader jar ships the other loader's entry classes too; they never run on this one.
    if let Some(r) = f.all_imports.iter().find_map(|i| other_loaders.iter().find(|r| i.starts_with(**r))) {
        return Some(format!("another loader's code ({}*)", r));
    }
    if let Some(s) = pkg.split('.').find(|s| crate::porting::shaded_segment(s)) {
        return Some(format!("shaded library (`{s}`: library code packed into the mod, not its logic)"));
    }
    let seg: Vec<&str> = pkg.split('.').collect();
    let has = |names: &[&str]| seg.iter().any(|s| names.contains(s));
    let imports = || f.all_imports.iter().chain(f.static_imports.iter().map(|(o, _)| o));
    // A Mixin's body is an injection into vanilla code: the mixin-porter routes it from PORTING.md's Mixin table
    // (hook, Part, host method), so a translated class would only be `todo!` scaffolding.
    if imports().any(|i| i.starts_with("org.spongepowered.asm.mixin.")) {
        return Some(MIXIN_REASON.into());
    }
    if has(&["ponder"]) || imports().any(|i| i.contains("SceneBuilder") || i.contains("SceneBuildingUtil") || i.contains("PonderStoryBoard")) {
        return Some("tutorial (Ponder scenes)".into());
    }
    if has(&["gametest", "gametests", "test", "tests"]) {
        return Some("game tests".into());
    }
    let sup_provider = superclass.into_iter().chain(ifaces.iter().map(|s| s.as_str())).any(|s| s.ends_with("Provider") || s.ends_with("DataGenerator"));
    let data_import = imports().any(|i| i.starts_with("net.minecraft.data.") || i.starts_with("net.neoforged.neoforge.common.data.") || i.contains("registrate.providers") || i.ends_with(".DataGenContext"));
    if has(&["datagen"]) || (data_import && (has(&["data"]) || sup_provider)) {
        return Some("datagen".into());
    }
    let foreign = |i: &str| !i.starts_with(own_root) && !PLATFORM_ROOTS.iter().any(|r| i.starts_with(r));
    if has(&["compat", "integration", "jei", "emi", "rei", "kubejs"]) && imports().any(|i| foreign(i)) {
        return Some("compat module for another mod".into());
    }
    None
}

/// Import roots of the loaders a crate was not converted from, read from the loader its `src/lib.rs` header names.
fn other_loader_roots(lib_rs: &str) -> &'static [&'static str] {
    let head = lib_rs.lines().next().unwrap_or("");
    if head.contains("(fabric)") {
        &["net.neoforged.", "net.minecraftforge."]
    } else if head.contains("(neoforge)") || head.contains("(forge)") {
        &["net.fabricmc."]
    } else {
        &[]
    }
}

/// The skip reason of Mixin classes.
const MIXIN_REASON: &str = "mixin: route with mixin-porter (PORTING.md lists each injection)";

/// A Java static field that is assigned: its value lives in a per-thread cell (`java_static` in the
/// prelude), created from `init` on first use. A primitive or `String` getter returns a copy; any other
/// type's returns the cell's `RefMut`, so `X().field = v` and `X().method()` change the one value.
fn is_value_type(rty: &str) -> bool {
    matches!(rty, "i8" | "i16" | "i32" | "i64" | "f32" | "f64" | "bool" | "char" | "String")
}

fn static_cell(rn: &str, rty: &str, init: &str) -> String {
    let value = is_value_type(rty);
    let cell = format!("{{ thread_local!(static C: JavaStatic<{rty}> = const {{ JavaStatic::new() }}); java_static(&C, || {init}) }}");
    if value {
        format!("    #[track_caller]\n    fn {rn}_cell() -> std::cell::RefMut<'static, {rty}> {cell}\n    #[track_caller]\n    pub fn {rn}() -> {rty} {{ Self::{rn}_cell().clone() }}\n    #[track_caller]\n    pub fn set_{rn}(v: {rty}) {{ *Self::{rn}_cell() = v; }}\n")
    } else {
        format!("    #[track_caller]\n    pub fn {rn}() -> std::cell::RefMut<'static, {rty}> {cell}\n    #[track_caller]\n    pub fn set_{rn}(v: {rty}) {{ *Self::{rn}() = v; }}\n")
    }
}

/// What kind of Horizon thing a class is, from its root superclass and interfaces.
fn route(ci: &ClassInfo, has_subscribe: bool, is_mixin: bool) -> &'static str {
    if is_mixin {
        return "mixin (see the mixin-porter role)";
    }
    let sup = ci.root_super.clone().or(ci.superclass.clone()).unwrap_or_default();
    let all: Vec<&str> = std::iter::once(sup.as_str()).chain(ci.ifaces.iter().map(|s| s.as_str())).collect();
    let any = |f: &dyn Fn(&str) -> bool| all.iter().any(|s| f(s));
    if has_subscribe {
        "event listener (hooks)"
    } else if any(&|s| s.ends_with("BlockEntity")) {
        "block entity part"
    } else if any(&|s| s.ends_with("Renderer") || s.ends_with("Screen") || s.ends_with("Layer") || s.ends_with("Model") || s.contains("Gui")) {
        "client renderer / screen"
    } else if any(&|s| s.ends_with("Block") || s == "EntityBlock") {
        "block part"
    } else if any(&|s| s.ends_with("Item") || s == "ItemLike") {
        "item part"
    } else if any(&|s| s.ends_with("Menu") || s.ends_with("Container")) {
        "menu part"
    } else if any(&|s| s.ends_with("Entity") || matches!(s, "Mob" | "Monster" | "Animal" | "PathfinderMob")) {
        "entity part"
    } else if ci.kind == Kind::Enum || ci.kind == Kind::Record {
        "data (plain Rust)"
    } else if ci.kind == Kind::Interface {
        "trait (plain Rust)"
    } else if sup.is_empty() {
        "plain logic (plain Rust)"
    } else {
        "unknown (extends an unmapped class)"
    }
}

fn family_path(route: &str) -> Option<&'static str> {
    Some(match route {
        "block part" => "net/minecraft/world/level/block/Block",
        "block entity part" => "net/minecraft/world/level/block/entity/BlockEntity",
        "item part" => "net/minecraft/world/item/Item",
        "menu part" => "net/minecraft/world/inventory/Menu",
        "entity part" => "net/minecraft/world/entity/Entity",
        _ => return None,
    })
}

/// The `//~ horizon` note above a method that overrides a vanilla method or listens to an event.
fn hook_note(route: &str, mname: &str, annotations: &str, first_param_type: &str) -> (Option<String>, Option<String>, Vec<String>) {
    use crate::extras::{Answer, override_answer};
    if annotations.contains("SubscribeEvent") || annotations.contains("EventBusSubscriber") && !first_param_type.is_empty() {
        let e = first_param_type;
        let short = e.rsplit('.').next().unwrap_or(e);
        let hit = crate::hooks::all().find(|h| h.neoforge.split(',').any(|n| n == e || n.ends_with(&format!(".{e}")) || n == short || n.ends_with(&format!(".{short}"))));
        return match hit {
            Some(h) => (Some(format!("hook `{}` ({}): {}", h.name, h.side, h.signature)), None, vec![h.name.to_string()]),
            None => match crate::hooks::neoforge_event(e) {
                Some(h) => {
                    let sig = crate::hooks::get(&h).map_or(String::new(), |k| format!(" ({}): {}", k.side, k.signature));
                    (Some(format!("hook `{h}`{sig}")), None, vec![h])
                }
                None => (None, Some(format!("event:{e}")), vec![]),
            },
        };
    }
    if let Some(p) = family_path(route) {
        match override_answer(p, mname) {
            Answer::Hook(names) => {
                let sigs: Vec<String> = names.iter().map(|n| crate::hooks::get(n).map_or(n.to_string(), |h| format!("{} `{}`", h.owner, h.signature))).collect();
                return (Some(format!("hook {}", sigs.join(" + "))), None, names.iter().map(|n| n.to_string()).collect());
            }
            Answer::Data(s) => return (Some(format!("data: {s}")), None, vec![]),
            Answer::None(_) => {}
        }
    }
    (None, None, vec![])
}

/// A translated override or event listener, to be shown in the hook stub it answers (`src/lib.rs`).
#[derive(Default, Clone)]
pub struct Candidate {
    pub hook: String,
    pub class: String,
    pub method: String,
    /// The translated method (with its `//~ java:` lines still in; they are dropped when it is placed).
    pub code: String,
    pub stmts: usize,
    pub stmts_ok: usize,
}

#[derive(Default)]
pub struct ClassReport {
    pub candidates: Vec<Candidate>,
    /// The module file, and how many statements `--check` quarantined in it.
    pub file: String,
    pub quarantined: usize,
    pub fqn: String,
    pub route: String,
    pub package: String,
    pub methods: usize,
    pub mech_methods: usize,
    pub stats: Stats,
    pub unmapped_events: Vec<String>,
}

pub struct Summary {
    pub classes: usize,
    pub methods: usize,
    pub mech_methods: usize,
    pub stats: Stats,
    pub files: usize,
    pub parse_errors: usize,
    /// Classes left out by a `skip` route, and the `todo!`s their translation would have held.
    pub skipped: usize,
    pub skipped_todos: usize,
    /// `--check`: what `cargo check --features ported` said and what was quarantined.
    pub check: Option<check::CheckReport>,
    /// Translated overrides and listeners put into `src/lib.rs`'s stubs, and those without a stub there.
    pub candidates_placed: usize,
    pub candidates_unplaced: usize,
    /// `src/ported/` cut down to `kept` for a low mechanical share (`Opts::drop_when_low`).
    pub dropped_low: bool,
    /// The classes such a cut kept: they translate with no `todo!` and use only kept classes.
    pub kept: Vec<String>,
}

fn walk_java(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut v: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            walk_java(&p, out);
        } else if p.extension().is_some_and(|e| e == "java") {
            out.push(p);
        }
    }
}

fn alias_ok(n: &str) -> bool {
    !n.is_empty() && n != "JavaType" && n != "Self"
}

/// Translates every decompiled class of the crate at `dir`. Runs on a big stack: decompiled code
/// has deep expression chains and the translation recurses on them.
pub fn run(dir: &Path, force: bool, extra_maps: &[PathBuf]) -> Result<Summary, String> {
    run_with(dir, &Opts { force, ..Default::default() }, extra_maps)
}

#[derive(Default, Clone)]
pub struct Opts {
    pub force: bool,
    /// Translate the classes the `skip` routes would leave out.
    pub include_skipped: bool,
    /// Run `cargo check --features ported` and quarantine what does not type-check (see `check.rs`).
    pub check: bool,
    /// `convert --translate`: keep only the classes that translate fully when under half the methods translate mechanically (see `LOW_SHARE`).
    pub drop_when_low: bool,
}

/// Under this share of methods translated with no `todo!`, ports rewrote most of the code anyway (batch L: 18-46%), so
/// `convert --translate` keeps only the classes that translate fully (`fully_translated`); TRANSLATION.md and the candidates stay.
pub const LOW_SHARE: f64 = 0.5;

pub fn run_with(dir: &Path, opts: &Opts, extra_maps: &[PathBuf]) -> Result<Summary, String> {
    let (d, m, o) = (dir.to_path_buf(), extra_maps.to_vec(), opts.clone());
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run_inner(&d, &o, &m))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "translate panicked".to_string())?
}

/// The classes that stand on their own in the translation: no `todo!` in their code (an abstract method's placeholder body
/// is none) and every translated class they use is one of them too.
fn fully_translated(emitted: &BTreeMap<usize, Emitted>) -> BTreeSet<usize> {
    let whole = |code: &str| !code.replace("todo!(\"abstract or native method\")", "").contains("todo!(");
    let mut keep: BTreeSet<usize> = emitted.iter().filter(|(_, e)| whole(&e.0)).map(|(i, _)| *i).collect();
    loop {
        let next: BTreeSet<usize> = keep.iter().copied().filter(|i| emitted[i].2.iter().all(|u| keep.contains(u))).collect();
        if next.len() == keep.len() {
            return keep;
        }
        keep = next;
    }
}

#[allow(clippy::too_many_lines)]
fn run_inner(dir: &Path, opts: &Opts, extra_maps: &[PathBuf]) -> Result<Summary, String> {
    let force = opts.force;
    let dec = dir.join("decompiled");
    if !dec.is_dir() {
        return Err(format!("{}: no decompiled/ folder (run convert with --decompile first)", dir.display()));
    }
    let out = dir.join("src/ported");
    if out.exists() {
        if !force {
            return Err(format!("{} exists: your edits live there; pass --force to move it to src/ported.orig-N and translate again", out.display()));
        }
        for n in 1.. {
            let o = dir.join(format!("src/ported.orig-{n}"));
            if !o.exists() {
                fs::rename(&out, &o).map_err(|e| e.to_string())?;
                break;
            }
        }
    }
    // Even when every class is skipped, the module files below are written into it.
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut maps = vec![];
    for p in extra_maps.iter().cloned().chain([dir.join("java-map.tsv")]) {
        if let Ok(t) = fs::read_to_string(&p) {
            maps.push(t);
        }
    }
    let mut map = JavaMap::load(&maps);
    if let Ok(t) = fs::read_to_string(dir.join("java-map.unverified.tsv")) {
        map.add_hints(&t);
    }
    let mut files = vec![];
    walk_java(&dec, &mut files);
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_java::LANGUAGE.into()).map_err(|e| e.to_string())?;
    let mut parsed: Vec<Parsed> = vec![];
    let mut parse_errors = 0;
    let mut seen_fqn = HashSet::new();
    for f in &files {
        let src = String::from_utf8_lossy(&fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?).into_owned();
        let Some(tree) = parser.parse(&src, None) else { continue };
        if tree.root_node().has_error() {
            parse_errors += 1;
        }
        let mut fc = FileCtx::default();
        for c in kids(tree.root_node()) {
            match c.kind() {
                "package_declaration" => fc.package = kids(c).first().map(|x| text(&src, *x).to_string()).unwrap_or_default(),
                "import_declaration" => {
                    let t = text(&src, c);
                    let name = kids(c).first().map(|x| text(&src, *x).to_string()).unwrap_or_default();
                    fc.all_imports.push(name.clone());
                    if t.contains("static ") {
                        // `import static a.B.NAME;` (member) or `import static a.B.*;` (all members)
                        if t.trim_end_matches(';').ends_with('*') {
                            fc.static_imports.push((name, None));
                        } else if let Some((o, m)) = name.rsplit_once('.') {
                            fc.static_imports.push((o.to_string(), Some(m.to_string())));
                        }
                        continue;
                    }
                    if t.trim_end_matches(';').ends_with('*') {
                        fc.wildcards.push(name);
                    } else if let Some(s) = name.rsplit('.').next() {
                        fc.imports.insert(s.to_string(), name.clone());
                    }
                }
                _ => {}
            }
        }
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        // the first declaration of a name wins (a library nested twice)
        let key = format!("{}.{stem}", fc.package);
        if !seen_fqn.insert(key) {
            continue;
        }
        let pkg_path: Vec<String> = fc.package.split('.').filter(|s| !s.is_empty()).map(|s| rust_ident(&s.to_lowercase().replace('-', "_"))).collect();
        parsed.push(Parsed { src, tree, file: fc, path: f.strip_prefix(&dec).unwrap_or(f).to_string_lossy().replace('\\', "/"), stem: rust_ident(&snake(&stem)), pkg_path });
    }
    // package directories, so a class module never shares a name with a package directory
    let mut pkg_dirs = HashSet::new();
    for p in &parsed {
        for i in 1..=p.pkg_path.len() {
            pkg_dirs.insert(p.pkg_path[..i].join("/"));
        }
    }
    let mut index = Index::default();
    let mut all_decls: Vec<Vec<Decl>> = vec![];
    for p in &parsed {
        let mut decls = vec![];
        collect_decls(&p.src, &p.file.package, None, p.tree.root_node(), &mut decls);
        pass1(p, &decls, &mut index, &pkg_dirs);
        all_decls.push(decls);
    }
    // file-local names, then supertypes
    let mut first = vec![];
    let mut n = 0;
    for decls in &all_decls {
        first.push(n);
        n += decls.len();
    }
    // `index.classes` has one entry per declaration in order, except duplicates share by_fqn only
    for (pi, decls) in all_decls.iter().enumerate() {
        let _ = &parsed[pi];
        let _ = decls;
    }
    let mut locals: Vec<HashMap<String, usize>> = vec![];
    for (pi, decls) in all_decls.iter().enumerate() {
        let mut m = HashMap::new();
        for (k, d) in decls.iter().enumerate() {
            m.entry(d.name.clone()).or_insert(first[pi] + k);
        }
        locals.push(m);
    }
    for (pi, p) in parsed.iter().enumerate() {
        *p.file.local.borrow_mut() = std::mem::take(&mut locals[pi]);
    }
    for (pi, decls) in all_decls.iter().enumerate() {
        for (k, _) in decls.iter().enumerate() {
            let i = first[pi] + k;
            let sup = index.classes[i].superclass.clone();
            let sidx = sup.as_ref().and_then(|s| index.resolve(s, &parsed[pi].file));
            index.classes[i].super_idx = sidx.filter(|s| *s != i);
            let ifs: Vec<usize> = index.classes[i].ifaces.clone().iter().filter_map(|s| index.resolve(s, &parsed[pi].file)).filter(|j| *j != i).collect();
            index.classes[i].iface_idx = ifs;
            let outer = index.classes[i].fqn.rsplit_once('.').and_then(|(o, _)| index.by_fqn.get(o).copied());
            index.classes[i].outer_idx = outer.filter(|o| *o != i);
        }
    }
    for i in 0..index.classes.len() {
        let mut c = i;
        let mut root = index.classes[i].superclass.clone();
        for _ in 0..32 {
            match index.classes[c].super_idx {
                Some(s) => {
                    root = index.classes[s].superclass.clone();
                    c = s;
                }
                None => break,
            }
        }
        index.classes[i].root_super = if index.classes[i].super_idx.is_some() || root.is_some() { root } else { None };
    }

    for p in &parsed {
        for (ev, h, l) in crate::hooks::registrations(&p.src) {
            if let Some((c, m)) = l {
                let c = if c == "this" { p.stem.clone() } else { c };
                index.listener_refs.entry((c, m)).or_default().push((ev, h));
            }
        }
    }

    // ---- skip routes: library, tutorial, datagen and compat classes are not translated by default
    let own_root = own_root(&parsed);
    let skip_extra: Vec<String> = fs::read_to_string(dir.join("translate-skip.txt")).map(|t| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()).unwrap_or_default();
    let other_loaders = other_loader_roots(&fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default());
    let mut reasons: Vec<Option<String>> = vec![None; index.classes.len()];
    for (pi, decls) in all_decls.iter().enumerate() {
        if decls.is_empty() {
            continue;
        }
        let c0 = &index.classes[first[pi]];
        let r = if parsed[pi].path.starts_with(PACKED) {
            Some("packed jar (`decompiled/_jars/`: a library or bundled mod, ported on its own)".to_owned())
        } else {
            skip_reason(&parsed[pi].file, &own_root, c0.superclass.as_deref(), &c0.ifaces, &skip_extra, other_loaders)
        };
        for k in 0..decls.len() {
            reasons[first[pi] + k] = r.clone();
        }
    }
    let mut skipped_list: Vec<(String, String, usize)> = vec![];
    for (pi, decls) in all_decls.iter().enumerate() {
        let Some(reason) = decls.first().and_then(|_| reasons[first[pi]].clone()) else { continue };
        let mut todos = 0;
        for (k, d) in decls.iter().enumerate() {
            let (_, rep, _, _) = emit_class(&map, &index, &parsed[pi].file, &parsed[pi].src, &index.classes[first[pi] + k], d);
            todos += rep.stats.todo_total();
        }
        skipped_list.push((index.classes[first[pi]].fqn.clone(), reason, todos));
    }
    if !opts.include_skipped {
        index.skip = reasons;
        // a skipped class is no supertype, no enclosing type
        let gone: Vec<bool> = index.skip.iter().map(|s| s.is_some()).collect();
        for c in index.classes.iter_mut() {
            c.super_idx = c.super_idx.filter(|s| !gone[*s]);
            c.iface_idx.retain(|s| !gone[*s]);
            c.outer_idx = c.outer_idx.filter(|s| !gone[*s]);
        }
    }

    // ---- pass 1b: which methods need the hook's `host` (they use it, or call one that does); the
    // fixpoint is by (name, arity), so an override and its interface method agree.
    for (pi, decls) in all_decls.iter().enumerate() {
        if decls.is_empty() || index.skip.get(first[pi]).is_some_and(|s| s.is_some()) {
            continue;
        }
        for (k, d) in decls.iter().enumerate() {
            let _ = emit_class(&map, &index, &parsed[pi].file, &parsed[pi].src, &index.classes[first[pi] + k], d);
        }
    }
    let graph = index.host_graph.take();
    let mut need: HashSet<(String, usize)> = graph.iter().filter(|e| e.1).map(|e| e.0.clone()).collect();
    loop {
        let mut changed = false;
        for (key, _, callees) in &graph {
            if !need.contains(key) && callees.iter().any(|c| need.contains(c)) {
                need.insert(key.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    index.host_methods = need;

    // ---- pass 2: emit
    let mut summary = Summary { classes: 0, methods: 0, mech_methods: 0, stats: Stats::default(), files: 0, parse_errors, skipped: 0, skipped_todos: 0, check: None, candidates_placed: 0, candidates_unplaced: 0, dropped_low: false, kept: vec![] };
    if !opts.include_skipped {
        summary.skipped = skipped_list.len();
        summary.skipped_todos = skipped_list.iter().map(|s| s.2).sum();
    }
    let mut reports: Vec<ClassReport> = vec![];
    let mut ext_all: BTreeSet<String> = BTreeSet::new();
    let mut tree_dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Puzzles Lib config classes get their forgeconfigapiport spec beside the translation (live when the crate depends on it).
    let config_kinds: HashMap<String, String> = parsed.iter().flat_map(|p| puzzles::holder_kinds(&p.src)).collect();
    let fcap = fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|t| t.contains("forgeconfigapiport"));
    let mut emitted: BTreeMap<usize, Emitted> = BTreeMap::new();
    for (pi, p) in parsed.iter().enumerate() {
        let decls = &all_decls[pi];
        if decls.is_empty() || index.skip.get(first[pi]).is_some_and(|s| s.is_some()) {
            continue;
        }
        for (k, d) in decls.iter().enumerate() {
            let e = emit_class(&map, &index, &p.file, &p.src, &index.classes[first[pi] + k], d);
            summary.classes += 1;
            summary.methods += e.1.methods;
            summary.mech_methods += e.1.mech_methods;
            summary.stats.merge(&e.1.stats);
            emitted.insert(first[pi] + k, e);
        }
    }
    let low = opts.drop_when_low && (summary.mech_methods as f64) < LOW_SHARE * summary.methods as f64;
    let keep = if low { fully_translated(&emitted) } else { emitted.keys().copied().collect() };
    if low {
        summary.kept = keep.iter().map(|i| index.classes[*i].fqn.clone()).collect();
    }
    for (pi, p) in parsed.iter().enumerate() {
        let mut body = String::new();
        let mut used: BTreeSet<usize> = BTreeSet::new();
        let first_report = reports.len();
        let own = first[pi]..first[pi] + all_decls[pi].len();
        for i in own.clone() {
            let Some((code, rep, u, e)) = emitted.remove(&i) else { continue };
            if keep.contains(&i) {
                body.push_str(&code);
                body.push('\n');
                used.extend(u);
                ext_all.extend(e);
            }
            reports.push(ClassReport { package: p.file.package.clone(), ..rep });
        }
        if !own.clone().any(|i| keep.contains(&i)) {
            continue;
        }
        let this_module = index.classes[first[pi]].module.clone();
        let mut uses = String::from("use crate::ported::prelude::*;\n");
        let mut names = HashSet::new();
        // a call on a value of a used class needs the traits it implements in scope
        let with_traits: BTreeSet<usize> = used.iter().flat_map(|&i| std::iter::once(i).chain(index.iface_closure(i, true))).collect();
        for i in with_traits {
            let c = &index.classes[i];
            if c.module == this_module || !names.insert(c.rust.clone()) {
                continue;
            }
            uses.push_str(&format!("use {}::{};\n", c.module, c.rust));
            if c.kind == Kind::Interface {
                uses.push_str(&format!("use {}::{}Statics;\n", c.module, c.rust));
            }
        }
        let simple = p.path.rsplit(['/', '\\']).next().unwrap_or(&p.path).trim_end_matches(".java");
        if keep.contains(&first[pi])
            && let Some(spec) = puzzles::spec(&p.src, simple, config_kinds.get(simple).map(String::as_str), fcap)
        {
            body.push('\n');
            body.push_str(&spec);
        }
        let rel = this_module.trim_start_matches("crate::ported::").replace("::", "/");
        let path = out.join(format!("{rel}.rs"));
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let header = format!("//! Translated from `{}` by horizon-mod-porter translate. Starting point: fix the `todo!`s, move code into the hooks it names.\n\n", p.path);
        fs::write(&path, format!("{header}{uses}\n{body}")).map_err(|e| format!("{}: {e}", path.display()))?;
        for r in &mut reports[first_report..] {
            r.file = path.to_string_lossy().into_owned();
        }
        summary.files += 1;
        let parts: Vec<&str> = rel.split('/').collect();
        let mut prefix = String::new();
        for (i, part) in parts.iter().enumerate() {
            tree_dirs.entry(prefix.clone()).or_default().insert(part.to_string());
            if i + 1 < parts.len() {
                prefix = if prefix.is_empty() { part.to_string() } else { format!("{prefix}/{part}") };
            }
        }
    }
    for (d, children) in &tree_dirs {
        let mut s = String::new();
        for c in children {
            s.push_str(&format!("pub mod {c};\n"));
        }
        if d.is_empty() {
            let s = format!("//! The pre-translation of the decompiled Java (feature `ported`). Generated; edit it freely.\n#![allow(warnings, clippy::all)]\npub mod prelude;\npub mod types;\n{s}");
            fs::write(out.join("mod.rs"), s).map_err(|e| e.to_string())?;
        } else {
            fs::write(out.join(d).join("mod.rs"), s).map_err(|e| e.to_string())?;
        }
    }
    let mut types = String::from("//! Placeholders for Java types with no Horizon form yet (map them in docs/porting/java-map.tsv and regenerate, or replace by hand).\nuse super::prelude::JavaType;\n");
    for e in &ext_all {
        if alias_ok(e) {
            types.push_str(&format!("pub type {} = JavaType;\n", map::alias_name(e)));
        }
    }
    fs::write(out.join("types.rs"), types).map_err(|e| e.to_string())?;
    fs::write(
        out.join("prelude.rs"),
        include_str!("prelude.rs.in"),
    )
    .map_err(|e| e.to_string())?;
    wire(dir)?;
    (summary.candidates_placed, summary.candidates_unplaced) = place_candidates(dir, &reports)?;
    if opts.check {
        let c = check::run(dir).inspect_err(|_| {
            let _ = unwire(dir);
        })?;
        // `--check` turned statements into `todo!("quarantined: ...")`: count them per class.
        for r in &mut reports {
            r.quarantined = fs::read_to_string(&r.file).map_or(0, |t| t.matches("todo!(\"quarantined").count());
        }
        if c.remaining > 0 {
            // a translation that still does not type-check is no starting point: the crate gets none
            unwire(dir)?;
        }
        summary.check = Some(c);
    }
    if low && summary.check.as_ref().is_none_or(|c| c.remaining == 0) {
        if summary.kept.is_empty() {
            drop_translation(dir)?;
        }
        summary.dropped_low = true;
        let porting = dir.join("PORTING.md");
        if let Ok(t) = fs::read_to_string(&porting) {
            let note = format!("\n## Pre-translation left out\n\nOnly {} of the methods translated with no `todo!`, so {}: port the rest from `decompiled/` and the candidates in `src/lib.rs` (TRANSLATION.md has the numbers; `horizon-mod-porter translate --force` brings the whole translation back).\n", pct(summary.mech_methods, summary.methods), low_cut(&summary.kept));
            let _ = fs::write(&porting, format!("{}{note}", t.split("\n## Pre-translation left out\n").next().unwrap_or(&t)));
        }
    }
    fs::write(dir.join("TRANSLATION.md"), report_md(&summary, &reports, &map, &skipped_list, opts.include_skipped, crate::porting::java_measure(&dec))).map_err(|e| e.to_string())?;
    Ok(summary)
}

/// What a low mechanical share left of `src/ported/`, for PORTING.md and TRANSLATION.md.
fn low_cut(kept: &[String]) -> String {
    if kept.is_empty() {
        return "`src/ported/` (with `mod ported;` and the `ported` feature) was left out".to_owned();
    }
    format!(
        "`src/ported/` holds only the {} classes that translate fully (no `todo!`, using only classes kept too; start from them, feature `ported`): {}. The other classes were left out",
        kept.len(),
        kept.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ")
    )
}

const CAND_BEGIN: &str = "//~ >>> translated candidate";
const CAND_END: &str = "//~ <<< end candidate";

/// `lib` without the candidate blocks an earlier `translate` placed (they are rewritten each run).
fn strip_candidates(lib: &str) -> String {
    let (mut out, mut inside) = (String::new(), false);
    for l in lib.lines() {
        let t = l.trim_start();
        if t.starts_with(CAND_BEGIN) {
            inside = true;
        } else if inside && t.starts_with(CAND_END) {
            inside = false;
        } else if !inside {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

/// `line` with the Java text of each `todo!("java: <call>; horizon: <hint>")` left out: the call is
/// decompiled code and `src/lib.rs` is the mod's own source (the hint stays; the Java is in `out/`).
pub fn without_java_text(line: &str) -> String {
    const OPEN: &str = "todo!(\"java: ";
    let (mut out, mut rest) = (String::new(), line);
    while let Some(i) = rest.find(OPEN) {
        out.push_str(&rest[..i]);
        let body = &rest[i + OPEN.len()..];
        // the end of the string literal: the first quote that is not escaped
        let (mut end, mut esc) = (body.len(), false);
        for (k, c) in body.char_indices() {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                end = k;
                break;
            }
        }
        let hint = body[..end].split_once("; horizon: ").map_or("", |x| x.1);
        out.push_str(&format!("todo!(\"java call left out; horizon: {hint}\""));
        rest = &body[(end + 1).min(body.len())..];
    }
    out.push_str(rest);
    out
}

/// One candidate as a block of `//~ ` lines (the decompiled `//~ java:` lines are left out: this goes
/// into the mod's own source).
fn candidate_block(c: &Candidate, indent: &str) -> String {
    let mut o = format!(
        "{indent}{CAND_BEGIN} for `{}` from `{}::{}` (reuse estimate: {} of {} statements mechanical, {} need work). Derived from the decompiled Java: delete this block once ported, never publish it.\n",
        c.hook,
        c.class,
        c.method,
        c.stmts_ok,
        c.stmts,
        c.stmts - c.stmts_ok.min(c.stmts)
    );
    for l in c.code.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//~ java:") && !l.trim_start().starts_with("//~ horizon:")) {
        o.push_str(&format!("{indent}//~ {}\n", without_java_text(l)));
    }
    o.push_str(&format!("{indent}{CAND_END}\n"));
    o
}

/// Puts each translated override or listener into the commented stub of the hook it answers in
/// `src/lib.rs` (the place a worker edits); candidates whose hook has no stub there go to the end.
/// Returns (placed, unplaced).
fn place_candidates(dir: &Path, reports: &[ClassReport]) -> Result<(usize, usize), String> {
    let lib = dir.join("src/lib.rs");
    let Ok(text) = fs::read_to_string(&lib) else { return Ok((0, 0)) };
    let text = strip_candidates(&text);
    let mut cands: Vec<&Candidate> = reports.iter().flat_map(|r| &r.candidates).collect();
    cands.sort_by(|a, b| (&a.hook, &a.class, &a.method).cmp(&(&b.hook, &b.class, &b.method)));
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let (mut placed, mut loose) = (0, vec![]);
    for c in cands {
        let needle = [format!("fn {}(", c.hook), format!("fn {}<", c.hook)];
        let at = lines.iter().position(|l| l.trim_start().starts_with("//~ fn ") && needle.iter().any(|n| l.contains(n.as_str())));
        match at {
            Some(i) => {
                let indent = " ".repeat(lines[i].len() - lines[i].trim_start().len());
                let block: Vec<String> = candidate_block(c, &indent).lines().map(str::to_owned).collect();
                // after the stub's own comment lines and any candidate already placed there
                let mut k = i + 1;
                while lines.get(k).is_some_and(|l| l.trim_start().starts_with("//~")) {
                    k += 1;
                }
                lines.splice(k..k, block);
                placed += 1;
            }
            None => loose.push(c),
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    if !loose.is_empty() {
        out.push_str("\n// Translated overrides and listeners whose hook has no stub above: add the hook (`horizon-mod-porter api <name>`), then move the code.\n");
        for c in &loose {
            out.push_str(&candidate_block(c, ""));
        }
    }
    fs::write(&lib, out).map_err(|e| format!("{}: {e}", lib.display()))?;
    Ok((placed, loose.len()))
}

/// `convert --force` on a crate whose old `src/` (now `backup`) is the new output plus a translation (`src/ported/`, the
/// candidate blocks and `mod ported;` in `lib.rs`, the rest byte-identical): the translation is moved back into `src/`
/// (nothing of it is lost) and the backup removed. Whether it was.
pub fn adopt_translation(dir: &Path, backup: &Path) -> Result<bool, String> {
    let src = dir.join("src");
    if !backup.join("ported").is_dir() || src.join("ported").exists() {
        return Ok(false);
    }
    let old_lib = fs::read_to_string(backup.join("lib.rs")).unwrap_or_default();
    let bare = strip_candidates(&old_lib).replace("\n#[cfg(feature = \"ported\")]\nmod ported;\n", "");
    if bare.trim_end() != strip_candidates(&fs::read_to_string(src.join("lib.rs")).unwrap_or_default()).trim_end() {
        return Ok(false);
    }
    let rest = |root: &Path| {
        let mut files = vec![];
        let mut stack = vec![root.to_owned()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                let rel = p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                if rel == "ported" || rel == "lib.rs" {
                    continue;
                }
                if p.is_dir() { stack.push(p) } else { files.push((rel, fs::read(&p).unwrap_or_default())) }
            }
        }
        files.sort();
        files
    };
    if rest(backup) != rest(&src) {
        return Ok(false);
    }
    fs::rename(backup.join("ported"), src.join("ported")).map_err(|e| format!("{}: {e}", backup.display()))?;
    fs::write(src.join("lib.rs"), old_lib).map_err(|e| format!("{}: {e}", src.display()))?;
    wire(dir)?;
    fs::remove_dir_all(backup).map_err(|e| format!("{}: {e}", backup.display()))?;
    Ok(true)
}

/// `[features] ported = []` in Cargo.toml and `mod ported;` behind it in src/lib.rs.
fn wire(dir: &Path) -> Result<(), String> {
    let cargo = dir.join("Cargo.toml");
    let mut t = fs::read_to_string(&cargo).map_err(|e| format!("{}: {e}", cargo.display()))?;
    if !t.lines().any(|l| l.trim_start().starts_with("ported")) {
        if let Some(pos) = t.find("[features]") {
            let eol = t[pos..].find('\n').map_or(t.len(), |e| pos + e + 1);
            t.insert_str(eol, "ported = []\n");
        } else {
            let at = t.find("\n[workspace]").map_or(t.len(), |p| p + 1);
            t.insert_str(at, "\n[features]\n# the annotated pre-translation of the decompiled Java (src/ported/); enable it module by module\nported = []\n\n");
        }
        fs::write(&cargo, t).map_err(|e| e.to_string())?;
    }
    let lib = dir.join("src/lib.rs");
    let l = fs::read_to_string(&lib).map_err(|e| format!("{}: {e}", lib.display()))?;
    if !l.contains("mod ported;") {
        fs::write(&lib, format!("{l}\n#[cfg(feature = \"ported\")]\nmod ported;\n")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `translate --drop`: the translation out of the crate for good: `src/ported/`, `mod ported;` and the `ported` feature
/// (TRANSLATION.md and the candidate blocks in `src/lib.rs` stay). Whether there was one.
pub fn drop_translation(dir: &Path) -> Result<bool, String> {
    let had = dir.join("src/ported").exists();
    unwire(dir)?;
    let cargo = dir.join("Cargo.toml");
    let t = fs::read_to_string(&cargo).map_err(|e| format!("{}: {e}", cargo.display()))?;
    let mut lines: Vec<&str> = t.lines().filter(|l| !l.trim_start().starts_with("ported = ") && !l.contains("annotated pre-translation of the decompiled Java")).collect();
    // a `[features]` table left empty goes too
    if let Some(i) = lines.iter().position(|l| l.trim() == "[features]")
        && lines[i + 1..].iter().take_while(|l| !l.trim_start().starts_with('[')).all(|l| l.trim().is_empty())
    {
        lines.remove(i);
    }
    let mut new = lines.join("\n");
    while new.contains("\n\n\n") {
        new = new.replace("\n\n\n", "\n\n");
    }
    new.push('\n');
    let changed = new != t;
    if changed {
        fs::write(&cargo, new).map_err(|e| e.to_string())?;
    }
    Ok(had || changed)
}

/// Leaves the translation out of the crate: `src/ported/` and the `mod ported;` lines of `src/lib.rs`.
fn unwire(dir: &Path) -> Result<(), String> {
    let p = dir.join("src/ported");
    if p.exists() {
        fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let lib = dir.join("src/lib.rs");
    let l = fs::read_to_string(&lib).map_err(|e| format!("{}: {e}", lib.display()))?;
    let t = l.replace("\n#[cfg(feature = \"ported\")]\nmod ported;\n", "").replace("#[cfg(feature = \"ported\")]\nmod ported;\n", "");
    if t != l {
        fs::write(&lib, t).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn pct(a: usize, b: usize) -> String {
    if b == 0 { "n/a".into() } else { format!("{:.0}%", a as f64 * 100.0 / b as f64) }
}

fn report_md(s: &Summary, reps: &[ClassReport], map: &JavaMap, skipped: &[(String, String, usize)], included: bool, java: (usize, usize)) -> String {
    let mut o = String::from("# TRANSLATION.md\n\nGenerated by `horizon-mod-porter translate`. The Rust under `src/ported/` is an annotated pre-translation of `decompiled/` (feature `ported`).\nIt holds decompiled lines in its `//~ java:` comments: keep it in this folder, never publish it.\n\n");
    let mapped: usize = s.stats.mapped.values().sum();
    let todo = s.stats.todo_total();
    o.push_str("## Totals\n\n| | |\n|---|---|\n");
    o.push_str(&format!("| classes | {} |\n| files (modules) | {} |\n| methods with a body | {} |\n| methods translated mechanically (no `todo!`) | {} ({}) |\n", s.classes, s.files, s.methods, s.mech_methods, pct(s.mech_methods, s.methods)));
    o.push_str(&format!("| statements | {} |\n| statements translated mechanically | {} ({}) |\n| Java lines in those statements | {} (mechanical {}) |\n", s.stats.stmts, s.stats.stmts_ok, pct(s.stats.stmts_ok, s.stats.stmts), s.stats.lines, pct(s.stats.lines_ok, s.stats.lines)));
    o.push_str(&format!("| calls mapped through java-map.tsv ({} rows) | {mapped} |\n| `todo!` count | {todo} |\n| files with parse errors | {} |\n", map.rows, s.parse_errors));
    let (lane, why) = crate::porting::work_lane(java.0, java.1, Some(todo));
    o.push_str(&format!("| **lane by work** (triage) | `{lane}`: {why} |\n"));
    let quarantined: usize = reps.iter().map(|r| r.quarantined).sum();
    let reusable = s.stats.stmts_ok.saturating_sub(quarantined);
    o.push_str(&format!(
        "| **reuse estimate** (statements usable as they are, server-logic classes) | {reusable} of {} ({}): {} need work (`todo!`), {quarantined} quarantined by `--check` |\n| translated overrides and listeners placed as commented candidates in `src/lib.rs` | {} ({} without a stub there, at the end of the file) |\n\n",
        s.stats.stmts,
        pct(reusable, s.stats.stmts),
        s.stats.stmts - s.stats.stmts_ok.min(s.stats.stmts),
        s.candidates_placed,
        s.candidates_unplaced
    ));
    let ranked = |m: &BTreeMap<String, usize>, n: usize| {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        v.into_iter().take(n).map(|(k, c)| format!("| `{k}` | {c} |\n")).collect::<String>()
    };
    o.push_str("## Unmapped APIs by frequency (the gap list)\n\nEach is a `todo!` in the code. Add a row to `docs/porting/java-map.tsv` (or this crate's `java-map.tsv`) for the ones Horizon can answer and run `translate --force`; send the rest to `gap-reporter`.\n`?.name` is a call on a receiver whose type the translator could not tell; `instanceof`, `ident`, `*.new` are language constructs and constructors.\n\n| API | todo! count |\n|---|---|\n");
    o.push_str(&ranked(&s.stats.todo, 150));
    o.push_str("\n## Mapped calls by frequency\n\n| API | count |\n|---|---|\n");
    o.push_str(&ranked(&s.stats.mapped, 40));
    let mut routes: BTreeMap<String, usize> = BTreeMap::new();
    for r in reps {
        *routes.entry(r.route.clone()).or_default() += 1;
    }
    o.push_str("\n## Classes by Horizon route\n\n| route | classes |\n|---|---|\n");
    o.push_str(&ranked(&routes, 20));
    // per package
    let mut pk: BTreeMap<String, (usize, usize, Stats, usize)> = BTreeMap::new();
    for r in reps {
        let e = pk.entry(r.package.clone()).or_default();
        e.0 += 1;
        e.1 += r.methods;
        e.2.merge(&r.stats);
        e.3 += r.mech_methods;
    }
    o.push_str("\n## By package (the planner splits units here)\n\n| package | classes | methods | mechanical methods | statements ok | todo! | top unmapped |\n|---|---|---|---|---|---|---|\n");
    for (p, (c, m, st, mm)) in &pk {
        let mut top: Vec<_> = st.todo.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let top: Vec<String> = top.iter().take(3).map(|(k, v)| format!("`{k}` {v}")).collect();
        o.push_str(&format!("| `{p}` | {c} | {m} | {mm} | {} | {} | {} |\n", pct(st.stmts_ok, st.stmts), st.todo_total(), top.join(", ")));
    }
    if s.dropped_low {
        o.push_str(&format!("\n**Translation cut down:** only {} of the methods translated with no `todo!` (under {:.0}%), where ports rewrite most of the code anyway, so {}. The candidates in `src/lib.rs` and this report stay; `translate --force` brings the whole translation back.\n", pct(s.mech_methods, s.methods), LOW_SHARE * 100.0, low_cut(&s.kept)));
    }
    if let Some(c) = &s.check {
        o.push_str(&format!(
            "\n## Type-check (`--check`)\n\n`cargo check --features ported` reported {} errors on the translation itself. {} rounds of quarantining (a statement with an error becomes `todo!(\"quarantined: rustc ...\")`, a method with a signature error is commented out as `//~ quarantined`): {} statements and {} methods; errors left: {}.\nSearch `quarantined` in `src/ported/` for them; the `//~ java:` lines above each hold the original.\n\n",
            c.errors_before, c.rounds, c.quarantined_statements, c.quarantined_methods, c.remaining
        ));
        if c.remaining > 0 {
            o.push_str("**`src/ported/` was left out** (and the `mod ported;` line of `src/lib.rs`): errors were left after the last round. Port from `decompiled/`, or run `translate --force` without `--check` to get the unchecked translation back.\n\n");
        }
        if !c.by_code.is_empty() {
            o.push_str("| rustc error | count (first round) |\n|---|---|\n");
            let mut v: Vec<_> = c.by_code.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1));
            for (k, n) in v {
                o.push_str(&format!("| `{k}` | {n} |\n"));
            }
        }
    }
    if !skipped.is_empty() {
        let mut by: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
        for (fqn, reason, todos) in skipped {
            let pkg = fqn.rsplit_once('.').map_or("", |x| x.0).to_string();
            let e = by.entry((reason.clone(), pkg)).or_default();
            e.0 += 1;
            e.1 += todos;
        }
        let total: usize = skipped.iter().map(|s| s.2).sum();
        o.push_str(&format!(
            "\n## Skipped classes (route `skip`)\n\n{} classes are {} (library, tutorial, datagen, test and compat code): {} `todo!`s {}. Rules in `src/translate/mod.rs` (`skip_reason`); add package prefixes to `translate-skip.txt` in the crate; `translate --include-skipped` forces them in.\n\n| reason | package | classes | todo! (not emitted) |\n|---|---|---|---|\n",
            skipped.len(),
            if included { "translated anyway (`--include-skipped`)" } else { "not translated" },
            total,
            if included { "are in the totals above" } else { "are not in the totals above" }
        ));
        for ((reason, pkg), (c, t)) in &by {
            o.push_str(&format!("| {reason} | `{pkg}` | {c} | {t} |\n"));
        }
    }
    o.push_str("\n## By class\n\n`reuse estimate` = statements usable as they are / all statements: the rest hold a `todo!` (unmapped call) or were quarantined by `--check`.\n\n| class | route | methods | mechanical | statements ok | reuse estimate | mapped | todo! | top unmapped |\n|---|---|---|---|---|---|---|---|---|\n");
    let mut sorted: Vec<&ClassReport> = reps.iter().collect();
    sorted.sort_by(|a, b| a.fqn.cmp(&b.fqn));
    for r in sorted {
        let mut top: Vec<_> = r.stats.todo.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let mut top: Vec<String> = top.iter().take(3).map(|(k, v)| format!("`{k}` {v}")).collect();
        top.extend(r.unmapped_events.iter().map(|e| format!("`{e}`")));
        let reuse = format!(
            "{}/{}: {} todo, {} quarantined",
            r.stats.stmts_ok.saturating_sub(r.quarantined),
            r.stats.stmts,
            r.stats.stmts - r.stats.stmts_ok.min(r.stats.stmts),
            r.quarantined
        );
        o.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r.fqn,
            r.route,
            r.methods,
            r.mech_methods,
            pct(r.stats.stmts_ok, r.stats.stmts),
            reuse,
            r.stats.mapped.values().sum::<usize>(),
            r.stats.todo_total(),
            top.join(", ")
        ));
    }
    o
}

type Emitted = (String, ClassReport, BTreeSet<usize>, BTreeSet<String>);

fn emit_class(map: &JavaMap, index: &Index, file: &FileCtx, src: &str, ci: &ClassInfo, d: &Decl) -> Emitted {
    let n = d.node;
    let t = |x: Node| text(src, x);
    let mem = members(n);
    let has_subscribe = mem.iter().any(|m| mods(src, *m).contains("SubscribeEvent")) || mods(src, n).contains("EventBusSubscriber");
    let is_mixin = mods(src, n).contains("@Mixin");
    let rt = route(ci, has_subscribe, is_mixin);
    let tparams = type_params(src, n);
    let generics = if tparams.is_empty() { String::new() } else { format!("<{}>", tparams.join(", ")) };
    // impl and trait headers bound each parameter by `'static` (the `AsAny` supertrait needs it)
    let generics_b = if tparams.is_empty() { String::new() } else { format!("<{}>", tparams.iter().map(|p| format!("{p}: 'static")).collect::<Vec<_>>().join(", ")) };
    let mut stats = Stats::default();
    let mut used = BTreeSet::new();
    let mut ext = BTreeSet::new();
    let mut rep = ClassReport { fqn: ci.fqn.clone(), route: rt.to_string(), ..Default::default() };
    let mut fields = String::new();
    let mut statics = String::new();
    let mut inst = String::new();
    let mut finit = String::new();
    let mut traitbody = String::new();
    let is_iface = ci.kind == Kind::Interface;
    let cls_idx = index.class_idx(ci).unwrap_or(0);
    let mut edges_acc: Vec<(String, usize)> = vec![];
    let mut field_names: Vec<(String, String)> = vec![];
    let mut ctor_i = 0usize;
    let mut overload_seen: HashMap<String, usize> = HashMap::new();
    let mut trait_impls: BTreeMap<usize, String> = BTreeMap::new();
    let client_side = rt == "client renderer / screen" || file.all_imports.iter().any(|i| i.starts_with("net.minecraft.client"));
    let host_ty = if client_side { "&mut dyn mod_api::ClientHost" } else { "&mut dyn mod_api::ServerHost" };
    let has_finit = mem.iter().any(|m| {
        !is_iface && matches!(m.kind(), "field_declaration" | "constant_declaration") && !has_word(mods(src, *m), "static") && kids(*m).iter().any(|d| d.kind() == "variable_declarator" && d.child_by_field_name("value").is_some())
    });

    // a context for one body
    macro_rules! with_ctx {
        ($is_static:expr, $in_ctor:expr, |$c:ident| $body:expr) => {{
            let mut $c = Ctx::new(src, map, index, file, ci);
            $c.is_static = $is_static;
            $c.in_ctor = $in_ctor;
            let r = $body;
            used.extend($c.used.borrow().iter().copied());
            ext.extend($c.ext.borrow().iter().cloned());
            edges_acc.extend($c.host_edges.borrow().iter().cloned());
            (r, $c.stats.clone())
        }};
    }

    let params_of = |c: &mut Ctx, ps: Option<Node>| -> String {
        let mut v = vec![];
        if let Some(ps) = ps {
            for p in kids(ps) {
                let nm = p.child_by_field_name("name").or_else(|| kids(p).into_iter().find(|k| k.kind() == "variable_declarator").and_then(|k| k.child_by_field_name("name")));
                let Some(nm) = nm else { continue };
                let mut ty = p.child_by_field_name("type").map(|x| c.jtype(x)).unwrap_or_default();
                if p.kind() == "spread_parameter" {
                    ty = c.jtype(kids(p)[0]);
                    ty.dims += 1;
                }
                ty.dims += p.child_by_field_name("dimensions").map_or(0, |d| t(d).matches('[').count());
                v.push(format!("mut {}: {}", rust_ident(&snake(t(nm))), c.rt(&ty)));
                c.declare(t(nm), ty);
            }
        }
        v.join(", ")
    };

    for m in &mem {
        let md = mods(src, *m);
        let is_static = has_word(md, "static");
        match m.kind() {
            "field_declaration" | "constant_declaration" => {
                let ty = Ctx::jtype_free(src, m.child_by_field_name("type").unwrap());
                for dc in kids(*m).into_iter().filter(|c| c.kind() == "variable_declarator") {
                    let nm = t(dc.child_by_field_name("name").unwrap());
                    let fi = ci.fields.get(nm).unwrap();
                    let (rty, _) = with_ctx!(true, false, |c| c.rt(&fi.ty));
                    ext.extend(std::iter::empty());
                    if fi.is_static {
                        let rn = expr::name_const(nm, false);
                        match (dc.child_by_field_name("value"), fi.konst) {
                            (Some(v), true) => {
                                let (e, st) = with_ctx!(true, false, |c| c.expr(v).code);
                                stats.merge(&st);
                                statics.push_str(&format!("    //~ java: {}\n    pub const {rn}: {rty} = {e};\n", t(dc).lines().next().unwrap_or("")));
                            }
                            (Some(v), false) => {
                                let (e, st) = with_ctx!(true, false, |c| c.expr(v).code);
                                let ok = st.todo_total() == 0;
                                stats.stmts += 1;
                                stats.lines += t(dc).lines().count();
                                if ok {
                                    stats.stmts_ok += 1;
                                    stats.lines_ok += t(dc).lines().count();
                                }
                                stats.merge(&Stats { mapped: st.mapped, todo: st.todo, ..Default::default() });
                                let java: String = t(dc).lines().map(|l| format!("    //~ java: {}\n", l.trim())).collect();
                                statics.push_str(&java);
                                let collection = ["Vec<", "std::collections::"].iter().any(|p| rty.starts_with(p));
                                if has_word(md, "final") && !collection {
                                    // never assigned again (a constant, a codec, a default): a plain getter gives the same value;
                                    // shortcut: a final static whose object is changed through it (not a collection) is a fresh value per read
                                    statics.push_str(&format!("    pub fn {rn}() -> {rty} {{ {e} }}\n"));
                                } else {
                                    statics.push_str(&static_cell(&rn, &rty, &e));
                                }
                            }
                            (None, _) => statics.push_str(&static_cell(&rn, &rty, "Default::default()")),
                        }
                    } else {
                        fields.push_str(&format!("    pub {}: {rty},\n", rust_ident(&snake(nm))));
                        field_names.push((rust_ident(&snake(nm)), rty.clone()));
                        if let Some(v) = dc.child_by_field_name("value") {
                            let (e, st) = with_ctx!(false, true, |c| c.expr(v).code);
                            stats.stmts += 1;
                            stats.lines += 1;
                            if st.todo_total() == 0 {
                                stats.stmts_ok += 1;
                                stats.lines_ok += 1;
                            }
                            stats.merge(&Stats { mapped: st.mapped, todo: st.todo, ..Default::default() });
                            finit.push_str(&format!("        //~ java: {}\n        this.{} = {e};\n", t(dc).lines().next().unwrap_or("").trim(), rust_ident(&snake(nm))));
                        }
                    }
                    let _ = &ty;
                }
            }
            "constructor_declaration" if ci.kind == Kind::Enum => {} // the constants' arguments became accessors
            "method_declaration" | "constructor_declaration" | "compact_constructor_declaration" => {
                let is_ctor = m.kind() != "method_declaration";
                let name_node = m.child_by_field_name("name").unwrap();
                let jname = t(name_node);
                let nparams = m.child_by_field_name("parameters").map_or(0, |p| kids(p).len());
                let body = m.child_by_field_name("body");
                let st_method = is_static || (is_iface && body.is_some() && is_static);
                // constructors of equal arity get the names pass 1 gave them, in declaration order
                let ctor_name_here = if is_ctor && ci.kind == Kind::Class {
                    ctor_i += 1;
                    ci.ctors.get(ctor_i - 1).map(|c| c.1.clone())
                } else {
                    None
                };
                let e0 = edges_acc.len();
                let ((s, miss, hnames), mst) = with_ctx!(st_method, is_ctor, |c| {
                    c.erased.extend(type_params(src, *m));
                    c.takes_host = !is_ctor && index.host_methods.contains(&(jname.to_string(), nparams));
                    let ps = params_of(&mut c, m.child_by_field_name("parameters"));
                    let ps = match (c.takes_host, ps.is_empty()) {
                        (false, _) => ps,
                        (true, true) => format!("host: {host_ty}"),
                        (true, false) => format!("host: {host_ty}, {ps}"),
                    };
                    let mg = String::new();
                    let rust_name = if is_ctor {
                        ctor_name_here.clone().unwrap_or_else(|| ci.ctor_name(nparams))
                    } else {
                        // the k-th declaration of an overloaded name has the k-th row (two of one arity differ)
                        let k = {
                            let n = overload_seen.entry(jname.to_string()).or_default();
                            *n += 1;
                            *n - 1
                        };
                        ci.methods.get(jname).and_then(|v| v.get(k).filter(|x| x.arity == nparams).or_else(|| v.iter().find(|x| x.arity == nparams))).map(|x| x.rust.clone()).unwrap_or_else(|| snake(jname))
                    };
                    let mut ret = m.child_by_field_name("type").map(|x| c.jtype(x)).unwrap_or_default();
                    ret.dims += m.child_by_field_name("dimensions").map_or(0, |d| t(d).matches('[').count());
                    if !is_ctor {
                        ret = nullable_ret(src, *m, ret);
                    }
                    c.ret_ty = ret.clone();
                    let rets = if is_ctor { " -> Self".to_string() } else if ret.name == "void" || ret.is_unknown() { String::new() } else { format!(" -> {}", c.rt(&ret)) };
                    let recv = if st_method || is_ctor { String::new() } else if ps.is_empty() { "&mut self".to_string() } else { "&mut self, ".to_string() };
                    let mut sig = format!("pub fn {rust_name}{mg}({recv}{ps}){rets}");
                    if is_iface && !st_method && !mg.is_empty() {
                        sig.push_str(" where Self: Sized"); // keeps the trait usable as `dyn`
                    }
                    // the override / listener note
                    let first_p = m.child_by_field_name("parameters").and_then(|p| kids(p).first().and_then(|f| f.child_by_field_name("type"))).map(|x| t(x).to_string()).unwrap_or_default();
                    let (mut note, miss, mut hnames) = if is_ctor { (None, None, vec![]) } else { hook_note(rt, jname, md, &first_p) };
                    // `X.EVENT.register(lambda)` (Fabric): the hook it stands for, with this method as the candidate
                    if let (false, Some(b)) = (is_ctor, body) {
                        let regs = crate::hooks::registrations(t(b)).into_iter().map(|(ev, h, l)| (ev, h, l.map(|(c, m)| format!("{c}::{m}"))));
                        // a listener registered by method reference: the candidate is the referenced method, not this one
                        let refd = index.listener_refs.get(&(ci.name.clone(), jname.to_string())).into_iter().flatten().map(|(ev, h)| (ev.clone(), h.clone(), None));
                        for (ev, h, by_ref) in regs.chain(refd) {
                            let sig = crate::hooks::get(&h).map_or(String::new(), |k| format!(" ({}): {}", k.side, k.signature));
                            let kind = if crate::hooks::is_library(ev.split('.').next().unwrap_or("")) { "Library event" } else { "Fabric event" };
                            let what = match &by_ref {
                                Some(r) => format!("{kind} `{ev}` -> hook `{h}`{sig}, listener `{r}`"),
                                None => format!("{kind} `{ev}` -> hook `{h}`{sig}"),
                            };
                            note = Some(match note {
                                Some(n) => format!("{n}; {what}"),
                                None => what,
                            });
                            if by_ref.is_none() && !hnames.contains(&h) {
                                hnames.push(h);
                            }
                        }
                    }
                    let mut s = String::new();
                    if let Some(nt) = note {
                        s.push_str(&format!("    //~ horizon: {nt}\n"));
                    }
                    let body_code = match body {
                        Some(b) => {
                            let mut blk = c.block(b, 2);
                            if c.takes_host && blk.contains("host.add_particle(") {
                                // a client-only host method: the method belongs to the client side
                                sig = sig.replace("&mut dyn mod_api::ServerHost", "&mut dyn mod_api::ClientHost");
                            }
                            if !c.takes_host && mentions_host(&blk) {
                                // templates use the hook's `host` argument: bind it where the body starts
                                blk = blk.replacen("{\n", &format!("{{\n        let host: {host_ty} = todo!(\"thread the hook's host argument through (a constructor or initializer cannot take it)\");\n"), 1);
                            }
                            if is_ctor {
                                let init = if !has_finit { "Self::default()".to_string() } else { "Self::field_defaults()".to_string() };
                                format!("{{\n        let mut this = {init};\n        {}\n        this\n    }}", blk.trim_start_matches("{\n").trim_end_matches("    }").trim_start())
                            } else {
                                blk
                            }
                        }
                        None => format!("{{ todo!({}) }}", rstr("abstract or native method")),
                    };
                    if is_iface && !st_method {
                        s.push_str(&format!("    {sig} {body_code}\n").replacen("pub fn", "fn", 1));
                    } else {
                        s.push_str(&format!("    {sig} {body_code}\n"));
                    }
                    (s, miss, hnames)
                });
                let ok = mst.todo_total() == 0;
                index.host_graph.borrow_mut().push(((jname.to_string(), nparams), mentions_host(&s), edges_acc[e0..].to_vec()));
                // a method that implements a translated interface's method goes into `impl Trait for Class`
                let decl_iface = if !is_iface && !is_static && !is_ctor {
                    index.iface_closure(cls_idx, false).into_iter().find(|&i| index.classes[i].methods.get(jname).is_some_and(|v| v.iter().any(|x| x.arity == nparams)))
                } else {
                    None
                };
                let target = if is_iface && (body.is_none() || !is_static) { &mut traitbody } else if is_static && is_iface { &mut statics } else { &mut inst };
                if let Some(i) = decl_iface {
                    trait_impls.entry(i).or_default().push_str(&s.replacen("pub fn", "fn", 1));
                } else {
                    target.push_str(&s);
                }
                if body.is_some() && !is_ctor {
                    for h in &hnames {
                        rep.candidates.push(Candidate { hook: h.clone(), class: ci.fqn.clone(), method: jname.to_string(), code: s.clone(), stmts: mst.stmts, stmts_ok: mst.stmts_ok });
                    }
                }
                stats.merge(&mst);
                if body.is_some() {
                    rep.methods += 1;
                    if ok {
                        rep.mech_methods += 1;
                    }
                }
                if let Some(e) = miss {
                    rep.unmapped_events.push(e.clone());
                    *stats.todo.entry(e).or_default() += 1;
                }
            }
            "static_initializer" => {
                let b = kids(*m)[0];
                let (s, st) = with_ctx!(true, false, |c| c.block(b, 2));
                stats.merge(&st);
                statics.push_str(&format!("    pub fn static_init() {s}\n"));
            }
            _ => {}
        }
        let _ = &mut finit;
    }
    // a Java file's enum constants / record components
    let mut head = String::new();
    head.push_str(&format!("/// `{}`: route {rt}.{}\n", ci.fqn, {
        let mut top: Vec<_> = stats.todo.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        if top.is_empty() { String::new() } else { format!("\n/// Unmapped APIs: {}", top.iter().map(|(k, v)| format!("{k} x{v}")).collect::<Vec<_>>().join(", ")) }
    }));
    if let Some(s) = &ci.superclass {
        head.push_str(&format!("/// extends `{s}`{}\n", if ci.super_idx.is_some() { " (translated: embedded as the field `super_`; inherited members are reached through it)" } else { " (not translated: its behaviour is a `todo!` on `super.`)" }));
    }
    // type arguments written in `implements A<X>` / `extends A<X>`, by interface name
    let mut iface_args: HashMap<String, Vec<String>> = HashMap::new();
    for k in kids(n) {
        if matches!(k.kind(), "super_interfaces" | "extends_interfaces") {
            for tl in kids(k) {
                for ty in kids(tl) {
                    let jt = Ctx::jtype_free(src, ty);
                    let (args, _) = with_ctx!(false, false, |c| jt.args.iter().map(|a| c.rt(a)).collect::<Vec<_>>());
                    iface_args.insert(jt.name.clone(), args);
                }
            }
        }
    }
    let targs = |i: usize| -> String {
        let ic = &index.classes[i];
        let mut a = iface_args.get(&ic.name).cloned().unwrap_or_default();
        a.resize(ic.ngen, "JavaType".to_string());
        if a.is_empty() { String::new() } else { format!("<{}>", a.join(", ")) }
    };
    let super_field = ci.super_idx.map(|s| {
        let sty = n.child_by_field_name("superclass").and_then(|sc| kids(sc).first().copied()).map(|tn| Ctx::jtype_free(src, tn)).unwrap_or_else(|| JType::named(&index.classes[s].name));
        with_ctx!(false, false, |c| c.rt(&sty)).0
    });
    let mut trait_head = String::from(" AsAny");
    for &i in &ci.iface_idx {
        used.insert(i);
        trait_head.push_str(&format!(" + {}{}", index.classes[i].rust, targs(i)));
    }
    let mut impls = String::new();
    if !is_iface {
        for i in index.iface_closure(cls_idx, false) {
            used.insert(i);
            let body = trait_impls.remove(&i).unwrap_or_default();
            impls.push_str(&format!("\nimpl{generics_b} {}{} for {}{generics} {{\n{body}}}\n", index.classes[i].rust, targs(i), ci.rust));
        }
    }
    let default_ok = field_names.iter().all(|(_, t)| default_ty(t));
    if !default_ok && matches!(ci.kind, Kind::Class | Kind::Record) {
        *stats.todo.entry("no-default".to_string()).or_default() += 1;
    }
    if !ci.ifaces.is_empty() {
        head.push_str(&format!("/// implements {}\n", ci.ifaces.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join(", ")));
    }
    let r = ci.rust.as_str();
    let marker = if tparams.is_empty() { String::new() } else { format!("    pub _marker: std::marker::PhantomData<({},)>,\n", tparams.join(", ")) };
    let finit_fn = if finit.is_empty() { String::new() } else { format!("    fn field_defaults() -> Self {{\n        let mut this = Self::default();\n{finit}        this\n    }}\n") };
    let mut out = head;
    match ci.kind {
        Kind::Class | Kind::Record => {
            if ci.kind == Kind::Record {
                fields.clear();
                let (cfields, st) = with_ctx!(false, false, |c| {
                    let ps = n.child_by_field_name("parameters");
                    let mut names = vec![];
                    let mut s = String::new();
                    if let Some(ps) = ps {
                        for p in kids(ps) {
                            let (Some(nmn), Some(tn)) = (p.child_by_field_name("name"), p.child_by_field_name("type")) else { continue };
                            let nm = t(nmn);
                            let ty = c.jtype(tn);
                            s.push_str(&format!("    pub {}: {},\n", rust_ident(&snake(nm)), c.rt(&ty)));
                            names.push(rust_ident(&snake(nm)));
                        }
                    }
                    (s, names)
                });
                let _ = st;
                fields = cfields.0;
                let args: Vec<String> = cfields.1.iter().map(|nm| format!("{nm}: {}", fields.lines().find(|l| l.trim_start().starts_with(&format!("pub {nm}:"))).map(|l| l.split_once(": ").unwrap().1.trim_end_matches(',').to_string()).unwrap_or("JavaType".into()))).collect();
                // a record may write its own accessor
                let own_accessor = |nm: &String| mem.iter().any(|m| m.kind() == "method_declaration" && m.child_by_field_name("parameters").is_some_and(|p| kids(p).is_empty()) && m.child_by_field_name("name").is_some_and(|x| rust_ident(&snake(t(x))) == *nm));
                let acc: String = cfields.1.iter().filter(|nm| !own_accessor(nm)).map(|nm| format!("    pub fn {nm}(&self) -> {} {{ self.{nm}.clone() }}\n", fields.lines().find(|l| l.trim_start().starts_with(&format!("pub {nm}:"))).map(|l| l.split_once(": ").unwrap().1.trim_end_matches(',').to_string()).unwrap_or("JavaType".into()))).collect();
                let declared = mem.iter().any(|m| m.kind() == "compact_constructor_declaration" || m.kind() == "constructor_declaration" && m.child_by_field_name("parameters").map_or(0, |p| kids(p).len()) == cfields.1.len());
                let canonical = if declared { String::new() } else { format!("    pub fn new({}) -> Self {{ Self {{ {} }} }}\n", args.join(", "), cfields.1.join(", ")) };
                inst.push_str(&format!("{canonical}{acc}"));
            }
            if ci.kind == Kind::Class && !mem.iter().any(|m| m.kind() == "constructor_declaration") {
                // Java's implicit default constructor
                let init = if has_finit { "Self::field_defaults()" } else { "Self::default()" };
                inst.push_str(&format!("    pub fn new() -> Self {{ {init} }}\n"));
            }
            let sup = super_field.as_ref().map(|s| format!("    pub super_: {s},\n")).unwrap_or_default();
            let mut inits: Vec<String> = field_names.iter().map(|(f, _)| format!("{f}: Default::default()")).collect();
            if ci.kind == Kind::Record {
                inits = fields.lines().filter_map(|l| l.trim_start().strip_prefix("pub ")).filter_map(|l| l.split_once(':')).map(|(f, _)| format!("{f}: Default::default()")).collect();
            }
            if super_field.is_some() {
                inits.push("super_: Default::default()".into());
            }
            if !tparams.is_empty() {
                inits.push("_marker: Default::default()".into());
            }
            let default_body = if default_ok || ci.kind == Kind::Record {
                format!("Self {{ {} }}", inits.join(", "))
            } else {
                "todo!(\"java: a field type has no default value (null in Java): build the object in the constructor instead of Self::default()\")".to_string()
            };
            // a record is a value: Clone, Eq and Hash (a map key) when its components allow it
            let derive = if ci.kind == Kind::Record && tparams.is_empty() {
                let simple = |t: &str| matches!(t, "i8" | "i16" | "i32" | "i64" | "bool" | "char" | "String" | "[i32; 3]" | "JavaType") || ext.iter().any(|e| map::alias_name(e) == t);
                let ok = fields.lines().filter_map(|l| l.trim_start().strip_prefix("pub ")).filter_map(|l| l.split_once(": ")).all(|(_, t)| simple(t.trim_end_matches(',')));
                if ok { "#[derive(Clone, Debug, PartialEq, Eq, Hash)]\n" } else { "" }
            } else {
                ""
            };
            out.push_str(&format!(
                "{derive}pub struct {r}{generics} {{\n{sup}{fields}{marker}}}\n\nimpl{generics} Default for {r}{generics} {{\n    fn default() -> Self {{ {default_body} }}\n}}\n\nimpl{generics} {r}{generics} {{\n{finit_fn}{statics}{inst}}}\n{impls}"
            ));
        }
        Kind::Enum => {
            let vs: Vec<String> = ci.variants.iter().enumerate().map(|(i, v)| format!("    {}{v},\n", if i == 0 { "#[default]\n    " } else { "" })).collect();
            // each instance field becomes an accessor: a `match` over the constants' constructor arguments
            let consts: Vec<Node> = mem.iter().copied().filter(|m| m.kind() == "enum_constant").collect();
            let ctors: Vec<Node> = mem.iter().copied().filter(|m| m.kind() == "constructor_declaration").collect();
            let mut fnames: Vec<&String> = ci.fields.iter().filter(|(_, f)| !f.is_static).map(|(k, _)| k).collect();
            fnames.sort();
            let mut fcomment = String::new();
            for f in fnames {
                let fi = &ci.fields[f];
                let (rty, _) = with_ctx!(true, false, |c| c.rt(&fi.ty));
                let init: Option<Node> = mem.iter().copied().filter(|m| m.kind() == "field_declaration").flat_map(kids).filter(|d| d.kind() == "variable_declarator" && d.child_by_field_name("name").is_some_and(|x| t(x) == f)).find_map(|d| d.child_by_field_name("value"));
                let mut arms = String::new();
                for cn in &consts {
                    let vname = t(cn.child_by_field_name("name").unwrap());
                    let args: Vec<Node> = cn.child_by_field_name("arguments").map(kids).unwrap_or_default();
                    let from_ctor = ctors.iter().find(|c| c.child_by_field_name("parameters").map_or(0, |p| kids(p).len()) == args.len()).and_then(|c| {
                        let params: Vec<&str> = kids(c.child_by_field_name("parameters")?).iter().filter_map(|p| p.child_by_field_name("name")).map(t).collect();
                        kids(c.child_by_field_name("body")?).into_iter().filter(|s| s.kind() == "expression_statement").find_map(|s| {
                            let a = kids(s).into_iter().next().filter(|a| a.kind() == "assignment_expression")?;
                            let (l, r) = (a.child_by_field_name("left")?, a.child_by_field_name("right")?);
                            let target = if l.kind() == "field_access" { t(l.child_by_field_name("field")?) } else { t(l) };
                            if target != f.as_str() {
                                return None;
                            }
                            params.iter().position(|p| *p == t(r)).and_then(|i| args.get(i).copied())
                        })
                    });
                    let e = match from_ctor.or(init) {
                        Some(node) => {
                            let code = with_ctx!(true, false, |c| c.expr(node).code).0;
                            if is_fn_type(&fi.ty) { expr::boxed(&code) } else { code }
                        }
                        None => "Default::default()".to_string(),
                    };
                    arms.push_str(&format!("            Self::{vname} => {e},\n"));
                }
                let name = ci.accessor(f);
                fcomment.push_str(&format!("    //~ java: field {f}: its value per constant comes from the constructor arguments\n    pub fn {name}(&self) -> {rty} {{\n        match self {{\n{arms}        }}\n    }}\n"));
            }
            out.push_str(&format!("#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Hash)]\npub enum {r} {{\n{}}}\n\nimpl {r} {{\n{fcomment}{statics}{inst}}}\n{impls}", vs.concat()));
        }
        Kind::Interface => {
            out.push_str(&format!("pub trait {r}{generics_b}:{trait_head} {{\n{traitbody}}}\n"));
            if !statics.is_empty() {
                out.push_str(&format!("\n/// The static members of the interface `{}`.\npub struct {r}Statics;\n\nimpl {r}Statics {{\n{statics}}}\n", ci.name));
            } else {
                out.push_str(&format!("\npub struct {r}Statics;\n"));
            }
        }
    }
    rep.stats = stats;
    (out, rep, used, ext)
}

#[cfg(test)]
mod tests;

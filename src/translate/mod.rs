//! `horizon-mod-porter translate <out/modid>`: an annotated pre-translation of the decompiled Java
//! into Rust modules under `<crate>/src/ported/`, behind the cargo feature `ported`, plus
//! `TRANSLATION.md` (totals, the ranked gap list, a per-class status table for the planner).
//!
//! The Java is parsed with tree-sitter-java; types and calls are mapped through the data table
//! `docs/porting/java-map.tsv`. Every Java statement stays next to its translation as a `//~ java:`
//! comment. The output holds decompiled code: it stays in the user's out dir.
pub mod expr;
pub mod map;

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
    pub root_super: Option<String>,
    pub fields: HashMap<String, FieldInfo>,
    pub methods: HashMap<String, Vec<MethodInfo>>,
    pub ctors: Vec<(usize, String)>,
    pub variants: Vec<String>,
}

impl ClassInfo {
    pub fn static_owner(&self) -> String {
        if self.kind == Kind::Interface { format!("{}Statics", self.rust) } else { self.rust.clone() }
    }
    pub fn find_field<'a>(&'a self, idx: &'a Index, name: &str) -> Option<&'a FieldInfo> {
        let mut c = self;
        for _ in 0..16 {
            if let Some(f) = c.fields.get(name) {
                return Some(f);
            }
            c = &idx.classes[c.super_idx?];
        }
        None
    }
    pub fn find_method<'a>(&'a self, idx: &'a Index, name: &str, argc: usize) -> Option<(&'a MethodInfo, bool)> {
        let mut c = self;
        for depth in 0..16 {
            if let Some(m) = c.methods.get(name).and_then(|v| v.iter().find(|m| m.arity == argc)) {
                return Some((m, depth == 0));
            }
            c = &idx.classes[c.super_idx?];
        }
        None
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
    pub local: std::cell::RefCell<HashMap<String, usize>>,
}

#[derive(Default)]
pub struct Index {
    pub classes: Vec<ClassInfo>,
    by_fqn: HashMap<String, usize>,
    by_simple: HashMap<String, Vec<usize>>,
}

impl Index {
    pub fn resolve(&self, simple: &str, f: &FileCtx) -> Option<usize> {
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
                None => (name.clone(), if pkg.is_empty() { name.clone() } else { format!("{pkg}.{name}") }),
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
            root_super: None,
            fields: HashMap::new(),
            methods: HashMap::new(),
            ctors: vec![],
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
                    let is_static = has_word(mods(src, m), "static");
                    let v = ci.methods.entry(nm.clone()).or_default();
                    let mut rust = rust_ident(&snake(&nm));
                    if !v.is_empty() {
                        rust = format!("{rust}_{arity}");
                        while v.iter().any(|o| o.rust == rust) {
                            rust.push('_');
                        }
                    }
                    v.push(MethodInfo { arity, ret, is_static, rust });
                }
                "constructor_declaration" => {
                    let arity = m.child_by_field_name("parameters").map_or(0, |p| kids(p).len());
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
                    ci.methods.entry(nm.clone()).or_default().push(MethodInfo { arity: 0, ret: ty.clone(), is_static: false, rust: rust_ident(&snake(&nm)) });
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
fn hook_note(route: &str, mname: &str, annotations: &str, first_param_type: &str) -> (Option<String>, Option<String>) {
    use crate::extras::{Answer, override_answer};
    if annotations.contains("SubscribeEvent") || annotations.contains("EventBusSubscriber") && !first_param_type.is_empty() {
        let e = first_param_type;
        let short = e.rsplit('.').next().unwrap_or(e);
        let hit = crate::hooks::all().find(|h| h.neoforge.split(',').any(|n| n == e || n.ends_with(&format!(".{e}")) || n == short || n.ends_with(&format!(".{short}"))));
        return match hit {
            Some(h) => (Some(format!("hook `{}` ({}): {}", h.name, h.side, h.signature)), None),
            None => (None, Some(format!("event:{e}"))),
        };
    }
    if let Some(p) = family_path(route) {
        match override_answer(p, mname) {
            Answer::Hook(names) => {
                let sigs: Vec<String> = names.iter().map(|n| crate::hooks::get(n).map_or(n.to_string(), |h| format!("{} `{}`", h.owner, h.signature))).collect();
                return (Some(format!("hook {}", sigs.join(" + "))), None);
            }
            Answer::Data(s) => return (Some(format!("data: {s}")), None),
            Answer::None(_) => {}
        }
    }
    (None, None)
}

#[derive(Default)]
pub struct ClassReport {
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
    !n.is_empty() && !map::RESERVED.contains(&n)
}

/// Translates every decompiled class of the crate at `dir`. Runs on a big stack: decompiled code
/// has deep expression chains and the translation recurses on them.
pub fn run(dir: &Path, force: bool, extra_maps: &[PathBuf]) -> Result<Summary, String> {
    let (d, m) = (dir.to_path_buf(), extra_maps.to_vec());
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || run_inner(&d, force, &m))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "translate panicked".to_string())?
}

#[allow(clippy::too_many_lines)]
fn run_inner(dir: &Path, force: bool, extra_maps: &[PathBuf]) -> Result<Summary, String> {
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
    let mut maps = vec![];
    for p in extra_maps.iter().cloned().chain([dir.join("java-map.tsv")]) {
        if let Ok(t) = fs::read_to_string(&p) {
            maps.push(t);
        }
    }
    let map = JavaMap::load(&maps);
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
                    if t.contains("static ") {
                        continue;
                    }
                    let name = kids(c).first().map(|x| text(&src, *x).to_string()).unwrap_or_default();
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

    // ---- pass 2: emit
    let mut summary = Summary { classes: 0, methods: 0, mech_methods: 0, stats: Stats::default(), files: 0, parse_errors };
    let mut reports: Vec<ClassReport> = vec![];
    let mut ext_all: BTreeSet<String> = BTreeSet::new();
    let mut tree_dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (pi, p) in parsed.iter().enumerate() {
        let decls = &all_decls[pi];
        if decls.is_empty() {
            continue;
        }
        let mut body = String::new();
        let mut used: BTreeSet<usize> = BTreeSet::new();
        let this_module = index.classes[first[pi]].module.clone();
        for (k, d) in decls.iter().enumerate() {
            let ci = &index.classes[first[pi] + k];
            let (code, rep, u, e) = emit_class(&map, &index, &p.file, &p.src, ci, d);
            body.push_str(&code);
            body.push('\n');
            used.extend(u);
            ext_all.extend(e);
            summary.classes += 1;
            summary.methods += rep.methods;
            summary.mech_methods += rep.mech_methods;
            summary.stats.merge(&rep.stats);
            reports.push(ClassReport { package: p.file.package.clone(), ..rep });
        }
        let mut uses = String::from("use crate::ported::prelude::*;\n");
        let mut names = HashSet::new();
        for i in used {
            let c = &index.classes[i];
            if c.module == this_module || !names.insert(c.rust.clone()) {
                continue;
            }
            uses.push_str(&format!("use {}::{};\n", c.module, c.rust));
            if c.kind == Kind::Interface {
                uses.push_str(&format!("use {}::{}Statics;\n", c.module, c.rust));
            }
        }
        let rel = this_module.trim_start_matches("crate::ported::").replace("::", "/");
        let path = out.join(format!("{rel}.rs"));
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let header = format!("//! Translated from `{}` by horizon-mod-porter translate. Starting point: fix the `todo!`s, move code into the hooks it names.\n\n", p.path);
        fs::write(&path, format!("{header}{uses}\n{body}")).map_err(|e| format!("{}: {e}", path.display()))?;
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
        "//! What every translated module imports.\npub use super::types::*;\n\n/// A Java type with no Horizon form (yet).\n#[derive(Default, Clone, Debug, PartialEq)]\npub struct JavaType;\n",
    )
    .map_err(|e| e.to_string())?;
    wire(dir)?;
    fs::write(dir.join("TRANSLATION.md"), report_md(&summary, &reports, &map)).map_err(|e| e.to_string())?;
    Ok(summary)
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

fn pct(a: usize, b: usize) -> String {
    if b == 0 { "n/a".into() } else { format!("{:.0}%", a as f64 * 100.0 / b as f64) }
}

fn report_md(s: &Summary, reps: &[ClassReport], map: &JavaMap) -> String {
    let mut o = String::from("# TRANSLATION.md\n\nGenerated by `horizon-mod-porter translate`. The Rust under `src/ported/` is an annotated pre-translation of `decompiled/` (feature `ported`).\nIt holds decompiled lines in its `//~ java:` comments: keep it in this folder, never publish it.\n\n");
    let mapped: usize = s.stats.mapped.values().sum();
    let todo = s.stats.todo_total();
    o.push_str("## Totals\n\n| | |\n|---|---|\n");
    o.push_str(&format!("| classes | {} |\n| files (modules) | {} |\n| methods with a body | {} |\n| methods translated mechanically (no `todo!`) | {} ({}) |\n", s.classes, s.files, s.methods, s.mech_methods, pct(s.mech_methods, s.methods)));
    o.push_str(&format!("| statements | {} |\n| statements translated mechanically | {} ({}) |\n| Java lines in those statements | {} (mechanical {}) |\n", s.stats.stmts, s.stats.stmts_ok, pct(s.stats.stmts_ok, s.stats.stmts), s.stats.lines, pct(s.stats.lines_ok, s.stats.lines)));
    o.push_str(&format!("| calls mapped through java-map.tsv ({} rows) | {mapped} |\n| `todo!` count | {todo} |\n| files with parse errors | {} |\n\n", map.rows, s.parse_errors));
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
    o.push_str("\n## By class\n\n| class | route | methods | mechanical | statements ok | mapped | todo! | top unmapped |\n|---|---|---|---|---|---|---|---|\n");
    let mut sorted: Vec<&ClassReport> = reps.iter().collect();
    sorted.sort_by(|a, b| a.fqn.cmp(&b.fqn));
    for r in sorted {
        let mut top: Vec<_> = r.stats.todo.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let mut top: Vec<String> = top.iter().take(3).map(|(k, v)| format!("`{k}` {v}")).collect();
        top.extend(r.unmapped_events.iter().map(|e| format!("`{e}`")));
        o.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} | {} |\n",
            r.fqn,
            r.route,
            r.methods,
            r.mech_methods,
            pct(r.stats.stmts_ok, r.stats.stmts),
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
                v.push(format!("{}: {}", rust_ident(&snake(t(nm))), c.rt(&ty)));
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
                        let rn = nm.to_string();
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
                                statics.push_str(&format!("{java}    pub fn {rn}() -> {rty} {{ {e} }}\n"));
                            }
                            (None, _) => statics.push_str(&format!("    pub fn {rn}() -> {rty} {{ Default::default() }}\n")),
                        }
                    } else {
                        fields.push_str(&format!("    pub {}: {rty},\n", rust_ident(&snake(nm))));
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
            "method_declaration" | "constructor_declaration" | "compact_constructor_declaration" => {
                let is_ctor = m.kind() != "method_declaration";
                let name_node = m.child_by_field_name("name").unwrap();
                let jname = t(name_node);
                let nparams = m.child_by_field_name("parameters").map_or(0, |p| kids(p).len());
                let body = m.child_by_field_name("body");
                let st_method = is_static || (is_iface && body.is_some() && is_static);
                let ((s, miss), mst) = with_ctx!(st_method, is_ctor, |c| {
                    for tp in type_params(src, *m) {
                        c.declare(&tp, JType::named(&tp));
                    }
                    let ps = params_of(&mut c, m.child_by_field_name("parameters"));
                    let mg = type_params(src, *m);
                    let mg = if mg.is_empty() { String::new() } else { format!("<{}>", mg.join(", ")) };
                    let rust_name = if is_ctor {
                        ci.ctor_name(nparams)
                    } else {
                        ci.methods.get(jname).and_then(|v| v.iter().find(|x| x.arity == nparams)).map(|x| x.rust.clone()).unwrap_or_else(|| snake(jname))
                    };
                    let mut ret = m.child_by_field_name("type").map(|x| c.jtype(x)).unwrap_or_default();
                    ret.dims += m.child_by_field_name("dimensions").map_or(0, |d| t(d).matches('[').count());
                    let rets = if is_ctor { " -> Self".to_string() } else if ret.name == "void" || ret.is_unknown() { String::new() } else { format!(" -> {}", c.rt(&ret)) };
                    let recv = if st_method || is_ctor { String::new() } else if ps.is_empty() { "&self".to_string() } else { "&self, ".to_string() };
                    let mut sig = format!("pub fn {rust_name}{mg}({recv}{ps}){rets}");
                    if is_iface && !st_method && !mg.is_empty() {
                        sig.push_str(" where Self: Sized"); // keeps the trait usable as `dyn`
                    }
                    // the override / listener note
                    let first_p = m.child_by_field_name("parameters").and_then(|p| kids(p).first().and_then(|f| f.child_by_field_name("type"))).map(|x| t(x).to_string()).unwrap_or_default();
                    let (note, miss) = if is_ctor { (None, None) } else { hook_note(rt, jname, md, &first_p) };
                    let mut s = String::new();
                    if let Some(nt) = note {
                        s.push_str(&format!("    //~ horizon: {nt}\n"));
                    }
                    let body_code = match body {
                        Some(b) => {
                            let mut blk = c.block(b, 2);
                            if blk.contains("host") {
                                // templates use the hook's `host` argument: bind it where the body starts
                                blk = blk.replacen("{\n", "{\n        let host: &dyn mod_api::Host = todo!(\"thread the hook's host argument through\");\n", 1);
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
                    if is_iface && body.is_none() {
                        s.push_str(&format!("    {sig};\n").replace("pub fn", "fn"));
                    } else if is_iface && !st_method {
                        s.push_str(&format!("    {sig} {body_code}\n").replacen("pub fn", "fn", 1));
                    } else {
                        s.push_str(&format!("    {sig} {body_code}\n"));
                    }
                    (s, miss)
                });
                let ok = mst.todo_total() == 0;
                let target = if is_iface && (body.is_none() || !is_static) { &mut traitbody } else if is_static && is_iface { &mut statics } else { &mut inst };
                target.push_str(&s);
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
        head.push_str(&format!("/// extends `{s}`{}\n", if ci.super_idx.is_some() { " (translated: its fields and methods are not inherited here, use its module)" } else { "" }));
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
                let acc: String = cfields.1.iter().map(|nm| format!("    pub fn {nm}(&self) -> {} {{ self.{nm}.clone() }}\n", fields.lines().find(|l| l.trim_start().starts_with(&format!("pub {nm}:"))).map(|l| l.split_once(": ").unwrap().1.trim_end_matches(',').to_string()).unwrap_or("JavaType".into()))).collect();
                inst.push_str(&format!("    pub fn new({}) -> Self {{ Self {{ {} }} }}\n{acc}", args.join(", "), cfields.1.join(", ")));
            }
            out.push_str(&format!("#[derive(Default)]\npub struct {r}{generics} {{\n{fields}{marker}}}\n\nimpl{generics} {r}{generics} {{\n{finit_fn}{statics}{inst}}}\n"));
        }
        Kind::Enum => {
            let vs: Vec<String> = ci.variants.iter().enumerate().map(|(i, v)| format!("    {}{v},\n", if i == 0 { "#[default]\n    " } else { "" })).collect();
            let fcomment: String = fields.lines().map(|l| format!("    //~ enum field (store it per variant with a match): {}\n", l.trim().trim_end_matches(','))).collect();
            out.push_str(&format!("#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Hash)]\npub enum {r} {{\n{}}}\n\nimpl {r} {{\n{fcomment}{statics}{inst}}}\n", vs.concat()));
        }
        Kind::Interface => {
            out.push_str(&format!("pub trait {r}{generics} {{\n{traitbody}}}\n"));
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

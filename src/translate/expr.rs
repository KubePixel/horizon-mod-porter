//! Statement and expression translation of one Java method body (tree-sitter-java nodes) into Rust.
use super::map::{JType, JavaMap, fill};
use super::{ClassInfo, FileCtx, Index, rust_ident, snake};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tree_sitter::Node;

/// A translated expression.
#[derive(Clone, Default)]
pub struct Ex {
    pub code: String,
    pub ty: JType,
    /// An unresolved piece sits in it; calls on it are not counted again.
    pub poisoned: bool,
    /// A bare type name (the owner of a static call or field).
    pub is_type: bool,
    pub is_str_lit: bool,
    /// An `instanceof` binding that could not be a `let` condition: (name, Option-valued downcast).
    pub bind: Option<(String, String)>,
    /// A static field that is not a constant (`Owner::X()`): written through `Owner::set_X(..)`.
    pub stat: bool,
}

/// `Owner::X()` -> `Owner::set_X`.
fn setter(getter: &str) -> String {
    let base = getter.trim_end_matches("()");
    match base.rsplit_once("::") {
        Some((o, n)) => format!("{o}::set_{n}"),
        None => format!("set_{base}"),
    }
}

#[derive(Default, Clone)]
pub struct Stats {
    pub mapped: BTreeMap<String, usize>,
    pub todo: BTreeMap<String, usize>,
    pub stmts: usize,
    pub stmts_ok: usize,
    pub lines: usize,
    pub lines_ok: usize,
}

impl Stats {
    pub fn todo_total(&self) -> usize {
        self.todo.values().sum()
    }
    pub fn merge(&mut self, o: &Stats) {
        for (k, v) in &o.mapped {
            *self.mapped.entry(k.clone()).or_default() += v;
        }
        for (k, v) in &o.todo {
            *self.todo.entry(k.clone()).or_default() += v;
        }
        self.stmts += o.stmts;
        self.stmts_ok += o.stmts_ok;
        self.lines += o.lines;
        self.lines_ok += o.lines_ok;
    }
}

pub struct Ctx<'a> {
    pub src: &'a str,
    pub map: &'a JavaMap,
    pub idx: &'a Index,
    pub file: &'a FileCtx,
    pub cls: &'a ClassInfo,
    pub cls_idx: usize,
    pub scopes: Vec<HashMap<String, JType>>,
    pub is_static: bool,
    pub in_ctor: bool,
    pub stats: Stats,
    pub used: RefCell<BTreeSet<usize>>,
    /// (name, arity) of every own-class method called (for the host-threading fixpoint).
    pub host_edges: RefCell<Vec<(String, usize)>>,
    /// The method being translated has `host` as its first parameter.
    pub takes_host: bool,
    /// Indentation depth of the statement being translated (a lambda's block nests one deeper).
    pub cur_depth: usize,
    /// The Java return type of the method being translated (`Optional` when it can return null).
    pub ret_ty: JType,
    /// Type parameters of the method being translated.
    pub erased: std::collections::HashSet<String>,
    /// A pattern binding may become a `let` in the condition being translated.
    cond_ok: bool,
    /// `let x = ..downcast..;` lines for bindings that live after the enclosing `if`.
    pending_after: Vec<(String, String, JType)>,
    pub ext: RefCell<BTreeSet<String>>,
    loops: Vec<Option<String>>,
    tmp: usize,
}

pub fn kids<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}
fn all_kids<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut c = n.walk();
    n.children(&mut c).collect()
}

/// A Rust string literal holding `s`.
pub fn rstr(s: &str) -> String {
    format!("{s:?}")
}

/// Wraps code in parentheses unless it is a single postfix chain.
pub(crate) fn atom(code: &str) -> String {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut prev = ' ';
    for c in code.chars() {
        if in_str {
            if c == '"' && prev != '\\' {
                in_str = false;
            }
        } else {
            match c {
                '"' => in_str = true,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ' ' if depth == 0 => return format!("({code})"),
                _ => {}
            }
        }
        prev = c;
    }
    if code.starts_with('-') || code.starts_with('!') || code.starts_with('&') || code.starts_with('*') {
        return format!("({code})");
    }
    code.to_string()
}

/// Escapes braces for a `todo!`/`panic!` format string.
fn esc(s: &str) -> String {
    s.replace('{', "{{").replace('}', "}}")
}

/// A translation argument as a `mod_api::Text`: text as it is, a string, number or boolean as literal text.
fn as_text(ty: &JType, code: &str) -> Option<String> {
    match ty.name.as_str() {
        _ if ty.dims > 0 => None,
        "Component" | "MutableComponent" => Some(code.to_owned()),
        "boolean" | "Boolean" => Some(format!("mod_api::Text::literal(({code}).to_string())")),
        _ if ty.is_string() || ty.rank().is_some() => Some(format!("mod_api::Text::literal(({code}).to_string())")),
        _ => None,
    }
}

/// An argument as a receiver-safe expression: a cast must not be followed by a method call.
fn arg_code(a: &Ex) -> String {
    if a.code.contains(" as ") { format!("({})", a.code) } else { a.code.clone() }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl<'a> Ctx<'a> {
    pub fn new(src: &'a str, map: &'a JavaMap, idx: &'a Index, file: &'a FileCtx, cls: &'a ClassInfo) -> Ctx<'a> {
        Ctx {
            src,
            map,
            idx,
            file,
            cls,
            cls_idx: idx.class_idx(cls).unwrap_or(0),
            scopes: vec![HashMap::new()],
            is_static: false,
            in_ctor: false,
            stats: Stats::default(),
            used: RefCell::new(BTreeSet::new()),
            ext: RefCell::new(BTreeSet::new()),
            loops: vec![],
            host_edges: RefCell::new(vec![]),
            takes_host: false,
            cond_ok: false,
            erased: Default::default(),
            ret_ty: JType::default(),
            cur_depth: 0,
            pending_after: vec![],
            tmp: 0,
        }
    }

    fn t(&self, n: Node) -> &'a str {
        n.utf8_text(self.src.as_bytes()).unwrap_or("")
    }

    // ---- types
    pub fn jtype(&self, n: Node) -> JType {
        match n.kind() {
            "type_identifier" | "integral_type" | "floating_point_type" | "boolean_type" | "void_type" => JType::named(self.t(n)),
            "generic_type" => {
                let k = kids(n);
                let mut t = k.first().map(|f| self.jtype(*f)).unwrap_or_default();
                if let Some(a) = k.iter().find(|c| c.kind() == "type_arguments") {
                    t.args = kids(*a).into_iter().map(|x| self.jtype(x)).collect();
                }
                t
            }
            "scoped_type_identifier" => {
                let k = kids(n);
                k.last().map(|l| self.jtype(*l)).unwrap_or_default()
            }
            "array_type" => {
                let mut t = n.child_by_field_name("element").map(|e| self.jtype(e)).unwrap_or_default();
                t.dims += n.child_by_field_name("dimensions").map_or(1, |d| self.t(d).matches('[').count());
                t
            }
            "annotated_type" => kids(n).last().map(|l| self.jtype(*l)).unwrap_or_default(),
            "wildcard" => JType::named("?"),
            _ => JType::default(),
        }
    }

    /// A method's own type parameters are erased to `JavaType` (generic trait methods would not be object safe).
    fn erase(&self, t: &JType) -> JType {
        if self.erased.contains(&t.name) {
            return JType { name: "Object".into(), args: vec![], dims: t.dims };
        }
        JType { name: t.name.clone(), args: t.args.iter().map(|a| self.erase(a)).collect(), dims: t.dims }
    }

    pub fn rt(&self, t: &JType) -> String {
        let t = &self.erase(t);
        let is_mod = |n: &str| -> Option<(String, bool)> {
            let i = self.idx.resolve(n, self.file)?;
            self.used.borrow_mut().insert(i);
            Some((self.idx.classes[i].rust.clone(), self.idx.classes[i].kind == super::Kind::Interface))
        };
        let mut ext = |n: &str| {
            self.ext.borrow_mut().insert(n.to_string());
        };
        self.map.rust_type(t, &is_mod, &mut ext)
    }

    // ---- scopes
    pub fn declare(&mut self, name: &str, t: JType) {
        self.scopes.last_mut().unwrap().insert(name.to_string(), t);
    }
    fn lookup(&self, name: &str) -> Option<&JType> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    // ---- todo bookkeeping
    fn todo(&mut self, api: &str, java: &str, guess: &str) -> Ex {
        *self.stats.todo.entry(api.to_string()).or_default() += 1;
        let g = if guess.is_empty() { "unmapped" } else { guess };
        Ex {
            code: format!("todo!({})", rstr(&esc(&format!("java: {}; horizon: {g}", one_line(java))))),
            poisoned: true,
            ..Default::default()
        }
    }
    fn silent_todo(&self, java: &str, why: &str) -> Ex {
        Ex { code: format!("todo!({})", rstr(&esc(&format!("java: {}; horizon: {why}", one_line(java))))), poisoned: true, ..Default::default() }
    }
    fn mapped(&mut self, api: &str) {
        *self.stats.mapped.entry(api.to_string()).or_default() += 1;
    }

    /// The hint for a todo on a known receiver type: an unverified mapping row, else `guess`.
    fn guess_for(&self, owner: &str, name: &str, argc: usize) -> String {
        match self.map.hint(owner, name, argc) {
            Some(r) => format!("unverified guess (not checked against the Horizon API): `{}`{}", r.template, if r.note.is_empty() { String::new() } else { format!(" ({})", r.note) }),
            None => self.guess(name, argc),
        }
    }

    fn guess(&self, name: &str, argc: usize) -> String {
        match self.map.guess(name, argc) {
            Some((o, r)) => format!("{o}.{name} maps to `{}` on another receiver type", r.template),
            None => format!("unmapped (try `{}`)", snake(name)),
        }
    }

    // ---- expressions
    /// Translates an expression. `cond_ok` stays set only through `(..)`, `&&` and `instanceof`, so a
    /// pattern binding can become a `let` in an `if` condition (let chains, edition 2024).
    pub fn expr(&mut self, n: Node) -> Ex {
        let keep = matches!(n.kind(), "parenthesized_expression" | "instanceof_expression")
            || (n.kind() == "binary_expression" && n.child_by_field_name("operator").is_some_and(|o| self.t(o) == "&&"));
        let saved = self.cond_ok;
        if !keep {
            self.cond_ok = false;
        }
        let r = self.expr_inner(n);
        self.cond_ok = saved;
        r
    }

    /// `x instanceof T` and `x instanceof T t`: a downcast through `AsAny` on the mod's own types, a
    /// `todo!` (named by the type) for types with no Rust form to test against.
    fn instance_of(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        let left = n.child_by_field_name("left").unwrap();
        let mut name: Option<&str> = None;
        let mut ty = n.child_by_field_name("right").map(|r| self.jtype(r)).unwrap_or_default();
        for c in kids(n) {
            if Some(c) == n.child_by_field_name("left") || Some(c) == n.child_by_field_name("right") {
                continue;
            }
            match c.kind() {
                "identifier" => name = Some(self.t(c)),
                "type_pattern" | "pattern" => {
                    // `Type name` inside a pattern node
                    for p in kids(c) {
                        if p.kind() == "identifier" {
                            name = Some(self.t(p));
                        } else if ty.is_unknown() {
                            ty = self.jtype(p);
                        }
                    }
                }
                "record_pattern" => return self.todo(&format!("instanceof.{}", ty.name), text, "record pattern"),
                _ => {}
            }
        }
        let l = self.expr(left);
        if let Some(nm) = name {
            self.declare(nm, ty.clone());
        }
        let mut e = Ex { ty: JType::named("boolean"), ..Default::default() };
        let target = self.idx.resolve(&ty.name, self.file);
        // a vanilla block class: membership of Horizon's generated `horizon:class/*` block tag
        if target.is_none() && !l.poisoned && let Some(tag) = super::map::block_class_tag(&ty.name) {
            let test = format!("host.block_in_tag({}, \"{tag}\").unwrap_or(false)", l.code);
            self.mapped(&format!("instanceof.{}", ty.name));
            match name {
                None => e.code = test,
                Some(nm) if self.cond_ok => e.code = format!("let Some({}) = {test}.then_some({})", rust_ident(&snake(nm)), l.code),
                Some(nm) => {
                    let rn = rust_ident(&snake(nm));
                    self.pending_after.push((format!("let {rn} = {};", l.code), nm.to_string(), ty.clone()));
                    e.bind = Some((rn, format!("{test}.then_some({})", l.code)));
                    e.code = test;
                }
            }
            return e;
        }
        // a player type: the entity's type key (no registrar key needed), and the player found by its UUID for a binding
        if target.is_none() && !l.poisoned && matches!(ty.name.as_str(), "Player" | "ServerPlayer" | "LocalPlayer" | "AbstractClientPlayer" | "RemotePlayer") {
            let ent = format!("{}.into()", atom(&l.code));
            let test = format!("host.entity_kind({ent}).is_some_and(|k| host.entity_type_key_id(k) == \"minecraft:player\")");
            let bind = format!("host.entity_uuid({ent}).and_then(|u| host.player(u))");
            self.mapped(&format!("instanceof.{}", ty.name));
            match name {
                None => e.code = test,
                Some(nm) if self.cond_ok => e.code = format!("let Some({}) = {bind}", rust_ident(&snake(nm))),
                Some(nm) => {
                    let rn = rust_ident(&snake(nm));
                    self.pending_after.push((format!("let {rn} = {bind}.unwrap();"), nm.to_string(), ty.clone()));
                    e.bind = Some((rn, bind));
                    e.code = test;
                }
            }
            return e;
        }
        let is_iface = target.is_some_and(|i| self.idx.classes[i].kind == super::Kind::Interface);
        let rty = self.rt(&ty);
        if l.poisoned && !l.is_type || rty == "JavaType" || is_iface || ty.is_unknown() {
            let what = if is_iface { "interface: no Rust type to test against (give the implementors a marker method)" } else { "type with no Rust form to test against" };
            let mut t = self.todo(&format!("instanceof.{}", ty.name), text, what);
            t.ty = e.ty;
            return t;
        }
        let owner_iface = self.idx.resolve(&l.ty.name, self.file).is_some_and(|i| self.idx.classes[i].kind == super::Kind::Interface);
        let recv = if owner_iface { format!("{}.as_ref().as_any()", atom(&l.code)) } else { format!("{}.as_any()", atom(&l.code)) };
        match name {
            None => e.code = format!("{recv}.is::<{rty}>()"),
            Some(nm) if self.cond_ok => e.code = format!("let Some({}) = {recv}.downcast_ref::<{rty}>()", rust_ident(&snake(nm))),
            Some(nm) => {
                // not a place a `let` can go (negated, `||`, a value): the test now, the binding after the `if`
                let rn = rust_ident(&snake(nm));
                self.pending_after.push((format!("let {rn} = {recv}.downcast_ref::<{rty}>().unwrap();"), nm.to_string(), ty.clone()));
                e.code = format!("{recv}.is::<{rty}>()");
                e.bind = Some((rn, format!("{recv}.downcast_ref::<{rty}>()")));
            }
        }
        e
    }

    /// `this::m`, `Own::m`, `Own::new`: a closure over the own-class method (its arity is the method's),
    /// a path for a static one; a reference to a class that is not translated is a todo named by it.
    fn method_ref(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        let k = kids(n);
        let owner = k.first().map(|f| self.t(*f)).unwrap_or("");
        let m = k.get(1).map_or("new", |m| self.t(*m));
        let params = |arity: usize| (0..arity).map(|i| format!("a{i}")).collect::<Vec<_>>();
        if owner == "this" {
            let found = self.idx.classes[self.cls_idx].methods.get(m).filter(|v| v.len() == 1).map(|v| v[0].arity).and_then(|a| self.idx.lookup_method(self.cls_idx, m, a).map(|h| (a, h.hops, h.owner, h.item.rust.clone())));
            if let Some((arity, hops, owner_i, rust)) = found {
                self.used.borrow_mut().insert(owner_i);
                let p = params(arity);
                let args = self.own_args(m, arity, &p, &[]);
                return Ex { code: format!("|{}| {}.{rust}({args})", p.join(", "), self.self_path(hops)), ..Default::default() };
            }
            return self.todo(&format!("this::{m}"), text, "a method of a superclass that is not translated");
        }
        let Some(i) = self.idx.resolve(owner, self.file) else {
            return self.todo(&format!("{owner}::ref"), text, "a reference to a class this mod does not translate");
        };
        self.used.borrow_mut().insert(i);
        let c = &self.idx.classes[i];
        if m == "new" {
            return Ex { code: format!("{}::{}", c.rust, c.ctors.first().map_or("new", |x| x.1.as_str())), ..Default::default() };
        }
        let rows: Vec<&super::MethodInfo> = c.methods.get(m).map(|v| v.iter().collect()).unwrap_or_default();
        match rows.as_slice() {
            [one] if one.is_static => Ex { code: format!("{}::{}", c.static_owner(), one.rust), ..Default::default() },
            [one] => {
                // `Own::instanceMethod`: the first argument is the receiver
                let p = params(one.arity + 1);
                let args = self.own_args(m, one.arity, &p[1..], &[]);
                Ex { code: format!("|{}| a0.{}({args})", p.join(", "), one.rust), ..Default::default() }
            }
            _ => self.todo(&format!("{owner}::ref"), text, "an overloaded method: write the closure"),
        }
    }

    /// A condition (`if`, `while`, `?:`): pattern bindings may be `let`s in it.
    fn cond(&mut self, n: Node) -> Ex {
        self.cond_ok = true;
        let e = self.expr(n);
        self.cond_ok = false;
        e
    }

    fn expr_inner(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        match n.kind() {
            "identifier" => self.ident(text, false),
            "this" => Ex { code: if self.in_ctor { "this".into() } else { "self".into() }, ty: JType::named(&self.cls.name), ..Default::default() },
            "super" => self.silent_todo(text, "super"),
            "true" | "false" => Ex { code: text.to_string(), ty: JType::named("boolean"), ..Default::default() },
            "null_literal" => Ex { code: "None".into(), ..Default::default() },
            "decimal_integer_literal" | "hex_integer_literal" | "octal_integer_literal" | "binary_integer_literal" => {
                let long = text.ends_with(['l', 'L']);
                let mut c = text.trim_end_matches(['l', 'L']).to_string();
                if text.starts_with("0") && text.len() > 1 && text.chars().all(|c| c.is_ascii_digit() || c == '_') {
                    c = format!("0o{}", &c[1..]);
                }
                Ex { code: if long { format!("{c}_i64") } else { c }, ty: JType::named(if long { "long" } else { "int" }), ..Default::default() }
            }
            "decimal_floating_point_literal" | "hex_floating_point_literal" => {
                let f = text.ends_with(['f', 'F']);
                let mut c = text.trim_end_matches(['f', 'F', 'd', 'D']).to_string();
                if !c.contains(['.', 'e', 'E']) {
                    c.push_str(".0");
                }
                Ex { code: if f { format!("{c}_f32") } else { c }, ty: JType::named(if f { "float" } else { "double" }), ..Default::default() }
            }
            "character_literal" => Ex { code: text.to_string(), ty: JType::named("char"), ..Default::default() },
            "string_literal" => {
                let s = text.replace("\\u", "\\u{").to_string();
                // `\uXXXX` becomes `\u{XXXX}`
                let mut out = String::new();
                let mut it = s.split("\\u{");
                out.push_str(it.next().unwrap_or(""));
                for part in it {
                    let (hex, rest) = part.split_at(part.len().min(4));
                    out.push_str(&format!("\\u{{{hex}}}{rest}"));
                }
                Ex { code: format!("{out}.to_string()"), ty: JType::named("String"), is_str_lit: true, ..Default::default() }
            }
            "text_block" => Ex { code: format!("{}.to_string()", rstr(text.trim_matches('"'))), ty: JType::named("String"), is_str_lit: true, ..Default::default() },
            "parenthesized_expression" => {
                let e = self.expr(kids(n)[0]);
                Ex { code: format!("({})", e.code), ..e }
            }
            "field_access" => self.field_access(n),
            "scoped_identifier" => self.silent_todo(text, "qualified name"),
            "method_invocation" => self.call(n),
            "object_creation_expression" => self.creation(n),
            "array_access" => {
                let a = self.expr(n.child_by_field_name("array").unwrap());
                let i = self.expr(n.child_by_field_name("index").unwrap());
                let mut ty = a.ty.clone();
                ty.dims = ty.dims.saturating_sub(1);
                Ex { code: format!("{}[{} as usize]", atom(&a.code), i.code), ty, poisoned: a.poisoned, ..Default::default() }
            }
            "array_creation_expression" => self.array_creation(n),
            "array_initializer" => {
                let items: Vec<String> = kids(n).into_iter().map(|c| self.expr(c).code).collect();
                Ex { code: format!("vec![{}]", items.join(", ")), ..Default::default() }
            }
            "ternary_expression" => {
                let c = self.cond(n.child_by_field_name("condition").unwrap());
                let a = self.expr(n.child_by_field_name("consequence").unwrap());
                let b = self.expr(n.child_by_field_name("alternative").unwrap());
                let ty = if a.ty.is_unknown() { b.ty.clone() } else { a.ty.clone() };
                Ex { code: format!("if {} {{ {} }} else {{ {} }}", c.code, a.code, b.code), ty, poisoned: a.poisoned || b.poisoned, ..Default::default() }
            }
            "unary_expression" => {
                let op = self.t(n.child_by_field_name("operator").unwrap());
                let e = self.expr(n.child_by_field_name("operand").unwrap());
                let (code, ty) = match op {
                    "!" => (format!("!{}", atom(&e.code)), JType::named("boolean")),
                    "~" => (format!("!{}", atom(&e.code)), e.ty.clone()),
                    "+" => (e.code.clone(), e.ty.clone()),
                    _ => (format!("-{}", atom(&e.code)), e.ty.clone()),
                };
                Ex { code, ty, poisoned: e.poisoned, ..Default::default() }
            }
            "update_expression" => {
                let k = all_kids(n);
                let prefix = k.first().is_some_and(|f| matches!(self.t(*f), "++" | "--"));
                let op = if text.contains("++") { "+=" } else { "-=" };
                let target = k.iter().find(|c| c.is_named()).unwrap();
                let e = self.expr(*target);
                self.tmp += 1;
                let step = self.incr(&e, op == "+=");
                let code = if prefix {
                    format!("{{ {step} {} }}", e.code)
                } else {
                    format!("{{ let t{} = {}; {step} t{} }}", self.tmp, e.code, self.tmp)
                };
                Ex { code, ty: e.ty, ..Default::default() }
            }
            "assignment_expression" => {
                let s = self.assignment(n);
                let l = self.lhs(n.child_by_field_name("left").unwrap());
                Ex { code: format!("{{ {s} {} }}", l.code), ty: l.ty, ..Default::default() }
            }
            "binary_expression" => self.binary(n),
            "cast_expression" => {
                let ty = self.jtype(n.child_by_field_name("type").unwrap());
                let e = self.expr(n.child_by_field_name("value").unwrap());
                if ty.name == "char" && ty.dims == 0 && e.ty.name != "char" {
                    Ex { code: format!("char::from_u32(({}) as u32).unwrap_or('\\0')", e.code), ty, poisoned: e.poisoned, ..Default::default() }
                } else if JavaMap::is_primitive(&ty.name) && ty.dims == 0 {
                    Ex { code: format!("{} as {}", atom(&e.code), self.rt(&ty)), ty, poisoned: e.poisoned, ..Default::default() }
                } else {
                    Ex { ty, ..e }
                }
            }
            "instanceof_expression" => self.instance_of(n),
            "lambda_expression" => self.lambda(n),
            "method_reference" => self.method_ref(n),
            "class_literal" => self.silent_todo(text, "class literal"),
            "switch_expression" | "switch_statement" => self.switch(n, true),
            _ => self.todo(&format!("expr:{}", n.kind()), text, ""),
        }
    }

    fn ident(&mut self, name: &str, lhs: bool) -> Ex {
        if let Some(t) = self.lookup(name) {
            return Ex { code: rust_ident(&snake(name)), ty: t.clone(), ..Default::default() };
        }
        if let Some(e) = self.member_field(name) {
            return e;
        }
        if name.chars().next().is_some_and(|c| c.is_uppercase()) && !name.chars().all(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit()) {
            return Ex { code: name.to_string(), ty: JType::named(name), is_type: true, ..Default::default() };
        }
        if lhs {
            return Ex { code: rust_ident(&snake(name)), ..Default::default() };
        }
        match self.cls.root_super.clone() {
            Some(sup) => self.vanilla_member(&sup, name, name),
            None => self.todo("ident", name, "a static import of an unresolved class, or an unknown name"),
        }
    }

    /// A field of the vanilla class this one extends (`level`, `worldPosition` of a block entity): a
    /// todo named `Super.field` so the gap list ranks it with the calls on that class.
    fn vanilla_member(&mut self, sup: &str, field: &str, java: &str) -> Ex {
        if let Some(r) = self.map.field(sup, field).cloned() {
            self.mapped(&format!("{sup}.{field}"));
            return Ex { code: r.template.clone(), ty: JType::named(&r.ret), ..Default::default() };
        }
        let g = format!("an inherited field of the vanilla `{sup}`; the Horizon Part or hook gives it by another route");
        self.todo(&format!("{sup}.{field}"), java, &g)
    }

    /// Whether the class's unresolved superclass is a vanilla class (a statement-level `super.m()` is then a no-op here).
    fn vanilla_super_noop(&self, _call: Node) -> bool {
        self.cls.superclass.is_some()
    }

    /// The argument list of a call to an own-class method: the `host` goes first for methods that take it.
    fn own_args(&self, name: &str, argc: usize, argcode: &[String], ptypes: &[JType]) -> String {
        self.host_edges.borrow_mut().push((name.to_string(), argc));
        let a = boxed_args(argcode, ptypes);
        if self.idx.host_methods.contains(&(name.to_string(), argc)) {
            if a.is_empty() { "host".to_string() } else { format!("host, {a}") }
        } else {
            a
        }
    }

    /// `self`, or `self.super_.super_` for a member `hops` superclasses up.
    fn self_path(&self, hops: usize) -> String {
        format!("{}{}", if self.in_ctor { "this" } else { "self" }, ".super_".repeat(hops))
    }

    fn owner_path(&self, owner: usize) -> String {
        let c = &self.idx.classes[owner];
        if owner == self.cls_idx && c.kind != super::Kind::Interface { "Self".to_string() } else { c.static_owner() }
    }

    fn static_field_ex(&mut self, owner: usize, name: &str, f: &super::FieldInfo) -> Ex {
        self.used.borrow_mut().insert(owner);
        let code = format!("{}::{}{}", self.owner_path(owner), name_const(name, f.konst), if f.konst { "" } else { "()" });
        Ex { code, ty: f.ty.clone(), stat: !f.konst, ..Default::default() }
    }

    /// A bare name that is a field or enum constant of this class, its superclasses and interfaces,
    /// a static of an enclosing class, or a static import.
    fn member_field(&mut self, name: &str) -> Option<Ex> {
        if let Some(h) = self.idx.lookup_field(self.cls_idx, name) {
            let (owner, hops, f) = (h.owner, h.hops, h.item);
            if f.is_static {
                return Some(self.static_field_ex(owner, name, f));
            }
            if !self.is_static {
                if self.idx.classes[owner].kind == super::Kind::Enum {
                    return Some(Ex { code: format!("{}.{}()", self.self_path(hops), self.idx.classes[owner].accessor(name)), ty: f.ty.clone(), ..Default::default() });
                }
                return Some(Ex { code: format!("{}.{}", self.self_path(hops), rust_ident(&snake(name))), ty: f.ty.clone(), ..Default::default() });
            }
        }
        if self.cls.variants.iter().any(|v| v == name) {
            return Some(Ex { code: format!("Self::{name}"), ty: JType::named(&self.cls.name), ..Default::default() });
        }
        let mut o = self.cls.outer_idx;
        while let Some(oi) = o {
            if let Some(h) = self.idx.lookup_field(oi, name)
                && h.item.is_static
            {
                return Some(self.static_field_ex(h.owner, name, h.item));
            }
            o = self.idx.classes[oi].outer_idx;
        }
        for (owner, member) in self.file.static_imports.iter() {
            if member.as_deref().is_some_and(|m| m != name) {
                continue;
            }
            if let Some(oi) = self.idx.by_fqn(owner) {
                if let Some(h) = self.idx.lookup_field(oi, name)
                    && h.item.is_static
                {
                    return Some(self.static_field_ex(h.owner, name, h.item));
                }
                if self.idx.classes[oi].variants.iter().any(|v| v == name) {
                    self.used.borrow_mut().insert(oi);
                    return Some(Ex { code: format!("{}::{name}", self.idx.classes[oi].rust), ty: JType::named(&self.idx.classes[oi].name), ..Default::default() });
                }
            } else if let Some(r) = self.map.field(owner.rsplit('.').next().unwrap_or(owner), name) {
                let simple = owner.rsplit('.').next().unwrap_or(owner).to_string();
                self.mapped(&format!("{simple}.{name}"));
                return Some(Ex { code: r.template.clone(), ty: JType::named(&r.ret), ..Default::default() });
            }
        }
        None
    }

    fn lhs(&mut self, n: Node) -> Ex {
        match n.kind() {
            "identifier" => self.ident(self.t(n), true),
            _ => self.expr(n),
        }
    }

    fn field_access(&mut self, n: Node) -> Ex {
        let obj = n.child_by_field_name("object").unwrap();
        let field = self.t(n.child_by_field_name("field").unwrap());
        let text = self.t(n);
        if obj.kind() == "super" {
            if let Some(s) = self.cls.super_idx
                && let Some(h) = self.idx.lookup_field(s, field)
                && !h.item.is_static
            {
                return Ex { code: format!("{}.{}", self.self_path(1 + h.hops), rust_ident(&snake(field))), ty: h.item.ty.clone(), ..Default::default() };
            }
            return self.todo(&format!("super.{field}"), text, "a field of an unresolved superclass");
        }
        let o = self.expr(obj);
        if o.poisoned && !o.is_type {
            return self.silent_todo(text, "receiver unresolved");
        }
        if o.is_type {
            let owner = o.ty.name.clone();
            if let Some(i) = self.idx.resolve(&owner, self.file) {
                self.used.borrow_mut().insert(i);
                let c = &self.idx.classes[i];
                if let Some(h) = self.idx.lookup_field(i, field) {
                    return self.static_field_ex(h.owner, field, h.item);
                }
                if c.variants.iter().any(|v| v == field) {
                    return Ex { code: format!("{}::{}", c.rust, field), ty: JType::named(&owner), ..Default::default() };
                }
                // a nested type: `Outer.Inner.X`
                if let Some(j) = self.idx.resolve(field, self.file) {
                    return Ex { code: self.idx.classes[j].rust.clone(), ty: JType::named(field), is_type: true, ..Default::default() };
                }
                return self.todo(&format!("{owner}.{field}"), text, "field not found in the class (inherited?)");
            }
            if let Some(r) = self.map.field(&owner, field) {
                self.mapped(&format!("{owner}.{field}"));
                return Ex { code: r.template.clone(), ty: JType::named(&r.ret), ..Default::default() };
            }
            if field.chars().next().is_some_and(|c| c.is_uppercase()) && !field.chars().all(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit()) {
                return Ex { code: format!("{owner}::{field}"), ty: JType::named(field), is_type: true, ..Default::default() };
            }
            return self.todo(&format!("{owner}.{field}"), text, "unmapped (static field)");
        }
        if field == "length" && o.ty.dims > 0 {
            return Ex { code: format!("{}.len() as i32", atom(&o.code)), ty: JType::named("int"), ..Default::default() };
        }
        let owner = o.ty.name.clone();
        if let Some(i) = self.idx.resolve(&owner, self.file) {
            self.used.borrow_mut().insert(i);
            return match self.idx.lookup_field(i, field) {
                Some(h) if h.item.is_static => self.static_field_ex(h.owner, field, h.item),
                Some(h) if self.idx.classes[h.owner].kind == super::Kind::Enum => {
                    Ex { code: format!("{}.{}()", atom(&o.code), self.idx.classes[h.owner].accessor(field)), ty: h.item.ty.clone(), ..Default::default() }
                }
                Some(h) => Ex { code: format!("{}{}.{}", atom(&o.code), ".super_".repeat(h.hops), rust_ident(&snake(field))), ty: h.item.ty.clone(), ..Default::default() },
                None => {
                    // not declared in the class or a translated superclass: a member of the vanilla class it extends
                    match self.idx.classes[i].root_super.clone() {
                        Some(sup) => self.vanilla_member(&sup, field, text),
                        None => Ex { code: format!("{}.{}", atom(&o.code), rust_ident(&snake(field))), ty: JType::default(), ..Default::default() },
                    }
                }
            };
        }
        if o.ty.is_unknown() {
            return self.todo(&format!("?.{field}"), text, "receiver type unknown");
        }
        if let Some(r) = self.map.field(&owner, field) {
            self.mapped(&format!("{owner}.{field}"));
            return Ex { code: fill(&r.template, &[atom(&o.code)]), ty: JType::named(&r.ret), ..Default::default() };
        }
        self.todo(&format!("{owner}.{field}"), text, "unmapped (field)")
    }

    fn args(&mut self, n: Node) -> Vec<Ex> {
        match n.child_by_field_name("arguments") {
            Some(a) => kids(a).into_iter().map(|c| self.expr(c)).collect(),
            None => vec![],
        }
    }

    fn args_of(&mut self, n: Node) -> Vec<String> {
        self.args(n).into_iter().map(|a| a.code).collect()
    }

    fn call(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        let name = self.t(n.child_by_field_name("name").unwrap());
        let args = self.args(n);
        let argc = args.len();
        let argcode: Vec<String> = args.iter().map(arg_code).collect();
        let Some(obj) = n.child_by_field_name("object") else {
            if let Some(e) = self.member_call(name, &args, &argcode) {
                return e;
            }
            if let Some(sup) = self.cls.root_super.clone() {
                // an inherited method of the vanilla class this one extends
                let g = self.guess_for(&sup, name, argc);
                return self.todo(&format!("{sup}.{name}"), text, &g);
            }
            let g = self.guess(name, argc);
            return self.todo(&format!("?.{name}"), text, &g);
        };
        if obj.kind() == "super" {
            if let Some(s) = self.cls.super_idx
                && let Some(h) = self.idx.lookup_method(s, name, argc)
                && !h.item.is_static
            {
                self.used.borrow_mut().insert(h.owner);
                let code = format!("{}.{}({})", self.self_path(1 + h.hops), h.item.rust, self.own_args(name, argc, &argcode, &h.item.ptypes));
                return Ex { code, ty: h.item.ret.clone(), ..Default::default() };
            }
            return self.todo(&format!("super.{name}"), text, "the parent class's behaviour (an unresolved superclass): inline it or call the vanilla default");
        }
        let r = self.expr(obj);
        if r.poisoned && !r.is_type {
            return self.silent_todo(text, "receiver unresolved");
        }
        let owner = r.ty.name.clone();
        let recv = atom(&r.code);
        if let Some(i) = self.idx.resolve(&owner, self.file) {
            self.used.borrow_mut().insert(i);
            if let Some(h) = self.idx.lookup_method(i, name, argc) {
                let m = h.item;
                self.used.borrow_mut().insert(h.owner);
                let code = if r.is_type {
                    format!("{}::{}({})", self.idx.classes[h.owner].static_owner(), m.rust, self.own_args(name, argc, &argcode, &m.ptypes))
                } else {
                    format!("{recv}.{}({})", m.rust, self.own_args(name, argc, &argcode, &m.ptypes))
                };
                return Ex { code, ty: m.ret.clone(), ..Default::default() };
            }
        }
        if r.ty.is_unknown() {
            let g = self.guess(name, argc);
            return self.todo(&format!("?.{name}"), text, &g);
        }
        // `Component.translatable(key, args..)`: each argument as a `Text`; an `Object...` array passed on has no such form (a todo)
        if owner == "Component" && name == "translatable" && argc > 1
            && let Some(texts) = args[1..].iter().zip(&argcode[1..]).map(|(a, code)| as_text(&a.ty, code)).collect::<Option<Vec<_>>>()
        {
            self.mapped("Component.translatable");
            return Ex { code: format!("mod_api::Text::translate({}, vec![{}])", argcode[0], texts.join(", ")), ty: JType::named("MutableComponent"), ..Default::default() };
        }
        let usable = |row: &&super::map::Row| !row.template.contains("format!($*)") || args.first().is_some_and(|f| f.is_str_lit);
        // an overload picked by its argument types (`is(TagKey)`) before the row of that arity
        let typed = format!("{name}({})", args.iter().map(|a| a.ty.name.as_str()).collect::<Vec<_>>().join(","));
        let found = self.map.call_owner(&owner, &typed, argc).or_else(|| self.map.call_owner(&owner, name, argc));
        if let Some((row_owner, row)) = found.filter(|(_, row)| usable(row)) {
            // an Entity row on a Player, LivingEntity, Mob or ItemEntity handle goes through `.entity()`
            let recv = if row_owner == "Entity" && owner != "Entity" && !r.is_type && matches!(owner.as_str(), "Player" | "ServerPlayer" | "LocalPlayer" | "AbstractClientPlayer" | "RemotePlayer" | "LivingEntity" | "Mob" | "ItemEntity") {
                format!("{recv}.entity()")
            } else {
                recv
            };
            let mut a = vec![if r.is_type { String::new() } else { recv }];
            a.extend(argcode);
            if row.template.contains("format!($*)") && args.first().is_some_and(|f| f.is_str_lit) {
                a[1] = a[1].trim_end_matches(".to_string()").to_string();
                // `log.info("{} {}", new Object[]{a, b})`: the varargs array is the argument list
                if a.len() == 3 && a[2].starts_with("vec![") && a[2].ends_with(']') {
                    a[2] = a[2]["vec![".len()..a[2].len() - 1].to_string();
                }
            }
            let mut code = fill(&row.template, &a);
            // a mapped `get` on a map of the mod's own objects hands out the object, not a clone
            if name == "get" && owner.ends_with("Map") && r.ty.args.get(1).is_some_and(|t| self.idx.resolve(&t.name, self.file).is_some()) {
                code = code.trim_end_matches(".cloned()").to_string();
            }
            let lit = fold_literal_format(&row.template, &args);
            if let Some(l) = &lit {
                code = l.clone();
            }
            let ty = elem_ret(&r.ty, name, argc, &row.ret);
            self.mapped(&format!("{owner}.{name}"));
            return Ex { code, ty, is_str_lit: lit.is_some(), ..Default::default() }.tap_todo(self, &owner, name);
        }
        let g = self.guess_for(&owner, name, argc);
        self.todo(&format!("{owner}.{name}"), text, &g)
    }

    /// A call without a receiver: a method of this class, its superclasses and interfaces, of an
    /// enclosing class (statics), or a static import.
    fn member_call(&mut self, name: &str, args: &[Ex], argcode: &[String]) -> Option<Ex> {
        let argc = args.len();
        if let Some(h) = self.idx.lookup_method(self.cls_idx, name, argc) {
            let m = h.item;
            self.used.borrow_mut().insert(h.owner);
            if m.is_static {
                let code = format!("{}::{}({})", self.owner_path(h.owner), m.rust, self.own_args(name, argc, argcode, &m.ptypes));
                return Some(Ex { code, ty: m.ret.clone(), ..Default::default() });
            }
            if !self.is_static {
                let code = format!("{}.{}({})", self.self_path(h.hops), m.rust, self.own_args(name, argc, argcode, &m.ptypes));
                return Some(Ex { code, ty: m.ret.clone(), ..Default::default() });
            }
        }
        let mut o = self.cls.outer_idx;
        while let Some(oi) = o {
            if let Some(h) = self.idx.lookup_method(oi, name, argc)
                && h.item.is_static
            {
                self.used.borrow_mut().insert(h.owner);
                let code = format!("{}::{}({})", self.owner_path(h.owner), h.item.rust, self.own_args(name, argc, argcode, &h.item.ptypes));
                return Some(Ex { code, ty: h.item.ret.clone(), ..Default::default() });
            }
            o = self.idx.classes[oi].outer_idx;
        }
        for (owner, member) in self.file.static_imports.iter() {
            if member.as_deref().is_some_and(|m| m != name) {
                continue;
            }
            if let Some(oi) = self.idx.by_fqn(owner) {
                if let Some(h) = self.idx.lookup_method(oi, name, argc)
                    && h.item.is_static
                {
                    self.used.borrow_mut().insert(h.owner);
                    let code = format!("{}::{}({})", self.idx.classes[h.owner].static_owner(), h.item.rust, self.own_args(name, argc, argcode, &h.item.ptypes));
                    return Some(Ex { code, ty: h.item.ret.clone(), ..Default::default() });
                }
            } else {
                let simple = owner.rsplit('.').next().unwrap_or(owner).to_string();
                let usable = |row: &&super::map::Row| !row.template.contains("format!($*)") || args.first().is_some_and(|f| f.is_str_lit);
                if let Some(row) = self.map.call(&simple, name, argc).filter(usable) {
                    let mut a = vec![String::new()];
                    a.extend(argcode.iter().cloned());
                    let code = fill(&row.template, &a);
                    self.mapped(&format!("{simple}.{name}"));
                    return Some(Ex { code, ty: JType::named(&row.ret), ..Default::default() }.tap_todo(self, &simple, name));
                }
            }
        }
        None
    }

    fn creation(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        let ty = self.jtype(n.child_by_field_name("type").unwrap());
        let args = self.args(n);
        let argcode: Vec<String> = args.iter().map(arg_code).collect();
        if n.child_by_field_name("body").is_some() || kids(n).iter().any(|c| c.kind() == "class_body") {
            return self.todo(&format!("{}.anonymous", ty.name), text, "an anonymous class: a closure or a small struct implementing the trait");
        }
        if let Some(i) = self.idx.resolve(&ty.name, self.file) {
            self.used.borrow_mut().insert(i);
            let c = &self.idx.classes[i];
            let rust = c.ctor_name(args.len());
            let ptypes = c.ctors.iter().position(|(a, _)| *a == args.len()).and_then(|k| c.ctor_ptypes.get(k)).cloned().unwrap_or_default();
            return Ex { code: format!("{}::{rust}({})", c.rust, boxed_args(&argcode, &ptypes)), ty, ..Default::default() };
        }
        if let Some(row) = self.map.call(&ty.name, "new", args.len()) {
            let mut a = vec![String::new()];
            a.extend(argcode);
            self.mapped(&format!("{}.new", ty.name));
            let code = fill(&row.template, &a);
            return Ex { code, ty: JType { name: if row.ret.is_empty() { ty.name.clone() } else { row.ret.clone() }, args: ty.args, dims: 0 }, ..Default::default() }
                .tap_todo(self, &ty.name, "new");
        }
        let g = format!("unmapped (constructor; add `call\t{}\tnew\t{}\t<template>` to java-map.tsv)", ty.name, args.len());
        let mut e = self.todo(&format!("{}.new", ty.name), text, &g);
        e.ty = ty;
        e
    }

    fn array_creation(&mut self, n: Node) -> Ex {
        let text = self.t(n);
        let ty = n.child_by_field_name("type").map(|t| self.jtype(t)).unwrap_or_default();
        if let Some(v) = n.child_by_field_name("value") {
            let mut e = self.expr(v);
            e.ty = JType { dims: 1, ..ty };
            return e;
        }
        let dims: Vec<Node> = kids(n).into_iter().filter(|c| c.kind() == "dimensions_expr").collect();
        if dims.len() != 1 {
            return self.todo("array.multi", text, "nested vec![vec![..]]");
        }
        let len = self.expr(kids(dims[0])[0]);
        let fill = match ty.name.as_str() {
            "int" | "long" | "short" | "byte" => "0",
            "float" | "double" => "0.0",
            "boolean" => "false",
            "char" => "'\\0'",
            _ => "Default::default()",
        };
        Ex { code: format!("vec![{fill}; {} as usize]", len.code), ty: JType { dims: 1, ..ty }, ..Default::default() }
    }

    fn lambda(&mut self, n: Node) -> Ex {
        let saved_ret = std::mem::take(&mut self.ret_ty); // `return` inside a lambda is the lambda's
        let r = self.lambda_inner(n);
        self.ret_ty = saved_ret;
        r
    }

    fn lambda_inner(&mut self, n: Node) -> Ex {
        let p = n.child_by_field_name("parameters").unwrap();
        self.scopes.push(HashMap::new());
        let mut names = vec![];
        if p.kind() == "identifier" {
            names.push(rust_ident(&snake(self.t(p))));
            self.declare(self.t(p), JType::default());
        } else {
            for c in kids(p) {
                let nm = if c.kind() == "identifier" { c } else { c.child_by_field_name("name").unwrap_or(c) };
                let ty = c.child_by_field_name("type").map(|t| self.jtype(t)).unwrap_or_default();
                self.declare(self.t(nm), ty);
                names.push(rust_ident(&snake(self.t(nm))));
            }
        }
        let body = n.child_by_field_name("body").unwrap();
        let code = if body.kind() == "block" {
            format!("|{}| {}", names.join(", "), self.block(body, self.cur_depth + 1))
        } else {
            let e = self.expr(body);
            format!("|{}| {}", names.join(", "), e.code)
        };
        self.scopes.pop();
        Ex { code, ..Default::default() }
    }

    fn binary(&mut self, n: Node) -> Ex {
        let op = self.t(n.child_by_field_name("operator").unwrap());
        let l = self.expr(n.child_by_field_name("left").unwrap());
        let r = self.expr(n.child_by_field_name("right").unwrap());
        let poisoned = l.poisoned || r.poisoned;
        let bool_t = JType::named("boolean");
        if poisoned && !matches!(op, "&&" | "||") {
            // `todo!() + 1` does not type-check: the unresolved operand makes the whole operation one todo
            let mut e = self.silent_todo(self.t(n), "an operand is unresolved");
            e.ty = if matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") { bool_t } else { l.ty.clone() };
            return e;
        }
        if matches!(op, "==" | "!=") && (r.code == "None" || l.code == "None") {
            let other = if r.code == "None" { &l } else { &r };
            let f = if op == "==" { "is_none" } else { "is_some" };
            if !other.poisoned && !other.ty.is_unknown() && other.ty.name != "Optional" && !is_option_code(&other.code) {
                // a handle or object that this translation never holds as an `Option`: a null check is a constant
                return Ex { code: format!("({} /* null check on a value that is never null here */, {}).1", other.code, op == "!="), ty: bool_t, poisoned, ..Default::default() };
            }
            return Ex { code: format!("{}.{f}()", atom(&other.code)), ty: bool_t, poisoned, ..Default::default() };
        }
        if op == "+" && (l.ty.is_string() || r.ty.is_string() || l.is_str_lit || r.is_str_lit) {
            let strip = |e: &Ex| if e.is_str_lit { e.code.trim_end_matches(".to_string()").to_string() } else { e.code.clone() };
            let (a, b) = (strip(&l), strip(&r));
            // a value with no Display (a handle, a vector, a list) is written with `{:?}`
            let ph = |e: &Ex| {
                let t = if e.ty.is_unknown() { String::new() } else { self.rt(&e.ty) };
                if t.contains("mod_api::") && !t.contains("Text") || t.starts_with('[') || t.starts_with("Vec<") || t.starts_with("Option<") { "{:?}" } else { "{}" }.to_string()
            };
            let fmt = |e: &Ex, c: &str| if e.is_str_lit { c.trim_matches('"').replace('{', "{{").replace('}', "}}") } else { ph(e) };
            let (fa, fb) = (fmt(&l, &a), fmt(&r, &b));
            let mut args = vec![];
            if !l.is_str_lit {
                args.push(a);
            }
            if !r.is_str_lit {
                args.push(b);
            }
            let code = if args.is_empty() { format!("format!(\"{fa}{fb}\")") } else { format!("format!(\"{fa}{fb}\", {})", args.join(", ")) };
            return Ex { code, ty: JType::named("String"), poisoned, ..Default::default() };
        }
        if op == "&&"
            && let Some((name, opt)) = &l.bind
        {
            // `x instanceof T t && use(t)` outside an `if` condition: the binding lives in a closure
            self.pending_after.pop();
            return Ex { code: format!("{opt}.is_some_and(|{name}| {})", r.code), ty: bool_t, poisoned, ..Default::default() };
        }
        let cmp = matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||");
        if !cmp && let Some(e) = self.java_int_op(op, &l, &r, poisoned) {
            return e;
        }
        let (mut lc, mut rc) = (atom(&l.code), atom(&r.code));
        if op == "&&" {
            // a `let` pattern must stay bare in a let chain
            let has_let = |c: &str| c.starts_with("let ") || c.contains(" && let ");
            if has_let(&l.code) {
                lc = l.code.clone();
            }
            if has_let(&r.code) {
                rc = r.code.clone();
            }
        }
        let mut ty = if l.ty.is_unknown() { r.ty.clone() } else { l.ty.clone() };
        if let (Some(a), Some(b)) = (l.ty.rank(), r.ty.rank()) {
            let (wide, rank) = if a >= b { (&l.ty, a) } else { (&r.ty, b) };
            let w = self.rt(wide);
            if a != b && op != "<<" && op != ">>" {
                if a < rank {
                    lc = format!("({} as {w})", l.code);
                } else {
                    rc = format!("({} as {w})", r.code);
                }
            }
            ty = wide.clone();
        }
        let rop = match op {
            ">>>" => {
                return Ex { code: format!("(({} as u32) >> {}) as i32", l.code, r.code), ty, poisoned, ..Default::default() };
            }
            o => o,
        };
        Ex { code: format!("{lc} {rop} {rc}"), ty: if cmp { bool_t } else { ty }, poisoned, ..Default::default() }
    }

    /// `x++` / `x--` as a statement: wrapping on a known integer type.
    fn incr(&self, e: &Ex, plus: bool) -> String {
        let int_t = e.ty.dims == 0 && matches!(e.ty.name.as_str(), "int" | "long" | "short" | "byte" | "Integer" | "Long" | "Short" | "Byte");
        if e.stat {
            let v = if int_t { format!("{}.wrapping_{}(1)", e.code, if plus { "add" } else { "sub" }) } else { format!("{} {} 1", e.code, if plus { "+" } else { "-" }) };
            return format!("{}({v});", setter(&e.code));
        }
        if int_t {
            format!("{0} = {0}.wrapping_{1}(1);", e.code, if plus { "add" } else { "sub" })
        } else {
            format!("{} {}= 1;", e.code, if plus { "+" } else { "-" })
        }
    }

    /// Java integer arithmetic on two known integer types: `+ - * / %` wrap (`MIN / -1` too), shifts
    /// mask their count (`<<`, `>>`, `>>>` on 32 or 64 bits), as in the JVM. `byte` and `short` promote to `int`.
    fn java_int_op(&self, op: &str, l: &Ex, r: &Ex, poisoned: bool) -> Option<Ex> {
        let int_t = |t: &JType| t.dims == 0 && matches!(t.name.as_str(), "int" | "long" | "short" | "byte" | "Integer" | "Long" | "Short" | "Byte");
        if !int_t(&l.ty) || !int_t(&r.ty) {
            return None;
        }
        let long = |t: &JType| matches!(t.name.as_str(), "long" | "Long");
        let shift = matches!(op, "<<" | ">>" | ">>>");
        // the type the operation happens in
        let wide = if shift { if long(&l.ty) { "i64" } else { "i32" } } else if long(&l.ty) || long(&r.ty) { "i64" } else { "i32" };
        let cast = |e: &Ex, from_long: bool| -> String {
            let t = if from_long { "i64" } else { "i32" };
            if e.code.chars().all(|c| c.is_ascii_digit() || c == '_') {
                format!("{}_{wide}", e.code.trim_end_matches("_i64").trim_end_matches("_i32"))
            } else if t == wide && e.ty.rank().is_some_and(|k| k >= 3) {
                atom(&e.code)
            } else {
                format!("({} as {wide})", e.code)
            }
        };
        let lc = cast(l, long(&l.ty));
        let jt = JType::named(if wide == "i64" { "long" } else { "int" });
        let code = match op {
            "+" => format!("{}.wrapping_add({})", atom(&lc), cast(r, long(&r.ty))),
            "-" => format!("{}.wrapping_sub({})", atom(&lc), cast(r, long(&r.ty))),
            "*" => format!("{}.wrapping_mul({})", atom(&lc), cast(r, long(&r.ty))),
            "/" => format!("{}.wrapping_div({})", atom(&lc), cast(r, long(&r.ty))),
            "%" => format!("{}.wrapping_rem({})", atom(&lc), cast(r, long(&r.ty))),
            "<<" => format!("{}.wrapping_shl(({}) as u32)", atom(&lc), r.code),
            ">>" => format!("{}.wrapping_shr(({}) as u32)", atom(&lc), r.code),
            ">>>" => {
                let u = if wide == "i64" { "u64" } else { "u32" };
                format!("(({} as {u}).wrapping_shr(({}) as u32) as {wide})", lc, r.code)
            }
            _ => return None,
        };
        Some(Ex { code, ty: jt, poisoned, ..Default::default() })
    }

    /// `a = b;`, `a += b;` as one statement text (with the semicolon).
    fn assignment(&mut self, n: Node) -> String {
        let op = self.t(n.child_by_field_name("operator").unwrap());
        let l = self.lhs(n.child_by_field_name("left").unwrap());
        let mut r = self.expr(n.child_by_field_name("right").unwrap());
        if op == "=" && super::is_fn_type(&l.ty) {
            r.code = boxed(&r.code);
        }
        let bop = op.trim_end_matches('=');
        if op != "=" && matches!(bop, "+" | "-" | "*" | "/" | "%" | "<<" | ">>" | ">>>")
            && let Some(e) = self.java_int_op(bop, &l, &r, false)
        {
            let lt = self.rt(&l.ty);
            let rhs = if e.ty.name == l.ty.name || (e.ty.name == "int" && l.ty.name == "Integer") || (e.ty.name == "long" && l.ty.name == "Long") { e.code } else { format!("({}) as {lt}", e.code) };
            if l.stat {
                return format!("{}({rhs});", setter(&l.code));
            }
            return format!("{} = {rhs};", l.code);
        }
        if let (Some(a), Some(b)) = (l.ty.rank(), r.ty.rank()) {
            if a != b && a > b {
                r.code = format!("({}) as {}", r.code, self.rt(&l.ty));
            } else if a < b && op != "=" {
                if l.stat {
                    return format!("{}((({} as {}) {} {}) as {});", setter(&l.code), l.code, self.rt(&r.ty), op.trim_end_matches('='), r.code, self.rt(&l.ty));
                }
                return format!("{} = (({} as {}) {} {}) as {};", l.code, l.code, self.rt(&r.ty), op.trim_end_matches('='), r.code, self.rt(&l.ty));
            }
        }
        if l.stat {
            // a static that is not a constant lives in a cell (see the class's `set_X`); the getter's borrow ends before the setter's
            return match op {
                "=" => format!("{}({});", setter(&l.code), r.code),
                "+=" if l.ty.is_string() => format!("{}({} + &({}));", setter(&l.code), l.code, r.code.trim_end_matches(".to_string()")),
                _ => format!("{}({} {} {});", setter(&l.code), atom(&l.code), op.trim_end_matches('='), atom(&r.code)),
            };
        }
        if op == ">>>=" {
            return format!("{0} = (({0} as u32) >> {1}) as i32;", l.code, r.code);
        }
        if op == "+=" && l.ty.is_string() {
            return format!("{} += &({});", l.code, r.code.trim_end_matches(".to_string()"));
        }
        if op == "=" && !r.code.ends_with(".0") && matches!(l.ty.name.as_str(), "double" | "float") && r.ty.name == "int" && r.code.chars().all(|c| c.is_ascii_digit()) {
            r.code.push_str(".0");
        }
        format!("{} {op} {};", l.code, r.code)
    }

    // ---- statements
    pub fn block(&mut self, n: Node, depth: usize) -> String {
        self.scopes.push(HashMap::new());
        let mut out = String::from("{\n");
        for s in kids(n) {
            if s.kind() == "line_comment" || s.kind() == "block_comment" {
                continue;
            }
            self.stmt(s, &mut out, depth);
        }
        out.push_str(&format!("{}}}", "    ".repeat(depth - 1)));
        self.scopes.pop();
        out
    }

    fn body(&mut self, n: Node, depth: usize) -> String {
        if n.kind() == "block" {
            self.block(n, depth + 1)
        } else {
            self.scopes.push(HashMap::new());
            let mut out = String::from("{\n");
            self.stmt(n, &mut out, depth + 1);
            out.push_str(&format!("{}}}", "    ".repeat(depth)));
            self.scopes.pop();
            out
        }
    }

    fn java_comment(&self, n: Node, out: &mut String, depth: usize) {
        let pad = "    ".repeat(depth);
        let lines: Vec<&str> = self.t(n).lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if i == 6 {
                out.push_str(&format!("{pad}//~ java: ... ({} more lines)\n", lines.len() - 6));
                break;
            }
            out.push_str(&format!("{pad}//~ java: {}\n", l.trim()));
        }
    }

    /// Counts a leaf statement: its Java lines, and whether it translated without a `todo!`.
    fn count(&mut self, n: Node, todos_before: usize) {
        let lines = n.end_position().row - n.start_position().row + 1;
        let ok = self.stats.todo_total() == todos_before;
        self.stats.stmts += 1;
        self.stats.lines += lines;
        if ok {
            self.stats.stmts_ok += 1;
            self.stats.lines_ok += lines;
        }
    }

    pub fn stmt(&mut self, n: Node, out: &mut String, depth: usize) {
        let p0 = self.pending_after.len();
        let saved_depth = std::mem::replace(&mut self.cur_depth, depth);
        self.stmt_inner(n, out, depth);
        self.cur_depth = saved_depth;
        if n.kind() != "if_statement" {
            self.pending_after.truncate(p0);
        }
    }

    fn stmt_inner(&mut self, n: Node, out: &mut String, depth: usize) {
        let pad = "    ".repeat(depth);
        let before = self.stats.todo_total();
        match n.kind() {
            "block" => {
                let b = self.block(n, depth + 1);
                out.push_str(&format!("{pad}{b}\n"));
            }
            "expression_statement" => {
                self.java_comment(n, out, depth);
                let e = kids(n)[0];
                let code = match e.kind() {
                    "assignment_expression" => self.assignment(e),
                    "update_expression" => {
                        let k = all_kids(e);
                        let target = k.iter().find(|c| c.is_named()).unwrap();
                        let t = self.expr(*target);
                        self.incr(&t, self.t(e).contains("++"))
                    }
                    "switch_expression" | "switch_statement" => {
                        let c = self.switch(e, false).code;
                        if c.starts_with("match") { c } else { format!("{c};") }
                    }
                    "method_invocation" if e.child_by_field_name("object").is_some_and(|o| o.kind() == "super") && self.cls.super_idx.is_none() && self.vanilla_super_noop(e) => {
                        // `super.m(args);` on a vanilla superclass: the vanilla default runs unless the hook overrides it
                        let name = self.t(e.child_by_field_name("name").unwrap());
                        let args = self.args_of(e);
                        self.mapped(&format!("super.{name} (vanilla default)"));
                        let a = if args.is_empty() { String::new() } else { format!("\n{pad}let _ = ({},);", args.join(", ")) };
                        format!("// super.{name}(..): the vanilla default; a Horizon hook runs it unless the mod overrides the behaviour{a}")
                    }
                    _ => {
                        let x = self.expr(e);
                        if x.code.ends_with('}') && x.code.starts_with("match") { x.code } else { format!("{};", x.code) }
                    }
                };
                out.push_str(&format!("{pad}{code}\n"));
                self.count(n, before);
            }
            "local_variable_declaration" => {
                self.java_comment(n, out, depth);
                let ty = self.jtype(n.child_by_field_name("type").unwrap());
                for d in kids(n).into_iter().filter(|c| c.kind() == "variable_declarator") {
                    let name = self.t(d.child_by_field_name("name").unwrap());
                    let mut t = ty.clone();
                    if let Some(dm) = d.child_by_field_name("dimensions") {
                        t.dims += self.t(dm).matches('[').count();
                    }
                    let rn = rust_ident(&snake(name));
                    match d.child_by_field_name("value") {
                        Some(v) => {
                            let mut e = self.expr(v);
                            if t.is_unknown() {
                                t = e.ty.clone();
                            }
                            if matches!(t.name.as_str(), "double" | "float") && e.ty.name == "int" && e.code.chars().all(|c| c.is_ascii_digit()) {
                                e.code.push_str(".0");
                            } else if let (Some(a), Some(b)) = (t.rank(), e.ty.rank())
                                && a != b
                                && t.dims == 0
                            {
                                e.code = format!("({}) as {}", e.code, self.rt(&t));
                            }
                            if !t.is_unknown() && t.name != "Optional" && t.dims == 0 && !JavaMap::is_primitive(&t.name) && is_option_code(&e.code) {
                                // the initializer may be null (a map `get`, a downcast): the variable holds an Option
                                t = JType { name: "Optional".into(), args: vec![t], dims: 0 };
                            }
                            let ann = if ty.is_unknown() { String::new() } else { format!(": {}", self.rt(&t)) };
                            if super::is_fn_type(&t) {
                                e.code = boxed(&e.code);
                            }
                            out.push_str(&format!("{pad}let mut {rn}{ann} = {};\n", e.code));
                        }
                        None => {
                            out.push_str(&format!("{pad}let mut {rn}: {};\n", self.rt(&t)));
                        }
                    }
                    self.declare(name, t);
                }
                self.count(n, before);
            }
            "return_statement" => {
                self.java_comment(n, out, depth);
                match kids(n).first() {
                    Some(e) => {
                        let x = self.expr(*e);
                        let mut code = x.code.clone();
                        if super::is_fn_type(&self.ret_ty) {
                            code = boxed(&code);
                        } else if self.ret_ty.name == "Optional" && x.ty.name != "Optional" && !x.poisoned && !is_option_code(&code) && code != "None" {
                            code = format!("Some({code})"); // the method can return null: its result is an Option
                        }
                        out.push_str(&format!("{pad}return {code};\n"));
                    }
                    None => out.push_str(&format!("{pad}return;\n")),
                }
                self.count(n, before);
            }
            "yield_statement" => {
                let x = self.expr(kids(n)[0]);
                out.push_str(&format!("{pad}{}\n", x.code));
                self.count(n, before);
            }
            "throw_statement" => {
                self.java_comment(n, out, depth);
                out.push_str(&format!("{pad}panic!(\"{{}}\", {});\n", rstr(&one_line(self.t(n)))));
                self.count(n, before);
            }
            "break_statement" | "continue_statement" => {
                let kw = if n.kind() == "break_statement" { "break" } else { "continue" };
                let label = kids(n).first().map(|l| format!(" '{}", self.t(*l)));
                let code = match (label, kw, self.loops.last()) {
                    (Some(l), _, _) => format!("{kw}{l};"),
                    (None, "continue", Some(Some(l))) => format!("break '{l};"),
                    _ => format!("{kw};"),
                };
                out.push_str(&format!("{pad}{code}\n"));
            }
            "if_statement" => self.if_stmt(n, out, depth),
            "while_statement" => {
                let c = self.cond(n.child_by_field_name("condition").unwrap());
                self.stats_header(n, before);
                self.loops.push(None);
                let b = self.body(n.child_by_field_name("body").unwrap(), depth);
                self.loops.pop();
                out.push_str(&format!("{pad}//~ java: while {}\n{pad}while {} {b}\n", one_line(self.t(n.child_by_field_name("condition").unwrap())), strip_parens(&c.code)));
            }
            "do_statement" => {
                self.loops.push(None);
                let b = self.body(n.child_by_field_name("body").unwrap(), depth + 1);
                self.loops.pop();
                let c = self.expr(n.child_by_field_name("condition").unwrap());
                self.stats_header(n, before);
                out.push_str(&format!("{pad}loop {{\n{pad}    {b}\n{pad}    if !{} {{ break; }}\n{pad}}}\n", atom(&c.code)));
            }
            "for_statement" => self.for_stmt(n, out, depth),
            "enhanced_for_statement" => {
                let ty = self.jtype(n.child_by_field_name("type").unwrap());
                let name = self.t(n.child_by_field_name("name").unwrap());
                let v = self.expr(n.child_by_field_name("value").unwrap());
                self.scopes.push(HashMap::new());
                let mut elem = ty.clone();
                if elem.is_unknown() {
                    elem = v.ty.args.first().cloned().unwrap_or_default();
                    if v.ty.dims > 0 {
                        elem = JType { dims: v.ty.dims - 1, ..v.ty.clone() };
                    }
                }
                let elem_ty = elem.clone();
                self.declare(name, elem);
                self.stats_header(n, before);
                self.loops.push(None);
                let b = self.body(n.child_by_field_name("body").unwrap(), depth);
                self.loops.pop();
                self.scopes.pop();
                // objects are iterated in place (`iter_mut`, `values_mut`): cloning a `Box<dyn Trait>` does not compile
                let obj_elem = elem_ty.dims == 0 && self.idx.resolve(&elem_ty.name, self.file).is_some();
                let vnode = n.child_by_field_name("value").unwrap();
                let iter_code = if obj_elem && vnode.kind() == "method_invocation" && self.t(vnode.child_by_field_name("name").unwrap()) == "values" && vnode.child_by_field_name("object").is_some() {
                    let recv = self.expr(vnode.child_by_field_name("object").unwrap());
                    format!("{}.values_mut()", atom(&recv.code))
                } else if obj_elem && matches!(v.ty.name.as_str(), "List" | "ArrayList" | "LinkedList" | "Collection") {
                    format!("{}.iter_mut()", atom(&v.code))
                } else if v.code.ends_with(".collect::<Vec<_>>()") {
                    format!("{}.into_iter()", atom(&v.code))
                } else {
                    format!("{}.iter().cloned()", atom(&v.code))
                };
                out.push_str(&format!("{pad}//~ java: for ({} {} : {})\n{pad}for {} in {iter_code} {b}\n", self.t(n.child_by_field_name("type").unwrap()), name, one_line(self.t(n.child_by_field_name("value").unwrap())), rust_ident(&snake(name))));
            }
            "try_statement" | "try_with_resources_statement" => {
                self.java_comment_head(n, out, depth, "try");
                self.scopes.push(HashMap::new());
                if let Some(r) = n.child_by_field_name("resources") {
                    for res in kids(r) {
                        let nm = res.child_by_field_name("name").map(|x| self.t(x)).unwrap_or("");
                        if let Some(v) = res.child_by_field_name("value") {
                            let e = self.expr(v);
                            out.push_str(&format!("{pad}let {} = {};\n", rust_ident(&snake(nm)), e.code));
                        }
                    }
                }
                let b = self.block(n.child_by_field_name("body").unwrap(), depth + 1);
                out.push_str(&format!("{pad}{b}\n"));
                for c in kids(n) {
                    match c.kind() {
                        "catch_clause" => {
                            let spec = c.children(&mut c.walk()).find(|x| x.kind() == "catch_formal_parameter");
                            let nm = spec.and_then(|s| s.child_by_field_name("name")).map(|x| self.t(x)).unwrap_or("e");
                            self.scopes.push(HashMap::new());
                            self.declare(nm, JType::default());
                            let h = self.block(c.child_by_field_name("body").unwrap(), depth + 2);
                            self.scopes.pop();
                            out.push_str(&format!("{pad}//~ java: catch ({})\n{pad}if false {h}\n", spec.map_or("", |s| self.t(s))));
                        }
                        "finally_clause" => {
                            let h = self.block(kids(c)[0], depth + 1);
                            out.push_str(&format!("{pad}//~ java: finally\n{pad}{h}\n"));
                        }
                        _ => {}
                    }
                }
                self.scopes.pop();
            }
            "synchronized_statement" => {
                let b = self.block(n.child_by_field_name("body").unwrap(), depth + 1);
                out.push_str(&format!("{pad}//~ java: synchronized\n{pad}{b}\n"));
            }
            "labeled_statement" => {
                let k = kids(n);
                let label = self.t(k[0]).to_string();
                let mut inner = String::new();
                self.stmt(k[1], &mut inner, depth);
                let inner = inner.replacen(&pad, &format!("{pad}'{label}: "), 1);
                out.push_str(&inner);
            }
            "assert_statement" => {
                let e = self.expr(kids(n)[0]);
                out.push_str(&format!("{pad}debug_assert!({});\n", e.code));
            }
            "switch_expression" | "switch_statement" => {
                self.java_comment_head(n, out, depth, "switch");
                let e = self.switch(n, false);
                out.push_str(&format!("{pad}{}{}
", e.code, if e.code.starts_with("match") { "" } else { ";" }));
                self.count(n, before);
            }
            "local_class_declaration" | "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration" => {
                self.java_comment_head(n, out, depth, "local class");
                let e = self.todo("local-class", self.t(n).lines().next().unwrap_or(""), "a struct next to the function");
                out.push_str(&format!("{pad}{};\n", e.code));
                self.count(n, before);
            }
            "explicit_constructor_invocation" => {
                self.java_comment(n, out, depth);
                let args = self.args_of(n);
                if self.t(n).trim_start().starts_with("this") {
                    let c = self.cls.ctor_name(args.len());
                    out.push_str(&format!("{pad}this = Self::{c}({});\n", args.join(", ")));
                } else if let Some(s) = self.cls.super_idx {
                    self.used.borrow_mut().insert(s);
                    let sc = &self.idx.classes[s];
                    out.push_str(&format!("{pad}this.super_ = {}::{}({});\n", sc.rust, sc.ctor_name(args.len()), args.join(", ")));
                } else {
                    out.push_str(&format!("{pad}// super(...): the parent's constructor (a vanilla or unresolved class), nothing to run here\n"));
                }
                self.count(n, before);
            }
            "line_comment" | "block_comment" | ";" => {}
            k => {
                self.java_comment(n, out, depth);
                let e = self.todo(&format!("stmt:{k}"), self.t(n), "");
                out.push_str(&format!("{pad}{};\n", e.code));
                self.count(n, before);
            }
        }
    }

    fn java_comment_head(&self, n: Node, out: &mut String, depth: usize, what: &str) {
        let head = self.t(n).lines().next().unwrap_or("").trim().to_string();
        out.push_str(&format!("{}//~ java: {} {}\n", "    ".repeat(depth), what, if head.starts_with(what) { "" } else { &head }).replace("  ", " "));
    }

    /// A compound statement's header counts as one statement.
    fn stats_header(&mut self, n: Node, before: usize) {
        let _ = n;
        self.stats.stmts += 1;
        self.stats.lines += 1;
        if self.stats.todo_total() == before {
            self.stats.stmts_ok += 1;
            self.stats.lines_ok += 1;
        }
    }

    fn if_stmt(&mut self, n: Node, out: &mut String, depth: usize) {
        let pad = "    ".repeat(depth);
        let before = self.stats.todo_total();
        let cn = n.child_by_field_name("condition").unwrap();
        out.push_str(&format!("{pad}//~ java: if {}\n", one_line(self.t(cn))));
        self.scopes.push(HashMap::new());
        let p0 = self.pending_after.len();
        let c = self.cond(cn);
        let mut mine = self.pending_after.split_off(p0);
        self.stats_header(n, before);
        let then = self.body(n.child_by_field_name("consequence").unwrap(), depth);
        self.scopes.pop();
        out.push_str(&format!("{pad}if {} {then}", strip_parens(&c.code)));
        let mut alt = n.child_by_field_name("alternative");
        while let Some(a) = alt {
            if a.kind() == "if_statement" {
                let before = self.stats.todo_total();
                let cn = a.child_by_field_name("condition").unwrap();
                out.push_str(&format!("\n{pad}//~ java: else if {}\n{pad}", one_line(self.t(cn))));
                self.scopes.push(HashMap::new());
                let c = self.cond(cn);
                mine.extend(self.pending_after.split_off(p0));
                self.stats_header(a, before);
                let then = self.body(a.child_by_field_name("consequence").unwrap(), depth);
                self.scopes.pop();
                out.push_str(&format!("else if {} {then}", strip_parens(&c.code)));
                alt = a.child_by_field_name("alternative");
            } else {
                let b = self.body(a, depth);
                out.push_str(&format!(" else {b}"));
                alt = None;
            }
        }
        out.push('\n');
        // `if (!(x instanceof T t)) return;` binds `t` for the rest of the block
        for (line, name, ty) in mine {
            out.push_str(&format!("{pad}{line}\n"));
            self.declare(&name, ty);
        }
    }

    #[allow(clippy::collapsible_if)]
    fn for_stmt(&mut self, n: Node, out: &mut String, depth: usize) {
        let pad = "    ".repeat(depth);
        let before = self.stats.todo_total();
        let head: String = self.t(n).lines().next().unwrap_or("").trim().to_string();
        out.push_str(&format!("{pad}//~ java: {head}\n"));
        self.scopes.push(HashMap::new());
        let init: Vec<Node> = n.children_by_field_name("init", &mut n.walk()).collect();
        let upd: Vec<Node> = n.children_by_field_name("update", &mut n.walk()).collect();
        let cond = n.child_by_field_name("condition");
        let body = n.child_by_field_name("body").unwrap();
        // for (int i = a; i < b; i++) -> for i in a..b
        if let (1, Some(c), 1) = (init.len(), cond, upd.len()) {
            if init[0].kind() == "local_variable_declaration" {
                let decl = kids(init[0]).into_iter().find(|d| d.kind() == "variable_declarator");
                let var = decl.map(|d| self.t(d.child_by_field_name("name").unwrap()));
                let ut = self.t(upd[0]).replace(' ', "");
                if let (Some(d), Some(var), "binary_expression") = (decl, var, c.kind()) {
                    let l = c.child_by_field_name("left").map(|x| self.t(x));
                    let op = self.t(c.child_by_field_name("operator").unwrap());
                    if l == Some(var) && matches!(op, "<" | "<=") && (ut == format!("{var}++") || ut == format!("++{var}")) && d.child_by_field_name("value").is_some() {
                        let ty = self.jtype(init[0].child_by_field_name("type").unwrap());
                        let a = self.expr(d.child_by_field_name("value").unwrap());
                        let b = self.expr(c.child_by_field_name("right").unwrap());
                        self.declare(var, ty);
                        self.stats_header(n, before);
                        self.loops.push(None);
                        let bd = self.body(body, depth);
                        self.loops.pop();
                        self.scopes.pop();
                        let rng = if op == "<" { "..".to_string() } else { "..=".to_string() };
                        out.push_str(&format!("{pad}for {} in {}{rng}{} {bd}\n", rust_ident(&snake(var)), a.code, b.code));
                        return;
                    }
                }
            }
        }
        let mut pre = String::new();
        for i in &init {
            if i.kind() == "local_variable_declaration" {
                self.stmt(*i, &mut pre, depth + 1);
            } else {
                let code = if i.kind() == "assignment_expression" { self.assignment(*i) } else { format!("{};", self.expr(*i).code) };
                pre.push_str(&format!("{pad}    {code}\n"));
            }
        }
        let c = cond.map(|c| self.expr(c).code).unwrap_or("true".into());
        let has_continue = !upd.is_empty() && self.t(body).contains("continue");
        self.tmp += 1;
        let label = has_continue.then(|| format!("c{}", self.tmp));
        self.stats_header(n, before);
        self.loops.push(label.clone());
        let bd = self.body(body, depth + 1);
        self.loops.pop();
        let mut upds = String::new();
        for u in &upd {
            let code = match u.kind() {
                "assignment_expression" => self.assignment(*u),
                "update_expression" => {
                    let target = all_kids(*u).into_iter().find(|c| c.is_named()).unwrap();
                    let t = self.expr(target);
                    self.incr(&t, self.t(*u).contains("++"))
                }
                _ => format!("{};", self.expr(*u).code),
            };
            upds.push_str(&format!("{pad}        {code}\n"));
        }
        self.scopes.pop();
        let bd = match &label {
            Some(l) => format!("'{l}: {bd}"),
            None => bd,
        };
        out.push_str(&format!("{pad}{{\n{pre}{pad}    while {} {{\n{pad}        {bd}\n{upds}{pad}    }}\n{pad}}}\n", strip_parens(&c)));
    }

    /// A `switch` as `match` when every label is a constant or an enum name and nothing falls through.
    fn switch(&mut self, n: Node, as_expr: bool) -> Ex {
        let text = self.t(n);
        let sel = self.expr(n.child_by_field_name("condition").map(|c| if c.kind() == "parenthesized_expression" { kids(c)[0] } else { c }).unwrap());
        let enum_idx = self.idx.resolve(&sel.ty.name, self.file).filter(|i| !self.idx.classes[*i].variants.is_empty());
        let block = n.child_by_field_name("body").unwrap();
        let groups = kids(block);
        let mut arms = String::new();
        let mut pending: Vec<String> = vec![];
        let mut has_default = false;
        for (gi, g) in groups.iter().enumerate() {
            let labels: Vec<Node> = kids(*g).into_iter().filter(|c| c.kind() == "switch_label").collect();
            let mut pats = std::mem::take(&mut pending);
            for l in &labels {
                if self.t(*l).trim_start().starts_with("default") {
                    pats.push("_".into());
                    has_default = true;
                    continue;
                }
                for c in kids(*l) {
                    if c.kind() == "identifier" {
                        match enum_idx {
                            Some(i) => {
                                self.used.borrow_mut().insert(i);
                                pats.push(format!("{}::{}", self.idx.classes[i].rust, self.t(c)))
                            }
                            None => return self.todo("switch", text, "switch on a type this translator cannot resolve"),
                        }
                    } else if matches!(c.kind(), "pattern" | "type_pattern" | "record_pattern") {
                        return self.todo("switch", text, "pattern switch");
                    } else {
                        let e = self.expr(c);
                        pats.push(e.code.trim_end_matches(".to_string()").to_string());
                    }
                }
            }
            let pat = pats.join(" | ");
            
            if g.kind() == "switch_rule" {
                let body: Vec<Node> = kids(*g).into_iter().filter(|c| c.kind() != "switch_label").collect();
                let b = body[0];
                let code = match b.kind() {
                    "block" => self.block(b, 2),
                    "expression_statement" => {
                        let e = kids(b)[0];
                        if as_expr { self.expr(e).code } else {
                            let mut s = String::new();
                            self.stmt(b, &mut s, 2);
                            format!("{{\n{s}        }}")
                        }
                    }
                    _ => {
                        let mut s = String::new();
                        self.stmt(b, &mut s, 2);
                        format!("{{\n{s}        }}")
                    }
                };
                arms.push_str(&format!("        {pat} => {code},\n"));
            } else {
                let mut body: Vec<Node> = kids(*g).into_iter().filter(|c| c.kind() != "switch_label").collect();
                if body.is_empty() {
                    pending = pats;
                    continue;
                }
                let last = *body.last().unwrap();
                let exits = matches!(last.kind(), "break_statement" | "return_statement" | "throw_statement" | "continue_statement" | "yield_statement");
                let last_group = gi == groups.len() - 1;
                if !exits && !last_group {
                    return self.todo("switch", text, "switch falls through between cases");
                }
                if last.kind() == "break_statement" && kids(last).is_empty() {
                    body.pop();
                }
                self.scopes.push(HashMap::new());
                let mut s = String::new();
                for b in body {
                    self.stmt(b, &mut s, 3);
                }
                self.scopes.pop();
                arms.push_str(&format!("        {pat} => {{\n{s}        }}\n"));
            }
        }
        if !has_default && !(as_expr && enum_idx.is_some()) {
            arms.push_str("        _ => {}\n");
        }
        let scrutinee = if sel.ty.is_string() { format!("{}.as_str()", atom(&sel.code)) } else { sel.code.clone() };
        Ex { code: format!("match {scrutinee} {{\n{arms}    }}"), ..Default::default() }
    }
}

/// A lambda or method reference where a `Box<dyn Fn>` is wanted.
pub fn boxed(code: &str) -> String {
    let c = code.trim();
    let path = !c.is_empty() && !c.contains('(') && c.contains("::") && c.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == ':');
    if c.starts_with('|') || c.starts_with("move |") || path { format!("Box::new({c})") } else { code.to_string() }
}

/// An argument list; an argument whose declared parameter type is a function is boxed.
fn boxed_args(argcode: &[String], ptypes: &[JType]) -> String {
    argcode.iter().enumerate().map(|(i, a)| if ptypes.get(i).is_some_and(super::is_fn_type) { boxed(a) } else { a.clone() }).collect::<Vec<_>>().join(", ")
}

/// Whether translated code evaluates to an `Option` (a mapped `get`, `find`...).
pub fn is_option_code(c: &str) -> bool {
    let c = c.trim();
    c == "None" || c.starts_with("Some(") || [".cloned()", ".copied()", ".next()", ".ok()", ".last().cloned()"].iter().any(|s| c.ends_with(s)) || c.contains(".get(&") || c.contains(".find(") || c.contains(".first()") || c.contains(".downcast_ref::<") && !c.starts_with("let ")
}

fn strip_parens(c: &str) -> String {
    let b = c.as_bytes();
    if c.starts_with('(') && c.ends_with(')') {
        let mut d = 0;
        for (i, ch) in b.iter().enumerate() {
            match ch {
                b'(' => d += 1,
                b')' => {
                    d -= 1;
                    if d == 0 && i != b.len() - 1 {
                        return c.to_string();
                    }
                }
                _ => {}
            }
        }
        return c[1..c.len() - 1].to_string();
    }
    c.to_string()
}

pub fn name_const(name: &str, _konst: bool) -> String {
    name.replace('$', "_")
}

/// The result type of a mapped call: the row's, or the element type for `get`-like calls.
fn elem_ret(recv: &JType, name: &str, argc: usize, ret: &str) -> JType {
    if !ret.is_empty() {
        return JType::named(ret);
    }
    match (recv.name.as_str(), name, argc) {
        ("List" | "ArrayList" | "LinkedList" | "Collection", "get" | "getFirst" | "getLast" | "remove", _) | ("Optional", "get" | "orElse" | "orElseThrow", _) => recv.args.first().cloned().unwrap_or_default(),
        ("Map" | "HashMap" | "LinkedHashMap", "get" | "getOrDefault" | "remove", _) => recv.args.get(1).cloned().unwrap_or_default(),
        _ => JType::default(),
    }
}

trait TapTodo {
    fn tap_todo(self, ctx: &mut Ctx, owner: &str, name: &str) -> Ex;
}
impl TapTodo for Ex {
    /// A mapped row whose template is itself a `todo!` counts as a todo, not as mapped.
    fn tap_todo(mut self, ctx: &mut Ctx, owner: &str, name: &str) -> Ex {
        if self.code.starts_with("todo!") {
            let api = format!("{owner}.{name}");
            if let Some(m) = ctx.stats.mapped.get_mut(&api) {
                *m -= 1;
                if *m == 0 {
                    ctx.stats.mapped.remove(&api);
                }
            }
            *ctx.stats.todo.entry(api).or_default() += 1;
            self.poisoned = true;
        }
        self
    }
}

/// A `format!("{}:{}", $1, $2)` row called with string literals only is the literal itself:
/// `ResourceLocation.fromNamespaceAndPath("a", "b")` is `"a:b".to_string()`.
fn fold_literal_format(template: &str, args: &[Ex]) -> Option<String> {
    let rest: String = (1..=args.len()).map(|i| format!(", ${i}")).collect();
    let f = template.strip_prefix("format!(\"")?.strip_suffix(&format!("\"{rest})"))?;
    let lits: Vec<&str> = args.iter().map(|a| a.is_str_lit.then(|| a.code.strip_suffix(".to_string()")?.strip_prefix('"')?.strip_suffix('"')).flatten()).collect::<Option<_>>()?;
    if args.is_empty() || f.matches("{}").count() != lits.len() || f.contains(['\\', '"']) || lits.iter().any(|l| l.contains(['{', '}', '\\', '"'])) {
        return None;
    }
    let mut out = f.to_string();
    for l in lits {
        out = out.replacen("{}", l, 1);
    }
    Some(format!("\"{out}\".to_string()"))
}

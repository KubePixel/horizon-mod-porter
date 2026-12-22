//! The mod's own registration code (the author's source or `decompiled/`) read as text: which
//! blocks and items it registers, and each block's `Properties` chain (`ofFullCopy(Blocks.X)`,
//! `lightLevel`, `strength`, `sound`, `noOcclusion`, `pushReaction`, `randomTicks`), its class
//! chain and its `createBlockStateDefinition`. Names built by `String.format` or `+` become
//! patterns, so a loop over colours still matches. Nothing is executed and no code is copied.
use std::{collections::BTreeMap, fs, path::Path};

/// A registration key: one name, or a pattern whose pieces sit between wildcards.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Exact(String),
    Pattern(Vec<String>),
}

impl Key {
    pub fn matches(&self, name: &str) -> bool {
        match self {
            Key::Exact(k) => k == name,
            Key::Pattern(parts) => {
                let (first, last) = (&parts[0], &parts[parts.len() - 1]);
                if name.len() < first.len() + last.len() + parts.len() - 1 || !name.starts_with(first.as_str()) || !name.ends_with(last.as_str()) {
                    return false;
                }
                let mut at = first.len();
                let end = name.len() - last.len();
                for mid in &parts[1..parts.len() - 1] {
                    // Each wildcard takes at least one character.
                    match name.get(at + 1..end).and_then(|s| s.find(mid.as_str())) {
                        Some(i) => at += 1 + i + mid.len(),
                        None => return false,
                    }
                }
                end > at
            }
        }
    }

    /// Literal characters: a more specific key beats a looser one.
    pub fn weight(&self) -> usize {
        match self {
            Key::Exact(k) => k.len() + 1000,
            Key::Pattern(p) => p.iter().map(String::len).sum(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Light {
    Const(i64),
    /// `state -> state.getValue(LIT) ? n : 0`: the property's name and the light when set.
    State(String, i64),
    /// A helper call with the light as its argument (`litBlockEmission(15)`): usually the lit state's.
    Helper(i64),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JProps {
    /// `ofFullCopy(Blocks.X)`: `x`.
    pub copy: Option<String>,
    pub light: Option<Light>,
    pub hardness: Option<f64>,
    pub resistance: Option<f64>,
    pub sound: Option<String>,
    pub no_occlusion: bool,
    pub push: Option<String>,
    pub random_ticks: bool,
    pub requires_tool: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reg {
    pub key: Key,
    /// The class the supplier constructs.
    pub class: Option<String>,
    pub props: Option<JProps>,
    pub stacks_to: Option<i64>,
    /// `new Item.Properties()` or an item registration call.
    pub item: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    Boolean,
    Enum(Vec<String>),
}

#[derive(Debug, Default)]
pub struct Class {
    pub superclass: String,
    /// What `createBlockStateDefinition` adds: property name and kind (None when the Java does not say).
    pub states: Vec<(String, Option<Prop>)>,
    /// The int `getBurnTime` returns, or the field it returns.
    pub burn: Option<Burn>,
    /// `registerDefaultState(... .setValue(LIT, true))`: property name and value.
    pub defaults: Vec<(String, String)>,
    /// The first `Properties.of...` chain in the class body: a constructor's `super(Properties.of()...)`.
    pub props: Option<JProps>,
    pub enum_values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Burn {
    Const(i64),
    Field(String),
}

#[derive(Debug, Default)]
pub struct Registry {
    pub regs: Vec<Reg>,
    pub classes: BTreeMap<String, Class>,
    /// Every string literal of the source: a name found here may still be registered by code the scan cannot follow.
    pub literals: std::collections::BTreeSet<String>,
    /// Every `UPPER_SNAKE` identifier: a registry that names blocks by constant (`BIO_GENERATOR`) still shows the name.
    pub constants: std::collections::BTreeSet<String>,
    /// Field defaults of burn-time classes: `this.burnTime = 100` in the first constructor.
    pub burn_defaults: BTreeMap<String, i64>,
}

// ---- text helpers

fn skip_string(b: &[u8], mut i: usize) -> usize {
    let q = b[i];
    i += 1;
    while i < b.len() && b[i] != q {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}

/// Index just past the `)` closing the `(` at `open`.
fn close(s: &str, open: usize) -> usize {
    let b = s.as_bytes();
    let (mut depth, mut i) = (0, open);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

pub(crate) fn strip_comments(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' || b[i] == b'\'' {
            let e = skip_string(b, i).min(b.len());
            out.extend_from_slice(&b[i..e]);
            i = e;
        } else if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i..].starts_with(b"/*") {
            i = s[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
            out.push(b' ');
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Statements: split at `;`, `{` and `}` outside parentheses (a block lambda sits inside them).
fn statements(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut out, mut start, mut depth, mut i) = (vec![], 0, 0i32, 0);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            b';' | b'{' | b'}' if depth <= 0 => {
                out.push(&s[start..i]);
                start = i + 1;
                depth = 0;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

pub(crate) fn literals(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'"' {
            let e = skip_string(b, i).min(b.len());
            out.push(s[i + 1..e.saturating_sub(1).max(i + 1)].to_owned());
            i = e;
        } else {
            i += 1;
        }
    }
    out
}

/// The arguments of the call whose `(` is at `open`, split at top-level commas.
pub(crate) fn args(s: &str, open: usize) -> Vec<&str> {
    let end = close(s, open) - 1;
    let b = s.as_bytes();
    let (mut out, mut depth, mut start, mut i) = (vec![], 0, open + 1, open + 1);
    while i < end {
        match b[i] {
            b'"' | b'\'' => {
                i = skip_string(b, i);
                continue;
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let last = s[start..end.max(start)].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

// ---- keys

/// `"name"`, `String.format("%s_x", n)`, `n + "_x"`, `"a_" + n + "_b"` as a key.
pub fn parse_key(expr: &str) -> Option<Key> {
    let e = expr.trim();
    let lits = literals(e);
    if lits.is_empty() {
        return None;
    }
    let fmt = |f: &str| {
        let mut parts = vec![String::new()];
        let mut rest = f;
        while let Some(i) = rest.find('%') {
            let spec_len = rest[i + 1..].find(|c: char| c.is_ascii_alphabetic()).map_or(1, |n| n + 1);
            parts.last_mut().unwrap().push_str(&rest[..i]);
            parts.push(String::new());
            rest = &rest[(i + 1 + spec_len).min(rest.len())..];
        }
        parts.last_mut().unwrap().push_str(rest);
        parts
    };
    let parts = if e.starts_with("String.format(") || e.contains(".formatted(") {
        fmt(&lits[0])
    } else {
        // Top-level `+` pieces: literals stay, anything else is a wildcard.
        let b = e.as_bytes();
        let (mut pieces, mut depth, mut start, mut i) = (vec![], 0, 0, 0);
        while i < b.len() {
            match b[i] {
                b'"' => {
                    i = skip_string(b, i);
                    continue;
                }
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'+' if depth == 0 => {
                    pieces.push(e[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        pieces.push(e[start..].trim());
        let mut parts = vec![String::new()];
        for p in pieces {
            if p.starts_with('"') && p.ends_with('"') && p.len() >= 2 && literals(p).len() == 1 {
                parts.last_mut().unwrap().push_str(&p[1..p.len() - 1]);
            } else {
                parts.push(String::new());
            }
        }
        parts
    };
    if parts.len() == 1 {
        return (!parts[0].is_empty()).then(|| Key::Exact(parts[0].clone()));
    }
    // A pattern with no literal at all says nothing.
    parts.iter().any(|p| !p.is_empty()).then_some(Key::Pattern(parts))
}

// ---- properties

fn num(s: &str) -> Option<f64> {
    s.trim().trim_end_matches(['F', 'f', 'D', 'd']).parse().ok()
}

fn light_of(arg: &str) -> Option<Light> {
    let body = arg.split_once("->").map_or(arg, |(_, b)| b).trim();
    if let Ok(n) = body.parse::<i64>() {
        return Some(Light::Const(n));
    }
    if let (Some(g), Some(q)) = (body.find("getValue("), body.find('?')) {
        let inner = &body[g + 9..];
        let name = inner.split(')').next()?.rsplit('.').next()?.trim().to_ascii_lowercase();
        let n = body[q + 1..].split(':').next()?.trim().trim_start_matches('(').trim_end_matches(')').parse().ok()?;
        return Some(Light::State(name, n));
    }
    if let Some(p) = body.find('(') {
        let a = args(body, p);
        if let [one] = a.as_slice()
            && let Ok(n) = one.parse::<i64>()
        {
            return Some(Light::Helper(n));
        }
    }
    None
}

/// The `Properties` chain in `text`, starting at its `Properties.of...`.
pub fn parse_props(text: &str) -> Option<JProps> {
    let at = text.find("Properties.of")?;
    Some(chain(text, at + "Properties.".len(), JProps::default()))
}

/// `glassProp().strength(1.0F)`: the helper's chain with the links that follow the call.
fn with_helper(text: &str, helpers: &BTreeMap<String, JProps>) -> Option<JProps> {
    helpers.iter().find_map(|(name, base)| {
        let at = text.find(&format!("{name}()"))?;
        let after = text[at + name.len() + 2..].trim_start();
        Some(match after.strip_prefix('.') {
            Some(rest) => chain(text, text.len() - rest.len(), base.clone()),
            None => base.clone(),
        })
    })
}

/// Private static helpers that return a `Properties` chain (`private static Properties glassProp() { return ...; }`).
fn helpers_of(src: &str) -> BTreeMap<String, JProps> {
    let mut out = BTreeMap::new();
    for (i, _) in src.match_indices("Properties ") {
        let rest = &src[i + 11..];
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() || !rest[name.len()..].trim_start().starts_with("()") {
            continue;
        }
        let Some(body) = rest.find("return ").map(|r| &rest[r + 7..]) else { continue };
        if rest[..rest.find("return ").unwrap()].contains(";") {
            continue;
        }
        if let Some(p) = parse_props(statements(body)[0]) {
            out.insert(name, p);
        }
    }
    out
}

fn chain(text: &str, mut i: usize, mut p: JProps) -> JProps {
    let b = text.as_bytes();
    loop {
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = &text[start..i];
        if name.is_empty() || b.get(i) != Some(&b'(') {
            break;
        }
        let a = args(text, i);
        i = close(text, i);
        match name {
            "ofFullCopy" | "ofLegacyCopy" => {
                p.copy = a.first().and_then(|x| x.rsplit_once("Blocks.")).map(|(_, n)| n.trim().to_ascii_lowercase()).filter(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
            }
            "lightLevel" => p.light = a.first().and_then(|x| light_of(x)),
            "strength" => {
                p.hardness = a.first().and_then(|x| num(x));
                p.resistance = a.get(1).and_then(|x| num(x)).or(p.hardness);
            }
            "destroyTime" => p.hardness = a.first().and_then(|x| num(x)),
            "explosionResistance" => p.resistance = a.first().and_then(|x| num(x)),
            "instabreak" => (p.hardness, p.resistance) = (Some(0.), Some(0.)),
            "sound" => p.sound = a.first().and_then(|x| x.rsplit('.').next()).map(str::to_owned),
            "noOcclusion" => p.no_occlusion = true,
            "pushReaction" => p.push = a.first().and_then(|x| x.rsplit('.').next()).map(str::to_owned),
            "randomTicks" => p.random_ticks = true,
            "requiresCorrectToolForDrops" => p.requires_tool = true,
            _ => {}
        }
        // The next link: `.name(`
        let mut j = i;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b'.') {
            break;
        }
        i = j + 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
    }
    p
}

fn first_new_class(text: &str) -> Option<String> {
    let mut rest = text;
    while let Some(i) = rest.find("new ") {
        let name: String = rest[i + 4..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect();
        let simple = name.rsplit('.').next().unwrap_or("").to_owned();
        if !simple.is_empty() && simple != "Properties" && simple != "Item" && !rest[i + 4 + name.len()..].starts_with('<') || rest[i + 4 + name.len()..].starts_with('<') && simple != "Properties" {
            return Some(simple);
        }
        rest = &rest[i + 4 + name.len()..];
    }
    None
}

/// `EntangledBlock::new` as the class the supplier constructs.
fn method_ref_class(text: &str) -> Option<String> {
    let i = text.find("::new")?;
    let name: String = text[..i].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
    name.chars().next().filter(char::is_ascii_uppercase).map(|_| name)
}

fn stacks_to(text: &str) -> Option<i64> {
    let i = text.find(".stacksTo(")?;
    args(text, i + 9).first()?.parse().ok()
}

fn reg_of(stmt: &str) -> Option<Reg> {
    let call = stmt.match_indices("egister").find_map(|(i, _)| {
        // `register`, `registerBlock`, `registerSimpleItem`, `registerWithTab`...
        let name_end = stmt[i..].find('(')? + i;
        stmt[i..name_end].chars().all(|c| c.is_ascii_alphanumeric() || c == '_').then_some(name_end)
    })?;
    let key = parse_key(args(stmt, call).first()?)?;
    let props = parse_props(stmt);
    // The method says what it registers when it names one (`registerBlock`, `registerItem`); its arguments may name items either way.
    let method = stmt[..call].rsplit('.').next().unwrap_or("");
    let by_method = match (method.contains("Block") && !method.contains("Entity"), method.contains("Item")) {
        (true, false) => Some(false),
        (false, true) => Some(true),
        _ => None,
    };
    let item = by_method.unwrap_or_else(|| props.is_none()
        && (stmt.contains("Item") || stmt.contains("ITEMS"))
        && !stmt.contains("DeferredBlock")
        || stmt.contains("Item.Properties"));
    Some(Reg { key, class: first_new_class(stmt).or_else(|| method_ref_class(stmt)), props, stacks_to: stacks_to(stmt), item, text: stmt.trim().to_owned() })
}

// ---- classes

fn enum_constants(body: &str) -> Vec<String> {
    let head = body.split([';', '{', '}']).next().unwrap_or("");
    let head = if head.trim().is_empty() { body.split(';').next().unwrap_or("") } else { head };
    let mut out = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    for c in head.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        if depth == 0 || c == '(' {
            cur.push(c);
        }
    }
    out.push(cur);
    out.into_iter()
        .map(|s| s.split('(').next().unwrap_or("").trim().to_owned())
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

const BOOLEANS: &[&str] = &[
    "lit", "powered", "open", "waterlogged", "hanging", "locked", "triggered", "enabled", "extended", "inverted", "attached", "in_wall",
    "occupied", "bottom", "persistent", "signal_fire", "snowy", "unstable", "conditional", "up", "down", "north", "south", "east", "west",
    "has_book", "disarmed", "eye", "tip", "berries", "short", "drag", "crafting", "ominous",
];

/// A `BlockStateProperties` constant: its property name and kind.
fn known_property(ident: &str) -> Option<(String, Prop)> {
    let h4 = || Prop::Enum(["north", "south", "east", "west"].map(String::from).to_vec());
    let e = |name: &str, v: &[&str]| Some((name.to_owned(), Prop::Enum(v.iter().map(|s| s.to_string()).collect())));
    let lower = ident.to_ascii_lowercase();
    match ident {
        "HORIZONTAL_FACING" => Some(("facing".into(), h4())),
        "FACING" => e("facing", &["north", "east", "south", "west", "up", "down"]),
        "HORIZONTAL_AXIS" => e("axis", &["x", "z"]),
        "AXIS" => e("axis", &["x", "y", "z"]),
        "HALF" => e("half", &["top", "bottom"]),
        "DOUBLE_BLOCK_HALF" => e("half", &["upper", "lower"]),
        "SLAB_TYPE" => e("type", &["top", "bottom", "double"]),
        "CHEST_TYPE" => e("type", &["single", "left", "right"]),
        "DOOR_HINGE" => e("hinge", &["left", "right"]),
        "ATTACH_FACE" => e("face", &["floor", "wall", "ceiling"]),
        "BED_PART" => e("part", &["head", "foot"]),
        "STAIRS_SHAPE" => e("shape", &["straight", "inner_left", "inner_right", "outer_left", "outer_right"]),
        "ROTATION_16" => e("rotation", &(0..16).map(|n| Box::leak(n.to_string().into_boxed_str()) as &str).collect::<Vec<_>>()),
        _ if BOOLEANS.contains(&lower.as_str()) => Some((lower, Prop::Boolean)),
        _ => None,
    }
}

fn declared_property(src: &str, ident: &str, enums: &BTreeMap<String, Vec<String>>) -> Option<(String, Prop)> {
    if let Some((i, _)) = src.match_indices(&format!(" {ident} = BlockStateProperties.")).next() {
        let other = src[i..].split("BlockStateProperties.").nth(1)?.split(';').next()?.trim();
        return known_property(other);
    }
    let at = src.match_indices(&format!(" {ident} =")).find(|(i, _)| src[*i..].contains(".create("))?.0;
    let create = at + src[at..].find(".create(")? + 7;
    let a = args(src, create);
    let name = literals(a.first()?).into_iter().next()?;
    let kind = &src[at..create];
    if kind.contains("BooleanProperty") {
        return Some((name, Prop::Boolean));
    }
    if kind.contains("IntegerProperty") {
        let (lo, hi): (i64, i64) = (a.get(1)?.parse().ok()?, a.get(2)?.parse().ok()?);
        return Some((name, Prop::Enum((lo..=hi).map(|n| n.to_string()).collect())));
    }
    if kind.contains("DirectionProperty") {
        let all = a.iter().any(|x| x.contains("Direction.class") || x.contains("ALL"));
        let v: &[&str] = if all { &["north", "east", "south", "west", "up", "down"] } else { &["north", "south", "east", "west"] };
        return Some((name, Prop::Enum(v.iter().map(|s| s.to_string()).collect())));
    }
    // `EnumProperty.create("part", TikiPart.class)`.
    let class = a.get(1)?.strip_suffix(".class")?.rsplit('.').next()?.to_owned();
    enums.get(&class).filter(|v| !v.is_empty()).map(|v| (name, Prop::Enum(v.clone())))
}

fn parse_class_file(src: &str, reg: &mut Registry) {
    let enums: BTreeMap<String, Vec<String>> = {
        let mut m = BTreeMap::new();
        for (i, _) in src.match_indices("enum ") {
            let name = src[i + 5..].split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
            if let Some(o) = src[i..].find('{') {
                m.insert(name.to_owned(), enum_constants(&src[i + o + 1..]));
            }
        }
        m
    };
    for (i, _) in src.match_indices("class ") {
        let before = src[..i].trim_end();
        if !(before.is_empty() || before.ends_with(['}', ';', '>']) || before.ends_with(" static") || before.ends_with("public") || before.ends_with("final") || before.ends_with("abstract") || before.ends_with("static")) {
            continue;
        }
        let head: String = src[i..].chars().take_while(|c| *c != '{').collect();
        let words: Vec<&str> = head.split(|c: char| c.is_whitespace() || c == '<' || c == ',').filter(|w| !w.is_empty()).collect();
        let (Some(name), Some(ext)) = (words.get(1), words.iter().position(|w| *w == "extends").and_then(|p| words.get(p + 1))) else {
            if let Some(name) = words.get(1) {
                reg.classes.entry((*name).to_owned()).or_default();
            }
            continue;
        };
        let ext = ext.rsplit('.').next().unwrap_or(ext);
        let c = reg.classes.entry((*name).to_owned()).or_default();
        c.superclass = ext.to_owned();
        let body = &src[i..];
        if c.props.is_none() {
            let own = body[1..].find("
class ").map_or(body, |n| &body[..n + 1]);
            c.props = parse_props(own);
        }
        if let Some(m) = body.find("createBlockStateDefinition") {
            let mut rest = &body[m..];
            // Only this class's method: stop at the next class keyword.
            if let Some(n) = rest[1..].find("\nclass ").or_else(|| rest[1..].find(" class ")) {
                rest = &rest[..n + 1];
            }
            for (k, _) in rest.match_indices(".add(") {
                let list = args(rest, k + 4);
                // `add(new Property[]{A, B})`
                let joined = list.join(",");
                let items: Vec<&str> = match joined.split_once('{') {
                    Some((_, rest)) => rest.split('}').next().unwrap_or("").split(',').map(str::trim).filter(|x| !x.is_empty()).collect(),
                    None => list.clone(),
                };
                for a in items {
                    let ident = a.rsplit('.').next().unwrap_or(a).trim();
                    // `HorizontalDirectionalBlock.FACING` is the four-way one, `DirectionalBlock.FACING` the six-way.
                    let ident = if a.contains("HorizontalDirectionalBlock.FACING") { "HORIZONTAL_FACING" } else { ident };
                    if let Some((n, p)) = declared_property(src, ident, &enums).or_else(|| known_property(ident)) {
                        if !c.states.iter().any(|(x, _)| *x == n) {
                            c.states.push((n, Some(p)));
                        }
                    } else if !ident.is_empty() && !c.states.iter().any(|(x, _)| x == ident) {
                        c.states.push((ident.to_ascii_lowercase(), None));
                    }
                }
            }
        }
        if let Some(m) = body.find("registerDefaultState(") {
            let call = &body[m..];
            let text = &call[..close(call, "registerDefaultState".len()).min(call.len())];
            for (k, _) in text.match_indices(".setValue(") {
                let a = args(text, k + 9);
                if let [prop, value] = a.as_slice() {
                    let ident = prop.rsplit('.').next().unwrap_or(prop).trim();
                    let name = declared_property(src, ident, &enums).or_else(|| known_property(ident)).map(|(n, _)| n).unwrap_or_else(|| ident.to_ascii_lowercase());
                    let v = value.trim_start_matches("Boolean.").rsplit('.').next().unwrap_or(value).to_ascii_lowercase();
                    c.defaults.push((name, v));
                }
            }
        }
        if let Some(m) = body.find("getBurnTime") {
            let after = &body[m..];
            if let Some(r) = after.find("return ") {
                let v = after[r + 7..].split(';').next().unwrap_or("").trim();
                c.burn = v.parse().ok().map(Burn::Const).or_else(|| v.strip_prefix("this.").map(|f| Burn::Field(f.to_owned())));
            }
        }
        if let Some(Burn::Field(f)) = &c.burn
            && let Some(d) = body.find(&format!("this.{f} = "))
            && let Ok(n) = body[d + 8 + f.len()..].split(';').next().unwrap_or("").trim().parse()
        {
            reg.burn_defaults.insert((*name).to_owned(), n);
        }
    }
    for (name, values) in enums {
        reg.classes.entry(name).or_default().enum_values = values;
    }
}

pub fn walk(dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "java")
            && let Ok(t) = fs::read_to_string(&p)
        {
            out.push(t);
        }
    }
}

/// Registrations through a helper method and key constants, in one file (seamlesssleep):
/// `X_ID = Identifier.fromNamespaceAndPath("ns", "name")`, `X_KEY = ResourceKey.create(Registries.BLOCK, X_ID)`,
/// `block = createX(X_KEY)` and `static Block createX(ResourceKey<Block> key) { return new C(Properties.of()...); }`:
/// a block `name` of class `C` with that chain.
fn helper_regs(src: &str) -> Vec<Reg> {
    let stmts = statements(src);
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let last_ident = |t: &str| -> String { t.trim_end().chars().rev().take_while(|&c| ident(c)).collect::<Vec<_>>().into_iter().rev().collect() };
    // the name of the method a header statement declares (`private static Block createX(ResourceKey<Block> key)`)
    let header = |st: &str| -> Option<String> {
        let st = st.trim();
        let open = st.find('(')?;
        let head = st[..open].trim_end();
        let name = last_ident(head);
        let before = head[..head.len() - name.len()].trim();
        (st.ends_with(')') && !name.is_empty() && !before.is_empty() && !before.ends_with(['=', '.', '(', ',', '>']) && !before.contains("return") && !before.contains("new "))
            .then_some(name)
    };
    let mut helpers: BTreeMap<String, (Option<String>, JProps)> = BTreeMap::new();
    for w in stmts.windows(2) {
        if let (Some(name), Some(ret)) = (header(w[0]), w[1].trim().strip_prefix("return ")) {
            if let Some(p) = parse_props(ret) {
                helpers.insert(name, (first_new_class(ret), p));
            }
        }
    }
    if helpers.is_empty() {
        return vec![];
    }
    // `NAME = <expr>` constants: the registry path their last literal names, or another constant's.
    let mut consts: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..3 {
        for st in &stmts {
            let Some((lhs, rhs)) = st.split_once(" = ") else { continue };
            let name = last_ident(lhs);
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') || consts.contains_key(&name) {
                continue;
            }
            let key = match literals(rhs).last() {
                Some(l) => Some(l.rsplit(':').next().unwrap_or(l).to_owned()),
                None => rhs.split(|c: char| !ident(c)).find_map(|w| consts.get(w).cloned()),
            };
            if let Some(k) = key.filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_/.-".contains(c))) {
                consts.insert(name, k);
            }
        }
    }
    let mut out = vec![];
    for st in stmts.iter().filter(|st| header(st).is_none()) {
        for (name, (class, props)) in &helpers {
            let pat = format!("{name}(");
            let Some(at) = st.match_indices(&pat).map(|(i, _)| i).find(|&i| !st[..i].ends_with(ident)) else { continue };
            if let Some(key) = args(st, at + name.len()).iter().find_map(|a| consts.get(a.trim()).cloned()) {
                out.push(Reg { key: Key::Exact(key), class: class.clone(), props: Some(props.clone()), stacks_to: None, item: false, text: st.trim().to_owned() });
            }
        }
    }
    out
}

/// The `.java` files under `root` and how many of them, the first ones, are the mod's own: those of the packed jars
/// (`_jars/<name>/`, libraries and bundled mods) come after.
pub fn own_then_packed(root: &Path) -> (Vec<String>, usize) {
    let (mut own, mut packed) = (vec![], vec![]);
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, if e.file_name() == "_jars" { &mut packed } else { &mut own });
        } else if p.extension().is_some_and(|x| x == "java")
            && let Ok(t) = fs::read_to_string(&p)
        {
            own.push(t);
        }
    }
    let n = own.len();
    own.append(&mut packed);
    (own, n)
}

/// Reads every `.java` file under `root` (nested library folders included).
pub fn scan(root: &Path) -> Registry {
    let mut files = vec![];
    walk(root, &mut files);
    scan_sources(&files)
}

pub fn scan_sources(files: &[String]) -> Registry {
    let mut reg = Registry::default();
    let mut helpers = BTreeMap::new();
    for f in files {
        let src = strip_comments(f);
        reg.literals.extend(literals(&src));
        reg.constants.extend(src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| w.len() > 2 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') && w.chars().any(|c| c.is_ascii_uppercase())).map(|w| w.to_ascii_lowercase()));
        for stmt in statements(&src) {
            if let Some(r) = reg_of(stmt) {
                reg.regs.push(r);
            }
        }
        parse_class_file(&src, &mut reg);
        reg.regs.extend(helper_regs(&src));
        helpers.extend(helpers_of(&src));
    }
    for r in reg.regs.iter_mut().filter(|r| r.props.is_none() && !helpers.is_empty()) {
        r.props = with_helper(&r.text, &helpers);
    }
    reg
}

/// The registrar calls (Rust statements) for the entity types without a mob's body that the Java builds:
/// `EntityType.Builder.of(X::new, MobCategory.MISC)` and Fabric's older `FabricEntityTypeBuilder.create(MobCategory.MISC, X::new)`.
// shortcut: only classes straight on Entity, BlockAttachedEntity or HangingEntity; add projectile and vehicle bases when a port needs them.
pub fn entity_types(files: &[String], reg: &Registry) -> Vec<String> {
    let mut out = vec![];
    for src in files.iter().map(|f| strip_comments(f)) {
        for stmt in statements(&src) {
            let Some(at) = ["Builder.of(", "EntityTypeBuilder.create("].iter().find_map(|b| Some(stmt.find(b)? + b.len() - 1)) else { continue };
            let made = args(stmt, at);
            if !made.iter().any(|a| a.trim().ends_with("MobCategory.MISC")) {
                continue;
            }
            let Some(class) = method_ref_class(&made.join(",")) else { continue };
            let bare = reg.chain(&class).last().is_some_and(|c| matches!(c.rsplit('.').next(), Some("Entity" | "BlockAttachedEntity" | "HangingEntity")));
            let Some(path) = literals(&stmt[..at]).pop().filter(|_| bare) else { continue };
            let path = path.rsplit(':').next().unwrap_or(&path).to_owned();
            let call = |names: &[&str]| names.iter().find_map(|n| Some(args(stmt, stmt.find(&format!(".{n}("))? + n.len() + 1)));
            let int = |names: &[&str]| match call(names)?.first()?.trim() {
                "Integer.MAX_VALUE" => Some(i64::from(i32::MAX)),
                n => n.parse::<i64>().ok(),
            };
            let size = call(&["sized", "dimensions"]).map(|a| match a.first().and_then(|d| Some((*d, d.find('(')?))) {
                Some((d, open)) => args(d, open),
                None => a,
            });
            let side = |i: usize, vanilla: f64| size.as_ref().map_or(Some(vanilla), |s| num(s.get(i)?));
            let (Some(w), Some(h)) = (side(0, 0.6), side(1, 1.8)) else { continue };
            let range = int(&["clientTrackingRange", "trackRangeChunks"]).or_else(|| int(&["trackRangeBlocks"]).map(|b| (b + 15) / 16)).unwrap_or(5);
            let every = match int(&["updateInterval", "trackedUpdateRate"]).unwrap_or(3) {
                n if n == i64::from(i32::MAX) => "i32::MAX".to_owned(),
                n => n.to_string(),
            };
            let save = if call(&["noSave", "disableSaving"]).is_some() { "NoSave" } else { "Save" };
            let summon = call(&["noSummon", "disableSummon"]).is_none();
            out.push(format!("r.declare_general_entity({path:?}, GeneralEntityCategory::Misc, {w:?}, {h:?}, GeneralSavePolicy::{save}, {summon}, {range}, {every}, 1, &[])"));
            if let Some(v) = call(&["alwaysUpdateVelocity", "forceTrackedVelocityUpdates"]).and_then(|a| a.first()?.trim().parse::<bool>().ok()) {
                out.push(format!("r.declare_entity_type_flags({path:?}, EntityTypeFlags {{ always_update_velocity: Some({v}), ..Default::default() }})"));
            }
        }
    }
    out
}

impl Registry {
    pub fn block_regs(&self) -> impl Iterator<Item = &Reg> {
        self.regs.iter().filter(|r| !r.item)
    }

    /// The most specific block registration whose key matches `name`.
    pub fn block(&self, name: &str) -> Option<&Reg> {
        self.block_regs().filter(|r| r.key.matches(name)).max_by_key(|r| r.key.weight())
    }

    /// The `Properties` of a block: its registration's chain, else its class chain's constructor's.
    pub fn props_of(&self, r: &Reg) -> Option<JProps> {
        r.props.clone().or_else(|| r.class.as_deref().and_then(|c| self.chain(c).iter().find_map(|k| self.classes.get(k)?.props.clone())))
    }

    pub fn item(&self, name: &str) -> Option<&Reg> {
        self.regs.iter().filter(|r| r.item && r.key.matches(name)).max_by_key(|r| r.key.weight())
    }

    /// Whether the Java could register a block of this name: a key, or the name in a string.
    pub fn may_register_block(&self, name: &str) -> bool {
        self.block(name).is_some() || self.literals.contains(name) || self.constants.contains(name)
    }

    /// Whether the scan follows this mod's registration: most of `names` have a registration key. A registry
    /// that builds names in code the scan cannot read (a name per constant) proves nothing about absent blocks.
    pub fn trusted(&self, names: &[String]) -> bool {
        !names.is_empty() && names.iter().filter(|n| self.block(n).is_some()).count() * 5 >= names.len() * 4
    }

    /// The class chain from `class` up: own classes first, ending at the vanilla (or unknown) one.
    pub fn chain(&self, class: &str) -> Vec<String> {
        let mut out = vec![class.to_owned()];
        while let Some(c) = self.classes.get(out.last().unwrap().as_str()).filter(|c| !c.superclass.is_empty()) {
            if out.len() > 24 {
                break;
            }
            out.push(c.superclass.clone());
        }
        out
    }

    /// The block states the class chain's `createBlockStateDefinition` adds.
    pub fn states(&self, class: &str) -> Vec<(String, Option<Prop>)> {
        let mut out: Vec<(String, Option<Prop>)> = vec![];
        for c in self.chain(class) {
            for s in self.classes.get(&c).map(|c| c.states.as_slice()).unwrap_or(&[]) {
                if !out.iter().any(|(n, _)| *n == s.0) {
                    out.push(s.clone());
                }
            }
        }
        // The inherited `FACING` of a `HorizontalDirectionalBlock` has the four horizontal values.
        if self.chain(class).iter().any(|c| c == "HorizontalDirectionalBlock") {
            for s in out.iter_mut().filter(|s| s.0 == "facing") {
                s.1 = Some(Prop::Enum(["north", "south", "east", "west"].map(String::from).to_vec()));
            }
        }
        out
    }

    /// The default state the class chain sets (the nearest class wins).
    pub fn defaults(&self, class: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for c in self.chain(class) {
            for d in self.classes.get(&c).map(|c| c.defaults.as_slice()).unwrap_or(&[]) {
                if !out.iter().any(|(n, _)| *n == d.0) {
                    out.push(d.clone());
                }
            }
        }
        out
    }

    /// Fuel burn time of the item registered under `name`.
    pub fn burn_time(&self, name: &str) -> Option<i64> {
        let r = self.item(name)?;
        let class = r.class.as_deref()?;
        match self.chain(class).iter().find_map(|c| self.classes.get(c)?.burn.clone())? {
            Burn::Const(n) => Some(n),
            Burn::Field(_) => {
                // The last int-literal argument of the constructor call, else the constructor's default.
                let at = r.text.find(&format!("new {class}("))?;
                let a = args(&r.text, at + 4 + class.len());
                a.last().and_then(|x| x.parse().ok()).or_else(|| self.burn_defaults.get(class).copied())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entity_type_without_a_mobs_body_is_declared() {
        let files = [r#"class Types {
            static final EntityType<Buoy> BUOY = register("buoy", Builder.of(Buoy::new, MobCategory.MISC).updateInterval(Integer.MAX_VALUE).alwaysUpdateVelocity(false).sized(0.5F, 1.0F).noSave().noSummon());
            static final EntityType<Rope> ROPE = Registry.register(X.ENTITY_TYPE, id("rope"), FabricEntityTypeBuilder.create(MobCategory.MISC, Rope::new).dimensions(EntityDimensions.fixed(3.0F, 4.0F)).trackRangeBlocks(64).build(KEY));
            static final EntityType<Crab> CRAB = register("crab", Builder.of(Crab::new, MobCategory.MISC).sized(1.0F, 1.0F));
        }"#, "class Buoy extends Entity {}", "class Rope extends BlockAttachedEntity {}", "class Crab extends PathfinderMob {}"].map(str::to_owned);
        assert_eq!(entity_types(&files, &scan_sources(&files)), [
            r#"r.declare_general_entity("buoy", GeneralEntityCategory::Misc, 0.5, 1.0, GeneralSavePolicy::NoSave, false, 5, i32::MAX, 1, &[])"#,
            r#"r.declare_entity_type_flags("buoy", EntityTypeFlags { always_update_velocity: Some(false), ..Default::default() })"#,
            r#"r.declare_general_entity("rope", GeneralEntityCategory::Misc, 3.0, 4.0, GeneralSavePolicy::Save, true, 4, 3, 1, &[])"#,
        ]);
    }

    fn reg(src: &str) -> Registry {
        scan_sources(&[src.to_owned()])
    }

    #[test]
    fn keys_from_literals_formats_and_concatenation() {
        assert_eq!(parse_key("\"lamp\""), Some(Key::Exact("lamp".into())));
        let k = parse_key("String.format(\"%s_glow_block\", name)").unwrap();
        assert!(k.matches("red_glow_block") && !k.matches("_glow_block") && !k.matches("red_glow"));
        let k = parse_key("\"dim_\" + name + \"_x\"").unwrap();
        assert!(k.matches("dim_blue_x") && !k.matches("blue_x"));
        assert_eq!(parse_key("name"), None);
        assert_eq!(parse_key("name + suffix"), None);
    }

    #[test]
    fn the_specific_pattern_wins() {
        let r = reg(
            "BLOCKS.register(String.format(\"%s_glow\", n), () -> new Block(Properties.of().strength(1.0F)));\n\
             BLOCKS.register(String.format(\"dim_%s_glow\", n), () -> new Block(Properties.of().strength(2.0F)));",
        );
        assert_eq!(r.block("dim_red_glow").unwrap().props.as_ref().unwrap().hardness, Some(2.0));
        assert_eq!(r.block("red_glow").unwrap().props.as_ref().unwrap().hardness, Some(1.0));
    }

    #[test]
    fn a_properties_chain_gives_its_settings() {
        let r = reg(
            "public static final X A = BLOCKS.register(\"lamp\", () -> new Lamp(Properties.of().lightLevel(state -> 15).mapColor(MapColor.WOOD).strength(1.5F, 2.5F).sound(SoundType.WOOD).noOcclusion().pushReaction(PushReaction.DESTROY).randomTicks()));",
        );
        let p = r.block("lamp").unwrap().props.clone().unwrap();
        assert_eq!(p.light, Some(Light::Const(15)));
        assert_eq!((p.hardness, p.resistance), (Some(1.5), Some(2.5)));
        assert_eq!(p.sound.as_deref(), Some("WOOD"));
        assert!(p.no_occlusion && p.random_ticks);
        assert_eq!(p.push.as_deref(), Some("DESTROY"));
        assert_eq!(r.block("lamp").unwrap().class.as_deref(), Some("Lamp"));
    }

    #[test]
    fn full_copy_names_the_vanilla_block_and_overrides_follow() {
        let r = reg("BLOCKS.register(\"slab\", () -> new SlabBlock(BlockBehaviour.Properties.ofFullCopy(Blocks.STONE_SLAB).lightLevel(s -> s.getValue(LIT) ? 7 : 0)));");
        let p = r.block("slab").unwrap().props.clone().unwrap();
        assert_eq!(p.copy.as_deref(), Some("stone_slab"));
        assert_eq!(p.light, Some(Light::State("lit".into(), 7)));
        let r = reg("BLOCKS.register(\"l\", () -> new Lamp(Properties.of().lightLevel(blockOffLightValue(12))));");
        assert_eq!(r.block("l").unwrap().props.as_ref().unwrap().light, Some(Light::Helper(12)));
    }

    #[test]
    fn items_are_not_blocks_and_carry_their_stack_size_and_fuel() {
        let r = reg(
            "ITEMS.register(\"gem\", () -> new Item(new Item.Properties().stacksTo(16)));\n\
             class FuelBlockItem extends BlockItem { public int getBurnTime(ItemStack s, RecipeType<?> t) { return 300; } }\n\
             ITEMS.register(\"lamp\", () -> new FuelBlockItem(LAMP.get(), new Item.Properties()));",
        );
        assert!(r.block("gem").is_none());
        assert_eq!(r.item("gem").unwrap().stacks_to, Some(16));
        assert_eq!(r.burn_time("lamp"), Some(300));
    }

    #[test]
    fn a_fuel_field_comes_from_the_constructor_call_or_its_default() {
        let src = "class F extends BlockItem { public final int burnTime; F(Block b, Properties p) { super(b, p); this.burnTime = 100; } F(Block b, Properties p, int t) { this.burnTime = t; } int getBurnTime(ItemStack s, RecipeType<?> t) { return this.burnTime; } }\n\
                   ITEMS.register(\"a\", () -> new F(A.get(), new Item.Properties(), 300));\n\
                   ITEMS.register(\"b\", () -> new F(B.get(), new Item.Properties()));";
        let r = reg(src);
        assert_eq!((r.burn_time("a"), r.burn_time("b")), (Some(300), Some(100)));
    }

    #[test]
    fn block_state_definitions_follow_the_class_chain() {
        let r = reg(
            "class Base extends Block { public static final BooleanProperty OPEN2 = BooleanProperty.create(\"ajar\"); protected void createBlockStateDefinition(Builder<Block, BlockState> b) { b.add(BlockStateProperties.LIT, OPEN2); } }\n\
             class Torch extends Base { public static final EnumProperty<Part> PART = EnumProperty.create(\"part\", Part.class); protected void createBlockStateDefinition(Builder<Block, BlockState> b) { super.createBlockStateDefinition(b); b.add(HorizontalDirectionalBlock.FACING, PART); } }\n\
             enum Part implements StringRepresentable { BASE, TOP, MIDDLE; }",
        );
        let s = r.states("Torch");
        let names: Vec<&str> = s.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["facing", "part", "lit", "ajar"]);
        assert_eq!(s[1].1, Some(Prop::Enum(vec!["base".into(), "top".into(), "middle".into()])));
        assert_eq!(s[3].1, Some(Prop::Boolean));
        assert_eq!(r.chain("Torch"), ["Torch", "Base", "Block"]);
    }

    #[test]
    fn array_adds_aliases_and_default_states() {
        let r = reg(
            "class A extends Block { public static final BooleanProperty ON = BlockStateProperties.LIT; A(Properties p) { super(p); this.registerDefaultState((BlockState)this.stateDefinition.any().setValue(ON, true).setValue(PART, Part.BOTTOM)); } protected void createBlockStateDefinition(Builder<Block, BlockState> b) { b.add(new Property[]{ON, POWERED}); } }
             enum Part { TOP, BOTTOM }",
        );
        let names: Vec<String> = r.states("A").into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["lit", "powered"]);
        assert_eq!(r.defaults("A"), [("lit".to_owned(), "true".to_owned()), ("part".to_owned(), "bottom".to_owned())]);
    }

    #[test]
    fn a_class_that_sets_its_own_properties_in_its_constructor_gives_them() {
        let r = reg(
            "class Pipe extends Block { Pipe() { super(BlockBehaviour.Properties.of().strength(0.5F).sound(SoundType.METAL)); } public static final EnumProperty<Conn> DOWN = EnumProperty.create(\"down\", Conn.class); protected void createBlockStateDefinition(Builder<Block, BlockState> b) { b.add(DOWN); } }
             enum Conn { FALSE, TRUE, EXTRACT }
BLOCKS.register(\"pipe\", () -> new Pipe());",
        );
        let reg1 = r.block("pipe").unwrap();
        assert_eq!(r.props_of(reg1).unwrap().hardness, Some(0.5));
        // The mod's own `DOWN` is an enum, not vanilla's boolean.
        assert_eq!(r.states("Pipe")[0].1, Some(Prop::Enum(vec!["false".into(), "true".into(), "extract".into()])));
    }

    #[test]
    fn a_name_in_a_string_may_still_be_registered() {
        let r = reg("static String[] NAMES = {\"odd_block\"};\nBLOCKS.register(\"even\", () -> new Block(Properties.of()));");
        assert!(r.may_register_block("even") && r.may_register_block("odd_block") && !r.may_register_block("ghost"));
        let r = reg("static final Object BIO_GEN = make();");
        assert!(r.may_register_block("bio_gen"));
        let r = reg("BLOCKS.register(\"a\", () -> new Block(Properties.of()));");
        assert!(r.trusted(&["a".into()]) && !r.trusted(&["a".into(), "b".into()]) && !r.trusted(&[]));
    }

    #[test]
    fn a_method_reference_names_the_class_and_an_enum_keeps_its_java_order() {
        let r = reg("handler.registerBlock(\"box\", BoxBlock::new);\n\
             class BoxBlock extends BaseBlock { static final EnumProperty<BoxBlock.Mode> MODE = EnumProperty.create(\"mode\", BoxBlock.Mode.class);\n\
             BoxBlock() { this.registerDefaultState(this.defaultBlockState().setValue(MODE, BoxBlock.Mode.ZEBRA)); }\n\
             void createBlockStateDefinition(Builder b) { b.add(new Property[]{MODE}); }\n\
             enum Mode implements StringRepresentable { ZEBRA, APE, MOLE; } }");
        assert_eq!(r.block("box").unwrap().class.as_deref(), Some("BoxBlock"));
        assert_eq!(r.states("BoxBlock"), [("mode".to_owned(), Some(Prop::Enum(["zebra", "ape", "mole"].map(String::from).to_vec())))]);
        assert_eq!(r.defaults("BoxBlock"), [("mode".to_owned(), "zebra".to_owned())]);
    }

    #[test]
    fn horizontal_blocks_have_four_facings_and_every_block_of_a_class_is_a_block() {
        let r = reg("handler.registerBlock(\"item_can\", () -> new Can(() -> item_can_tile, ItemCanContainer::new));\n\
             handler.registerBlock(\"liquid_can\", () -> new Can(() -> liquid_can_tile, LiquidCanContainer::new));\n\
             handler.registerItem(\"gem\", () -> new Gem(ItemProperties.create()));\n\
             class Base extends HorizontalDirectionalBlock { void createBlockStateDefinition(Builder b) { b.add(new Property[]{FACING, BlockStateProperties.WATERLOGGED}); } }\n\
             class Can extends Base { }");
        for n in ["item_can", "liquid_can"] {
            assert!(r.block(n).is_some(), "{n}");
        }
        assert!(r.block("gem").is_none() && r.item("gem").is_some());
        let s = r.states("Can");
        assert_eq!(s[0], ("facing".to_owned(), Some(Prop::Enum(["north", "south", "east", "west"].map(String::from).to_vec()))));
        assert_eq!(s[1].0, "waterlogged");
    }

    #[test]
    fn a_helper_method_called_with_a_key_constant_registers_its_block() {
        let src = "public class ModBlocks {\n   private static final Identifier SLEEP_BARRIER_ID = Identifier.fromNamespaceAndPath(\"seamlesssleep\", \"sleep_barrier\");\n   private static final ResourceKey<Block> SLEEP_BARRIER_KEY = ResourceKey.create(Registries.BLOCK, SLEEP_BARRIER_ID);\n   private static Block sleepBarrier;\n\n   public static void register(BiConsumer<Block, Identifier> consumer) {\n      sleepBarrier = createSleepBarrier(SLEEP_BARRIER_KEY);\n      consumer.accept(sleepBarrier, SLEEP_BARRIER_ID);\n   }\n\n   private static Block createSleepBarrier(ResourceKey<Block> key) {\n      return new SleepBarrier(Properties.of().strength(-1.0F, 3600000.0F).noLootTable().noOcclusion().setId(key));\n   }\n}\n";
        let reg = scan_sources(&[src.to_owned()]);
        let r = reg.block("sleep_barrier").expect("registered through the helper");
        assert_eq!(r.class.as_deref(), Some("SleepBarrier"));
        let p = r.props.clone().unwrap();
        assert_eq!((p.hardness, p.resistance, p.no_occlusion), (Some(-1.0), Some(3600000.0), true));
    }

    #[test]
    fn a_private_static_helper_that_returns_properties_is_read_like_an_inline_chain() {
        let r = reg("static Properties glassProp() { return Properties.ofFullCopy(Blocks.GLASS).noOcclusion(); }\n\
             REG.registerGlass(\"clear\", () -> new Clear(glassProp()), false);\n\
             REG.registerGlass(\"soft\", () -> new Soft(glassProp().strength(0.3F).lightLevel(s -> 4)), false);");
        let a = r.block("clear").unwrap().props.clone().unwrap();
        assert_eq!(a.copy.as_deref(), Some("glass"));
        assert!(a.no_occlusion);
        let b = r.block("soft").unwrap().props.clone().unwrap();
        assert_eq!((b.copy.as_deref(), b.hardness, b.light.clone()), (Some("glass"), Some(0.3), Some(Light::Const(4))));
        assert!(b.no_occlusion);
    }
}

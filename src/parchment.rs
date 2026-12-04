//! Parchment (ParchmentMC, CC0) parameter names and javadoc for decompiled Mojang-named code.
//! Vineflower 1.12 has no option for parameter mappings, so the names are applied to the
//! decompiled source afterwards: a method of a mod class is matched to a Parchment method by name
//! and the erased simple types of its parameters, its parameters are renamed (identifiers in its
//! body follow) and Minecraft's javadoc is put above it. Matching is conservative: an ambiguous
//! method (same name and types in unrelated Minecraft classes) is left alone.
use crate::net::{self, Check};
use std::{collections::HashMap, fs, path::Path};

pub const MAVEN: &str = "https://maven.parchmentmc.org/org/parchmentmc/data";

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    owner: String,
    /// (slot, name, javadoc)
    params: Vec<(usize, String, Vec<String>)>,
    /// slot width of each descriptor parameter
    widths: Vec<usize>,
    javadoc: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Index {
    pub version: String,
    methods: HashMap<(String, Vec<String>), Vec<Entry>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub files: usize,
    pub methods: usize,
    pub params: usize,
    pub javadoc: usize,
}

/// The parameter types of a descriptor as erased simple names (`Properties`, `int[]`) and widths.
fn desc_types(desc: &str) -> Option<(Vec<String>, Vec<usize>)> {
    let b = desc.strip_prefix('(')?.split(')').next()?.as_bytes();
    let (mut types, mut widths, mut i) = (vec![], vec![], 0);
    while i < b.len() {
        let mut dims = 0;
        while b[i] == b'[' {
            dims += 1;
            i += 1;
        }
        let base = match b[i] {
            b'L' => {
                let end = b[i..].iter().position(|&c| c == b';')? + i;
                let name = std::str::from_utf8(&b[i + 1..end]).ok()?;
                i = end;
                name.rsplit(['/', '$']).next()?.to_owned()
            }
            c => match c {
                b'I' => "int",
                b'J' => "long",
                b'F' => "float",
                b'D' => "double",
                b'Z' => "boolean",
                b'B' => "byte",
                b'C' => "char",
                b'S' => "short",
                _ => return None,
            }
            .to_owned(),
        };
        i += 1;
        widths.push(if dims == 0 && (base == "long" || base == "double") { 2 } else { 1 });
        types.push(format!("{base}{}", "[]".repeat(dims)));
    }
    Some((types, widths))
}

impl Index {
    pub fn parse(json: &str, version: &str) -> Result<Index, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("parchment.json: {e}"))?;
        let strings = |v: &serde_json::Value| -> Vec<String> {
            v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
        };
        let mut methods: HashMap<(String, Vec<String>), Vec<Entry>> = HashMap::new();
        for c in v["classes"].as_array().ok_or("parchment.json: no classes")? {
            let owner = c["name"].as_str().unwrap_or_default().rsplit(['/', '$']).next().unwrap_or_default().to_owned();
            for m in c["methods"].as_array().into_iter().flatten() {
                let (Some(name), Some(desc)) = (m["name"].as_str(), m["descriptor"].as_str()) else { continue };
                let Some((types, widths)) = desc_types(desc) else { continue };
                let params: Vec<_> = m["parameters"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| Some((p["index"].as_u64()? as usize, p["name"].as_str()?.to_owned(), strings(&p["javadoc"]))))
                    .collect();
                let javadoc = strings(&m["javadoc"]);
                if name == "<init>" || (params.is_empty() && javadoc.is_empty()) {
                    continue;
                }
                methods.entry((name.to_owned(), types)).or_default().push(Entry { owner: owner.clone(), params, widths, javadoc });
            }
        }
        Ok(Index { version: version.to_owned(), methods })
    }

    pub fn from_zip(zip: &Path, version: &str) -> Result<Index, String> {
        Index::parse(&net::zip_text(zip, "parchment.json")?, version)
    }
}

/// The Parchment zip nearest to Minecraft `mc` (same version, else older patches, else the
/// previous minor versions), downloaded and checked against the Maven repository's sha1.
/// Returns the index and what was chosen.
pub fn fetch(mc: &str) -> Result<(Index, String), String> {
    let (_, minor, patch) = crate::remap::version(mc).ok_or(format!("Parchment: cannot read Minecraft version {mc:?}"))?;
    let mut tries: Vec<String> = Vec::new();
    for p in (0..=patch).rev() {
        tries.push(if p == 0 { format!("1.{minor}") } else { format!("1.{minor}.{p}") });
    }
    // a later patch of the same minor is as close as an earlier one (1.20 has no release, 1.20.1 has)
    for p in patch + 1..=6 {
        tries.push(format!("1.{minor}.{p}"));
    }
    for m in (minor.saturating_sub(2)..minor).rev() {
        for p in (0..=8).rev() {
            tries.push(if p == 0 { format!("1.{m}") } else { format!("1.{m}.{p}") });
        }
    }
    for cand in tries {
        let Ok(xml) = net::get_text(&format!("{MAVEN}/parchment-{cand}/maven-metadata.xml")) else { continue };
        let Some(release) = xml.split("<release>").nth(1).and_then(|s| s.split("</release>").next()) else { continue };
        let name = format!("parchment-{cand}-{release}.zip");
        let zip = net::cached(&name, &format!("{MAVEN}/parchment-{cand}/{release}/{name}"), &Check::MavenSha1)?;
        let note = if cand == mc {
            format!("Parchment {release} for Minecraft {cand} (CC0)")
        } else {
            format!("Parchment {release} for Minecraft {cand} (CC0; nearest available to {mc})")
        };
        return Ok((Index::from_zip(&zip, &format!("{cand}-{release}"))?, note));
    }
    Err(format!("no Parchment release found for Minecraft {mc} or the versions just before it"))
}

const KEYWORDS: &[&str] = &[
    "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "default", "do",
    "double", "else", "enum", "extends", "final", "finally", "float", "for", "goto", "if", "implements", "import", "instanceof",
    "int", "interface", "long", "native", "new", "package", "private", "protected", "public", "return", "short", "static",
    "strictfp", "super", "switch", "synchronized", "this", "throw", "throws", "transient", "try", "void", "volatile", "while",
    "var", "yield", "record", "true", "false", "null", "_",
];

/// `List<Map<A, B>>[]` -> `List[]`; `BlockBehaviour.Properties` -> `Properties`.
fn simple_type(t: &str) -> String {
    let (mut depth, mut s) = (0, String::new());
    for c in t.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            c if depth == 0 => s.push(c),
            _ => {}
        }
    }
    let s: String = s.split_whitespace().collect::<Vec<_>>().join("");
    let dims = s.matches("[]").count();
    let base = s.trim_end_matches("[]");
    format!("{}{}", base.rsplit('.').next().unwrap_or(base), "[]".repeat(dims))
}

struct Edit {
    at: usize,
    end: usize,
    text: String,
}

fn walk<'a>(n: tree_sitter::Node<'a>, f: &mut dyn FnMut(tree_sitter::Node<'a>)) {
    f(n);
    let mut c = n.walk();
    for ch in n.children(&mut c) {
        walk(ch, f);
    }
}

fn supertypes(class: Option<tree_sitter::Node>, src: &[u8]) -> Vec<String> {
    let mut out = vec![];
    if let Some(c) = class {
        for key in ["superclass", "interfaces", "extends_interfaces"] {
            let mut cur = c.walk();
            for ch in c.children(&mut cur).filter(|n| n.kind() == key || c.child_by_field_name(key) == Some(*n)) {
                walk(ch, &mut |n| {
                    if n.kind() == "type_identifier" {
                        out.push(String::from_utf8_lossy(&src[n.byte_range()]).into_owned());
                    }
                });
            }
        }
    }
    out
}

/// Applies `idx` to one Java source; returns the new text and the counts.
pub fn apply_source(idx: &Index, text: &str) -> (String, Stats) {
    let mut st = Stats::default();
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&tree_sitter_java::LANGUAGE.into()).is_err() {
        return (text.to_owned(), st);
    }
    let Some(tree) = parser.parse(text, None) else { return (text.to_owned(), st) };
    let src = text.as_bytes();
    let mut methods = vec![];
    walk(tree.root_node(), &mut |n| {
        if n.kind() == "method_declaration" {
            methods.push(n);
        }
    });
    let mut edits: Vec<Edit> = vec![];
    for m in methods {
        let (Some(name), Some(params), Some(body)) =
            (m.child_by_field_name("name"), m.child_by_field_name("parameters"), m.child_by_field_name("body"))
        else {
            continue;
        };
        let mut formals = vec![];
        let mut ok = true;
        let mut c = params.walk();
        for p in params.named_children(&mut c) {
            let ty = p.child_by_field_name("type");
            let pname = p.child_by_field_name("name").or_else(|| {
                let mut cc = p.walk();
                p.named_children(&mut cc).find(|n| n.kind() == "variable_declarator").and_then(|d| d.child_by_field_name("name"))
            });
            match (p.kind(), ty, pname) {
                ("formal_parameter", Some(t), Some(n)) => {
                    let dims = p.child_by_field_name("dimensions").map(|d| d.utf8_text(src).unwrap_or("").to_owned()).unwrap_or_default();
                    formals.push((format!("{}{dims}", simple_type(t.utf8_text(src).unwrap_or(""))), n));
                }
                ("spread_parameter", _, Some(n)) => {
                    let mut cc = p.walk();
                    let t = p.named_children(&mut cc).find(|k| k.kind().ends_with("type") || k.kind() == "type_identifier");
                    match t {
                        Some(t) => formals.push((format!("{}[]", simple_type(t.utf8_text(src).unwrap_or(""))), n)),
                        None => ok = false,
                    }
                }
                _ => ok = false,
            }
        }
        if !ok {
            continue;
        }
        let mname = String::from_utf8_lossy(&src[name.byte_range()]).into_owned();
        let key = (mname, formals.iter().map(|f| f.0.clone()).collect::<Vec<_>>());
        let Some(cands) = idx.methods.get(&key) else { continue };
        let mut class = m.parent();
        while let Some(c) = class {
            if matches!(c.kind(), "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration") {
                break;
            }
            class = c.parent();
        }
        let sup = supertypes(class, src);
        let owned: Vec<&Entry> = cands.iter().filter(|e| sup.contains(&e.owner)).collect();
        let pick: Option<(&Entry, bool)> = if let Some(e) = owned.first() {
            Some((e, true))
        } else if key.1.len() >= 2 && cands.windows(2).all(|w| names(w[0].params.as_slice()) == names(w[1].params.as_slice())) {
            // unrelated owners agreeing on the names: names are safe, javadoc only if they agree too
            let same_doc = cands.windows(2).all(|w| w[0].javadoc == w[1].javadoc);
            cands.first().map(|e| (e, same_doc))
        } else {
            None
        };
        let Some((e, doc_ok)) = pick else { continue };
        let is_static = {
            let mut cc = m.walk();
            m.children(&mut cc).any(|k| k.kind() == "modifiers" && k.utf8_text(src).is_ok_and(|t| t.split_whitespace().any(|w| w == "static")))
        };
        // slot -> position
        let mut slot = usize::from(!is_static);
        let mut at_slot = HashMap::new();
        for (i, w) in e.widths.iter().enumerate() {
            at_slot.insert(slot, i);
            slot += w;
        }
        let mut idents: Vec<tree_sitter::Node> = vec![];
        // names that can clash or be renamed: not `x.field` or `x.method()` member names
        walk(m, &mut |n| {
            let member = n.parent().is_some_and(|p| {
                (p.kind() == "field_access" && p.child_by_field_name("field") == Some(n))
                    || (p.kind() == "method_invocation" && p.child_by_field_name("name") == Some(n))
                    || p.kind() == "method_reference"
            });
            if n.kind() == "identifier" && !member {
                idents.push(n);
            }
        });
        let used: std::collections::HashSet<&[u8]> = idents.iter().map(|n| &src[n.byte_range()]).collect();
        let mut renamed = vec![];
        let mut taken = std::collections::HashSet::new();
        for (slot, newname, _) in &e.params {
            let Some(&pos) = at_slot.get(slot) else { continue };
            let Some((_, pn)) = formals.get(pos) else { continue };
            let old = &src[pn.byte_range()];
            if old == newname.as_bytes()
                || KEYWORDS.contains(&newname.as_str())
                || used.contains(newname.as_bytes())
                || !taken.insert(newname.clone())
            {
                continue;
            }
            for id in idents.iter().filter(|n| &src[n.byte_range()] == old) {
                edits.push(Edit { at: id.start_byte(), end: id.end_byte(), text: newname.clone() });
            }
            renamed.push((pos, newname.clone()));
            st.params += 1;
        }
        let _ = body;
        if doc_ok && (!e.javadoc.is_empty() || e.params.iter().any(|p| !p.2.is_empty())) {
            let start = m.start_byte();
            let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
            let indent = &text[line..start];
            if indent.trim().is_empty() {
                let esc = |s: &str| s.replace("*/", "*&#47;");
                let mut d = format!("{indent}/**\n");
                for l in &e.javadoc {
                    d += &format!("{indent} * {}\n", esc(l));
                }
                for (slot, pname, docs) in &e.params {
                    if let (Some(first), Some(_)) = (docs.first(), at_slot.get(slot)) {
                        d += &format!("{indent} * @param {pname} {}\n", esc(first));
                    }
                }
                d += &format!("{indent} */\n");
                edits.push(Edit { at: line, end: line, text: d });
                st.javadoc += 1;
            }
        }
        if !renamed.is_empty() || doc_ok {
            st.methods += 1;
        }
        // the declaration's own parameter identifiers
        for (pos, newname) in &renamed {
            let n = formals[*pos].1;
            edits.push(Edit { at: n.start_byte(), end: n.end_byte(), text: newname.clone() });
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse((e.at, e.end)));
    edits.dedup_by(|a, b| a.at == b.at && a.end == b.end && a.text == b.text && a.end != a.at);
    let mut out = text.to_owned();
    for e in edits {
        out.replace_range(e.at..e.end, &e.text);
    }
    (out, st)
}

fn names(p: &[(usize, String, Vec<String>)]) -> Vec<(usize, &str)> {
    p.iter().map(|(i, n, _)| (*i, n.as_str())).collect()
}

/// Applies `idx` to every `.java` file under `dir`.
pub fn apply_dir(idx: &Index, dir: &Path) -> Result<Stats, String> {
    let mut total = Stats::default();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "java") {
                let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                let (new, s) = apply_source(idx, &text);
                if new != text {
                    fs::write(&p, new).map_err(|e| format!("{}: {e}", p.display()))?;
                }
                total.files += usize::from(s.methods > 0);
                total.methods += s.methods;
                total.params += s.params;
                total.javadoc += s.javadoc;
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"version":"1.1.0","classes":[
      {"name":"net/minecraft/world/level/block/Block","methods":[
        {"name":"setPlacedBy","descriptor":"(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/LivingEntity;J[I)V",
         "javadoc":["Called after placement.","Second line."],
         "parameters":[{"index":1,"name":"level"},{"index":2,"name":"pos"},{"index":3,"name":"placer","javadoc":["who"]},{"index":4,"name":"gameTime"},{"index":6,"name":"data"}]}]}]}"#;

    const SRC: &str = "class MyBlock extends Block {\n    @Override\n    public void setPlacedBy(Level var1, BlockPos p_2_, LivingEntity var3, long var4, int[] var6) {\n        this.use(var1, p_2_.above(), var3.level, var4, var6);\n        Runnable r = () -> var1.x();\n    }\n    public static void other(Level a) {}\n}\n";

    #[test]
    fn renames_parameters_and_adds_javadoc() {
        let idx = Index::parse(JSON, "t").unwrap();
        let (out, st) = apply_source(&idx, SRC);
        assert!(out.contains("setPlacedBy(Level level, BlockPos pos, LivingEntity placer, long gameTime, int[] data)"), "{out}");
        assert!(out.contains("this.use(level, pos.above(), placer.level, gameTime, data);"), "{out}");
        assert!(out.contains("() -> level.x()"), "{out}");
        assert!(out.contains("    /**\n     * Called after placement.\n     * Second line.\n     * @param placer who\n     */\n    @Override"), "{out}");
        assert!(out.contains("other(Level a)"));
        assert_eq!((st.methods, st.params, st.javadoc), (1, 5, 1));
    }

    #[test]
    fn an_unrelated_or_colliding_method_is_left_alone() {
        let idx = Index::parse(JSON, "t").unwrap();
        // wrong types
        let src = "class A extends Block { void setPlacedBy(Level a) { } }";
        assert_eq!(apply_source(&idx, src).0, src);
        // the new name is already used in the method
        let src = "class A { void setPlacedBy(Level v1, BlockPos v2, LivingEntity v3, long v4, int[] v5) { int level = 1; } }";
        let (out, _) = apply_source(&idx, src);
        assert!(out.contains("Level v1,") && out.contains("BlockPos pos,"), "{out}");
    }
}

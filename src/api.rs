//! `horizon-mod-porter api <query>`: the signatures of the CURRENT Horizon checkout. Reads the mod
//! vocabulary's Rust source (hooks, host methods, Part methods, types) and, when it is fresh, the
//! compiled `mod_api_generated.rs` (the exact trait methods and event structs a mod implements).
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: &'static str,
    pub name: String,
    /// The enclosing `trait`/`impl` (`Hooks`, `BlockPart`, `LevelHost`...).
    pub owner: Option<String>,
    pub file: String,
    pub line: usize,
    pub doc: String,
    /// `side`, `scope`, `neoforge`... of a `#[hook(...)]`.
    pub attr: String,
    pub text: String,
    pub generated: bool,
}

/// `line` without its `//` comment and with string contents blanked, for brace counting.
fn code(line: &str) -> String {
    let (mut out, mut s, mut esc) = (String::new(), false, false);
    let b: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if s {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                s = false;
                out.push('"');
            }
        } else if c == '"' {
            s = true;
            out.push('"');
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            break;
        } else if c == '\'' && b.get(i + 2) == Some(&'\'') {
            i += 2; // a char literal such as '{'
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

fn delta(c: &str) -> i32 {
    c.chars().map(|ch| match ch { '{' => 1, '}' => -1, _ => 0 }).sum()
}

fn strip_vis(mut t: &str) -> &str {
    loop {
        let before = t;
        if let Some(r) = t.strip_prefix("pub(") {
            t = r.split_once(')').map_or(r, |x| x.1).trim_start();
        }
        for p in ["pub ", "unsafe ", "async ", "extern \"C\" "] {
            t = t.strip_prefix(p).unwrap_or(t);
        }
        if t.starts_with("const fn ") || t.starts_with("const unsafe ") {
            t = &t[6..];
        }
        if t == before {
            return t;
        }
    }
}

fn ident(s: &str) -> String {
    s.trim_start_matches(|c: char| !(c.is_alphanumeric() || c == '_'))
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

fn attr_summary(attr: &str) -> String {
    ["side", "scope", "contract", "neoforge"]
        .iter()
        .filter_map(|k| {
            let i = attr.find(&format!("{k} = \""))? + k.len() + 4;
            Some(format!("{k}={}", attr[i..].split('"').next()?))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The items declared in one Rust file, with their docs, including the ones its own `macro_rules!` generate
/// (`typed_methods!(play_to_client_typed, play_to_server_typed, ..)`), placed at the macro call.
pub fn scan_source(text: &str, file: &str, generated: bool) -> Vec<Item> {
    let mut items = scan_plain(text, file, generated);
    for (line, expanded) in expand_macros(text) {
        items.extend(scan_plain(&expanded, file, generated).into_iter().map(|i| Item { line, ..i }));
    }
    items
}

/// The text from `open` (a `(`, `[` or `{` at byte `at`) to its matching close, without both; and the index after it.
fn balanced(text: &str, at: usize) -> Option<(&str, usize)> {
    let (open, close) = match text.as_bytes().get(at)? {
        b'(' => (b'(', b')'),
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (k, &b) in text.as_bytes().iter().enumerate().skip(at) {
        if in_str {
            (esc, in_str) = (!esc && b == b'\\', in_str && (esc || b != b'"'));
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some((&text[at + 1..k], k + 1));
            }
        }
    }
    None
}

/// Each call of a one-arm `macro_rules!` of `text` whose matcher is a plain list of `$name:fragment`, expanded by
/// substituting the call's comma-separated arguments: `(line of the call, expanded body)`.
fn expand_macros(text: &str) -> Vec<(usize, String)> {
    let mut out = vec![];
    for (at, _) in text.match_indices("macro_rules!") {
        let after = &text[at + 12..];
        let name = ident(after);
        let Some(open) = after.find('{').map(|o| at + 12 + o) else { continue };
        let Some((block, _)) = balanced(text, open) else { continue };
        let Some(m) = block.find('(') else { continue };
        let Some((matcher, rest)) = balanced(block, m) else { continue };
        let body_at = block[rest..].find("=>").and_then(|a| block[rest + a..].find('{').map(|b| rest + a + b));
        let Some((body, end)) = body_at.and_then(|b| balanced(block, b)) else { continue };
        // shortcut: one arm, no repetitions; a macro with `$(..)*` or several arms is not expanded.
        if matcher.contains("$(") || block[end..].contains("=>") {
            continue;
        }
        let mut params: Vec<String> = matcher.split('$').skip(1).map(ident).filter(|p| !p.is_empty()).collect();
        let order = params.clone();
        params.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let call = format!("{name}!");
        for (c, _) in text.match_indices(&call) {
            let mut k = c + call.len();
            while text.as_bytes().get(k).is_some_and(u8::is_ascii_whitespace) {
                k += 1;
            }
            let Some((args, _)) = balanced(text, k) else { continue };
            let args: Vec<&str> = args.split(',').map(str::trim).filter(|a| !a.is_empty()).collect();
            if args.len() != order.len() {
                continue;
            }
            let mut b = body.to_owned();
            for p in &params {
                let i = order.iter().position(|o| o == p).unwrap();
                b = b.replace(&format!("${p}"), args[i]);
            }
            out.push((text[..c].matches('\n').count() + 1, b));
        }
    }
    out
}

fn scan_plain(text: &str, file: &str, generated: bool) -> Vec<Item> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let (mut items, mut owners): (Vec<Item>, Vec<(i32, String)>) = (vec![], vec![]);
    let (mut depth, mut i) = (0i32, 0usize);
    let (mut doc, mut attr) = (String::new(), String::new());
    while i < lines.len() {
        let t = lines[i].trim();
        let c = code(&lines[i]);
        // Only members of the file or of a trait/impl are items (not locals of a fn body).
        let member = owners.last().is_none_or(|o| o.0 == depth) && (owners.is_empty() && depth == 0 || !owners.is_empty());
        if let Some(d) = t.strip_prefix("///") {
            doc += d.strip_prefix(' ').unwrap_or(d);
            doc.push('\n');
            i += 1;
            continue;
        }
        if t.starts_with("#[") {
            let (mut a, mut bal, mut rest) = (String::new(), 0i32, String::new());
            while i < lines.len() {
                let l = lines[i].trim();
                let mut cut = None;
                for (k, ch) in l.char_indices() {
                    match ch {
                        '[' => bal += 1,
                        ']' => {
                            bal -= 1;
                            if bal == 0 {
                                cut = Some(k + 1);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                a += &l[..cut.unwrap_or(l.len())];
                a.push(' ');
                if let Some(k) = cut {
                    rest = l[k..].trim().to_owned();
                    break;
                }
                i += 1;
            }
            attr += &a;
            if rest.is_empty() {
                i += 1;
            } else {
                // `#[doc(hidden)] fn ...` on one line: the code after the attribute is the item.
                lines[i] = rest;
            }
            continue;
        }
        let rest = strip_vis(t);
        let kind = [("fn ", "fn"), ("struct ", "struct"), ("enum ", "enum"), ("trait ", "trait"), ("type ", "type"), ("const ", "const"), ("static ", "static"), ("union ", "union")]
            .iter()
            .find(|(p, _)| rest.starts_with(p))
            .map(|x| x.1)
            .or_else(|| (rest.starts_with("impl") && rest[4..].starts_with([' ', '<'])).then_some("impl"))
            .or_else(|| rest.starts_with("mod ").then_some("mod"));
        let Some(kind) = kind.filter(|_| member && !t.is_empty()) else {
            if !t.is_empty() {
                doc.clear();
                attr.clear();
            }
            depth += delta(&c);
            while owners.last().is_some_and(|o| depth < o.0) {
                owners.pop();
            }
            i += 1;
            continue;
        };
        // Header: up to the first `{` or a `;` with balanced parentheses.
        let start = i;
        let mut head = String::new();
        loop {
            let hc = code(&lines[i]);
            head += lines[i].trim();
            head.push('\n');
            let balanced = head.matches('(').count() <= head.matches(')').count();
            if (hc.contains('{') || (hc.trim_end().ends_with(';') && balanced)) || i + 1 >= lines.len() {
                break;
            }
            i += 1;
        }
        let opens = code(&head).contains('{');
        let name_part = rest.split_once(' ').map_or("", |x| x.1);
        let name = match kind {
            "impl" => {
                let h = head.trim_start().trim_start_matches("pub ").trim_start_matches("unsafe ");
                let h = h.strip_prefix("impl").unwrap_or(h).trim_start();
                let h = if h.starts_with('<') { h.split_once("> ").map_or(h, |x| x.1) } else { h };
                let h = h.split(" where").next().unwrap_or(h).split('{').next().unwrap_or(h);
                // `impl crate::prelude::EntitiesBackend for FakeHost`: the trait's own name, not `crate`
                let t = h.split(" for ").next().unwrap_or(h).trim_start_matches("dyn ").trim_start_matches('&');
                let t = t.split('<').next().unwrap_or(t);
                ident(t.rsplit("::").next().unwrap_or(t))
            }
            _ => ident(name_part),
        };
        // Bodies of fn, struct, enum: keep the whole struct/enum, skip the fn body.
        let mut end = i;
        let mut d = delta(&code(&head));
        let body_wanted = matches!(kind, "struct" | "enum" | "union");
        if opens && matches!(kind, "fn" | "struct" | "enum" | "union" | "const" | "static" | "type") {
            while d > 0 && end + 1 < lines.len() {
                end += 1;
                d += delta(&code(&lines[end]));
            }
        }
        let text = if body_wanted {
            lines[start..=end].iter().take(40).map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
        } else {
            head.trim_end().trim_end_matches('{').trim_end().to_owned()
        };
        if !name.is_empty() && !matches!(kind, "impl" | "mod") {
            items.push(Item {
                kind,
                name: name.clone(),
                owner: owners.last().map(|o| o.1.clone()).filter(|o| !o.is_empty()),
                file: file.to_owned(),
                line: start + 1,
                doc: std::mem::take(&mut doc),
                attr: attr_summary(&std::mem::take(&mut attr)),
                text,
                generated,
            });
        }
        if kind == "struct" && opens && !name.is_empty() {
            items.extend(struct_fields(&lines[start + 1..end.max(start + 1)], &name, file, start + 2, generated));
        }
        doc.clear();
        attr.clear();
        if opens && matches!(kind, "trait" | "impl" | "mod") {
            let owner = if kind == "mod" { owners.last().map(|o| o.1.clone()).unwrap_or_default() } else { name.clone() };
            depth += 1;
            owners.push((depth, owner));
            i += 1;
            continue;
        }
        i = end + 1;
    }
    items
}

/// The named fields of a struct's body (`pub integrated_local: bool,` and its doc), as `field` items owned by the
/// struct, so `api dark_mojang_studios_background` finds an options field. `first` is the line number of `body[0]`.
fn struct_fields(body: &[String], owner: &str, file: &str, first: usize, generated: bool) -> Vec<Item> {
    let (mut out, mut doc, mut depth) = (vec![], String::new(), 0i32);
    for (k, l) in body.iter().enumerate() {
        let t = l.trim();
        if depth == 0 {
            if let Some(d) = t.strip_prefix("///") {
                doc += d.strip_prefix(' ').unwrap_or(d);
                doc.push('\n');
                continue;
            }
            let r = strip_vis(t);
            if let Some((n, _)) = r.split_once(':').filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                out.push(Item { kind: "field", name: n.to_owned(), owner: Some(owner.to_owned()), file: file.to_owned(), line: first + k, doc: std::mem::take(&mut doc), attr: String::new(), text: t.trim_end_matches(',').to_owned(), generated });
            } else if !t.starts_with("#[") && !t.is_empty() {
                doc.clear();
            }
        }
        depth += delta(&code(l));
    }
    out
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok()?.modified().ok()
}

/// The newest compiled `mod_api_generated.rs` under the checkout's `target/`, if it is newer than
/// every vocabulary source file (otherwise it describes an older API).
pub fn fresh_generated(src: &Path, vocab: &[PathBuf]) -> Option<PathBuf> {
    fresh_generated_file(&[src.join("target")], vocab, "mod_api_generated.rs")
}

/// The same for any file the vocabulary's build writes (`mod_api_generated_host.rs` holds the
/// `impl LevelRef { ... }` host methods).
/// `targets` are cargo target folders (the checkout's `target/`, the kit's shared `.target/`).
pub fn fresh_generated_file(targets: &[PathBuf], vocab: &[PathBuf], name: &str) -> Option<PathBuf> {
    let newest_src = vocab.iter().filter_map(|f| mtime(f)).max()?;
    generated_files(targets, name).into_iter().filter(|(t, _)| *t >= newest_src).max().map(|x| x.1)
}

/// Every compiled `name` under the vocabulary's build folders in `targets`, with its modification time.
fn generated_files(targets: &[PathBuf], name: &str) -> Vec<(SystemTime, PathBuf)> {
    let mut files = vec![];
    for profile in targets.iter().flat_map(|t| fs::read_dir(t).into_iter().flatten().flatten()) {
        let build = profile.path().join("build");
        for krate in fs::read_dir(&build).into_iter().flatten().flatten() {
            if !krate.file_name().to_string_lossy().starts_with("horizon-mod-vocab") {
                continue;
            }
            let mut hashes = vec![krate.path()];
            hashes.extend(fs::read_dir(krate.path()).into_iter().flatten().flatten().map(|h| h.path()));
            files.extend(hashes.into_iter().map(|h| h.join("out").join(name)).filter(|f| f.is_file()));
        }
    }
    files.into_iter().filter_map(|f| Some((mtime(&f)?, f))).collect()
}

/// Items already scanned, per file (absolute path and label) with the file's size and modification time: `api` reads
/// some 2000 source files, which took minutes on a disk busy with builds; a cached file is only stat'ed.
#[derive(Default)]
pub struct ScanCache {
    file: Option<PathBuf>,
    entries: serde_json::Map<String, serde_json::Value>,
    dirty: bool,
}

const KINDS: [&str; 9] = ["fn", "struct", "enum", "trait", "type", "const", "static", "union", "field"];

fn items_json(items: &[Item]) -> serde_json::Value {
    items
        .iter()
        .map(|i| serde_json::json!({"kind": i.kind, "name": i.name, "owner": i.owner, "file": i.file, "line": i.line, "doc": i.doc, "attr": i.attr, "text": i.text, "generated": i.generated}))
        .collect()
}

/// The items [`items_json`] wrote; `generated` overrides the stored flag (older cache entries lack it).
fn items_from_json(v: &serde_json::Value, generated: Option<bool>) -> Option<Vec<Item>> {
    v.as_array()?
        .iter()
        .map(|i| {
            let s = |k: &str| i[k].as_str().unwrap_or_default().to_owned();
            Some(Item {
                kind: KINDS.iter().find(|k| i["kind"] == **k)?,
                name: s("name"),
                owner: i["owner"].as_str().map(str::to_owned),
                file: s("file"),
                line: i["line"].as_u64()? as usize,
                doc: s("doc"),
                attr: s("attr"),
                text: s("text"),
                generated: generated.or_else(|| i["generated"].as_bool())?,
            })
        })
        .collect()
}

impl ScanCache {
    /// The cache in `file` (none: nothing is kept).
    pub fn open(file: Option<PathBuf>) -> ScanCache {
        let entries = file.as_ref().and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        ScanCache { file, entries, dirty: false }
    }

    /// The default one, in the user cache folder.
    pub fn user() -> ScanCache {
        ScanCache::open(crate::decompile::cache_dir().map(|d| d.join("api-index.json")))
    }

    /// [`scan_source`] of `path` under the name `label`, from the cache when the file is unchanged.
    pub fn scan(&mut self, path: &Path, label: &str, generated: bool) -> Option<Vec<Item>> {
        let meta = fs::metadata(path).ok()?;
        // `v2`: struct fields are items too; `v3`: an impl of a path (`crate::x::Trait`) is owned by `Trait`; older entries are scanned again
        let stamp = format!("v3:{}:{}", meta.len(), meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        let key = format!("{}|{label}|{generated}", path.display());
        if let Some(e) = self.entries.get(&key).filter(|e| e["stamp"] == stamp.as_str()) {
            if let Some(v) = items_from_json(&e["items"], Some(generated)) {
                return Some(v);
            }
        }
        let items = scan_source(&fs::read_to_string(path).ok()?, label, generated);
        self.entries.insert(key, serde_json::json!({"stamp": stamp, "items": items_json(&items)}));
        self.dirty = true;
        Some(items)
    }

    /// Writes the cache when something changed (best effort: a cache that cannot be written is only slower).
    pub fn save(&mut self) {
        if let (Some(f), true) = (&self.file, self.dirty) {
            let _ = fs::create_dir_all(f.parent().unwrap_or(Path::new(".")));
            let tmp = f.with_extension(format!("tmp{}", std::process::id()));
            if fs::write(&tmp, serde_json::Value::Object(self.entries.clone()).to_string()).is_ok() && fs::rename(&tmp, f).is_err() {
                let _ = fs::remove_file(&tmp);
            }
            self.dirty = false;
        }
    }
}

pub fn load(src: &Path) -> Result<Vec<Item>, String> {
    load_in(src, &[])
}

/// [`load`], also looking for the compiled API in the `extra` target folders (the kit's shared one).
pub fn load_in(src: &Path, extra: &[PathBuf]) -> Result<Vec<Item>, String> {
    load_cached(src, extra, &mut ScanCache::default())
}

/// [`load_in`] through `cache`.
pub fn load_cached(src: &Path, extra: &[PathBuf], cache: &mut ScanCache) -> Result<Vec<Item>, String> {
    let vocab_dir = src.join("crates/horizon-mod-vocab/src");
    if !vocab_dir.is_dir() {
        return Err(format!("{} is not a Horizon checkout (no crates/horizon-mod-vocab/src); set HORIZON_SRC or --horizon-src", src.display()));
    }
    let mut files = vec![];
    rs_files(&vocab_dir, &mut files);
    files.sort();
    let mut items = vec![];
    let targets: Vec<PathBuf> = std::iter::once(src.join("target")).chain(extra.iter().cloned()).collect();
    for name in ["mod_api_generated.rs", "mod_api_generated_host.rs"] {
        // An older build still gives the parameters of every hook it knows; say so instead of printing `fn x();`.
        let (g, label) = match fresh_generated_file(&targets, &files, name) {
            Some(g) => (g, "compiled API"),
            None => match generated_files(&targets, name).into_iter().max() {
                Some((_, g)) => (g, "compiled API, older than the vocabulary sources: hooks added since lack their parameters"),
                None => continue,
            },
        };
        let name = format!("{} ({label}; {})", g.file_name().unwrap().to_string_lossy(), g.display());
        items.extend(cache.scan(&g, &name, true).ok_or_else(|| format!("{}: cannot be read", g.display()))?);
    }
    for f in &files {
        let rel = f.strip_prefix(src).unwrap_or(f).to_string_lossy().replace('\\', "/");
        items.extend(cache.scan(f, &rel, false).unwrap_or_default());
    }
    Ok(with_handle_methods(items))
}

/// `snake_case` of a type name (`BlockEntity` -> `block_entity`, `HTTPRequest` -> `http_request`).
fn snake(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let mut out = String::new();
    for (i, ch) in c.iter().enumerate() {
        let next_lower = c.get(i + 1).is_some_and(|n| n.is_lowercase());
        if i > 0 && ch.is_uppercase() && (c[i - 1].is_lowercase() || (c[i - 1].is_uppercase() && next_lower)) {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// A hidden backend method a mod reaches as a handle method, as the API generator builds them
/// (`EntitiesBackend::entity_kind(&self, entity: EntityRef)` is `EntityRef::kind(self, host)`): handle, method name.
fn handle_form(it: &Item) -> Option<(String, String)> {
    if it.kind != "fn" || !it.owner.as_deref()?.contains("Backend") {
        return None;
    }
    let params = it.text.split_once('(')?.1;
    let ty: String = params.split(',').nth(1)?.split_once(':')?.1.trim().chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    let receiver = match ty.strip_suffix("Ref") {
        Some(stem) => snake(stem),
        None if ty.ends_with("Key") => snake(&ty),
        None => return None,
    };
    let short = it.name.strip_prefix(&receiver)?.strip_prefix('_')?;
    Some((ty.clone(), short.to_owned()))
}

/// `items` with the handle method of every backend method a mod calls through a handle ([`handle_form`]), unless the
/// compiled API already lists it: the backend traits are hidden from mods, their handle forms are what mods call.
pub fn with_handle_methods(mut items: Vec<Item>) -> Vec<Item> {
    let mut extra = vec![];
    for it in &items {
        let Some((handle, short)) = handle_form(it) else { continue };
        if items.iter().chain(&extra).any(|x: &Item| x.owner.as_deref() == Some(handle.as_str()) && x.name == short) {
            continue;
        }
        let owner = it.owner.as_deref().unwrap_or_default();
        let host = match (it.text.contains("&mut self"), owner.contains("Client")) {
            (true, true) => "&mut dyn ClientHost",
            (true, false) => "&mut dyn ServerHost",
            (false, true) => "&dyn ClientHost",
            (false, false) => "&dyn Host",
        };
        let params = it.text.split_once('(').map_or("", |p| p.1);
        let rest = params.splitn(3, ',').nth(2).map_or_else(|| params.split_once(')').map_or(String::new(), |r| format!("){}", r.1)), |r| format!(",{r}"));
        // The doc's `Side:` is the game's; a wrapper taking `ServerHost` cannot be called from a client hook (living_set_attribute_base).
        let side = if host.contains("ServerHost") && (it.doc.contains("Side: both") || it.doc.contains("Side: client")) {
            "; mods call it on the server only: it takes `&mut dyn ServerHost`, a client hook's `ClientHost` cannot reach it, whatever `Side:` says"
        } else {
            ""
        };
        extra.push(Item {
            name: short.clone(),
            owner: Some(handle),
            attr: format!("callable form of the hidden `{owner}::{}`{side}", it.name),
            text: format!("pub fn {short}(self, host: {host}{rest}"),
            ..it.clone()
        });
    }
    items.extend(extra);
    items
}

/// Types such as `BlockPos` or `Direction` live in the core crates the vocabulary re-exports.
fn load_core(src: &Path, cache: &mut ScanCache) -> Vec<Item> {
    let mut files = vec![];
    for c in ["horizon-core", "horizon-mod-api"] {
        rs_files(&src.join("crates").join(c).join("src"), &mut files);
    }
    files.sort();
    files
        .iter()
        .filter_map(|f| {
            let rel = f.strip_prefix(src).unwrap_or(f).to_string_lossy().replace('\\', "/");
            cache.scan(f, &rel, false)
        })
        .flatten()
        .collect()
}

/// Matches of `query` (`name`, `Owner::name`, or a NeoForge name), best first.
pub fn find<'a>(items: &'a [Item], query: &str) -> Vec<&'a Item> {
    let q = query.to_ascii_lowercase().replace('_', "");
    let (owner, name) = q.rsplit_once("::").map_or((None, q.as_str()), |(o, n)| (Some(o.rsplit("::").next().unwrap_or(o)), n));
    let mut hits: Vec<(u8, &Item)> = items
        .iter()
        .filter(|it| owner.is_none_or(|o| it.owner.as_deref().is_some_and(|x| x.to_ascii_lowercase().contains(o))))
        .filter_map(|it| {
            let n = it.name.to_ascii_lowercase().replace('_', "");
            let tier = if n == name {
                0
            } else if n.contains(name) {
                1
            } else if it.attr.to_ascii_lowercase().replace('_', "").contains(name) {
                2
            } else {
                return None;
            };
            Some((tier * 4 + u8::from(backend_side(items, it)) * 2 + u8::from(!it.generated), it))
        })
        .collect();
    // `EntityRef::kind`: `EntityRef`'s own method, not `BlockEntityRef`'s, when it has one
    if let Some(o) = owner
        && hits.iter().any(|h| h.1.owner.as_deref().is_some_and(|x| norm(x) == o))
    {
        hits.retain(|h| h.1.owner.as_deref().is_some_and(|x| norm(x) == o));
    }
    hits.sort_by_key(|h| h.0);
    // A compiled item and its source twin (same kind, owner, name) show once; `answer` merges the twin's summary.
    let mut seen: Vec<(&str, Option<&str>, &str)> = vec![];
    hits.into_iter()
        .filter(|(_, it)| {
            let key = (it.kind, it.owner.as_deref(), it.name.as_str());
            let dup = seen.contains(&key);
            seen.push(key);
            !dup
        })
        .map(|h| h.1)
        .collect()
}

/// An item mods do not call: a hidden backend trait's method, or a free fn named like a host, handle or registrar
/// method (`effect_key` the game resolves keys with, beside `KeysHost::effect_key`).
fn backend_side(items: &[Item], it: &Item) -> bool {
    if it.owner.as_deref().is_some_and(|o| o.contains("Backend")) {
        return true;
    }
    it.kind == "fn" && it.owner.is_none() && items.iter().any(|x| x.kind == "fn" && x.name == it.name && x.owner.as_deref().is_some_and(|o| !o.contains("Backend")))
}

fn norm(s: &str) -> String {
    s.to_ascii_lowercase().replace('_', "")
}

/// `Owner::` (nothing after the colons): every method of the owner and of the traits it gets methods
/// from, compactly. A handle such as `LevelRef` has its own `impl` and also the methods of the host
/// traits named after it (`LevelHost`, `LevelWriteHost`, `LevelsHost`...).
pub fn listing(items: &[Item], query: &str) -> Option<String> {
    let owner = norm(query.strip_suffix("::")?.rsplit("::").next()?);
    if owner.is_empty() {
        return None;
    }
    let stem = owner.strip_suffix("ref").or_else(|| owner.strip_suffix("key")).unwrap_or(&owner).to_owned();
    let related = |o: &str| {
        let n = norm(o);
        n == owner || (n.ends_with("host") && n.starts_with(&stem) && n.len() > stem.len() + 3)
    };
    let mut groups: Vec<(String, Vec<&Item>)> = vec![];
    let mut seen: Vec<(String, String)> = vec![];
    for it in items.iter().filter(|i| i.kind == "fn") {
        let Some(o) = it.owner.as_deref().filter(|o| related(o)) else { continue };
        if seen.contains(&(o.to_owned(), it.name.clone())) {
            continue;
        }
        seen.push((o.to_owned(), it.name.clone()));
        match groups.iter_mut().find(|g| g.0 == o) {
            Some(g) => g.1.push(it),
            None => groups.push((o.to_owned(), vec![it])),
        }
    }
    if groups.is_empty() {
        return None;
    }
    groups.sort_by_key(|g| (norm(&g.0) != owner, g.0.clone()));
    let total: usize = groups.iter().map(|g| g.1.len()).sum();
    let mut out = format!("# {} methods reachable on `{}` ({} owners; `api {}::name` shows one with its doc)\n\n", total, query.trim_end_matches("::"), groups.len(), query.trim_end_matches("::"));
    for (o, v) in &groups {
        out += &format!("== {o} ({} methods)\n", v.len());
        for it in v {
            let sig = it.text.split('{').next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").replace("( ", "(").replace(" )", ")").replace(" ,", ",").replace(" : ", ": ").replace("& ", "&").replace("< ", "<").replace(" >", ">");
            let doc = it.doc.lines().next().unwrap_or("").trim();
            out += &format!("  {sig}{}\n", if doc.is_empty() { String::new() } else { format!("   // {doc}") });
        }
        out.push('\n');
    }
    Some(out)
}

/// The text for `query`: each match with file:line, doc and signature.
pub fn answer(items: &[Item], query: &str, max: usize) -> String {
    if let Some(l) = listing(items, query) {
        return l;
    }
    let mut hits = find(items, query);
    // `XEvent`: the hook's source declaration lists the fields as parameters, also before a build
    // regenerates the event struct (new fields, or a new event type).
    if let Some(stem) = query.rsplit("::").next().and_then(|q| q.strip_suffix("Event")).map(norm).filter(|s| !s.is_empty()) {
        for it in items.iter().filter(|i| i.kind == "fn" && !i.generated && i.owner.as_deref().is_none_or(|o| o == "Hooks") && norm(&i.name) == stem) {
            if !hits.iter().any(|h| std::ptr::eq(*h, it)) {
                hits.push(it);
            }
        }
    }
    if hits.is_empty() {
        return java_alias_answer(items, query).unwrap_or_else(|| format!("nothing named `{query}`. Try a shorter word, `Owner::name`, or the NeoForge name (`addHitEffects`).\n"));
    }
    let mut out = String::new();
    for it in hits.iter().take(max) {
        let owner = it.owner.as_ref().map(|o| format!("{o}::")).unwrap_or_default();
        out += &format!("== {} {owner}{}   [{}:{}]\n", it.kind, it.name, it.file, it.line);
        let twin = items.iter().find(|x| !x.generated && x.kind == it.kind && x.owner == it.owner && x.name == it.name);
        let attr = if it.attr.is_empty() { twin.map_or("", |t| t.attr.as_str()) } else { it.attr.as_str() };
        if !attr.is_empty() {
            out += &format!("   ({attr})\n");
        }
        if let Some(t) = twin.filter(|_| it.generated) {
            out += &format!("   source: {}:{}\n", t.file, t.line);
        }
        if backend_side(items, it) {
            let call = handle_form(it).map_or_else(|| "the method of the same name above".to_owned(), |(h, n)| format!("`{h}::{n}`"));
            out += &format!("   (game side, not callable from mods: call {call})\n");
        }
        for l in it.doc.lines() {
            out += &format!("   /// {l}\n");
        }
        out += &format!("{}\n\n", it.text);
    }
    if hits.len() > max {
        out += &format!("... {} more; narrow the query (`Owner::name`)\n", hits.len() - max);
    }
    out
}

/// A Java name (Mojang, Fabric, Architectury: `causeFoodExhaustion`, `Player.displayClientMessage`) no Horizon item
/// is named after: the porter's own tables (`java-map*.tsv` rows, `mixin-candidates.tsv`) and the doc comments that
/// cite it, then the Horizon items those rows call.
fn java_alias_answer(items: &[Item], query: &str) -> Option<String> {
    let (owner, name) = query.rsplit_once("::").or_else(|| query.rsplit_once('.')).map_or((None, query), |(o, n)| (Some(o.rsplit(['.', ':']).next().unwrap_or(o)), n));
    let owner_ok = |o: &str| owner.is_none_or(|w| w.eq_ignore_ascii_case(o));
    let mut lines = vec![];
    let mut calls: Vec<String> = vec![];
    let mut add_calls = |text: &str, handle: Option<&str>| {
        // `host.player_tell(` and `$0.add_exhaustion(`: the Horizon methods a row calls, the last of a chain first
        // (`host.client_session().client_server()` answers with `client_server`, then the service that reaches it)
        let mut found: Vec<String> = vec![];
        for (i, _) in text.match_indices('(') {
            let id: String = text[..i].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
            let dotted = text[..i - id.len()].ends_with('.');
            const STD: &[&str] = &["to_string", "unwrap", "unwrap_or", "unwrap_or_default", "ok", "clone", "cloned", "into", "as_str", "iter", "map", "then_some", "is_some_and", "is_some", "is_none", "expect", "len", "get", "contains", "format"];
            let on_handle = text[..i - id.len()].ends_with("$0.") && !STD.contains(&id.as_str());
            if dotted && id.contains('_') && !STD.contains(&id.as_str()) && !calls.contains(&id) && !found.contains(&id) {
                found.push(id);
            } else if on_handle && let Some(o) = handle {
                // `$0.kind(host)` of an `Entity` row: the handle method `EntityRef::kind`
                found.push(format!("{o}Ref::{id}"));
            }
        }
        calls.extend(found.into_iter().rev());
    };
    let rows = crate::translate::map::JavaMap::load(&[]).rows_named(name);
    for (o, r, verified) in &rows {
        let (o, verified) = (o.clone(), *verified);
        // an unverified hint (its note may say "NOT FOUND in the fork") is noise once a checked row answers the same name
        if !verified && rows.iter().any(|(o2, _, v)| *v && *o2 == o) {
            continue;
        }
        if owner_ok(&o) {
            let note = if r.note.is_empty() { String::new() } else { format!("   // {}", r.note.chars().take(160).collect::<String>()) };
            lines.push(format!("  {o}.{name} ({} args) -> {}{note}   [{}]", r.arity.map_or("any".into(), |a| a.to_string()), r.template, if verified { "java-map" } else { "unverified hint" }));
            add_calls(&r.template, Some(o.as_str()));
        }
    }
    // Fabric API and library events and calls (`PlayerInteractEvents.USE_ENTITY`, `Platform.getConfigFolder`)
    let (map, hooks) = crate::hooks::map_lines(owner, name);
    lines.extend(map);
    for h in hooks {
        if !calls.contains(&h) {
            calls.push(h);
        }
    }
    let mut cands: Vec<_> = crate::extras::candidate_rows().iter().filter(|(k, _)| k.split_once('#').is_some_and(|(o, m)| m == name && owner_ok(o))).collect();
    cands.sort();
    for (k, places) in cands {
        lines.push(format!("  {} -> {places}   [mixin-candidates]", k.replace('#', ".")));
        for p in places.split(';') {
            if let Some(f) = p.trim().rsplit(" fn ").next().filter(|_| p.contains(" fn ")) {
                if !calls.contains(&f.to_owned()) {
                    calls.push(f.to_owned());
                }
            }
        }
    }
    let cited: Vec<&Item> = items.iter().filter(|it| !it.generated && it.doc.contains(name)).take(8).collect();
    if lines.is_empty() && cited.is_empty() {
        return None;
    }
    let mut out = format!("`{query}` names no Horizon item; it is a Java name the porter's tables answer:\n");
    out += &lines.join("\n");
    out += "\n\n";
    for c in &calls {
        let a = answer(items, c, 2);
        if a.starts_with("== ") {
            out += &a;
        }
    }
    for it in cited {
        if !calls.contains(&it.name) {
            out += &format!("== {} {}{}   [{}:{}]   (its doc cites `{name}`)\n", it.kind, it.owner.as_ref().map(|o| format!("{o}::")).unwrap_or_default(), it.name, it.file, it.line);
            for l in it.doc.lines() {
                out += &format!("   /// {l}\n");
            }
            out += &format!("{}\n\n", it.text);
        }
    }
    Some(out)
}

/// The checkout's commit (`git rev-parse HEAD`; worktrees too), none outside git.
fn head_rev(src: &Path) -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(src).args(["rev-parse", "HEAD"]).output().ok()?;
    let rev = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !rev.is_empty()).then_some(rev)
}

/// The checkout's items and its core crates' items. With a commit and a cache folder they come from one index
/// file per checkout and commit (`<dir>/<checkout hash>-<rev>.json`), built on first use: a later call reads
/// that file instead of stat'ing some 2000 sources (over 120 s on a disk busy with builds). A new compiled API
/// in a target folder rebuilds it.
/// shortcut: uncommitted edits to the vocabulary are not seen until the next commit; key on `git status` if a fork agent needs them.
fn indexed(src: &Path, extra: &[PathBuf], rev: Option<&str>, dir: Option<&Path>) -> Result<(Vec<Item>, Vec<Item>), String> {
    let targets: Vec<PathBuf> = std::iter::once(src.join("target")).chain(extra.iter().cloned()).collect();
    let mut built: Vec<(SystemTime, PathBuf)> =
        ["mod_api_generated.rs", "mod_api_generated_host.rs"].iter().flat_map(|n| generated_files(&targets, n)).collect();
    built.sort();
    // bump `vN` when what the index holds changes (v2: the server-only note of handle wrappers)
    let stamp = format!("v2 {built:?}");
    let file = match (rev, dir) {
        (Some(rev), Some(dir)) => {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            fs::canonicalize(src).unwrap_or_else(|_| src.to_owned()).hash(&mut h);
            let prefix = format!("{:016x}-", h.finish());
            Some((dir.to_owned(), prefix.clone(), dir.join(format!("{prefix}{rev}.json"))))
        }
        _ => None,
    };
    if let Some((_, _, f)) = &file {
        let hit = fs::read(f).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).filter(|v| v["stamp"] == stamp.as_str());
        if let Some((items, core)) = hit.and_then(|v| Some((items_from_json(&v["items"], None)?, items_from_json(&v["core"], None)?))) {
            return Ok((items, core));
        }
    }
    let mut cache = ScanCache::open(dir.map(|d| d.join("files.json")));
    let items = load_cached(src, extra, &mut cache)?;
    let core = load_core(src, &mut cache);
    cache.save();
    if let Some((dir, prefix, f)) = file {
        let _ = fs::create_dir_all(&dir);
        let tmp = f.with_extension(format!("tmp{}", std::process::id()));
        let json = serde_json::json!({"stamp": stamp, "items": items_json(&items), "core": items_json(&core)});
        if fs::write(&tmp, json.to_string()).is_ok() && fs::rename(&tmp, &f).is_ok() {
            // Older commits of this checkout are not asked again.
            for old in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let n = old.file_name().to_string_lossy().into_owned();
                if n.starts_with(&prefix) && old.path() != f {
                    let _ = fs::remove_file(old.path());
                }
            }
        } else {
            let _ = fs::remove_file(&tmp);
        }
    }
    Ok((items, core))
}

/// Prints the answer for `query` from the checkout at `src`.
pub fn run(src: &Path, query: &str) -> Result<String, String> {
    run_in(src, query, &[])
}

/// [`run`] with extra cargo target folders to find the compiled API in.
pub fn run_in(src: &Path, query: &str, extra: &[PathBuf]) -> Result<String, String> {
    let rev = head_rev(src);
    let dir = crate::decompile::cache_dir().map(|d| d.join("api-index"));
    let (mut items, core) = indexed(src, extra, rev.as_deref(), dir.as_deref())?;
    if find(&items, query).is_empty() && !answer(&items, query, 1).starts_with("== ") {
        items.extend(core);
    }
    let head = format!("# Horizon checkout {} @ {}\n\n", src.display(), rev.as_deref().map_or("unknown rev", |r| &r[..r.len().min(12)]));
    let tags = fs::read_to_string(src.join("docs/modding/src/how-to/world/block-class-tags.md")).map_or(String::new(), |t| class_tags(&t, query));
    let mut text = answer(&items, query, 20);
    if !tags.is_empty() && text.starts_with("nothing named") {
        text.clear();
    }
    Ok(head + &tags + &with_event_fields(src, &items, text))
}

/// The `horizon:class/*` block tags the game makes of Java's classes (`table`: their list in the docs) that `query` names, by
/// tag or by class (`horizon:class/fence`, `FenceBlock`); a part of a tag's name finds all that have it.
fn class_tags(table: &str, query: &str) -> String {
    let q = query.trim_start_matches('#');
    let rows: Vec<(&str, &str)> = table.lines().filter_map(|l| Some((l.strip_prefix("| `")?.split_once("` | `")?.0, l.split_once("` | `")?.1.strip_suffix("` |")?))).filter(|r| r.0.starts_with("horizon:class/")).collect();
    let is = |r: &&(&str, &str)| r.0 == q || r.1 == q;
    let exact = rows.iter().any(|r| is(&r));
    let part = q.strip_prefix("horizon:").unwrap_or(q).strip_prefix("class/");
    rows.iter()
        .filter(|r| if exact { is(r) } else { part.is_some_and(|p| r.0["horizon:class/".len()..].contains(p.trim_end_matches('*'))) })
        .map(|(tag, class)| format!("== block tag #{tag}   [docs/modding/src/how-to/world/block-class-tags.md]\n   every block that is a `{class}` in Java (`instanceof {class}`), other mods' included\n\n"))
        .collect()
}

/// After each hook printed as `fn name();` (its source declaration names no parameters: the event fields are the
/// parameters of the game function that fires it), a line with those parameters, read from that function
/// (`Game::native_<name>` in `horizon-client/src/game/native_hooks/<name>.rs`, or the `native_hooks` module its
/// `target` names). The compiled event struct is only read when a build of the checkout is fresh.
fn with_event_fields(src: &Path, items: &[Item], text: String) -> String {
    let mut out = String::new();
    for l in text.lines() {
        out += l;
        out.push('\n');
        let Some(name) = l.strip_prefix("fn ").and_then(|r| r.strip_suffix("();")).filter(|n| n.chars().all(|c| c.is_alphanumeric() || c == '_')) else { continue };
        let target = items.iter().find(|i| i.kind == "fn" && !i.generated && i.owner.as_deref() == Some("Hooks") && i.name == name).map_or("", |i| i.attr.as_str());
        if let Some(fields) = event_fields(src, name, target) {
            out += &fields;
        }
    }
    out
}

fn event_fields(src: &Path, name: &str, attr: &str) -> Option<String> {
    let dir = src.join("crates/horizon-client/src/game/native_hooks");
    let module = attr.split("native_hooks::").nth(1).and_then(|r| r.split("::").next()).unwrap_or(name);
    let file = [module, name].iter().map(|m| dir.join(format!("{m}.rs"))).find(|f| f.is_file())?;
    let text = fs::read_to_string(&file).ok()?;
    let at = text.find(&format!("fn native_{name}("))?;
    let (params, _) = balanced(&text, at + text[at..].find('(')?)?;
    let fields: Vec<String> = params.split(',').map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty() && !p.ends_with("self")).collect();
    let line = text[..at].matches('\n').count() + 1;
    let rel = file.strip_prefix(src).unwrap_or(&file).to_string_lossy().replace('\\', "/");
    Some(format!("   event fields (`{}Event`, from `native_{name}` [{rel}:{line}]; no fresh compiled API to quote): {}\n", pascal(name), fields.join(", ")))
}

fn pascal(snake: &str) -> String {
    snake.split('_').map(|w| w[..w.len().min(1)].to_ascii_uppercase() + &w[w.len().min(1)..]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
/// Client block hit particles.
pub trait Hooks {
    /// Asked before the crumb particle.
    /// Second line.
    #[hook(
        side = "client",
        neoforge = "IClientBlockExtensions.addHitEffects"
    )]
    fn add_hit_effects(state: BlockState, cancel: &mut bool);
    fn other(x: u8) -> u8 { let _y = "{"; x }
}
/// A block position.
#[derive(Clone)]
pub struct Pos {
    pub x: i32,
}
impl LevelRef {
    /// Reads a block.
    pub fn block_state(&self,
        pos: BlockPos) -> BlockState { todo!() }
}
fn free() {}
"#;

    #[test]
    fn block_class_tags_are_found_by_tag_and_by_class() {
        let table = "| Tag | Vanilla class |\n| --- | --- |\n| `horizon:class/fence` | `FenceBlock` |\n| `horizon:class/fence_gate` | `FenceGateBlock` |\n| `horizon:class/air` | `AirBlock` |\n";
        let found = |q: &str| class_tags(table, q).matches("== block tag").count();
        assert!(class_tags(table, "#horizon:class/fence").starts_with("== block tag #horizon:class/fence   ["));
        assert_eq!([found("horizon:class/fence"), found("FenceGateBlock"), found("class/fence_"), found("horizon:class/*"), found("fence"), found("horizon:class/x")], [1, 1, 1, 3, 0, 0]);
    }

    #[test]
    fn a_hook_without_parameters_prints_the_game_functions_as_event_fields() {
        let t = crate::convert::Scratch::new("apifields").unwrap();
        let dir = t.0.join("crates/horizon-client/src/game/native_hooks");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("render_entity_models.rs"), "impl Game<'_> {\n    pub(in crate::game) fn native_render_entity_models(\n        &self,\n        entity: u32,\n        kind: &str,\n        models: &mut Vec<mod_api::ModelSubmit>,\n    ) {}\n}\n").unwrap();
        let items = scan_source("pub trait Hooks {\n    /// Models.\n    #[hook(side = \"client\")]\n    fn render_entity_models();\n}\n", "h.rs", false);
        let out = with_event_fields(&t.0, &items, answer(&items, "RenderEntityModelsEvent", 5));
        assert!(out.contains("event fields (`RenderEntityModelsEvent`, from `native_render_entity_models` [crates/horizon-client/src/game/native_hooks/render_entity_models.rs:2]; no fresh compiled API to quote): entity: u32, kind: &str, models: &mut Vec<mod_api::ModelSubmit>"), "{out}");
    }

    #[test]
    fn the_index_is_built_once_per_commit() {
        let t = crate::convert::Scratch::new("apiindex").unwrap();
        let src = t.0.join("hz");
        let vocab = src.join("crates/horizon-mod-vocab/src");
        fs::create_dir_all(&vocab).unwrap();
        fs::write(vocab.join("a.rs"), "pub fn first_thing() {}\n").unwrap();
        let dir = t.0.join("cache");
        let (items, _) = indexed(&src, &[], Some("aaa"), Some(&dir)).unwrap();
        assert!(items.iter().any(|i| i.name == "first_thing"));
        // An edit without a new commit is not read again: the index answers.
        fs::write(vocab.join("a.rs"), "pub fn second_thing() {}\n").unwrap();
        let (items, _) = indexed(&src, &[], Some("aaa"), Some(&dir)).unwrap();
        assert!(items.iter().any(|i| i.name == "first_thing"), "from the index");
        let (items, _) = indexed(&src, &[], Some("bbb"), Some(&dir)).unwrap();
        assert!(items.iter().any(|i| i.name == "second_thing"), "a new commit rebuilds it");
        let files: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(files.iter().any(|f| f.ends_with("-bbb.json")) && !files.iter().any(|f| f.ends_with("-aaa.json")), "{files:?}");
    }

    #[test]
    fn scan_cache_answers_unchanged_files_and_rescans_changed_ones() {
        let t = crate::convert::Scratch::new("apicache").unwrap();
        let (f, idx) = (t.0.join("a.rs"), t.0.join("idx.json"));
        fs::write(&f, SRC).unwrap();
        let mut c = ScanCache::open(Some(idx.clone()));
        let first = c.scan(&f, "a.rs", false).unwrap();
        c.save();
        let mut again = ScanCache::open(Some(idx.clone()));
        assert_eq!(again.scan(&f, "a.rs", false).unwrap(), first);
        assert!(!again.dirty, "answered from the cache");
        fs::write(&f, "pub fn other_thing() {}\n").unwrap();
        let changed = again.scan(&f, "a.rs", false).unwrap();
        assert!(again.dirty && changed.iter().any(|i| i.name == "other_thing"));
    }

    #[test]
    fn finds_hooks_types_and_methods_with_docs() {
        let items = scan_source(SRC, "x.rs", false);
        let h = find(&items, "add_hit_effects");
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].owner.as_deref(), Some("Hooks"));
        assert!(h[0].doc.contains("crumb") && h[0].doc.contains("Second line"));
        assert!(h[0].attr.contains("side=client") && h[0].attr.contains("neoforge=IClientBlockExtensions.addHitEffects"));
        assert_eq!(find(&items, "addHitEffects").len(), 1);
        let p = find(&items, "Pos");
        assert!(p[0].text.contains("pub x: i32") && p[0].doc.contains("block position"));
        let m = find(&items, "LevelRef::block_state");
        assert_eq!(m.len(), 1);
        assert!(m[0].text.contains("pos: BlockPos) -> BlockState"));
        assert!(find(&items, "Hooks::free").is_empty());
    }

    #[test]
    fn code_on_the_attribute_line_still_counts_and_camel_names_match() {
        let src = "pub trait T {\n#[doc(hidden)] fn a(&self) -> u8 { if true { 1 } else { 2 } }\n}\n#[derive(Clone)] pub struct After {\npub x: u8,\n}\n#[doc(hidden)] pub fn d() { if x { return; }\n let y = Z { a }; }\npub struct AfterD;\n";
        let items = scan_source(src, "x.rs", false);
        for n in ["a", "After", "d", "AfterD"] {
            assert!(!find(&items, n).is_empty(), "{n}: {items:?}");
        }
        let src = "/// d\n#[hook(neoforge = \"X.addHitEffects\")]\nfn add_hit_effects();\n";
        let items = scan_source(src, "x.rs", false);
        assert!(!find(&items, "addHitEffects").is_empty() && !find(&items, "addhiteffects").is_empty());
    }

    #[test]
    fn the_generated_docs_come_from_the_pinned_rev() {
        let rev = crate::hooks::rev();
        for (name, doc) in [("api-map.md", include_str!("../docs/porting/api-map.md")), ("host-methods.md", include_str!("../docs/porting/host-methods.md"))] {
            assert!(doc.lines().take(4).any(|l| l.contains(rev)), "{name} was not generated from {rev}: run `python tools/gen_api_map.py <horizon-src>` at that commit");
        }
    }

    #[test]
    fn owner_listing_includes_the_host_traits_of_a_handle() {
        let src = "impl LevelRef {\n    /// Reads.\n    pub fn block_state (self , host : & dyn Host , pos : BlockPos) -> BlockState { x }\n    pub fn set_block(self) {}\n}\npub trait LevelHost {\n    fn fluid_state(&self, pos: BlockPos) -> u8;\n}\npub trait LevelWriteHost {\n    fn explode(&mut self);\n}\npub trait LevelsHost {\n    fn levels(&self);\n}\npub trait PlayerHost {\n    fn player_thing(&self);\n}\n";
        let items = scan_source(src, "x.rs", false);
        let l = answer(&items, "LevelRef::", 20);
        for n in ["block_state", "set_block", "fluid_state", "explode", "levels"] {
            assert!(l.contains(n), "{n}: {l}");
        }
        assert!(!l.contains("player_thing") && l.contains("(self, host: &dyn Host, pos: BlockPos)") && l.contains("// Reads."), "{l}");
        assert!(l.find("block_state") < l.find("fluid_state"), "the handle's own methods first: {l}");
        assert!(listing(&items, "LevelRef::set_block").is_none());
    }

    #[test]
    fn hidden_backend_methods_answer_with_their_callable_form_first() {
        let src = "pub trait EntitiesBackend {\n    /// The type (`Entity.getType`).\n    fn entity_kind(&self, entity: EntityRef) -> Option<EntityTypeKey>;\n    fn entity_hurt(&mut self, entity: EntityRef, amount: f32) -> bool;\n}\nimpl crate::prelude::EntitiesBackend for FakeHost {\n    fn entity_kind(&self, entity: EntityRef) -> Option<EntityTypeKey> { None }\n}\npub trait BlockEntitiesBackend {\n    fn block_entity_kind(&self, entity: BlockEntityRef) -> Option<u8>;\n}\n/// Game side.\npub fn effect_key(id: &str) -> Option<EffectKey> { None }\npub trait KeysHost {\n    /// The effect's key.\n    fn effect_key(&self, id: &str) -> Option<EffectKey>;\n}\n";
        let src = src.replace("    fn entity_hurt", "    /// Side: both.\n    fn entity_hurt");
        let items = with_handle_methods(scan_source(&src, "host/entities.rs", false));
        assert!(answer(&items, "EntityRef::hurt", 5).contains("mods call it on the server only: it takes `&mut dyn ServerHost`"));
        assert!(!answer(&items, "EntityRef::kind", 5).contains("server only"));
        let a = answer(&items, "EntityRef::kind", 5);
        assert!(a.starts_with("== fn EntityRef::kind") && a.contains("pub fn kind(self, host: &dyn Host) -> Option<EntityTypeKey>;") && !a.contains("BlockEntityRef"), "{a}");
        let a = answer(&items, "EntityRef::hurt", 5);
        assert!(a.contains("pub fn hurt(self, host: &mut dyn ServerHost, amount: f32) -> bool;"), "{a}");
        let a = answer(&items, "entity_kind", 5);
        assert!(a.contains("not callable from mods: call `EntityRef::kind`") && !a.contains("crate::"), "{a}");
        let a = answer(&items, "effect_key", 5);
        assert!(a.find("== fn KeysHost::effect_key").unwrap() < a.find("== fn effect_key").unwrap() && a.contains("(game side, not callable"), "{a}");
        // the Java name: the java-map row's `$0.kind(host)` on `Entity` shows `EntityRef::kind` before the backend
        let a = answer(&items, "Entity.getType", 20);
        assert!(a.find("== fn EntityRef::kind").unwrap() < a.find("== fn EntitiesBackend::entity_kind").unwrap_or(usize::MAX), "{a}");
    }

    #[test]
    fn an_event_query_also_shows_the_hooks_declaration() {
        let src = "pub trait Hooks {\n    /// Drawn.\n    fn fishing_line(hook_end: [f64; 3], cancel: &mut bool);\n}\n";
        let items = scan_source(src, "hooks/fishing_line.rs", false);
        let a = answer(&items, "FishingLineEvent", 5);
        assert!(a.contains("fn fishing_line(hook_end"), "{a}");
    }

    #[test]
    fn java_names_answer_through_the_porters_tables() {
        let src = "pub trait PlayersHost {\n    /// Chat line.\n    fn player_tell(&mut self, player: PlayerRef, line: Text) -> bool;\n    /// Hotbar line.\n    fn player_action_bar(&mut self, player: PlayerRef, line: Text) -> bool;\n    /// `Player.causeFoodExhaustion`: adds exhaustion.\n    fn player_add_exhaustion(&mut self, player: PlayerRef, amount: f32) -> bool;\n}\n";
        let items = scan_source(src, "host/players.rs", false);
        let a = answer(&items, "displayClientMessage", 20);
        assert!(a.contains("Player.displayClientMessage (2 args)") && a.contains("== fn PlayersHost::player_action_bar") && a.contains("== fn PlayersHost::player_tell"), "{a}");
        let a = answer(&items, "Player.causeFoodExhaustion", 20);
        assert!(a.contains("== fn PlayersHost::player_add_exhaustion"), "{a}");
        // Architectury's name: the row's note is the answer (no call)
        assert!(answer(&items, "canPlayerReceive", 20).contains("NetworkManager.canPlayerReceive (2 args) -> true"));
        assert!(answer(&items, "Other.displayClientMessage", 20).starts_with("nothing named"));
        // library events and calls: the library map's route, and the hook's own declaration
        let hooks = scan_source("pub trait Hooks {\n    /// Right-click on an entity.\n    fn entity_interact(&self);\n}\n", "hooks/entity_interact.rs", false);
        let a = answer(&hooks, "PlayerInteractEvents.USE_ENTITY", 20);
        assert!(a.contains("PlayerInteractEvents.USE_ENTITY -> hook:entity_interact") && a.contains("== fn Hooks::entity_interact"), "{a}");
        assert!(answer(&items, "Platform.getConfigFolder", 20).contains("-> host.config_files()"));
        assert!(answer(&items, "EventResult.pass", 20).contains("Flow::Continue"));
        let opts = scan_source("pub struct AccessibilityOptions {\n    /// Monochrome logo.\n    pub dark_mojang_studios_background: bool,\n    pub menu_blur: i32,\n}\n", "client/types.rs", false);
        let a = answer(&opts, "dark_mojang_studios_background", 5);
        assert!(a.contains("field AccessibilityOptions::dark_mojang_studios_background") && a.contains("Monochrome logo") && a.contains("pub dark_mojang_studios_background: bool"), "{a}");
        // a checked row hides the stale hint ("NOT FOUND in the fork"), and the end of its chain is answered first
        let session = scan_source("pub trait ServicesClientHost {\n    /// The service.\n    fn client_session(&self) -> &dyn ClientSession;\n}\npub trait ClientSession {\n    /// The connected server.\n    fn client_server(&self) -> Option<ClientServer>;\n}\n", "host/services.rs", false);
        let a = answer(&session, "hasSingleplayerServer", 20);
        assert!(a.contains("integrated_local") && !a.contains("NOT FOUND"), "{a}");
        assert!(a.find("== fn ClientSession::client_server").unwrap() < a.find("== fn ServicesClientHost::client_session").unwrap(), "{a}");
    }

    #[test]
    fn methods_a_macro_generates_are_found_at_its_call() {
        let src = "struct R;\nmacro_rules! typed {\n    ($to_server:ident, $to:ident, $p:ident) => {\n        impl R {\n            /// Typed serverbound, `{ T }`.\n            pub fn $to_server<T>(&mut self, id: u8) -> P::$p { todo!(\"}\") }\n        }\n    };\n}\ntyped!(play_to_server_typed, x, Play);\ntyped!(\n    common_to_server_typed,\n    y,\n    Common\n);\n";
        let items = scan_source(src, "payload/typed.rs", false);
        let m = find(&items, "R::play_to_server_typed");
        assert_eq!(m.len(), 1, "{items:?}");
        assert_eq!((m[0].line, m[0].owner.as_deref()), (10, Some("R")));
        assert!(m[0].doc.contains("Typed serverbound") && m[0].text.contains("-> P::Play"), "{:?}", m[0]);
        assert_eq!(find(&items, "common_to_server_typed")[0].line, 11);
        assert!(find(&items, "to_server").iter().all(|i| !i.name.contains('$')));
    }

    #[test]
    fn exact_beats_substring() {
        let items = scan_source("fn get() {}\nfn get_block() {}\n", "x.rs", false);
        assert_eq!(find(&items, "get")[0].name, "get");
        assert_eq!(find(&items, "get").len(), 2);
        assert!(answer(&items, "zzz", 5).contains("nothing named"));
    }

}

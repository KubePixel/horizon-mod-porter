//! The generated crate's files: `Cargo.toml`, `horizon-mod.toml`, `src/lib.rs` (the hook stubs),
//! `src/content.rs` (the registrations) and `.gitignore`. Pure text from a [`Plan`].
use crate::hooks::{self, Answer, Hook};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// Everything the generated files say about one mod.
#[derive(Debug, Default)]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader: String,
    /// The Minecraft versions the original declares (`[1.21.1,1.22)`), as written.
    pub minecraft: String,
    pub license: String,
    pub description: String,
    pub authors: Vec<String>,
    pub url: String,
    pub issues: String,
    /// The original's mod id (may hold `-`, which the folder id turns into `_`).
    pub original_id: String,
    pub namespaces: Vec<String>,
    pub content: Content,
    /// Each referenced NeoForge name and how the catalog answers it.
    pub neoforge: BTreeMap<String, Answer>,
    /// Each referenced Fabric API name, its hooks and its other routes as text (`hooks::fabric`).
    pub fabric: BTreeMap<String, (Vec<Hook>, String)>,
    /// The mod's own recipe types, registered raw in `register` (their files are carried).
    pub recipe_types: Vec<String>,
    /// A config skeleton, when the jar registers a config spec.
    pub config: Option<ConfigSkeleton>,
    /// The Java's config classes as Rust (`translate::config_src`), appended to `src/config.rs`.
    pub config_src: String,
    /// A pure library: no blocks or items, other mods depend on it. Its entry point sits behind a `standalone` default feature.
    pub library: bool,
    /// The original runs on the client only (`fabric.mod.json` `"environment": "client"`) and the crate has no `data/`.
    pub client_only: bool,
    /// Hooks found by other means (vanilla overrides, Mixin targets, menus): hook -> why.
    pub extra_stubs: BTreeMap<String, Vec<String>>,
    /// The Horizon commit `Cargo.toml` and `[native]` pin: a local checkout's HEAD (`checkout_rev`); empty means the compiled-in rev.
    pub horizon_rev: String,
    /// Dependencies with a ported library crate (`libraries.md`): mod id, Cargo `path` from this crate, Cargo package name, and
    /// whether it is optional (only recommended or suggested: a Cargo feature and an optional manifest dependency).
    pub libraries: Vec<(String, String, String, bool)>,
    /// Config files not named after the mod (`extras::foreign_config_names`).
    pub config_files: Vec<String>,
    /// The mod's own text resources its Java reads through `ResourceManager` (`assets/<ns>/config/x.json`): `src/data.rs` embeds them.
    pub data_files: Vec<String>,
    /// A client entry point reads the config folder (`extras::client_config_read`): `client_tick_pre` is generated live,
    /// reading it once behind `Mod::init` (`client_setup` refuses `host.config_files()`).
    pub client_config_read: bool,
    /// How the main entry point (both sides) reads the config folder (`extras::main_config_read`): `register` reads it.
    pub main_config_read: Option<&'static str>,
    /// The calls that declare the mod's entity types without a mob's body (`registry::entity_types`).
    pub entity_types: Vec<String>,
    /// The vanilla block the mod replaces with its own (`src/block_conversion.rs`).
    pub conversion: Option<crate::blockconv::Conversion>,
    /// The mod's packs: its replacements of vanilla's files (`structfix::OVERRIDES`) and those built into the jar.
    pub packs: Vec<crate::extras::Pack>,
}

impl Plan {
    pub fn rev(&self) -> &str {
        if self.horizon_rev.is_empty() { hooks::rev() } else { &self.horizon_rev }
    }
}

/// The HEAD commit of a local Horizon checkout, when a remote branch has it (a git dependency must resolve,
/// and cargo fetches the pinned commit even under a `[patch]`).
/// shortcut: an unpushed HEAD falls back to the compiled-in rev, not to its newest pushed ancestor; upgrade if forks diverge a lot.
pub fn checkout_rev(src: &Path) -> Option<String> {
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git").arg("-C").arg(src).args(args).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let head = git(&["rev-parse", "HEAD"])?;
    (head.len() == 40 && !git(&["branch", "-r", "--contains", &head])?.is_empty()).then_some(head)
}

/// The config file the jar registers (`ModConfigSpec`), as far as the class files say.
#[derive(Debug, Default, Clone)]
pub struct ConfigSkeleton {
    pub file: String,
    /// `Common`, `Client`, `Server` or `Startup` (a guess when the class names several).
    pub kind: String,
    /// `section.key = default` of the Java's `ModConfigSpec` chains, else option names from the lang file's `<id>.configuration.*` keys.
    pub options: Vec<String>,
}

impl ConfigSkeleton {
    pub fn toml(&self) -> String {
        let mut t = String::from("# Skeleton generated by horizon-mod-porter: port the original's options here.\n");
        for o in &self.options {
            // `key = default` from the Java's builder calls, else a bare key from the lang file
            t += &if o.contains(" = ") { format!("# {o}\n") } else { format!("# {o} = <default from the original's ModConfigSpec>\n") };
        }
        t
    }
}

/// Registry entries read from the carried data and assets (no code).
#[derive(Debug, Default, PartialEq)]
pub struct Content {
    pub blocks: Vec<String>,
    pub items: Vec<String>,
    pub blockstates: Vec<String>,
    pub item_models: Vec<String>,
    pub loot_tables: Vec<String>,
    pub recipes: Vec<String>,
    pub tags: Vec<String>,
    pub lang_keys: Vec<String>,
}

/// The ids under `<root>/<namespace>/<sub>/` (`.json` files, any depth): `namespace:path`.
fn ids(root: &Path, sub: &str) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if path.is_dir() {
                walk(&path, &format!("{prefix}{name}/"), out);
            } else if let Some(stem) = name.strip_suffix(".json") {
                out.push(format!("{prefix}{stem}"));
            }
        }
    }
    let mut out = Vec::new();
    for ns in fs::read_dir(root).into_iter().flatten().flatten() {
        let ns_name = ns.file_name().to_string_lossy().into_owned();
        walk(&ns.path().join(sub), &format!("{ns_name}:"), &mut out);
    }
    out.sort();
    out
}

impl Content {
    /// Reads a crate (or carry) folder's `assets/` and `data/`.
    pub fn read(dir: &Path, id: &str) -> Content {
        let (data, assets) = (dir.join("data"), dir.join("assets"));
        let lang = fs::read(assets.join(id).join("lang/en_us.json")).ok();
        let lang: Option<serde_json::Map<String, serde_json::Value>> =
            lang.and_then(|b| serde_json::from_slice(&b).ok());
        Content {
            blocks: ids(&data, "horizon/block"),
            items: ids(&data, "horizon/item"),
            blockstates: ids(&assets, "blockstates"),
            item_models: ids(&assets, "items"),
            loot_tables: ids(&data, "loot_table"),
            recipes: ids(&data, "recipe"),
            tags: ids(&data, "tags"),
            lang_keys: lang
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default(),
        }
    }
}

/// `s` inside a Rust or TOML basic string literal.
pub fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One line of text safe inside a `//` comment.
fn line(s: &str) -> String {
    s.replace(|c: char| c.is_control(), " ")
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "crate", "do", "dyn", "else",
    "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop",
    "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "self",
    "static", "struct", "super", "trait", "true", "try", "type", "typeof", "unsafe", "unsized",
    "use", "virtual", "where", "while", "yield",
];

/// A field name for registry id `id`: its path for the mod's own namespace, else
/// `namespace_path`; unique within `used`.
fn field(id: &str, own: &str, used: &mut BTreeSet<String>) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("", id));
    let raw = if ns == own {
        path.to_owned()
    } else {
        format!("{ns}_{path}")
    };
    let mut name: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    if KEYWORDS.contains(&name.as_str()) || name == "_" {
        name.push('_');
    }
    let mut unique = name.clone();
    let mut n = 2;
    while !used.insert(unique.clone()) {
        unique = format!("{name}_{n}");
        n += 1;
    }
    unique
}

impl Plan {
    /// Whether the crate gets `src/content.rs`: a library with no blocks, items or recipe types has nothing to list.
    pub fn has_content(&self) -> bool {
        !(self.library && self.content.blocks.is_empty() && self.content.items.is_empty() && self.recipe_types.is_empty())
    }
}

pub fn cargo_toml(plan: &Plan) -> String {
    let text = format!(
        r#"# {name} for Horizon, generated by horizon-mod-porter. The mod's id and version live in
# horizon-mod.toml; Cargo's package name and version are not the mod's identity.
[package]
name = "mod-{id}"
version = "0.1.0"
edition = "2024"
publish = false

[lib]
path = "src/lib.rs"

[dependencies]
# The mod API at the Horizon commit this crate was generated against (the stubs in src/lib.rs
# match it). Building against a local checkout instead:
# horizon-mod-api = {{ path = "../horizon-src/crates/horizon-mod-api" }}
horizon-mod-api = {{ git = "https://github.com/KubePixel/kuberizon", rev = "{rev}" }}
# Already in Horizon's build (no extra compile): Gson code ports to serde_json, a Java logger to log.
serde_json = "1"
log = "0.4"

# A crate of its own, outside any workspace it is generated into.
[workspace]
"#,
        name = line(&plan.name),
        id = plan.id,
        rev = plan.rev(),
    );
    let mut text = text;
    if !plan.libraries.is_empty() {
        let deps: String = plan
            .libraries
            .iter()
            .map(|(id, path, package, optional)| {
                let (why, opt) = if *optional { (" Optional (the original only suggests it): its code goes behind `if_installed!`.", ", optional = true") } else { ("", "") };
                format!("# {id}: a ported library (docs/porting/libraries.md); its entry point stays out (default features off).{why}\n{id} = {{ path = {}, package = {}, default-features = false{opt} }}\n", quote(path), quote(package))
            })
            .collect();
        // Cloth Config's and YACL's ports take the config type through serde (`T: Serialize + DeserializeOwned`); a library adds serde below.
        let serde = if plan.libraries.iter().any(|l| matches!(l.0.as_str(), "cloth_config" | "yet_another_config_lib_v3")) && !plan.library {
            "# The config types of Cloth Config and YACL derive serde's traits (`#[derive(Serialize, Deserialize)]`).\nserde = { version = \"1\", features = [\"derive\"] }\n"
        } else {
            ""
        };
        text = text.replace("log = \"0.4\"\n", &format!("log = \"0.4\"\n{serde}{deps}"));
    }
    if plan.library {
        // Dependents use the crate with default features off, so its entry point is not linked twice.
        return text.replace(
            "[workspace]",
            "# A library's config and data formats (both already in Horizon's build).
serde = { version = \"1\", features = [\"derive\"] }
toml = \"1\"

[features]
# Off in a dependent (`default-features = false`): the `#[horizon_mod]` entry point is built only standalone.
default = [\"standalone\"]
standalone = []

[workspace]",
        );
    }
    text
}

pub fn manifest(plan: &Plan) -> String {
    let list = |v: &[String]| v.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ");
    let mut out = format!(
        "# Generated by horizon-mod-porter from the mod's own metadata.\n\
         id = {}\nname = {}\nversion = {}\ndescription = {}\nauthors = [{}]\nlicense = {}\n",
        quote(&plan.id),
        quote(if plan.name.is_empty() {
            &plan.id
        } else {
            &plan.name
        }),
        quote(&plan.version),
        quote(&plan.description),
        list(&plan.authors),
        quote(&plan.license),
    );
    let link = |u: &str| (u.starts_with("https://") || u.starts_with("http://")) && u.len() <= 2048;
    if link(&plan.url) {
        out += &format!("homepage = {}\n", quote(&plan.url));
    }
    if link(&plan.issues) {
        out += &format!("issues = {}\n", quote(&plan.issues));
    }
    let content = !(plan.content.blocks.is_empty() && plan.content.items.is_empty() && plan.recipe_types.is_empty());
    let side = if plan.client_only && !content { "client" } else { "both" };
    out += &format!("api = {}\nside = \"{side}\"\n", quote(horizon_mod_package::manifest::API));
    // A mod with no content of its own (a client-only listener) leaves the capability out: Horizon accepts that since 6330da5817.
    if content {
        out += "# registries: \"May add blocks, items, mob effects and entity types to your worlds\".\ncapabilities = [\"registries\"]\n";
    }
    if !plan.namespaces.is_empty() {
        out += &format!("namespaces = [{}]\n", list(&plan.namespaces));
    }
    if !plan.config_files.is_empty() {
        out += &format!("config_files = [{}]\n", list(&plan.config_files));
    }
    // The original, so its licence travels with the port; Horizon requires its page as a link.
    if link(&plan.url) {
        out += &format!(
            "ported_from = {{ id = {}, version = {}, license = {}, url = {} }}\n",
            quote(&plan.original_id),
            quote(&plan.version),
            quote(&plan.license),
            quote(&plan.url),
        );
    }
    if !plan.libraries.is_empty() {
        // Before [native]: packing keeps the manifest up to that table.
        out += "\n# Ported libraries this mod calls (Cargo.toml has their path dependencies).\n[dependencies]\n";
        for (id, _, _, optional) in &plan.libraries {
            out += &if *optional { format!("{id} = {{ version = \"*\", optional = true }}\n") } else { format!("{id} = \"*\"\n") };
        }
    }
    out += &format!(
        "\n# A native mod: Rust in src/, compiled by the launcher against the game build [native] pins.\n\
         # `cargo horizon-mod update` moves the pin to a newer Horizon build.\n\
         [native]\ngame = \"26.3\"\nhorizon = \"{}\"\nmixins = \"{}\"\n",
        plan.rev(),
        horizon_mod_package::mixins_tool::REV,
    );
    out
}

/// The `.gitignore` at the out root (the folder that holds the crates and the shared `.target/`): a
/// `git add -A` in a project that keeps its crates there never swallows the build folder or the
/// decompiled code. One line per entry.
pub const OUT_GITIGNORE: &[&str] = &[
    "# horizon-mod-porter: the shared cargo target folder, build output and decompiled code never go in git",
    "/.target/",
    "*/target/",
    "*/.horizon/",
    "*/.cargo/",
    "*/decompiled/",
    "*/src/ported/",
    "*/src/ported.orig-*/",
    "*/java-source/",
    "*/source/",
    "/.remapped/",
    "*/verify/screenshots/",
];

/// The out root's `.gitignore` text with the missing entries of [`OUT_GITIGNORE`] added to `existing`.
pub fn out_gitignore(existing: &str) -> String {
    let mut out = existing.to_owned();
    for line in OUT_GITIGNORE {
        if !existing.lines().any(|l| l.trim() == *line) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out += line;
            out.push('\n');
        }
    }
    out
}

/// A crate's `.cargo/config.toml` that builds it (`cargo check`, `cargo test`) against a local Horizon
/// checkout, the same one the kit's runner uses. Uncommitted by design (the crate's `.gitignore` lists it).
/// `target` is the kit's shared target folder: a plain `cargo check` or `cargo test` in the crate then reuses
/// the Horizon the kit already compiled instead of compiling it again in the crate's own `target/`.
pub fn cargo_patch_config(horizon_src: &Path, target: &Path) -> String {
    format!(
        "# Generated by horizon-mod-porter: build this crate against the local Horizon checkout the kit uses.\n\
         # Not part of the mod (git-ignored, never packed). Delete it to build against the pinned commit.\n\
         [build]\n\
         target-dir = \"{target}\"\n\n\
         [patch.\"https://github.com/KubePixel/kuberizon\"]\n\
         horizon-mod-api = {{ path = \"{path}/crates/horizon-mod-api\" }}\n\n\
         [patch.\"{old}\"]\n\
         horizon-mod-api = {{ path = \"{path}/crates/horizon-mod-api\" }}\n",
        path = crate::kit::toml_path(horizon_src),
        target = crate::kit::toml_path(target),
        old = crate::kit::OLD_REPO
    )
}

pub fn gitignore() -> &'static str {
    "/target/\n/.horizon/\n/.cargo/\n\
     # Decompiled Java and its pre-translation (`//~ java:` lines): the mod author's work, for reference only. Never commit or publish it.\n\
     /decompiled/\n/src/ported/\n/src/ported.orig-*/\n\
     # The Java source unpacked from a --source zip.\n/java-source/\n\
     # Official source fetched with --fetch-source.\n/source/\n\
     # Test evidence `verify` and `client` write.\n/verify/screenshots/\n"
}

pub fn content_rs(plan: &Plan) -> String {
    let c = &plan.content;
    let mut out = String::from(
        "//! Every registry entry this mod's data declares, generated by horizon-mod-porter from the\n\
         //! carried `data/` and `assets/` (no code read). Blocks and items are requested as keys in\n\
         //! `Hooks::register`; attach Parts to them there (`r.block_part(keys.blocks.x, MyPart)`).\n\
         #![allow(dead_code)]\nuse mod_api::*;\n\n",
    );
    for (ty, key, method, ids) in [
        ("Blocks", "BlockKey", "block_key", &c.blocks),
        ("Items", "ItemKey", "item_key", &c.items),
    ] {
        let mut used = BTreeSet::new();
        let fields: Vec<(String, &String)> = ids
            .iter()
            .map(|id| (field(id, &plan.id, &mut used), id))
            .collect();
        out += &format!(
            "/// The {} the mod declares (`data/<namespace>/horizon/{}/`).\npub struct {ty} {{\n",
            ty.to_lowercase(),
            method.trim_end_matches("_key")
        );
        for (f, id) in &fields {
            out += &format!("    /// `{id}`\n    pub {f}: {key},\n");
        }
        out += &format!(
            "}}\n\nimpl {ty} {{\n    pub fn request(r: &mut dyn Registrar) -> Self {{\n        let _ = &r;\n        Self {{\n"
        );
        for (f, id) in &fields {
            out += &format!("            {f}: r.{method}({}),\n", quote(id));
        }
        out += "        }\n    }\n}\n\n";
    }
    out += "/// The keys `Hooks::register` requested.\npub struct Keys {\n    pub blocks: Blocks,\n    pub items: Items,\n}\n\n\
            impl Keys {\n    pub fn request(r: &mut dyn Registrar) -> Self {\n        Keys { blocks: Blocks::request(r), items: Items::request(r) }\n    }\n}\n";
    out += "\n/// The mod's own recipe types, registered raw in `register`.\npub const RECIPE_TYPES: &[&str] = &[";
    for t in &plan.recipe_types {
        out += &format!("\n    {},", quote(t));
    }
    out += if plan.recipe_types.is_empty() { "];\n" } else { "\n];\n" };
    for (name, doc, ids) in [
        (
            "BLOCKSTATES",
            "Blockstate files (`assets/<namespace>/blockstates/`).",
            &c.blockstates,
        ),
        (
            "ITEM_MODELS",
            "Item definitions (`assets/<namespace>/items/`).",
            &c.item_models,
        ),
        (
            "LOOT_TABLES",
            "Loot tables (`data/<namespace>/loot_table/`).",
            &c.loot_tables,
        ),
        (
            "RECIPES",
            "Recipes (`data/<namespace>/recipe/`).",
            &c.recipes,
        ),
        (
            "TAGS",
            "Tags (`data/<namespace>/tags/<registry>/`).",
            &c.tags,
        ),
        (
            "LANG_KEYS",
            "Translation keys of `en_us.json`, for `Text::translatable`.",
            &c.lang_keys,
        ),
    ] {
        out += &format!("\n/// {doc}\npub const {name}: &[&str] = &[");
        for id in ids {
            out += &format!("\n    {},", quote(id));
        }
        out += if ids.is_empty() { "];\n" } else { "\n];\n" };
    }
    out
}

/// The stubs to write: each hook once, with the Java names it answers.
pub fn stubs(plan: &Plan) -> BTreeMap<&'static str, (Hook, Vec<String>)> {
    let mut out: BTreeMap<&'static str, (Hook, Vec<String>)> = BTreeMap::new();
    for (java, answer) in &plan.neoforge {
        for name in &answer.stubs {
            if let Some(hook) = hooks::get(name) {
                out.entry(hook.name)
                    .or_insert((hook, vec![]))
                    .1
                    .push(format!("NeoForge `{java}` ({})", answer.coverage));
            }
        }
    }
    for (class, (hooks, _)) in &plan.fabric {
        for hook in hooks {
            out.entry(hook.name)
                .or_insert((*hook, vec![]))
                .1
                .push(format!("Fabric API `{class}`"));
        }
    }
    for (name, why) in &plan.extra_stubs {
        if let Some(hook) = hooks::get(name) {
            out.entry(hook.name).or_insert((hook, vec![])).1.extend(why.iter().cloned());
        }
    }
    // Opt-in gates: `entity_tick_pre` fires only for a mod whose `entity_tick_listened` sets `listened`.
    let gated: Vec<(&'static str, &'static str)> = out
        .keys()
        .filter_map(|name| gate_of(name).map(|g| (*name, g)))
        .collect();
    for (name, gate) in gated {
        if let Some(hook) = hooks::get(gate) {
            out.entry(hook.name).or_insert((hook, vec![])).1.push(format!("the gate of `{name}`: set `event.listened = true`, or `{name}` never fires"));
        }
    }
    out
}

/// The `<prefix>_listened` hook that gates `name` (`entity_tick_pre` -> `entity_tick_listened`), if one exists.
fn gate_of(name: &str) -> Option<&'static str> {
    if name.ends_with("_listened") {
        return None;
    }
    let mut prefix = name;
    while let Some((head, _)) = prefix.rsplit_once('_') {
        if let Some(h) = hooks::get(&format!("{head}_listened")) {
            return Some(h.name);
        }
        prefix = head;
    }
    None
}

fn stub(hook: &Hook, from: &[String], rev: &str) -> String {
    let side = if hook.side.is_empty() {
        String::new()
    } else {
        format!(" Side: {}.", hook.side)
    };
    // Commented out (`//~`): an implemented hook subscribes the mod, so a fresh crate subscribes
    // to nothing. Remove the `//~ ` prefix of a stub when you port it.
    format!(
        "    // Ported from {}.{side}\n    // Hook docs: <{}>\n    // TODO(port): move the Java listener's logic here, then remove the `//~ ` prefix.\n    //~ {}\n",
        from.join(", "),
        hook.doc_url(rev),
        hook.signature
    )
}

fn snake(trait_name: &str) -> String {
    let mut out = String::new();
    for (i, c) in trait_name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// `src/java_compat.rs` of a crate with Java code: Gson's null file, `Float.toString` / `Double.toString`.
pub const JAVA_COMPAT: &str = include_str!("java_compat.rs.in");

/// `src/data.rs`: the files of [`Plan::data_files`] embedded, by resource id (`ns:path`), as `getResource` names them.
pub fn data_rs(plan: &Plan) -> String {
    let mut out = String::from(
        "//! The mod's own resources its Java reads through `ResourceManager` (generated by horizon-mod-porter), embedded:\n\
         //! `get(\"ns:path\")` is `getResource(id)` on the mod's own copy, `list(\"ns:dir/\")` is `listResources`. A resource\n\
         //! pack's override of one file is `host.resource(PackType::ClientResources, &id)` (Horizon cannot list resources).\n\
         #![allow(dead_code)]\n\npub const FILES: &[(&str, &str)] = &[\n",
    );
    for f in &plan.data_files {
        let mut parts = f.splitn(3, '/').skip(1);
        let id = format!("{}:{}", parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        out += &format!("    ({}, include_str!({})),\n", quote(&id), quote(&format!("../{f}")));
    }
    out + "];\n\npub fn get(id: &str) -> Option<&'static str> {\n    FILES.iter().find(|(k, _)| *k == id).map(|(_, v)| *v)\n}\n\n\
           pub fn list(prefix: &'static str) -> impl Iterator<Item = &'static (&'static str, &'static str)> {\n    FILES.iter().filter(move |(k, _)| k.starts_with(prefix))\n}\n"
}

/// The crate gets `src/java_compat.rs`: it was converted from a jar with code (not a data-only mod).
pub fn has_java_compat(plan: &Plan) -> bool {
    !plan.loader.is_empty()
}

pub fn lib_rs(plan: &Plan) -> String {
    let mut stubs = stubs(plan);
    if plan.config.is_some() {
        stubs.remove("register_configs");
        stubs.remove("config_loading");
    }
    if plan.conversion.is_some() {
        stubs.remove("right_click_block");
    }
    if !plan.packs.is_empty() {
        stubs.remove("add_pack_finders");
    }
    let config_mod = if plan.config.is_some() || !plan.config_src.is_empty() { "mod config;\n" } else { "" };
    let mut out = format!(
        "//! {name} for Horizon, generated by horizon-mod-porter from `{original}` {version} ({loader}).\n\
         //!\n\
         //! The content (blocks, items, recipes, loot, tags, models, textures) was carried into\n\
         //! `assets/` and `data/`; `content.rs` names every entry. Each hook below stands for a loader\n\
         //! API the original references and does nothing yet: port the original's logic into it.\n\
         //! PORTING.md lists what is left. The marked `impl Hooks` must stay at the crate root.\n\
         #![allow(unused_imports)]\n{lib_attr}\
         {content_mod}{config_mod}{conversion_mod}{compat_mod}{data_mod}\
         use mod_api::*;\n\
         // Styled text (chat lines, tooltips) is built from these; the glob above does not bring them.\n\
         use mod_api::text::{{TextClick, TextContent, TextStyle}};\n\n\
         {gate}#[derive(Default)]\n\
         pub struct Mod {{{keys_field}}}\n\n\
         {gate}#[mod_api::horizon_mod]\n\
         impl Hooks for Mod {{\n\
         \x20   /// Once, at startup: request the mod's registry keys and attach its Parts.\n\
         \x20   fn register(&self, r: &mut dyn Registrar, {cx}: &RegistrationContext) {{\n{keys_set}",
        cx = if plan.main_config_read.is_some() { "cx" } else { "_cx" },
        content_mod = if plan.has_content() { "mod content;\n" } else { "" },
        conversion_mod = if plan.conversion.is_some() { "mod block_conversion;\n" } else { "" },
        compat_mod = if has_java_compat(plan) { "/// Java behaviours ports need (Gson's empty file, `Float.toString`): see the file.\nmod java_compat;\n" } else { "" },
        data_mod = if plan.data_files.is_empty() { "" } else { "/// The mod's own resources its Java reads (`ResourceManager`), embedded: `data::get(\"ns:path\")`.\nmod data;\n" },
        keys_field = format!(
            "{}{}",
            if plan.has_content() { "\n    /// Every block and item the mod declares, requested in `register`.\n    keys: std::sync::OnceLock<content::Keys>,\n" } else { "" },
            if plan.client_config_read { "\n    /// The client config is read once, on the first `client_tick_pre`.\n    init: std::sync::Once,\n" } else { "" }
        ),
        keys_set = if plan.has_content() { "        let _ = self.keys.set(content::Keys::request(r));\n" } else { "        let _ = r;\n" },
        name = line(if plan.name.is_empty() {
            &plan.id
        } else {
            &plan.name
        }),
        original = line(&plan.original_id),
        gate = if plan.library { "#[cfg(feature = \"standalone\")]
" } else { "" },
        lib_attr = if plan.library { "#![cfg_attr(not(feature = \"standalone\"), allow(dead_code))]
" } else { "" },
        version = line(&plan.version),
        loader = if plan.loader.is_empty() {
            "data only"
        } else {
            &plan.loader
        },
    );
    if let Some(read) = plan.main_config_read {
        out += &format!(
            "        // The config the Java's main entry point reads (`{read}`), on the client and the dedicated server.\n\
             \x20       if let Some(_files) = cx.config_files() {{\n\
             \x20           // TODO(port): read (or write the defaults of) the config here: `_files.read(..)` / `_files.write(..)`, and keep it in `Mod`.\n\
             \x20       }}\n"
        );
    }
    if plan.conversion.is_some() {
        out += "        block_conversion::register(r);\n";
    }
    for call in &plan.entity_types {
        out += &format!("        if let Err(e) = {call} {{\n            log::error!(\"{}: entity type refused: {{e:?}}\");\n        }}\n", plan.id);
    }
    if !plan.recipe_types.is_empty() {
        out += "        // The mod's own recipe types: Horizon refuses a recipe load with an unregistered\n        // serializer. They are carried raw; read them with `host.recipes_of_type(..)`.\n        for id in content::RECIPE_TYPES {\n            r.register_recipe_type(id);\n            r.register_raw_recipe_serializer(id, id);\n        }\n";
    }
    for (java, answer) in &plan.neoforge {
        if answer.coverage == "mod API" {
            out += &format!(
                "        // TODO(port): NeoForge `{java}` -> {} (mod API, no hook).\n",
                line(&answer.horizon)
            );
        }
    }
    out += "    }\n";
    if plan.conversion.is_some() {
        out += "\n    // `BlockConversionHandler.onUseBlock`; port the mod's other block use listeners after it.\n    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {\n        block_conversion::use_block(host, event);\n        Flow::Continue\n    }\n";
    }
    if !plan.packs.is_empty() {
        let rows: String = plan
            .packs
            .iter()
            .flat_map(|p| p.kinds.iter().map(move |k| format!("            ({}, PackType::{k}, {}, {}),\n", quote(&p.path), p.title, p.on)))
            .collect();
        out += &format!(
            "\n    /// The mod's own packs. One that is `on` is always so, below the player's; the player turns the others on.\n\
             \x20   fn add_pack_finders(&self, _host: HostSide, event: &mut AddPackFindersEvent<'_>) {{\n\
             \x20       for (path, kind, title, on) in [\n{rows}\x20       ] {{\n\
             \x20           let location = Identifier::from_parts({id}, path).expect(\"a valid id\");\n\
             \x20           let mut pack = PackRegistration::new(location, kind, title);\n\
             \x20           pack.always_active = on;\n\
             \x20           if on {{\n\
             \x20               pack.position = PackPosition::Bottom;\n\
             \x20           }}\n\
             \x20           if let Err(e) = event.packs.add_pack_finders(pack) {{\n\
             \x20               log::error!(\"{raw}: its pack {{path}} was refused: {{e:?}}\");\n\
             \x20           }}\n\
             \x20       }}\n\
             \x20   }}\n",
            id = quote(&plan.id),
            raw = plan.id,
        );
    }
    if let Some(c) = &plan.config {
        out += &format!(
            "\n    // The original's config ({file}, {kind}). Remove the `//~ ` prefixes to register it.\n\
             \x20   //~ fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {{\n\
             \x20   //~     event.configs.push(Config::new({id}, ConfigKind::{kind}, config::DEFAULT_TOML).file({file_q}));\n\
             \x20   //~ }}\n\
             \x20   //~ fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {{\n\
             \x20   //~     if event.config.mod_id == {id} {{ /* parse event.config.text */ }}\n\
             \x20   //~ }}\n",
            file = line(&c.file),
            kind = c.kind,
            id = quote(&plan.id),
            file_q = quote(&c.file),
        );
    }
    for (hook, from) in stubs.values().filter(|(h, _)| h.owner == "Hooks") {
        out += "\n";
        if hook.name == "client_setup" {
            out += "    // `client_setup` runs in the load phase: `host.config_files()` is refused here. Read the client config on the\n    // first `client_tick_pre` instead (once, behind a `std::sync::Once` or a flag).\n";
        }
        if hook.name == "data_pack_files" {
            out += "    // `data_pack_files` runs while the server reloads its data: `host.config_files()` is refused here. Read the\n    // config before (`register`'s `cx.config_files()`, or a world hook) and keep what this hook needs in a static.\n";
        }
        if hook.name == "client_tick_pre" && plan.client_config_read {
            out += &format!(
                "    // Ported from {}.\n    // Hook docs: <{}>\n    // Live: reads the client config once (the Java's load call goes here; `client_setup` cannot).\n\
                 \x20   fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {{\n\
                 \x20       self.init.call_once(|| {{\n\
                 \x20           let _files = host.config_files();\n\
                 \x20           // TODO(port): read (or write the defaults of) the config here: `_files.read(..)` / `_files.write(..)`.\n\
                 \x20       }});\n\
                 \x20   }}\n",
                from.join(", "),
                hook.doc_url(plan.rev())
            );
            continue;
        }
        out += &stub(hook, from, plan.rev());
    }
    out += "}\n";
    let mut parts: BTreeMap<&str, Vec<&(Hook, Vec<String>)>> = BTreeMap::new();
    for s in stubs.values().filter(|(h, _)| h.owner != "Hooks") {
        parts.entry(s.0.owner).or_default().push(s);
    }
    for (owner, stubs) in &parts {
        let ty = format!("Mod{owner}");
        out += &format!(
            "\n/// The original's per-object `{owner}` behaviour. Attach it in `register` to the objects it\n\
             /// belongs to (`r.{}(key, {ty})`), then port each method.\n#[allow(dead_code)]\nstruct {ty};\n\n\
             #[mod_api::horizon_part]\nimpl {owner} for {ty} {{\n",
            snake(owner)
        );
        for (i, (hook, from)) in stubs.iter().map(|s| (&s.0, &s.1)).enumerate() {
            if i > 0 {
                out += "\n";
            }
            out += &stub(hook, from, plan.rev());
        }
        out += "}\n";
    }
    if parts.contains_key("BlockEntityPart") {
        // BlockPart is BlockEntityPart's supertrait.
        out += "\n#[mod_api::horizon_part]\nimpl BlockPart for ModBlockEntityPart {}\n";
    }
    out
}

// The generated helper's own tests (outputs of a real JVM) run here too.
#[cfg(test)]
#[path = "java_compat.rs.in"]
mod java_compat_rs;

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn the_client_only_boot_scenario_parses() {
        let steps = crate::script::parse(BOOT_SERVER).unwrap();
        assert!(!steps.is_empty());
    }

    #[test]
    fn a_client_only_mod_without_content_is_a_client_side_mod() {
        let side = |p: &Plan| horizon_mod_package::manifest::Manifest::parse(&manifest(p)).unwrap().side;
        use horizon_mod_package::manifest::Side;
        let mut p = plan();
        p.client_only = true;
        assert_eq!(side(&p), Side::Both, "a block must be on the server too");
        p.content = Content::default();
        assert_eq!(side(&p), Side::Client);
        p.client_only = false;
        assert_eq!(side(&p), Side::Both);
    }

    #[test]
    fn a_gated_hook_brings_its_listened_gate() {
        assert_eq!(gate_of("entity_tick_pre"), Some("entity_tick_listened"));
        assert_eq!(gate_of("entity_tick_listened"), None);
        assert_eq!(gate_of("server_tick"), None);
    }

    fn plan() -> Plan {
        let catalog = hooks::catalog();
        let mut neoforge = BTreeMap::new();
        for n in [
            "ServerTickEvent.Post",
            "Capabilities.ItemHandler.BLOCK",
            "IBlockExtension.getLightEmission",
        ] {
            neoforge.insert(n.to_owned(), hooks::answer(&catalog, n));
        }
        Plan {
            id: "ruby".into(),
            name: "Ruby \"Mod\"".into(),
            version: "1.0".into(),
            loader: "neoforge".into(),
            license: "MIT".into(),
            url: "https://example.com/ruby".into(),
            original_id: "ruby".into(),
            content: Content {
                blocks: vec![
                    "ruby:ruby_block".into(),
                    "ruby:type".into(),
                    "other:ruby_block".into(),
                ],
                items: vec!["ruby:ruby".into()],
                ..Content::default()
            },
            neoforge,
            ..Plan::default()
        }
    }

    #[test]
    fn resources_the_java_reads_are_embedded_in_data_rs() {
        let mut p = plan();
        assert!(!lib_rs(&p).contains("mod data;"));
        p.data_files = vec!["assets/ruby/config/blockmaps/entity/cow.json".into()];
        assert!(lib_rs(&p).contains("mod data;"));
        let d = data_rs(&p);
        assert!(d.contains(r#"("ruby:config/blockmaps/entity/cow.json", include_str!("../assets/ruby/config/blockmaps/entity/cow.json")),"#), "{d}");
        assert!(d.contains("pub fn get(") && d.contains("pub fn list("), "{d}");
    }

    #[test]
    fn ported_libraries_are_path_dependencies_and_manifest_dependencies() {
        let mut p = plan();
        p.libraries = vec![("timelesslib".into(), "../timelesslib".into(), "mod-timelesslib".into(), false)];
        let cargo = cargo_toml(&p);
        assert!(cargo.contains("timelesslib = { path = \"../timelesslib\", package = \"mod-timelesslib\", default-features = false }"), "{cargo}");
        toml::from_str::<toml::Table>(&cargo).unwrap();
        let m = manifest(&p);
        let parsed = horizon_mod_package::manifest::Manifest::parse(&m).unwrap();
        assert!(parsed.dependencies.contains_key("timelesslib"), "{m}");
        assert!(crate::kit::package_manifest(&m).contains("timelesslib = \"*\""), "packing keeps it");
        // A suggested library (seamlesssleep's yacl) is optional on both sides.
        assert!(!cargo_toml(&p).contains("serde ="), "no cloth_config, no serde");
        p.libraries.push(("cloth_config".into(), "../cloth_config".into(), "mod-cloth_config".into(), false));
        let cargo = cargo_toml(&p);
        assert!(cargo.contains("serde = { version = \"1\", features = [\"derive\"] }"), "{cargo}");
        toml::from_str::<toml::Table>(&cargo).unwrap();
        p.library = true;
        toml::from_str::<toml::Table>(&cargo_toml(&p)).expect("one serde key in a library too");
        p.library = false;
        p.libraries.pop();
        p.libraries.push(("yacl".into(), "../yacl".into(), "mod-yacl".into(), true));
        let cargo = cargo_toml(&p);
        assert!(cargo.contains("yacl = { path = \"../yacl\", package = \"mod-yacl\", default-features = false, optional = true }"), "{cargo}");
        toml::from_str::<toml::Table>(&cargo).unwrap();
        let m = manifest(&p);
        let parsed = horizon_mod_package::manifest::Manifest::parse(&m).unwrap();
        assert!(matches!(&parsed.dependencies["yacl"], horizon_mod_package::manifest::Dependency::Detailed(d) if d.optional), "{m}");
    }

    #[test]
    fn client_setup_says_config_files_wait_for_the_first_tick() {
        let mut p = plan();
        p.extra_stubs.insert("client_setup".into(), vec!["test".into()]);
        p.extra_stubs.insert("client_tick_pre".into(), vec!["the client config the Java reads (`getConfigDir`)".into()]);
        let lib = lib_rs(&p);
        let at = lib.find("`host.config_files()` is refused here").expect("note");
        assert!(lib[at..].find("fn client_setup").is_some_and(|n| n < 800), "{lib}");
        assert!(lib.contains("Ported from the client config the Java reads (`getConfigDir`)"), "{lib}");
        assert!(!lib.contains("init: std::sync::Once") && lib.contains("//~ fn client_tick_pre"), "stubbed until the flag says a config is read: {lib}");
        p.client_config_read = true;
        let lib = lib_rs(&p);
        assert!(lib.contains("    init: std::sync::Once,\n") && lib.contains("    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {\n        self.init.call_once(|| {\n            let _files = host.config_files();"), "{lib}");
        assert!(!lib.contains("//~ fn client_tick_pre"), "{lib}");
    }

    #[test]
    fn a_main_entry_points_config_is_read_in_register() {
        let mut p = plan();
        assert!(lib_rs(&p).contains("_cx: &RegistrationContext") && !lib_rs(&p).contains("cx.config_files()"));
        p.main_config_read = Some("getConfigDir");
        let lib = lib_rs(&p);
        let at = lib.find("fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {").expect("cx is used");
        let body = &lib[at..at + lib[at..].find("\n    }\n").unwrap()];
        assert!(body.contains("(`getConfigDir`)") && body.contains("if let Some(_files) = cx.config_files() {"), "{body}");
    }

    #[test]
    fn data_pack_files_says_config_files_is_refused_there() {
        let mut p = plan();
        p.extra_stubs.insert("data_pack_files".into(), vec!["test".into()]);
        let lib = lib_rs(&p);
        let at = lib.find("`data_pack_files` runs while the server reloads its data: `host.config_files()` is refused here").expect("note");
        assert!(lib[at..].find("fn data_pack_files").is_some_and(|n| n < 2000), "{lib}");
    }

    #[test]
    fn a_checkout_rev_is_what_the_crate_pins() {
        let mut p = plan();
        assert!(cargo_toml(&p).contains(hooks::rev()) && manifest(&p).contains(hooks::rev()));
        p.horizon_rev = "1".repeat(40);
        assert!(cargo_toml(&p).contains(&format!("rev = \"{}\"", p.horizon_rev)), "{}", cargo_toml(&p));
        assert!(manifest(&p).contains(&format!("horizon = \"{}\"", p.horizon_rev)) && !manifest(&p).contains(hooks::rev()));
        // the stubs' hook links point at the pinned commit too
        let lib = lib_rs(&p);
        assert!(lib.contains(&format!("blob/{}/crates/horizon-mod-vocab", p.horizon_rev)) && !lib.contains(hooks::rev()), "{lib}");
        // a commit no remote has (a fresh repository) is not pinned: cargo could not fetch it
        let t = crate::convert::Scratch::new("ckrev").unwrap();
        let git = |a: &[&str]| std::process::Command::new("git").arg("-C").arg(&t.0).args(a).output().map(|o| o.status.success()).unwrap_or(false);
        if git(&["init", "-q"]) && git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x"]) {
            assert_eq!(checkout_rev(&t.0), None);
        }
        assert_eq!(checkout_rev(&t.0.join("missing")), None);
    }

    #[test]
    fn manifest_is_one_horizon_accepts() {
        let m = manifest(&plan());
        horizon_mod_package::manifest::Manifest::parse(&m).unwrap();
        assert!(m.contains("ported_from = { id = \"ruby\""));        assert!(m.contains("capabilities = [\"registries\"]"));
        // A client-only mod with no blocks, items or recipe types declares no capability.
        let mut p = plan();
        p.content = Content::default();
        p.config_files = vec!["rubies.json".into()];
        let m = manifest(&p);
        let parsed = horizon_mod_package::manifest::Manifest::parse(&m).unwrap();
        assert!(parsed.capabilities.is_empty() && !m.contains("capabilities"), "{m}");
        assert_eq!(parsed.config_files, ["rubies.json"]);
    }

    #[test]
    fn lib_has_registrations_and_stubs() {
        let p = plan();
        let lib = lib_rs(&p);
        assert!(lib.contains("fn server_tick(&self"));
        assert!(lib.contains("NeoForge `ServerTickEvent.Post` (hooked)"));
        assert!(lib.contains("impl BlockPart for ModBlockPart"));
        assert!(lib.contains("fn light_emission("));
        assert!(lib.contains("`Capabilities.ItemHandler.BLOCK` -> `mod_api::ITEMS`"));
        assert!(!lib.contains("todo!"));
        assert!(lib.contains("use mod_api::text::{TextClick, TextContent, TextStyle};"));
        let content = content_rs(&p);
        assert!(content.contains("pub ruby_block: BlockKey"));
        assert!(content.contains("pub type_: BlockKey"));
        assert!(content.contains("pub other_ruby_block: BlockKey"));
        assert!(content.contains("ruby_block: r.block_key(\"ruby:ruby_block\")"));
    }

    #[test]
    fn field_names_are_identifiers() {
        let mut used = BTreeSet::new();
        assert_eq!(field("m:1st-block", "m", &mut used), "_1st_block");
        assert_eq!(field("m:a/b", "m", &mut used), "a_b");
        assert_eq!(field("m:a_b", "m", &mut used), "a_b_2");
        assert_eq!(field("m:fn", "m", &mut used), "fn_");
    }

    #[test]
    fn the_out_gitignore_keeps_target_and_decompiled_out_of_git() {
        let fresh = out_gitignore("");
        for l in ["/.target/", "*/target/", "*/decompiled/", "*/src/ported/", "*/.cargo/"] {
            assert!(fresh.lines().any(|x| x == l), "{l}: {fresh}");
        }
        // kept lines stay, nothing is duplicated, and a missing final newline is handled
        let mine = out_gitignore("notes/\n/.target/");
        assert!(mine.starts_with("notes/\n/.target/\n") && mine.matches("/.target/").count() == 1, "{mine}");
        assert_eq!(out_gitignore(&mine), mine);
    }

    #[test]
    fn the_crate_patch_points_at_the_local_checkout() {
        let t = crate::convert::Scratch::new("patchcfg").unwrap();
        let text = cargo_patch_config(&t.0, &t.0.join("shared target"));
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert!(parsed["build"]["target-dir"].as_str().unwrap().ends_with("/shared target"), "{text}");
        let path = parsed["patch"]["https://github.com/KubePixel/kuberizon"]["horizon-mod-api"]["path"].as_str().unwrap();
        assert!(path.ends_with("/crates/horizon-mod-api") && !path.contains('\\'), "{path}");
        assert!(gitignore().lines().any(|l| l == "/.cargo/"));
    }

    #[test]
    fn a_library_gets_the_standalone_feature_gating_its_entry_point() {
        let mut p = plan();
        let (c, l) = (cargo_toml(&p), lib_rs(&p));
        assert!(!c.contains("standalone") && !l.contains("feature = \"standalone\""));
        p.library = true;
        let (c, l) = (cargo_toml(&p), lib_rs(&p));
        assert!(c.contains("default = [\"standalone\"]") && c.contains("standalone = []") && c.find("[features]") < c.find("[workspace]"));
        assert_eq!(l.matches("#[cfg(feature = \"standalone\")]").count(), 2, "{l}");
        let entry = l.find("#[mod_api::horizon_mod]").unwrap();
        assert!(l[..entry].ends_with("#[cfg(feature = \"standalone\")]\n"));
        assert!(c.contains("serde = { version = \"1\", features = [\"derive\"] }") && c.contains("toml = \"1\""), "{c}");
        // the test plan declares blocks: the library keeps its content module
        assert!(p.has_content() && l.contains("mod content;"));
        p.content.blocks.clear();
        p.content.items.clear();
        p.recipe_types.clear();
        let l = lib_rs(&p);
        assert!(!p.has_content() && !l.contains("content::") && !l.contains("mod content;"), "{l}");
    }
}

/// `scenarios/boot.server` of a client-only mod: the server still loads the crate, so verify has a server scenario.
pub const BOOT_SERVER: &str = "# Client-only mod (generated by horizon-mod-porter): the server loads it and stays clean.\nlist\n@reject \"panicked\"\n";

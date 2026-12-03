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
    /// Each referenced Fabric API class and the hooks that list it as a counterpart.
    pub fabric: BTreeMap<String, Vec<Hook>>,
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

pub fn cargo_toml(plan: &Plan) -> String {
    format!(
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
horizon-mod-api = {{ git = "https://github.com/KubePixel/horizon", rev = "{rev}" }}

# A crate of its own, outside any workspace it is generated into.
[workspace]
"#,
        name = line(&plan.name),
        id = plan.id,
        rev = hooks::rev(),
    )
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
    out += &format!(
        "api = {}\nside = \"both\"\n# registries: \"May add blocks, items, mob effects and entity types to your worlds\".\ncapabilities = [\"registries\"]\n",
        quote(horizon_mod_package::manifest::API)
    );
    if !plan.namespaces.is_empty() {
        out += &format!("namespaces = [{}]\n", list(&plan.namespaces));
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
    out += &format!(
        "\n# A native mod: Rust in src/, compiled by the launcher against the game build [native] pins.\n\
         # `cargo horizon-mod update` moves the pin to a newer Horizon build.\n\
         [native]\ngame = \"26.3\"\nhorizon = \"{}\"\nmixins = \"{}\"\n",
        hooks::rev(),
        horizon_mod_package::mixins_tool::REV,
    );
    out
}

pub fn gitignore() -> &'static str {
    "/target/\n/.horizon/\nCargo.lock\n# Decompiled Java: the mod author's work, for reference only. Never commit or publish it.\n/decompiled/\n# The Java source unpacked from a --source zip.\n/java-source/\n"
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
    for (class, hooks) in &plan.fabric {
        for hook in hooks {
            out.entry(hook.name)
                .or_insert((*hook, vec![]))
                .1
                .push(format!("Fabric API `{class}`"));
        }
    }
    out
}

fn stub(hook: &Hook, from: &[String]) -> String {
    let side = if hook.side.is_empty() {
        String::new()
    } else {
        format!(" Side: {}.", hook.side)
    };
    format!(
        "    /// Ported from {}.{side}\n    /// Hook docs: <{}>\n    /// TODO(port): move the Java listener's logic here; this default does nothing.\n    {}\n",
        from.join(", "),
        hook.doc_url(),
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

pub fn lib_rs(plan: &Plan) -> String {
    let stubs = stubs(plan);
    let mut out = format!(
        "//! {name} for Horizon, generated by horizon-mod-porter from `{original}` {version} ({loader}).\n\
         //!\n\
         //! The content (blocks, items, recipes, loot, tags, models, textures) was carried into\n\
         //! `assets/` and `data/`; `content.rs` names every entry. Each hook below stands for a loader\n\
         //! API the original references and does nothing yet: port the original's logic into it.\n\
         //! PORTING.md lists what is left. The marked `impl Hooks` must stay at the crate root.\n\
         #![allow(unused_imports)]\n\
         mod content;\n\
         use mod_api::*;\n\n\
         #[derive(Default)]\n\
         struct Mod {{\n    /// Every block and item the mod declares, requested in `register`.\n    keys: std::sync::OnceLock<content::Keys>,\n}}\n\n\
         #[mod_api::horizon_mod]\n\
         impl Hooks for Mod {{\n\
         \x20   /// Once, at startup: request the mod's registry keys and attach its Parts.\n\
         \x20   fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {{\n\
         \x20       let _ = self.keys.set(content::Keys::request(r));\n",
        name = line(if plan.name.is_empty() {
            &plan.id
        } else {
            &plan.name
        }),
        original = line(&plan.original_id),
        version = line(&plan.version),
        loader = if plan.loader.is_empty() {
            "data only"
        } else {
            &plan.loader
        },
    );
    for (java, answer) in &plan.neoforge {
        if answer.coverage == "mod API" {
            out += &format!(
                "        // TODO(port): NeoForge `{java}` -> {} (mod API, no hook).\n",
                line(&answer.horizon)
            );
        }
    }
    out += "    }\n";
    for (hook, from) in stubs.values().filter(|(h, _)| h.owner == "Hooks") {
        out += "\n";
        out += &stub(hook, from);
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
            out += &stub(hook, from);
        }
        out += "}\n";
    }
    if parts.contains_key("BlockEntityPart") {
        // BlockPart is BlockEntityPart's supertrait.
        out += "\n#[mod_api::horizon_part]\nimpl BlockPart for ModBlockEntityPart {}\n";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn manifest_is_one_horizon_accepts() {
        let m = manifest(&plan());
        horizon_mod_package::manifest::Manifest::parse(&m).unwrap();
        assert!(m.contains("ported_from = { id = \"ruby\""));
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
}

//! What the jar's class files say beyond the loader APIs `scan` finds: vanilla methods the mod's
//! classes override, Mixin targets, light-level lambdas, menus, creative tabs, config files, recipe
//! classes and per-class block facts. Read from class structure only (see `classfile`).
use crate::{archive, classfile};
use horizon_port_pack::entry::Budget;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const BLOCKSTATE: &str = "(Lnet/minecraft/world/level/block/state/BlockState;)I";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Override {
    pub class: String,
    /// The vanilla class the chain ends in (`net/minecraft/world/level/block/Block`).
    pub vanilla: String,
    pub methods: Vec<String>,
    /// `ENTITYBLOCK_ANIMATED`-style render shape constants the class names, for `getRenderShape`.
    pub render_shapes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mixin {
    pub class: String,
    pub targets: Vec<String>,
    /// `(annotation, method, at)` per injection, e.g. `("Inject", "tickServer", "TAIL")`.
    pub injections: Vec<(String, String, String)>,
    /// Per injection: the handler body is just `return` (the Mixin does nothing).
    pub empty: Vec<bool>,
}

/// What a block class says about its block, matched to a declared block by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockClass {
    pub class: String,
    pub air: bool,
    pub waterlogged: bool,
    pub animated: bool,
    /// `getRenderShape` answers only `INVISIBLE` (a barrier-like block that draws nothing but keeps its item).
    pub invisible: bool,
    pub block_entity: bool,
}

#[derive(Debug, Default)]
pub struct Analysis {
    pub overrides: BTreeSet<Override>,
    pub mixins: BTreeSet<Mixin>,
    /// The Mixin classes (as `Mixin::class`) that name `KeyMapping`: their input handlers match key mappings.
    pub key_mapping_mixins: BTreeSet<String>,
    pub light_values: BTreeSet<i32>,
    /// Concrete classes whose constructor takes a `BaseContainerType` (SuperMartijn642 core): menus registered through a library, not declared.
    pub library_menus: BTreeSet<String>,
    /// Menu classes left out, with why: abstract, or never registered as a `MenuType`.
    pub menus_skipped: BTreeMap<String, &'static str>,
    /// Menu classes (`net/.../FooMenu`).
    pub menus: BTreeSet<String>,
    pub creative_tab: bool,
    pub config_classes: BTreeSet<String>,
    pub config_files: BTreeSet<String>,
    pub config_kinds: BTreeSet<String>,
    /// Recipe and recipe-serializer classes of the mod.
    pub recipe_classes: BTreeSet<String>,
    /// Lines of `META-INF/accesstransformer*.cfg`.
    pub access_transformers: Vec<crate::extras::AtLine>,
    /// Root `textures/<name>.png` paths named by classes that use the vanilla GUI (screens), as `<name>`.
    pub gui_textures: BTreeSet<String>,
    /// Block classes by simple name.
    pub blocks: BTreeMap<String, BlockClass>,
    /// Some class calls a config registration (`ModContainer.registerConfig`, Forge Config API Port's `ConfigRegistry.register`...).
    pub config_registered: bool,
    /// Some class names vanilla's `PostChain` (the mod draws through a post-effect chain).
    pub post_chain: bool,
}

fn snake(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The metadata file each loader reads (a multi-loader jar carries several).
pub fn loader_metadata(loader: &str) -> &'static [&'static str] {
    match loader {
        "fabric" | "quilt" => &["fabric.mod.json", "quilt.mod.json"],
        "neoforge" => &["META-INF/neoforge.mods.toml"],
        "forge" => &["META-INF/mods.toml"],
        _ => &[],
    }
}

/// The Mixin classes (`a/b/FooMixin`) the configs of `loader`'s metadata list, or None when that
/// metadata names no config the jar has. A multi-loader jar holds every loader's Mixins; only these
/// are applied by the loader the pack runs.
pub fn loader_mixin_classes(jar: &Path, loader: &str) -> Option<BTreeSet<String>> {
    let mut zip = archive::open(jar).ok()?;
    let mut budget = Budget::archive();
    let mut text = |name: &str| archive::read(&mut zip, name, &mut budget, 1 << 20).ok().and_then(|b| String::from_utf8(b).ok());
    let mut configs = Vec::new();
    for meta in loader_metadata(loader) {
        let Some(t) = text(meta) else { continue };
        if meta.ends_with(".json") {
            let v: serde_json::Value = serde_json::from_str(&horizon_port_pack::jar::escape_string_controls(&t)).ok()?;
            for m in v["mixins"].as_array().into_iter().flatten() {
                configs.extend(m.as_str().or_else(|| m["config"].as_str()).map(str::to_owned));
            }
        } else if let Ok(doc) = toml::from_str::<toml::Table>(&t) {
            for m in doc.get("mixins").and_then(|m| m.as_array()).into_iter().flatten() {
                configs.extend(m.get("config").and_then(|c| c.as_str()).map(str::to_owned));
            }
        }
    }
    let mut classes = BTreeSet::new();
    let mut found = false;
    for config in configs {
        let Some(v) = text(&config).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
        found = true;
        let package = v["package"].as_str().unwrap_or("").replace('.', "/");
        for key in ["mixins", "client", "server"] {
            for c in v[key].as_array().into_iter().flatten().filter_map(|c| c.as_str()) {
                classes.insert(format!("{package}/{}", c.replace('.', "/")).trim_start_matches('/').to_owned());
            }
        }
    }
    found.then_some(classes)
}

/// Keeps the Mixins whose class is in `keep` (the configs list them); returns the classes dropped.
pub fn drop_unlisted(mixins: &mut BTreeSet<Mixin>, keep: &BTreeSet<String>) -> Vec<String> {
    let gone = mixins.iter().filter(|m| !keep.contains(&m.class)).map(|m| m.class.clone()).collect();
    mixins.retain(|m| keep.contains(&m.class));
    gone
}

pub fn read(jar: &Path) -> Result<Analysis, String> {
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    let mut own: BTreeMap<String, classfile::ClassFile> = BTreeMap::new();
    for name in archive::names(&zip)?
        .into_iter()
        .filter(|n| n.ends_with(".class") && !n.starts_with("META-INF/"))
    {
        if let Ok(bytes) = archive::read(&mut zip, &name, &mut budget, (1 << 24) - 1)
            && let Some(c) = classfile::parse(&bytes)
        {
            own.insert(c.name.clone(), c);
        }
    }
    let mut a = analyze(&own);
    let names = archive::names(&zip)?;
    for name in names.iter().filter(|n| n.starts_with("META-INF/accesstransformer") && n.ends_with(".cfg")) {
        if let Ok(bytes) = archive::read(&mut zip, name, &mut budget, 1 << 20) {
            a.access_transformers.extend(crate::extras::parse_access_transformer(&String::from_utf8_lossy(&bytes)));
        }
    }
    a.access_transformers.sort();
    a.access_transformers.dedup();
    Ok(a)
}

pub fn analyze(own: &BTreeMap<String, classfile::ClassFile>) -> Analysis {
    let mut a = Analysis::default();
    for c in own.values() {
        // The chain of own classes up to the first vanilla or library class.
        let mut chain = vec![c];
        let mut top = c.superclass.clone();
        while let Some(p) = own.get(&top) {
            if chain.len() > 32 {
                break;
            }
            chain.push(p);
            top = p.superclass.clone();
        }
        let uses = |needle: &str| chain.iter().any(|k| k.utf8.contains(needle));
        let simple = c.name.rsplit('/').next().unwrap_or(&c.name).to_owned();
        if c.access & 0x0600 == 0
            && chain.iter().any(|k| k.methods.iter().any(|m| m.name == "<init>" && m.desc.contains("/BaseContainerType;")))
        {
            a.library_menus.insert(c.name.clone());
        }
        // A Mixin may extend its target (`extends Player`) only to reach its members: it overrides nothing.
        let mixin = c.annotations.iter().any(|a| a.ty == "Lorg/spongepowered/asm/mixin/Mixin;");
        if top.starts_with("net/minecraft/") && !mixin {
            let methods: Vec<String> = c
                .methods
                .iter()
                .filter(|m| !m.name.starts_with(['<', '$']) && !m.name.contains('$'))
                .map(|m| m.name.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let render_shapes = if methods.iter().any(|m| m == "getRenderShape") {
                ["ENTITYBLOCK_ANIMATED", "INVISIBLE", "MODEL"]
                    .iter()
                    .filter(|s| c.utf8.contains(**s))
                    .map(|s| s.to_string())
                    .collect()
            } else {
                vec![]
            };
            let invisible = render_shapes == ["INVISIBLE"];
            if !methods.is_empty() {
                a.overrides.insert(Override {
                    class: c.name.clone(),
                    vanilla: top.clone(),
                    methods,
                    render_shapes,
                });
            }
            if top.starts_with("net/minecraft/world/level/block/")
                && !top.starts_with("net/minecraft/world/level/block/entity/")
            {
                a.blocks.insert(
                    snake(simple.strip_suffix("Block").unwrap_or(&simple)),
                    BlockClass {
                        class: c.name.clone(),
                        air: top == "net/minecraft/world/level/block/AirBlock",
                        waterlogged: uses("WATERLOGGED"),
                        animated: c.utf8.contains("ENTITYBLOCK_ANIMATED"),
                        invisible,
                        block_entity: top.ends_with("BaseEntityBlock")
                            || chain.iter().any(|k| {
                                k.interfaces
                                    .iter()
                                    .any(|i| i == "net/minecraft/world/level/block/EntityBlock")
                            }),
                    },
                );
            }
            if top == "net/minecraft/world/inventory/AbstractContainerMenu" {
                a.menus.insert(c.name.clone());
            }
        }
        if c.interfaces.iter().chain([&top]).any(|i| {
            i.starts_with("net/minecraft/world/item/crafting/")
                && (i.ends_with("/Recipe") || i.ends_with("/RecipeSerializer"))
        }) {
            a.recipe_classes.insert(c.name.clone());
        }
        for ann in &c.annotations {
            if ann.ty != "Lorg/spongepowered/asm/mixin/Mixin;" {
                continue;
            }
            let mut targets = ann.strings("value");
            targets.extend(ann.strings("targets"));
            let mut injections = Vec::new();
            let mut empty = Vec::new();
            for m in &c.methods {
                for inj in &m.annotations {
                    // `@Accessor` / `@Invoker`: the member read or called (the annotation's value, else the name less its prefix).
                    if let Some(kind) = inj.ty.strip_prefix("Lorg/spongepowered/asm/mixin/gen/").and_then(|k| k.strip_suffix(';')).filter(|k| matches!(*k, "Accessor" | "Invoker")) {
                        let name = m.name.rsplit('$').next().unwrap_or(&m.name);
                        let member = inj.strings("value").into_iter().next().unwrap_or_else(|| {
                            let bare = ["get", "set", "is", "invoke", "call"].iter().find_map(|p| name.strip_prefix(p).filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))).unwrap_or(name);
                            let mut cs = bare.chars();
                            cs.next().map(|f| f.to_ascii_lowercase().to_string() + cs.as_str()).unwrap_or_default()
                        });
                        injections.push((kind.to_owned(), member, String::new()));
                        empty.push(false);
                        continue;
                    }
                    if !inj.ty.starts_with("Lorg/spongepowered/asm/mixin/injection/")
                        && !inj.ty.contains("mixinextras")
                    {
                        continue;
                    }
                    let kind = inj.ty.trim_end_matches(';').rsplit(['/', '$']).next().unwrap_or("");
                    // `INVOKE Level.playLocalSound`: the value and, when given, the target's owner and name
                    let at = inj
                        .nested("at")
                        .first()
                        .map(|at| {
                            let v = at.strings("value").join(",");
                            match at.strings("target").first().map(|t| short_member(t)).filter(|t| !t.is_empty()) {
                                Some(t) => format!("{v} {t}"),
                                None => v,
                            }
                        })
                        .unwrap_or_default();
                    let mut methods = inj.strings("method");
                    if methods.is_empty() {
                        methods.push(m.name.clone());
                    }
                    for method in methods {
                        injections.push((kind.to_owned(), method, at.clone()));
                        empty.push(m.desc.ends_with(")V") && m.code.as_deref() == Some(&[0xb1][..]));
                    }
                }
            }
            if c.utf8.iter().any(|u| u.contains("net/minecraft/client/KeyMapping")) {
                a.key_mapping_mixins.insert(c.name.clone());
            }
            a.mixins.insert(Mixin {
                class: c.name.clone(),
                targets,
                injections,
                empty,
            });
        }
        for m in &c.methods {
            if m.name.starts_with("lambda$")
                && m.desc == BLOCKSTATE
                && let Some(v) = m.constant_int()
            {
                a.light_values.insert(v);
            }
        }
        if c.utf8.iter().any(|u| u.starts_with("net/minecraft/client/gui/")) {
            a.gui_textures.extend(c.utf8.iter().filter_map(|u| u.strip_prefix("textures/")?.strip_suffix(".png").filter(|x| !x.contains('/')).map(str::to_owned)));
        }
        if c.members.iter().any(|(o, n)| n.starts_with("register") && ["/ModContainer", "/ModLoadingContext", "ConfigRegistry", "/ConfigTracker"].iter().any(|s| o.ends_with(s))) {
            a.config_registered = true;
        }
        if c.utf8.contains("net/minecraft/client/renderer/PostChain") {
            a.post_chain = true;
        }
        if c.utf8.contains("net/minecraft/world/item/CreativeModeTab") {
            a.creative_tab = true;
        }
        if c.utf8.iter().any(|u| {
            u.ends_with("/ModConfigSpec") || u.ends_with("/ForgeConfigSpec") && u.starts_with("net/")
        }) {
            a.config_classes.insert(c.name.clone());
            a.config_files.extend(
                c.utf8
                    .iter()
                    .filter(|u| u.ends_with(".toml") && !u.contains(['/', ' ']))
                    .cloned(),
            );
            a.config_kinds.extend(
                ["COMMON", "CLIENT", "SERVER", "STARTUP"]
                    .iter()
                    .filter(|k| c.utf8.contains(**k))
                    .map(|k| k.to_string()),
            );
        }
    }
    // A menu is declared only when it is concrete and some other class builds it for a `MenuType`.
    let menu_types: Vec<&classfile::ClassFile> = own.values().filter(|c| c.utf8.iter().any(|u| u.contains("world/inventory/MenuType"))).collect();
    for m in std::mem::take(&mut a.menus) {
        let abstract_ = own.get(&m).is_some_and(|c| c.access & 0x0400 != 0);
        // `Outer$1` (anonymous) and `Outer$1Menu` (local): a segment after `$` starting with a digit.
        if m.split('$').skip(1).any(|seg| seg.starts_with(|c: char| c.is_ascii_digit())) {
            a.menus_skipped.insert(m, "an anonymous or local class, not a menu");
        } else if abstract_ {
            a.menus_skipped.insert(m, "abstract");
        } else if !menu_types.iter().any(|c| c.name != m && c.utf8.contains(&m)) {
            a.menus_skipped.insert(m, "never registered as a `MenuType`");
        } else {
            a.menus.insert(m);
        }
    }
    a
}


/// `Lnet/minecraft/world/level/Level;playLocalSound(DDD...)V` -> `Level.playLocalSound`; a field
/// target (`Lx/Y;f:I`) -> `Y.f`; anything else as it is, without its descriptor.
pub fn short_member(target: &str) -> String {
    let t = target.split('(').next().unwrap_or(target);
    let t = t.split(':').next().unwrap_or(t);
    match t.split_once(';') {
        Some((owner, name)) => format!("{}.{name}", owner.rsplit('/').next().unwrap_or(owner)),
        None => t.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_registration_call_is_seen() {
        let class = |members: &[(&str, &str)]| classfile::ClassFile {
            name: "a/Config".into(),
            superclass: "java/lang/Object".into(),
            utf8: ["net/neoforged/neoforge/common/ModConfigSpec".to_owned()].into(),
            members: members.iter().map(|(o, n)| (o.to_string(), n.to_string())).collect(),
            ..Default::default()
        };
        let one = |c: classfile::ClassFile| analyze(&[(c.name.clone(), c)].into());
        assert!(!one(class(&[("net/neoforged/neoforge/common/ModConfigSpec$Builder", "build")])).config_registered);
        assert!(one(class(&[("net/neoforged/fml/ModContainer", "registerConfig")])).config_registered);
        assert!(one(class(&[("fuzs/forgeconfigapiport/fabric/api/v5/ConfigRegistry", "register")])).config_registered);
    }

    #[test]
    fn each_loader_keeps_the_mixins_its_own_configs_list() {
        use std::io::Write;
        let t = crate::convert::Scratch::new("multi-loader").unwrap();
        let jar = t.0.join("m.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        let mut put = |name: &str, text: &str| {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        };
        put("fabric.mod.json", "{\"id\":\"m\",\"description\":\"two\nlines\",\"mixins\":[\"m.fabric.mixins.json\",{\"config\":\"m.client.mixins.json\"}]}");
        put("META-INF/neoforge.mods.toml", "[[mixins]]\nconfig = \"m.neoforge.mixins.json\"\n");
        put("m.fabric.mixins.json", r#"{"package":"a.fabric.mixin","mixins":["GoalMixin"],"server":["sub.ServerMixin"]}"#);
        put("m.client.mixins.json", r#"{"package":"a.fabric.mixin","client":["HudMixin"]}"#);
        put("m.neoforge.mixins.json", r#"{"package":"a.neoforge.mixin","mixins":["GoalMixin"]}"#);
        z.finish().unwrap();
        let fabric: Vec<_> = loader_mixin_classes(&jar, "fabric").unwrap().into_iter().collect();
        assert_eq!(fabric, ["a/fabric/mixin/GoalMixin", "a/fabric/mixin/HudMixin", "a/fabric/mixin/sub/ServerMixin"]);
        assert_eq!(loader_mixin_classes(&jar, "neoforge").unwrap().into_iter().collect::<Vec<_>>(), ["a/neoforge/mixin/GoalMixin"]);
        assert_eq!(loader_mixin_classes(&jar, "forge"), None);
    }

    #[test]
    fn mixins_no_config_lists_are_dropped() {
        let m = |c: &str| Mixin { class: c.into(), targets: vec![], injections: vec![], empty: vec![] };
        let mut set: BTreeSet<Mixin> = [m("a/mixin/DiveMixin"), m("a/mixin/CapeDisableMixin")].into();
        let gone = drop_unlisted(&mut set, &["a/mixin/DiveMixin".to_owned()].into());
        assert_eq!(gone, ["a/mixin/CapeDisableMixin"]);
        assert_eq!(set.into_iter().map(|m| m.class).collect::<Vec<_>>(), ["a/mixin/DiveMixin"]);
    }

    #[test]
    fn constant_ints() {
        let m = |code: &[u8]| classfile::Method {
            code: Some(code.to_vec()),
            ..Default::default()
        };
        assert_eq!(m(&[0x10, 15, 0xac]).constant_int(), Some(15));
        assert_eq!(m(&[0x08, 0xac]).constant_int(), Some(5));
        assert_eq!(m(&[0x2a, 0xac]).constant_int(), None);
    }

    #[test]
    fn class_names_become_block_names() {
        assert_eq!(snake("FeralFlareLantern"), "feral_flare_lantern");
    }

    #[test]
    fn menus_are_declared_only_when_concrete_and_registered_as_a_menu_type() {
        use classfile::{ClassFile, Method};
        let menu = |name: &str, access: u16| ClassFile {
            name: name.into(),
            access,
            superclass: "net/minecraft/world/inventory/AbstractContainerMenu".into(),
            ..Default::default()
        };
        let registrar = ClassFile {
            name: "p/Menus".into(),
            utf8: ["net/minecraft/world/inventory/MenuType", "p/GoodMenu", "p/Te$1"].map(String::from).into(),
            ..Default::default()
        };
        let lib_child = ClassFile {
            name: "p/ItemContainer".into(),
            superclass: "p/BaseContainer".into(),
            ..Default::default()
        };
        let lib_base = ClassFile {
            name: "p/BaseContainer".into(),
            access: 0x0400,
            superclass: "lib/Container".into(),
            methods: vec![Method { name: "<init>".into(), desc: "(Lcom/x/gui/BaseContainerType;)V".into(), ..Default::default() }],
            ..Default::default()
        };
        let own: BTreeMap<_, _> = [menu("p/GoodMenu", 1), menu("p/BaseMenu", 0x0401), menu("p/LostMenu", 1), menu("p/Te$1", 1), registrar, lib_child, lib_base]
            .into_iter()
            .map(|c| (c.name.clone(), c))
            .collect();
        let a = analyze(&own);
        assert_eq!(a.menus.iter().collect::<Vec<_>>(), ["p/GoodMenu"]);
        assert_eq!(a.menus_skipped["p/BaseMenu"], "abstract");
        assert!(a.menus_skipped["p/Te$1"].contains("anonymous"));
        assert!(a.menus_skipped["p/LostMenu"].contains("never registered"));
        assert_eq!(a.library_menus.iter().collect::<Vec<_>>(), ["p/ItemContainer"]);
    }

    #[test]
    fn a_mixin_extending_its_target_is_no_override() {
        use classfile::{Annotation, ClassFile, Method};
        let c = |name: &str, mixin: bool| ClassFile {
            name: name.into(),
            superclass: "net/minecraft/world/entity/player/Player".into(),
            methods: vec![Method { name: "tick".into(), desc: "()V".into(), ..Default::default() }],
            annotations: if mixin { vec![Annotation { ty: "Lorg/spongepowered/asm/mixin/Mixin;".into(), pairs: vec![] }] } else { vec![] },
            ..Default::default()
        };
        let own: BTreeMap<_, _> = [c("p/PlayerMixin", true), c("p/MyPlayer", false)].into_iter().map(|c| (c.name.clone(), c)).collect();
        let a = analyze(&own);
        assert_eq!(a.overrides.iter().map(|o| o.class.as_str()).collect::<Vec<_>>(), ["p/MyPlayer"]);
    }

    #[test]
    fn a_screen_names_its_gui_textures() {
        let screen = classfile::ClassFile {
            name: "p/S".into(),
            utf8: ["net/minecraft/client/gui/GuiGraphics", "textures/bg.png", "textures/gui/x.png"].map(String::from).into(),
            ..Default::default()
        };
        let be = classfile::ClassFile { name: "p/R".into(), utf8: ["textures/body.png".to_owned()].into(), ..Default::default() };
        let own = [screen, be].into_iter().map(|c| (c.name.clone(), c)).collect();
        assert_eq!(analyze(&own).gui_textures.iter().collect::<Vec<_>>(), ["bg"]);
    }
}

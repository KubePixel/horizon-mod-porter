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
}

/// What a block class says about its block, matched to a declared block by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockClass {
    pub class: String,
    pub air: bool,
    pub waterlogged: bool,
    pub animated: bool,
    pub block_entity: bool,
}

#[derive(Debug, Default)]
pub struct Analysis {
    pub overrides: BTreeSet<Override>,
    pub mixins: BTreeSet<Mixin>,
    pub light_values: BTreeSet<i32>,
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
        if top.starts_with("net/minecraft/") {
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
            for m in &c.methods {
                for inj in &m.annotations {
                    if !inj.ty.starts_with("Lorg/spongepowered/asm/mixin/injection/")
                        && !inj.ty.contains("mixinextras")
                    {
                        continue;
                    }
                    let kind = inj.ty.trim_end_matches(';').rsplit(['/', '$']).next().unwrap_or("");
                    let at = inj
                        .nested("at")
                        .first()
                        .map(|at| at.strings("value").join(","))
                        .unwrap_or_default();
                    let mut methods = inj.strings("method");
                    if methods.is_empty() {
                        methods.push(m.name.clone());
                    }
                    for method in methods {
                        injections.push((kind.to_owned(), method, at.clone()));
                    }
                }
            }
            a.mixins.insert(Mixin {
                class: c.name.clone(),
                targets,
                injections,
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
    a
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

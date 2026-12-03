//! The loader APIs a jar references, from its class files' constant pools and member names
//! (horizon-port-pack's `classes::parse`): events it listens to, capabilities it reads, NeoForge
//! extension methods it overrides, Fabric API classes it names. No class body is read.
use crate::archive;
use horizon_port_pack::{classes, entry::Budget, events::Catalog};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Default)]
pub struct Refs {
    /// NeoForge names as the hook catalog writes them (`ServerTickEvent.Post`,
    /// `Capabilities.ItemHandler.BLOCK`, `IBlockExtension.getLightEmission`).
    pub neoforge: BTreeSet<String>,
    /// Fabric API classes, by simple name (`ServerTickEvents`).
    pub fabric: BTreeSet<String>,
    /// The mod's own classes, by binary name (`com/example/Foo`).
    pub classes: BTreeSet<String>,
}

/// The extension interfaces NeoForge patches onto a vanilla class in `package`.
fn patched(superclass: &str) -> &'static [&'static str] {
    const TABLE: &[(&str, &[&str])] = &[
        (
            "net/minecraft/world/level/block/entity/",
            &["IBlockEntityExtension"],
        ),
        ("net/minecraft/world/level/block/", &["IBlockExtension"]),
        ("net/minecraft/world/item/", &["IItemExtension"]),
        (
            "net/minecraft/world/entity/",
            &["IEntityExtension", "ILivingEntityExtension"],
        ),
        ("net/minecraft/world/effect/", &["IMobEffectExtension"]),
        ("net/minecraft/world/level/material/", &["IFluidExtension"]),
    ];
    TABLE
        .iter()
        .find(|(p, _)| superclass.starts_with(p))
        .map_or(&[], |(_, x)| x)
}

fn simple(class: &str) -> String {
    class.rsplit('/').next().unwrap_or(class).replace('$', ".")
}

pub fn scan(jar: &Path, catalog: &Catalog) -> Result<Refs, String> {
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    let mut own = BTreeMap::new();
    for name in archive::names(&zip)?
        .into_iter()
        .filter(|n| n.ends_with(".class"))
    {
        // An entry over the cap is skipped, as horizon-port-pack's check does.
        if let Ok(bytes) = archive::read(&mut zip, &name, &mut budget, (1 << 24) - 1)
            && let Some(class) = classes::parse(&bytes)
        {
            own.insert(class.name.clone(), class);
        }
    }
    let mut refs = Refs::default();
    for class in own.values() {
        refs.classes.insert(class.name.clone());
        refs.neoforge
            .extend(class.listens.iter().map(|c| simple(c)));
        refs.neoforge.extend(class.capabilities.iter().cloned());
        refs.fabric.extend(
            class
                .refs
                .iter()
                .filter(|r| r.starts_with("net/fabricmc/fabric/api/"))
                .map(|r| simple(r)),
        );
        // The extensions this class can override: NeoForge interfaces it or its own
        // superclasses implement, and those patched onto the vanilla class it extends.
        let mut extensions = BTreeSet::new();
        let mut at = Some(class);
        for _ in 0..32 {
            let Some(c) = at else { break };
            for i in c
                .interfaces
                .iter()
                .filter(|i| i.starts_with("net/neoforged/"))
            {
                extensions.insert(simple(i));
            }
            match own.get(&c.superclass) {
                Some(parent) => at = Some(parent),
                None => {
                    extensions.extend(patched(&c.superclass).iter().map(|s| s.to_string()));
                    at = None;
                }
            }
        }
        for ext in &extensions {
            for method in &class.methods {
                let name = format!("{ext}.{method}");
                if crate::hooks::answer(catalog, &name).coverage != "missing" {
                    refs.neoforge.insert(name);
                }
            }
        }
    }
    Ok(refs)
}

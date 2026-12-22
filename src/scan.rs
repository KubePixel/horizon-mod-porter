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
    /// Fabric API classes, by simple name (`ServerTickEvents`), and library members (`InteractionEvent.RIGHT_CLICK_BLOCK`,
    /// `Platform.getConfigFolder`) of the packages `library-map.tsv` answers.
    pub fabric: BTreeSet<String>,
    /// The mod's own classes, by binary name (`com/example/Foo`).
    pub classes: BTreeSet<String>,
    /// Ported libraries (Horizon mod ids) whose packages its classes reference (`depdup::LIBRARY_ALIASES`).
    pub libraries: BTreeSet<String>,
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

/// Loader-abstraction libraries whose members a mod calls are answered like the Fabric API (`library-map.tsv`).
const LIBRARY_PACKAGES: [&str; 3] = ["dev/architectury/", "fuzs/puzzleslib/", "com/natamus/collective/"];

/// `Class.member` of each library member referenced (constructors, lambdas and a library's own classes left out).
fn library_calls(members: &BTreeSet<(String, String)>) -> Vec<String> {
    members
        .iter()
        .filter(|(c, m)| LIBRARY_PACKAGES.iter().any(|p| c.starts_with(p)) && !m.starts_with('<') && !m.starts_with("lambda$"))
        .map(|(c, m)| format!("{}.{m}", simple(c)))
        .collect()
}

/// `Class.member` of a Fabric API class whose static method has a row of its own (`ScreenEvents.afterRender`), and the side a class
/// asks `ResourceLoader.get(PackType)` for (`ResourceLoader.CLIENT_RESOURCES`): the class name alone stands for all its hooks.
fn fabric_members(members: &BTreeSet<(String, String)>) -> Vec<String> {
    let sides: Vec<&str> = members.iter().filter(|(c, _)| c.ends_with("/PackType")).map(|(_, m)| m.as_str()).collect();
    let api = || members.iter().filter(|(c, _)| c.starts_with("net/fabricmc/fabric/api/"));
    let methods = api().filter(|(_, m)| m.starts_with(|c: char| c.is_ascii_lowercase())).map(|(c, m)| format!("{}.{m}", simple(c)));
    let packs = api().filter(|(_, m)| m == "get").flat_map(|(c, _)| sides.iter().map(move |s| format!("{}.{s}", simple(c))));
    methods.chain(packs).filter(|n| crate::hooks::has_row(n)).collect()
}

pub fn scan(jar: &Path, catalog: &Catalog) -> Result<Refs, String> {
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    let mut own = BTreeMap::new();
    let (mut library, mut fabric) = (BTreeSet::new(), BTreeSet::new());
    for name in archive::names(&zip)?
        .into_iter()
        .filter(|n| n.ends_with(".class"))
    {
        // An entry over the cap is skipped, as horizon-port-pack's check does.
        if let Ok(bytes) = archive::read(&mut zip, &name, &mut budget, (1 << 24) - 1)
            && let Some(class) = classes::parse(&bytes)
        {
            if let Some(cf) = crate::classfile::parse(&bytes) {
                fabric.extend(fabric_members(&cf.members));
                library.extend(cf.members);
            }
            own.insert(class.name.clone(), class);
        }
    }
    library.retain(|(c, _)| !own.contains_key(c));
    let mut refs = Refs { fabric: library_calls(&library).into_iter().chain(fabric).collect(), ..Refs::default() };
    for class in own.values() {
        refs.classes.insert(class.name.clone());
        refs.libraries.extend(class.refs.iter().filter_map(|r| crate::depdup::library_of_class(r)).map(str::to_owned));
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

#[cfg(test)]
mod tests {
    #[test]
    fn fabric_methods_with_a_row_and_the_pack_side_are_listed() {
        let m = [
            ("net/fabricmc/fabric/api/client/screen/v1/ScreenEvents", "afterRender"),
            ("net/fabricmc/fabric/api/client/screen/v1/ScreenEvents", "noSuchRow"),
            ("net/fabricmc/fabric/api/resource/v1/ResourceLoader", "get"),
            ("net/fabricmc/fabric/api/resource/v1/ResourceLoader", "registerReloader"),
            ("net/minecraft/server/packs/PackType", "CLIENT_RESOURCES"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .into_iter()
        .collect();
        assert_eq!(super::fabric_members(&m), ["ScreenEvents.afterRender", "ResourceLoader.CLIENT_RESOURCES"]);
    }

    #[test]
    fn library_members_are_listed_by_simple_name() {
        let m = [
            ("dev/architectury/event/events/common/InteractionEvent", "RIGHT_CLICK_BLOCK"),
            ("dev/architectury/platform/Platform", "<init>"),
            ("net/minecraft/world/level/Level", "isClientSide"),
            ("fuzs/puzzleslib/api/event/v1/core/EventResult", "PASS"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .into_iter()
        .collect();
        assert_eq!(super::library_calls(&m), ["InteractionEvent.RIGHT_CLICK_BLOCK", "EventResult.PASS"]);
    }
}

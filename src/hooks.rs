//! The hook signatures the generated stubs copy (`hooks.tsv`, from `examples/snapshot_hooks.rs`)
//! and how the hook catalog answers a NeoForge name (horizon-port-pack's `events::Catalog`).
use horizon_port_pack::events::{CATALOG, Catalog, Status};

const TABLE: &str = include_str!("hooks.tsv");

/// The Horizon commit the snapshot and the catalog come from; generated crates pin it.
pub fn rev() -> &'static str {
    include_str!("horizon_rev.txt").trim()
}

/// One hook as the mod API declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hook {
    /// `Hooks`, or the Part trait it is a method of (`BlockPart`, `ItemPart`...).
    pub owner: &'static str,
    pub name: &'static str,
    pub side: &'static str,
    /// Its declaration file under `crates/horizon-mod-vocab/src/hooks/`.
    pub file: &'static str,
    /// Its Fabric API counterparts, comma-joined (`ServerTickEvents.END_SERVER_TICK`).
    pub fabric: &'static str,
    /// Its NeoForge counterparts, comma-joined, as its declaration names them.
    pub neoforge: &'static str,
    /// The trait method with its default body: compiles and does nothing.
    pub signature: &'static str,
}

impl Hook {
    pub fn doc_url(&self) -> String {
        format!(
            "https://github.com/KubePixel/horizon/blob/{}/crates/horizon-mod-vocab/src/hooks/{}",
            rev(),
            self.file
        )
    }
}

pub fn all() -> impl Iterator<Item = Hook> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|line| {
            let mut f = line.splitn(7, '\t');
            Some(Hook {
                owner: f.next()?,
                name: f.next()?,
                side: f.next()?,
                file: f.next()?,
                fabric: f.next()?,
                neoforge: f.next()?,
                signature: f.next()?,
            })
        })
}

pub fn get(name: &str) -> Option<Hook> {
    all().find(|h| h.name == name)
}

/// The hooks whose Fabric counterparts belong to the Fabric API class `class` (`ServerTickEvents`).
pub fn fabric(class: &str) -> Vec<Hook> {
    all()
        .filter(|h| {
            h.fabric
                .split(',')
                .any(|f| f.split('.').next() == Some(class))
        })
        .collect()
}

/// The hooks whose declaration names `name` (`IBlockExtension.getLightEmission`) as a NeoForge
/// counterpart: the catalog horizon-port-pack exports keeps only event and capability names.
pub fn by_neoforge(name: &str) -> Vec<String> {
    all()
        .filter(|h| h.neoforge.split(',').any(|n| n == name))
        .map(|h| h.name.to_owned())
        .collect()
}

pub fn catalog() -> Catalog {
    Catalog::parse(CATALOG).expect("the hook catalog horizon-port-pack was built with")
}

/// How one referenced API maps to Horizon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Short coverage label: `hooked`, `other phase`, `not quite`, `data`, `mod API`,
    /// `load phases`, `no hook`, `missing`.
    pub coverage: &'static str,
    /// What to use, in words (`mod_api::ITEMS`, the hook names...).
    pub horizon: String,
    /// Hooks that get a stub.
    pub stubs: Vec<String>,
}

pub fn answer(catalog: &Catalog, name: &str) -> Answer {
    let (status, under) = catalog.status(name);
    let code = |h: &[String]| {
        h.iter()
            .map(|h| format!("`{h}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (coverage, mut horizon, stubs) = match status {
        Status::Hooked(h) => ("hooked", code(&h), h),
        Status::Phase(h) => ("other phase", code(&h), h),
        Status::Noted(h) => ("not quite", format!("see {}", code(&h)), vec![]),
        Status::Data(r) => ("data", format!("data files: {}", code(&r)), vec![]),
        Status::Api(w) => ("mod API", format!("`{w}`"), vec![]),
        Status::Loading(p) => ("load phases", p, vec![]),
        Status::Unhooked(w) => ("no hook", w, vec![]),
        Status::Missing => match by_neoforge(name) {
            h if h.is_empty() => ("missing", "none yet".to_owned(), vec![]),
            h => ("hooked", code(&h), h),
        },
    };
    if let Some(u) = under {
        horizon += &format!(" (as `{u}`)");
    }
    Answer {
        coverage,
        horizon,
        stubs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_parses_and_covers_known_hooks() {
        assert!(all().count() > 500);
        let tick = get("server_tick").expect("server_tick");
        assert_eq!(tick.owner, "Hooks");
        assert!(tick.signature.starts_with("fn server_tick(&self"));
        assert!(tick.fabric.contains("ServerTickEvents.END_SERVER_TICK"));
        assert_eq!(get("light_emission").unwrap().owner, "BlockPart");
        assert_eq!(
            by_neoforge("IBlockExtension.getLightEmission"),
            ["light_emission"]
        );
        assert_eq!(rev().len(), 40);
    }

    #[test]
    fn catalog_answers_events_and_capabilities() {
        let c = catalog();
        let a = answer(&c, "ServerTickEvent.Post");
        assert_eq!(a.coverage, "hooked");
        assert_eq!(a.stubs, ["server_tick"]);
        assert_eq!(
            answer(&c, "Capabilities.ItemHandler.BLOCK").coverage,
            "mod API"
        );
        assert_eq!(answer(&c, "NoSuchEvent").coverage, "missing");
        assert!(!fabric("ServerTickEvents").is_empty());
    }
}

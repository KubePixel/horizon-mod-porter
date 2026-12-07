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
            "https://github.com/KubePixel/kuberizon/blob/{}/crates/horizon-mod-vocab/src/hooks/{}",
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

/// Hopper-derived event table (`docs/porting/event-map.tsv`): Fabric event fields and NeoForge event classes to hooks.
/// Provenance is its last column; the hooks were checked against the Horizon fork when it was generated.
const EVENT_MAP: &str = include_str!("../docs/porting/event-map.tsv");

fn event_rows(loader: &str) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> + '_ {
    EVENT_MAP.lines().filter(|l| !l.starts_with('#')).filter_map(move |l| {
        let mut f = l.split('\t');
        (f.next()? == loader).then_some(())?;
        Some((f.next()?, f.next()?, f.next()?))
    })
}

/// The hook of a Fabric event field (`ServerTickEvents`, `END_SERVER_TICK`): the hook catalog's Fabric
/// counterparts first, then the event table.
pub fn fabric_event(class: &str, field: &str) -> Option<String> {
    let full = format!("{class}.{field}");
    all()
        .find(|h| h.fabric.split(',').any(|f| f == full))
        .map(|h| h.name.to_owned())
        .or_else(|| event_rows("fabric").find(|(c, m, _)| *c == class && *m == field).map(|(_, _, h)| h.to_owned()))
}

/// The hook of a NeoForge event class written `ClientTickEvent.Post` or `Post`, from the event table (unique answer only).
pub fn neoforge_event(class: &str) -> Option<String> {
    let class = class.replace('$', ".");
    let mut hits: Vec<&str> = event_rows("neoforge")
        .filter(|(c, m, _)| m.is_empty() && (*c == class || c.ends_with(&format!(".{class}"))))
        .map(|(_, _, h)| h)
        .collect();
    hits.dedup();
    (hits.len() == 1).then(|| hits[0].to_owned())
}

/// `Class.FIELD.register(` calls in a body of Java: (`Class.FIELD`, hook) for each Fabric event the tables know.
pub fn registrations(body: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (i, _) in body.match_indices(".register(") {
        let head = &body[..i];
        let start = head.rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).map_or(0, |p| p + 1);
        let path: Vec<&str> = head[start..].split('.').collect();
        if let [.., class, field] = path[..]
            && !field.is_empty()
            && field.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            && let Some(h) = fabric_event(class, field)
            && !out.iter().any(|(_, x)| *x == h)
        {
            out.push((format!("{class}.{field}"), h));
        }
    }
    out
}

#[cfg(test)]
mod event_tests {
    use super::*;

    #[test]
    fn fabric_registrations_find_hooks() {
        let r = registrations("ClientTickEvents.END_CLIENT_TICK.register(client -> { x(); }); Foo.BAR.register(a);");
        assert_eq!(r, [("ClientTickEvents.END_CLIENT_TICK".to_string(), "client_tick_post".to_string())]);
        assert!(registrations("list.register(x)").is_empty());
    }

    #[test]
    fn neoforge_events_from_the_table() {
        assert_eq!(neoforge_event("ClientTickEvent.Post").as_deref(), Some("client_tick_post"));
        assert_eq!(neoforge_event("NoSuchEvent"), None);
    }
}

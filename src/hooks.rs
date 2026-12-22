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
    /// Its declaration at `rev`: the commit the crate pins (a local checkout's HEAD), not always [`rev`].
    pub fn doc_url(&self, rev: &str) -> String {
        format!("https://github.com/KubePixel/kuberizon/blob/{rev}/crates/horizon-mod-vocab/src/hooks/{}", self.file)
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
pub fn fabric_hooks(class: &str) -> Vec<Hook> {
    all()
        .filter(|h| {
            h.fabric
                .split(',')
                .any(|f| f.split('.').next() == Some(class))
        })
        .collect()
}

/// The fork's Fabric maps (copies, refreshed like the Mixin table) and our table of the other API classes.
// Ours first: a row of `fabric-classes.tsv` replaces the fork maps' row of the same name.
const FABRIC_MAPS: [&str; 4] = [
    include_str!("../docs/porting/fabric-classes.tsv"),
    LIBRARY_MAP,
    include_str!("../docs/porting/fabric-map.tsv"),
    include_str!("../docs/porting/fabric-injected-map.tsv"),
];

/// Libraries answered like the Fabric API (Architectury, Puzzles Lib, Collective): events and calls, ours.
const LIBRARY_MAP: &str = include_str!("../docs/porting/library-map.tsv");

/// Whether `class` (a simple name) is a class of a library `library-map.tsv` answers and no Fabric API class
/// (Puzzles Lib's `ClientTickEvents` shares the Fabric API's name: that one is labelled Fabric API).
pub fn is_library(class: &str) -> bool {
    let named = |t: &str| t.lines().skip(1).any(|l| l.split(['\t', '.']).next() == Some(class));
    named(LIBRARY_MAP) && !FABRIC_MAPS.iter().filter(|t| **t != LIBRARY_MAP).any(|t| named(t))
}

/// The map rows (library and Fabric maps) for `Class.member` or, without an owner, any `*.member`, as
/// `name -> route   // note` lines; and the hooks they route to.
pub fn map_lines(owner: Option<&str>, member: &str) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut hooks) = (vec![], vec![]);
    for l in FABRIC_MAPS.iter().flat_map(|t| t.lines().skip(1)).filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = l.trim_end_matches('\r').split('\t').collect();
        let Some((o, m)) = f[0].split_once('.') else { continue };
        if m != member || owner.is_some_and(|w| !w.eq_ignore_ascii_case(o)) || lines.iter().any(|x: &String| x.starts_with(&format!("  {} ", f[0]))) {
            continue;
        }
        let (route, note) = (f.get(2).copied().unwrap_or(""), f.get(3).copied().unwrap_or(""));
        lines.push(format!("  {} -> {}{}   [{}]", f[0], if route.is_empty() { f.get(1).copied().unwrap_or("") } else { route }, if note.is_empty() { String::new() } else { format!("   // {note}") }, if LIBRARY_MAP.contains(l) { "library-map" } else { "fabric map" }));
        hooks.extend(route.split([',', ';']).filter_map(|p| p.trim().strip_prefix("hook:")).map(str::to_owned));
    }
    (lines, hooks)
}

/// `(name, status, route)` rows of the Fabric maps.
/// Whether a map has a row for exactly `name` (`ScreenEvents.afterRender`).
pub fn has_row(name: &str) -> bool {
    fabric_rows().any(|r| r.0 == name)
}

fn fabric_rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    let mut seen = std::collections::HashSet::new();
    FABRIC_MAPS
        .iter()
        .flat_map(|t| t.lines().skip(1))
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.trim_end_matches('\r').split('\t');
            Some((f.next()?, f.next()?, f.next().unwrap_or("")))
        })
        .filter(move |(n, _, _)| seen.insert(*n))
}

/// A 1.21.x name and its Fabric API 26.3 spelling (`World` became `Level`).
fn names_26(name: &str) -> Vec<String> {
    let new = name.replace("World", "Level").replace("WORLD", "LEVEL");
    if new == name { vec![new] } else { vec![name.to_owned(), new] }
}

/// `EndWorldTick` -> `END_WORLD_TICK`: a callback interface's event field.
fn upper_snake(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

/// The Fabric map rows for a scanned API name: `Class.Callback` picks its event field, `Class` all its rows.
fn fabric_map_rows(name: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let (outer, inner) = name.split_once('.').map_or((name, None), |(o, i)| (o, Some(i)));
    for o in names_26(outer) {
        let rows: Vec<_> = fabric_rows().filter(|(n, _, _)| *n == o || n.split('.').next() == Some(o.as_str())).collect();
        if rows.is_empty() {
            continue;
        }
        if let Some(i) = inner {
            let exact: Vec<_> = rows.iter().filter(|(n, _, _)| *n == format!("{o}.{i}")).copied().collect();
            if !exact.is_empty() {
                return exact;
            }
            // `USE_ENTITY` is already a field name; `EndWorldTick` is a callback type
            let field = if i.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') { i.to_owned() } else { upper_snake(i) };
            let fields = names_26(&field);
            let hit: Vec<_> = rows.iter().filter(|(n, _, _)| fields.iter().any(|f| n.ends_with(&format!(".{f}")))).copied().collect();
            if !hit.is_empty() {
                return hit;
            }
            // `ClientTickEvents.EndTick` is the callback of `END_CLIENT_TICK`: same first and last word, and the
            // extra word is the class's own (`Client`), not another field's (`END_LEVEL_TICK`).
            let words: Vec<String> = upper_snake(i).split('_').map(str::to_owned).collect();
            let near: Vec<_> = rows
                .iter()
                .filter(|(n, _, _)| {
                    let f = n.rsplit('.').next().unwrap_or(n);
                    words.len() > 1 && f.starts_with(&format!("{}_", words[0])) && f.ends_with(&format!("_{}", words[words.len() - 1]))
                })
                .copied()
                .collect();
            let own = upper_snake(&o).split('_').next().unwrap_or("").to_owned();
            let picked: Vec<_> = near.iter().filter(|(n, _, _)| n.rsplit('.').next().unwrap_or(n).split('_').any(|w| w == own)).copied().collect();
            if !picked.is_empty() {
                return picked;
            }
            if near.len() == 1 {
                return near;
            }
            if is_library(&o) {
                // a library member the map does not name: the row of its (nested) class, no guess from the other members
                let nested = i.rsplit_once('.').map(|(class, _)| format!("{o}.{class}"));
                let of = |class: &str| rows.iter().filter(|(n, _, _)| *n == class).copied().collect::<Vec<_>>();
                return nested.map(|n| of(&n)).filter(|r| !r.is_empty()).unwrap_or_else(|| of(&o));
            }
        }
        return rows;
    }
    vec![]
}

/// How Horizon answers a referenced Fabric API name: its hooks (to stub), and the other routes as text
/// (`host:`, `data:`, an API method, `n/a`), empty when there are none.
pub fn fabric(name: &str) -> (Vec<Hook>, String) {
    let rows = fabric_map_rows(name);
    let mut hooks = fabric_hooks(name.split('.').next().unwrap_or(name));
    let mut other: Vec<String> = vec![];
    for (_, status, route) in &rows {
        if *status == "n/a" {
            other.push("n/a in Horizon".into());
            continue;
        }
        for part in route.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
            match part.strip_prefix("hook:").and_then(|h| get(h.split('(').next().unwrap_or(h).trim())) {
                Some(h) => hooks.push(h),
                None => other.push(part.to_owned()),
            }
        }
    }
    if !rows.is_empty() && rows.iter().any(|r| r.1 != "n/a") {
        // The map is precise per event: the class-wide attribute guess only fills in when it names nothing.
        hooks.retain(|h| rows.iter().any(|(_, _, route)| route.contains(&format!("hook:{}", h.name))));
    }
    hooks.sort_by_key(|h| h.name);
    hooks.dedup();
    other.sort();
    other.dedup();
    (hooks, other.join(", "))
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
    fn a_callback_interface_picks_its_own_event_field() {
        let (hooks, _) = fabric("ClientTickEvents.EndTick");
        assert_eq!(hooks.iter().map(|h| h.name).collect::<Vec<_>>(), ["client_tick_post"]);
    }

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
        assert!(!fabric("ServerTickEvents").0.is_empty());
    }

    #[test]
    fn fabric_names_resolve_through_the_fork_maps() {
        // A 1.21.x callback type: its field, `World` spelled `Level` as Fabric API 26.3 does.
        let (hooks, other) = fabric("ClientTickEvents.EndWorldTick");
        // A client callback: the client tick, not the both-sided level tick (which also runs on the server).
        assert_eq!(hooks.iter().map(|h| h.name).collect::<Vec<_>>(), ["client_tick_post"]);
        assert_eq!(fabric("ServerTickEvents.EndWorldTick").0.iter().map(|h| h.name).collect::<Vec<_>>(), ["level_tick_post"]);
        assert!(other.is_empty(), "{other}");
        // A route that is not a hook comes back as text.
        assert_eq!(fabric("ServerConfigurationConnectionEvents.Configure"), (vec![], "Registrar::register_configuration_task".to_owned()));
        assert_eq!(fabric("ClientboundConfigurationChannelEvents.Register").1, "n/a in Horizon");
        assert_eq!(fabric("NoSuchEvents"), (vec![], String::new()));
        // one method, one hook: not every hook of the class
        for (member, hook) in [
            ("ScreenEvents.afterRender", "screen_render_post"),
            ("ScreenMouseEvents.beforeMouseClick", "screen_mouse_button_pressed_pre"),
            ("ScreenKeyboardEvents.afterKeyRelease", "screen_key_released_post"),
            ("ResourceLoader.CLIENT_RESOURCES", "add_client_reload_listeners"),
        ] {
            assert_eq!(fabric(member).0.iter().map(|h| h.name).collect::<Vec<_>>(), [hook], "{member}");
        }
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
        .or_else(|| {
            // the Fabric and library maps: the first hook a row routes to
            fabric_rows().find(|(n, _, _)| *n == full).and_then(|(_, _, r)| r.split([',', ';']).find_map(|p| p.trim().strip_prefix("hook:")).map(str::to_owned))
        })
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

/// `Class.FIELD.register(` calls in a body of Java: (`Class.FIELD`, hook, listener) for each Fabric event the tables know;
/// listener is (class, method) when the argument is a method reference (`Handler::onUse`, `this::onUse`; class `this`).
pub fn registrations(body: &str) -> Vec<(String, String, Option<(String, String)>)> {
    let mut out: Vec<(String, String, Option<(String, String)>)> = vec![];
    for (i, m) in body.match_indices(".register(") {
        let arg = body[i + m.len()..].split([')', ',']).next().unwrap_or("").trim();
        let listener = arg.split_once("::").and_then(|(c, m)| {
            let c = c.rsplit('.').next().unwrap_or(c);
            let ident = |s: &str| !s.is_empty() && s.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$');
            (ident(c) && ident(m)).then(|| (c.to_string(), m.to_string()))
        });
        let head = &body[..i];
        let start = head.rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).map_or(0, |p| p + 1);
        let path: Vec<&str> = head[start..].split('.').collect();
        if let [.., class, field] = path[..]
            && !field.is_empty()
            && field.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            && let Some(h) = fabric_event(class, field)
            && !out.iter().any(|(_, x, l)| *x == h && *l == listener)
        {
            out.push((format!("{class}.{field}"), h, listener));
        }
    }
    out
}

#[cfg(test)]
mod event_tests {
    use super::*;

    #[test]
    fn library_events_and_calls_resolve_through_the_library_map() {
        let r = registrations("PlayerInteractEvents.USE_ENTITY.register(this::use); CollectiveBlockEvents.BLOCK_RIGHT_CLICK.register((a, b) -> true); InteractionEvent.RIGHT_CLICK_BLOCK.register(x);");
        assert_eq!(r.iter().map(|(e, h, _)| format!("{e}={h}")).collect::<Vec<_>>(), ["PlayerInteractEvents.USE_ENTITY=entity_interact", "CollectiveBlockEvents.BLOCK_RIGHT_CLICK=right_click_block"]);
        assert_eq!(r[0].2, Some(("this".to_string(), "use".to_string())));
        assert_eq!(r[1].2, None);
        assert_eq!(fabric_event("InteractionEvent", "RIGHT_CLICK_BLOCK").as_deref(), Some("right_click_block"));
        assert_eq!(fabric("PlayerInteractEvents.USE_ENTITY").0.iter().map(|h| h.name).collect::<Vec<_>>(), ["entity_interact"]);
        assert_eq!(fabric("Platform.getConfigFolder").1, "host:config_files");
        assert!(is_library("EventResult") && !is_library("ServerTickEvents"));
        assert!(fabric("ServerboundPlayMessage.Context.player").1.contains("server_host"), "a nested class's member");
        // a class row answers its members, a member without any row stays open
        assert_eq!(fabric("EventPhase.AFTER").1, "#[listener(priority = ..)]");
        assert_eq!(fabric("MenuScreensContext.registerMenuScreen").0.iter().map(|h| h.name).collect::<Vec<_>>(), ["menu_screen"]);
        assert_eq!(fabric("RegistryManager.noSuchMember"), (vec![], String::new()));
        let (lines, hooks) = map_lines(None, "USE_ENTITY");
        assert!(lines[0].contains("PlayerInteractEvents.USE_ENTITY -> hook:entity_interact") && hooks == ["entity_interact"], "{lines:?}");
        // every hook the library map names exists
        for l in LIBRARY_MAP.lines().skip(1).filter(|l| !l.starts_with('#')) {
            for h in l.split('\t').nth(2).unwrap_or("").split(", ").filter_map(|p| p.strip_prefix("hook:")) {
                assert!(get(h).is_some(), "library-map.tsv: no hook {h}");
            }
        }
    }

    #[test]
    fn fabric_registrations_find_hooks() {
        let r = registrations("ClientTickEvents.END_CLIENT_TICK.register(client -> { x(); }); Foo.BAR.register(a);");
        assert_eq!(r, [("ClientTickEvents.END_CLIENT_TICK".to_string(), "client_tick_post".to_string(), None)]);
        assert!(registrations("list.register(x)").is_empty());
    }

    #[test]
    fn neoforge_events_from_the_table() {
        assert_eq!(neoforge_event("ClientTickEvent.Post").as_deref(), Some("client_tick_post"));
        assert_eq!(neoforge_event("NoSuchEvent"), None);
    }
}

//! Everything the converter derives beside the stubs: `c:` convention tags used, the mod's own
//! recipe types, creative tab / menu / config declarations, vanilla-method and Mixin mappings,
//! nested libraries and junk assets. Each function returns what PORTING.md reports.
use crate::{analyze::Analysis, archive, hooks};
use horizon_port_pack::entry::Budget;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

fn json_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            json_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
}

/// A `c:` convention tag the mod's data uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvTag {
    pub tag: String,
    pub uses: usize,
    /// Whether the carried `data/c/tags/` has a file for it (the mod's own tag files are carried).
    pub carried: bool,
}

fn tag_refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            if let Some(t) = s.strip_prefix("#c:") {
                out.push(format!("c:{t}"));
            }
        }
        Value::Object(o) => {
            if let Some(t) = o.get("tag").and_then(Value::as_str).and_then(|t| t.strip_prefix("c:")) {
                out.push(format!("c:{t}"));
            }
            o.values().for_each(|v| tag_refs(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| tag_refs(v, out)),
        _ => {}
    }
}

/// Every `c:` tag the carried recipes, tags and loot name. Horizon is gaining a built-in `c:` set,
/// so nothing is generated for them; the report says which the mod relies on.
pub fn convention_tags(dir: &Path) -> Vec<ConvTag> {
    let mut files = vec![];
    json_files(&dir.join("data"), &mut files);
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for f in &files {
        let Some(v) = fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            continue;
        };
        let mut found = vec![];
        tag_refs(&v, &mut found);
        for t in found.into_iter().collect::<BTreeSet<_>>() {
            *uses.entry(t).or_default() += 1;
        }
    }
    let carried = |tag: &str| {
        let path = tag.trim_start_matches("c:");
        fs::read_dir(dir.join("data/c/tags"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|r| r.path().join(format!("{path}.json")).is_file())
    };
    uses.into_iter()
        .map(|(tag, uses)| ConvTag { carried: carried(&tag), tag, uses })
        .collect()
}

/// Recipe types of the carried recipes: the mod's own (namespace in `own`) and others, with counts.
pub fn recipe_types(dir: &Path, own: &[String]) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let mut files = vec![];
    json_files(&dir.join("data"), &mut files);
    let (mut mine, mut foreign) = (BTreeMap::new(), BTreeMap::new());
    for f in files {
        let in_recipe = f.components().any(|c| c.as_os_str() == "recipe");
        let ty = fs::read(&f)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["type"].as_str().map(str::to_owned));
        let Some(ty) = ty.filter(|_| in_recipe) else { continue };
        let ns = ty.split(':').next().unwrap_or("");
        if ns == "minecraft" {
            continue;
        }
        let m = if own.iter().any(|o| o == ns) { &mut mine } else { &mut foreign };
        *m.entry(ty).or_default() += 1;
    }
    (mine, foreign)
}

/// The namespaces whose recipe types a mod registers itself: its own, not those of the mods it requires
/// (an addon's `create:*` recipes stay data; the parent registers the types).
pub fn recipe_type_owners(own_ns: &[String], depends: &[String], id: &str) -> Vec<String> {
    let deps: Vec<String> = depends.iter().map(|d| d.replace('-', "_")).filter(|d| d != id).collect();
    own_ns.iter().filter(|n| !deps.contains(n)).cloned().collect()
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

/// Writes `data/<id>/horizon/creative_tab/<name>.json` when the jar registers a tab (its classes name `CreativeModeTab`), titled
/// by the lang's `itemGroup.<id>[.<name>]` key when there is one; returns a PORTING.md line. A lang key alone is no tab: the
/// Java may add its items to vanilla tabs (seamlesssleep's `itemGroup.seamlesssleep.general` names none).
pub fn creative_tab(dir: &Path, id: &str, title: &str, lang: &[String], a: &Analysis) -> Option<String> {
    if !a.creative_tab {
        return None;
    }
    let prefix = format!("itemGroup.{id}");
    let key = lang.iter().find(|k| *k == &prefix || k.starts_with(&format!("{prefix}.")));
    let (name, title_key) = match key.and_then(|k| k.strip_prefix(&format!("{prefix}."))) {
        Some(n) if !n.contains('.') => (n.to_owned(), format!("{prefix}.{n}")),
        _ if key.is_some() => (id.to_owned(), prefix.clone()),
        _ => (id.to_owned(), title.to_owned()),
    };
    let file = dir.join(format!("data/{id}/horizon/creative_tab/{name}.json"));
    if file.exists() {
        return None;
    }
    let mut items = vec![];
    let decls = |sub: &str| {
        let mut files = vec![];
        json_files(&dir.join(format!("data/{id}/horizon/{sub}")), &mut files);
        files.sort();
        files
    };
    for (sub, only_with_item) in [("block", true), ("item", false)] {
        let root = dir.join(format!("data/{id}/horizon/{sub}"));
        for f in decls(sub) {
            let v: Value = fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
            if only_with_item && v["item"] == json!(false) {
                continue;
            }
            let rel = f.strip_prefix(&root).ok()?.with_extension("");
            items.push(format!("{id}:{}", rel.to_string_lossy().replace('\\', "/")));
        }
    }
    let icon = items.first()?.clone();
    let v = json!({"title": title_key, "icon": icon, "items": items});
    fs::create_dir_all(file.parent()?).ok()?;
    fs::write(&file, serde_json::to_string_pretty(&v).ok()?).ok()?;
    Some(format!(
        "`creative_tab/{name}.json`: title `{title_key}`, icon `{icon}` (its first item: a guess), all {} items in declaration order. Set the icon and order from the original's `displayItems`.",
        items.len()
    ))
}

/// Writes `data/<id>/horizon/menu/<name>.json` for each menu class; returns a line each.
pub fn menus(dir: &Path, id: &str, a: &Analysis) -> Vec<String> {
    let mut out = vec![];
    for class in &a.menus {
        let simple = class.rsplit('/').next().unwrap_or(class);
        // PACKER-NAME: the packer accepts only [a-z0-9_.-] in file names; a named inner class (`Outer$InnerMenu`; anonymous and local ones are not declared, see analyze.rs) has a `$`.
        // If the engine later allows `$`, drop this map.
        let name: String = snake(simple.strip_suffix("Menu").unwrap_or(simple))
            .chars()
            .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || "_.-".contains(c) { c } else { '_' })
            .collect();
        let file = dir.join(format!("data/{id}/horizon/menu/{name}.json"));
        if file.exists() {
            continue;
        }
        let _ = fs::create_dir_all(file.parent().unwrap());
        let _ = fs::write(&file, "{\n  \"slots\": 1,\n  \"data_slots\": 0\n}");
        out.push(format!(
            "`menu/{name}.json` from `{class}`: GUESS `slots` 1, `data_slots` 0. Set them from the menu's `addSlot` / `addDataSlots` calls and its `MenuType` registration."
        ));
    }
    out.extend(a.menus_skipped.iter().map(|(c, why)| format!("menu class `{c}` not declared: {why}.")));
    out.extend(a.library_menus.iter().map(|c| format!("`{c}` is a menu registered through a library container type (`BaseContainerType`): not declared; read its slots and data from the Java and write `menu/<name>.json` by hand.")));
    out
}

/// Option names from the lang file's `<id>.configuration.*` keys.
pub fn config_options(id: &str, lang: &[String]) -> Vec<String> {
    let prefix = format!("{id}.configuration.");
    let mut v: Vec<String> = lang
        .iter()
        .filter_map(|k| k.strip_prefix(&prefix))
        .filter(|k| !k.contains('.') && !k.ends_with(".tooltip") && !matches!(*k, "title" | "section"))
        .map(str::to_owned)
        .collect();
    v.sort();
    v
}

/// Where a vanilla method override goes in Horizon.
pub enum Answer {
    Hook(&'static [&'static str]),
    Data(&'static str),
    None(&'static str),
}

fn family(vanilla: &str) -> &'static str {
    if vanilla.starts_with("net/minecraft/world/level/block/entity/") {
        "blockentity"
    } else if vanilla.starts_with("net/minecraft/world/level/block/") {
        "block"
    } else if vanilla.starts_with("net/minecraft/world/item/") {
        "item"
    } else if vanilla.starts_with("net/minecraft/world/inventory/") {
        "menu"
    } else if vanilla.starts_with("net/minecraft/world/entity/") {
        "entity"
    } else {
        "other"
    }
}

pub fn override_answer(vanilla: &str, method: &str) -> Answer {
    use Answer::*;
    match (family(vanilla), method) {
        ("block", "onPlace" | "onRemove" | "affectNeighborsAfterRemoval") => Hook(&["on_block_state_change"]),
        ("block", "useWithoutItem") => Hook(&["use_without_item"]),
        ("block", "useItemOn") => Hook(&["use_item_on"]),
        ("block", "neighborChanged") => Hook(&["neighbor_changed"]),
        ("block", "randomTick") => Hook(&["random_tick"]),
        ("block", "tick") => Hook(&["tick_block"]),
        ("block", "updateShape") => Hook(&["update_shape"]),
        ("block", "canSurvive") => Hook(&["can_survive"]),
        ("block", "entityInside") => Hook(&["entity_inside"]),
        ("block", "getStateForPlacement") => Hook(&["state_for_placement"]),
        ("block", "getAnalogOutputSignal") => Hook(&["analog_output"]),
        ("block", "hasAnalogOutputSignal") => Hook(&["has_analog_output"]),
        ("block", "getSignal" | "getDirectSignal") => Hook(&["block_signal"]),
        ("block", "isSignalSource") => Hook(&["is_signal_source"]),
        ("block", "playerDestroy" | "playerWillDestroy") => Hook(&["on_destroyed_by_player"]),
        ("block", "getCloneItemStack") => Hook(&["clone_item_stack"]),
        ("block", "getTicker") => Hook(&["block_entity_tick", "block_entity_ticks"]),
        ("block", "newBlockEntity") => Hook(&["block_entity"]),
        ("block", "getLightEmission") => Data("`properties.light` / `state_light` (or `BlockPart::light_emission` with `dynamic_light`)"),
        ("block", "getShape" | "getCollisionShape" | "getInteractionShape" | "getVisualShape") => {
            Data("`shapes` / `collision_shapes` in the block declaration")
        }
        ("block", "getFluidState") => Data("a `waterlogged` state property (declaration or template)"),
        ("block", "getRenderShape") => Data("`render_shape` in the declaration"),
        ("block", "createBlockStateDefinition" | "registerDefaultState") => Data("`state_properties` / `default_state`"),
        ("block", "propagatesSkylightDown" | "useShapeForLightOcclusion" | "getShadeBrightness" | "skipRendering") => {
            Data("`occludes` and the template's light rules")
        }
        ("block", "animateTick") => Hook(&["animate_tick"]),
        ("blockentity", "preRemoveSideEffects") => Hook(&["pre_remove_side_effects"]),
        ("blockentity", "getUpdateTag") => Hook(&["block_entity_update_tag"]),
        ("blockentity", "handleUpdateTag") => Hook(&["block_entity_receive_tag"]),
        ("blockentity", "onLoad") => Hook(&["block_entity_on_load"]),
        ("item", "use") => Hook(&["use_item"]),
        ("item", "useOn") => Hook(&["use_on"]),
        ("item", "hurtEnemy") => Hook(&["hurt_enemy"]),
        ("item", "inventoryTick") => Hook(&["inventory_tick"]),
        ("item", "appendHoverText") => Hook(&["tooltip"]),
        ("item", "getUseDuration") => Hook(&["use_duration"]),
        ("item", "getUseAnimation") => Hook(&["use_animation"]),
        ("item", "onUseTick") => Hook(&["on_use_tick"]),
        ("item", "releaseUsing") => Hook(&["release_using"]),
        ("item", "interactLivingEntity") => Hook(&["item_interact_mob"]),
        ("item", "isBarVisible" | "getBarWidth" | "getBarColor") => Hook(&["item_bar"]),
        ("menu", "stillValid") => Hook(&["menu_still_valid"]),
        // `menu_transfer` is a recipe viewer's transfer, not a shift-click
        ("menu", "quickMoveStack") => Hook(&["menu_quick_move"]),
        // the block's menu; a menu without a block
        ("menu", "clickMenuButton") => Hook(&["menu_button", "menu_button_clicked"]),
        // of a `Slot`
        ("menu", "mayPlace" | "getMaxStackSize") => Hook(&["menu_slot_rules"]),
        ("menu", "mayPickup") => Hook(&["menu_slot_pickup"]),
        ("block", "getSoundType") => Hook(&["sound_type"]),
        ("blockentity", "canPlaceItem") => Hook(&["can_place_item"]),
        ("blockentity", "clientTick") => Hook(&["block_entity_client_tick", "block_entity_client_ticks"]),
        ("blockentity", "saveAdditional" | "loadAdditional") => Data("`event.entity.nbt` in the `BlockEntityPart` hooks, under the Java's keys"),
        ("entity", "tick") => Hook(&["general_entity_tick"]),
        ("entity", "startSeenByPlayer") => Hook(&["send_pairing_data"]),
        ("entity", "addAdditionalSaveData" | "readAdditionalSaveData") => Data("an `AttachmentType` with a codec on the entity"),
        ("entity", "defineSynchedData" | "onSyncedDataUpdated") => Data("an `AttachmentType` with `sync` on the entity"),
        _ => None("no Horizon answer yet"),
    }
}

/// What a Mixin injection into a vanilla method maps to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MixinRoute {
    /// Horizon hooks, by name.
    Hooks(Vec<&'static str>),
    /// Horizon has the state through a host method; no hook.
    Host { horizon: String, note: String },
    /// A native `[[native.mixin]]` row is needed: its target path and selector.
    Native { target: String, selector: String, note: String },
    /// Not needed in Horizon, and why.
    NotNeeded(String),
    /// A Horizon gap, and what is missing.
    Gap(String),
    /// No table row, but Horizon code whose doc comment names the member (`docs/porting/mixin-candidates.tsv`):
    /// a route to confirm with REA, not a checked one.
    Candidate(String),
    /// Only a route another user shared (`docs/porting/mixin-shared.tsv`): unverified, to confirm before use.
    Shared(String),
    /// Nothing in any table.
    Unmapped,
}

/// Where a Mixin injection into a vanilla method goes. Order: the built-in rules, the fork's table
/// (`docs/porting/mixin-targets.tsv`, wins over Hopper), then the Hopper map.
pub fn mixin_route(target: &str, method: &str, at: &str) -> MixinRoute {
    mixin_route_in("", target, method, at)
}

/// `mixin_route` for a mod of Minecraft `mc` (its metadata's version or range): the target is first
/// translated to the canonical 1.21.1 names through `docs/porting/mixin-names/` (no file for `mc`, or a
/// name the table does not know: the name stays as it is). Rows for members newer than 1.21.1 are keyed
/// by their newer name, so a translation with no row falls back to the jar's own name when that has one.
pub fn mixin_route_in(mc: &str, target: &str, method: &str, at: &str) -> MixinRoute {
    // Injection targets come as `name(descriptor)`, e.g. `pickBlock()V`; the tables key on the name.
    let method = method.split('(').next().unwrap_or(method);
    let row = |t: &str, m: &str| target_rows().contains_key(&format!("{}#{m}", t.rsplit('/').next().unwrap_or(t)));
    let (target, method) = match crate::mixin_names::translate(mc, target, method) {
        Some((c, m, _)) if row(&c, &m) || !row(target, method) => (c, m),
        _ => (target.to_owned(), method.to_owned()),
    };
    let (target, method) = (target.as_str(), method.as_str());
    let class = target.rsplit('/').next().unwrap_or(target);
    if let Some(r) = porter_route(class, method, at) {
        return r;
    }
    let built_in = built_in_mixin_hooks(class, method, at.contains("HEAD"));
    if !built_in.is_empty() {
        return MixinRoute::Hooks(built_in);
    }
    if let Some(r) = target_rows().get(&format!("{class}#{method}")) {
        match r.status.as_str() {
            "hook" => {
                let hooks = resolve_hooks(&r.horizon);
                if !hooks.is_empty() {
                    return MixinRoute::Hooks(hooks);
                }
            }
            "host" => return MixinRoute::Host { horizon: r.horizon.clone(), note: r.notes.clone() },
            "native" => {
                return MixinRoute::Native { target: r.horizon.clone(), selector: r.selector.clone(), note: r.notes.clone() };
            }
            "n/a" => return MixinRoute::NotNeeded(r.notes.clone()),
            "gap" => return MixinRoute::Gap(r.notes.clone()),
            _ => {}
        }
    }
    // After the fork's table: a row there (when the hook lands) wins over this porter-side gap.
    if let Some(r) = vanilla_renderer_gap(class) {
        return r;
    }
    let hooks = hopper_hooks(class, method);
    if !hooks.is_empty() {
        return MixinRoute::Hooks(hooks);
    }
    if let Some(shared) = shared_rows().get(&format!("{class}#{method}")) {
        return MixinRoute::Shared(shared.clone());
    }
    // The candidates are 26.x names: try the 1.21.1 name, then its aliases.
    match std::iter::once((class.to_owned(), method.to_owned())).chain(aliases(class, method)).find_map(|(c, m)| candidate_rows().get(&format!("{c}#{m}"))) {
        Some(places) => MixinRoute::Candidate(places.clone()),
        None => MixinRoute::Unmapped,
    }
}

/// `docs/porting/mixin-shared.tsv` keyed by `Class#member`: each route as text, with the issue it came from.
fn shared_rows() -> &'static std::collections::HashMap<String, String> {
    static T: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    T.get_or_init(|| parse_shared(include_str!("../docs/porting/mixin-shared.tsv")))
}

fn parse_shared(text: &str) -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    for l in text.lines() {
        if l.starts_with('#') || l.starts_with("issue\t") {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 7 {
            continue;
        }
        let get = |i: usize| f.get(i).copied().unwrap_or("").trim();
        let class = get(2).rsplit('/').next().unwrap_or(get(2));
        let route = [get(6), get(7)].iter().filter(|v| !v.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let note = if get(10).is_empty() { String::new() } else { format!(": {}", get(10)) };
        m.entry(format!("{class}#{}", get(3))).or_insert_with(|| format!("{route}{note} (shared in issue {})", get(0)));
    }
    m
}

/// `docs/porting/mixin-candidates.tsv` (a copy of the fork's generated index) keyed by `Class#member`.
pub fn candidate_rows() -> &'static std::collections::HashMap<String, String> {
    static T: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for l in include_str!("../docs/porting/mixin-candidates.tsv").lines() {
            if l.starts_with('#') || l.starts_with("class\t") {
                continue;
            }
            let f: Vec<&str> = l.splitn(3, '\t').collect();
            if let [owners, member, places] = f[..] {
                for owner in owners.split(',') {
                    let class = owner.rsplit('/').next().unwrap_or(owner);
                    m.entry(format!("{class}#{member}")).or_insert_with(|| places.to_owned());
                }
            }
        }
        m
    })
}

/// The hook names in a table's horizon column that the hook snapshot knows.
fn resolve_hooks(horizon: &str) -> Vec<&'static str> {
    horizon.split(',').map(str::trim).filter_map(|h| hooks::get(h).map(|k| k.name)).collect()
}

/// The hooks a candidate's places declare (`crates/horizon-mod-vocab/src/hooks/<hook>.rs:N`).
fn candidate_hooks(places: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = places
        .split(';')
        .filter_map(|p| p.trim().strip_prefix("crates/horizon-mod-vocab/src/hooks/")?.split(".rs:").next())
        .filter_map(|h| hooks::get(h).map(|k| k.name))
        .collect();
    out.dedup();
    out
}

/// The Hopper map's hooks. Its names are 26.x, so a 1.21.1 name is also tried through the alias table.
fn hopper_hooks(class: &str, method: &str) -> Vec<&'static str> {
    let found = mixin_table().get(&(class, method)).cloned().or_else(|| aliases(class, method).find_map(|(c, m)| mixin_table().get(&(c.as_str(), m.as_str())).cloned()));
    found.into_iter().flatten().filter_map(|h| hooks::get(h).map(|k| k.name)).collect()
}

/// The 26.x names a 1.21.1 (class, method) may have: its `mixin-aliases.tsv` row, then 26.x's general rename of
/// drawing methods (`render` -> `extractRenderState`, `renderWidget` -> `extractWidgetRenderState`, `renderSlot` -> `extractSlot`).
fn aliases(class: &str, method: &str) -> impl Iterator<Item = (String, String)> {
    let row = alias_table().get(&(class, method)).map(|&(c, m)| (c.to_owned(), m.to_owned()));
    let rule = method.strip_prefix("render").filter(|r| row.is_none() && (r.is_empty() || r.starts_with(char::is_uppercase))).map(|rest| {
        [format!("extract{rest}RenderState"), format!("extract{rest}")].map(|m| (class.to_owned(), m))
    });
    row.into_iter().chain(rule.into_iter().flatten())
}

/// One row of `docs/porting/mixin-targets.tsv` (a copy of the fork's table, see AGENTS.md).
struct TargetRow {
    status: String,
    horizon: String,
    selector: String,
    notes: String,
}

/// The 1.21.1 `(class, member)` of a jar's Mixin member in Minecraft `mc`, when no row of `docs/porting/mixin-targets.tsv` has it.
pub fn missing_target(mc: &str, target: &str, member: &str) -> Option<(String, String)> {
    let row = |t: &str, m: &str| target_rows().contains_key(&format!("{}#{m}", t.rsplit('/').next().unwrap_or(t)));
    let (c, m) = crate::mixin_names::translate(mc, target, member).map_or((target.to_owned(), member.to_owned()), |(c, m, _)| (c, m));
    (!row(&c, &m) && !row(target, member)).then_some((c, m))
}

/// The fork's table keyed by `Class#member` (simple class name).
fn target_rows() -> &'static std::collections::HashMap<String, TargetRow> {
    static T: std::sync::OnceLock<std::collections::HashMap<String, TargetRow>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for l in include_str!("../docs/porting/mixin-targets.tsv").lines() {
            if l.starts_with('#') || l.starts_with("rank\t") {
                continue;
            }
            let f: Vec<&str> = l.splitn(10, '\t').collect();
            if f.len() < 6 {
                continue;
            }
            let field = |i: usize| f.get(i).copied().unwrap_or("").to_owned();
            let class = f[1].rsplit('/').next().unwrap_or(f[1]);
            m.entry(format!("{class}#{}", f[2])).or_insert(TargetRow {
                status: field(5),
                horizon: field(6),
                selector: field(7),
                notes: field(9),
            });
        }
        m
    })
}

type AliasTable = std::collections::HashMap<(&'static str, &'static str), (&'static str, &'static str)>;

/// `docs/porting/mixin-aliases.tsv`: a 1.21.1 class and method to the 26.x names the Hopper map uses.
fn alias_table() -> &'static AliasTable {
    static T: std::sync::OnceLock<AliasTable> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        include_str!("../docs/porting/mixin-aliases.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 4).then(|| ((f[0], f[1]), (f[2], f[3])))
            })
            .collect()
    })
}

type MixinTable = std::collections::HashMap<(&'static str, &'static str), Vec<&'static str>>;

/// `docs/porting/mixin-map.tsv` (imported from Hopper, see THIRD-PARTY-NOTICES.md): (target class, method) to hooks.
fn mixin_table() -> &'static MixinTable {
    static T: std::sync::OnceLock<MixinTable> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut m = MixinTable::new();
        for l in include_str!("../docs/porting/mixin-map.tsv").lines().filter(|l| !l.starts_with('#')) {
            let mut f = l.split('\t');
            if let (Some(c), Some(meth), Some(h)) = (f.next(), f.next(), f.next()) {
                let v = m.entry((c, meth)).or_default();
                if !v.contains(&h) {
                    v.push(h);
                }
            }
        }
        m
    })
}

/// Routes ports proved better than the table's row (the fork's row says otherwise; kept here so a table refresh does not undo them).
fn porter_route(class: &str, method: &str, at: &str) -> Option<MixinRoute> {
    let head = at.contains("HEAD");
    // the member an INVOKE (Redirect, WrapOperation...) is about: `INVOKE Level.playLocalSound` -> `playLocalSound`
    let invoked = at.strip_prefix("INVOKE").map(|t| t.trim().rsplit('.').next().unwrap_or("")).unwrap_or("");
    let hooks = |v: &[&'static str]| MixinRoute::Hooks(v.iter().copied().filter(|h| hooks::get(h).is_some()).collect());
    match (class, method) {
        // A sound the vanilla code plays: `play_sound` sees (and can replace or cancel) it; `ClientHost::play_local_sound` plays the mod's own.
        // Rain sounds are played from the client tick, so a mod's own rain sound goes in `client_tick_post`.
        ("WeatherEffectRenderer", "tickRainParticles") if matches!(invoked, "playLocalSound" | "playSound") => {
            Some(hooks(&["play_sound", "client_tick_post"]))
        }
        (_, _) if matches!(invoked, "playLocalSound" | "playSound") => Some(hooks(&["play_sound"])),
        // What vanilla does when everyone slept (`setDayTime`, `wakeUpAllPlayers`, `resetWeatherCycle` in `ServerLevel.tick`):
        // that moment is `sleep_finished_time` (the time it sets; waking the players and the weather reset are not up to a mod yet:
        // seamlesssleep GAPS G1, G2), not `level_tick_post`.
        ("ServerLevel", "tick") if matches!(invoked, "setDayTime" | "wakeUpAllPlayers" | "resetWeatherCycle") => Some(hooks(&["sleep_finished_time"])),
        // The local player's tick: the client tick around it (the player has moved by `client_tick_post`).
        ("LocalPlayer", "tick") => Some(hooks(&[if head { "client_tick_pre" } else { "client_tick_post" }])),
        ("MinecraftServer" | "DedicatedServer" | "IntegratedServer", "isDedicatedServer") => Some(MixinRoute::Host {
            horizon: "`server_started` event field `dedicated`".into(),
            note: "keep it in the mod's state when the server starts".into(),
        }),
        // Cancelling vanilla's HUD to draw an own one: a BelowAll layer that cancels the others, not render_gui_pre/post
        // (cancelling render_gui_pre hides mod layers and silences render_gui_post). Pitfalls 91.
        ("Gui", "render") if head => Some(MixinRoute::Hooks(vec!["register_gui_layers", "gui_layer_draw", "gui_layer_pre"])),
        // A mod adding packs to the server's repository: data_pack_files pushes the files into each load (partial: data only,
        // no pack entry in /datapack, no resource packs); add_pack_finders is NeoForge's event name, not this route.
        ("ServerPacksSource", "createPackRepository") => Some(MixinRoute::Hooks(vec!["data_pack_files"])),
        ("AbstractContainerScreen", "renderFloatingItem") => Some(MixinRoute::Gap(
            "no hook draws the stack a container screen carries under the cursor or animates back to a slot; `gui_draw_item_with` only draws a stack where the mod asks".into(),
        )),
        _ => None,
    }
}

/// Vanilla renderers of non-living entities (batch M: twod_projectiles, vectorientation) and the stuck-arrow layer: no hook
/// poses or replaces their drawing; the closest hooks and why they fall short, instead of "native mixin or lookup".
fn vanilla_renderer_gap(class: &str) -> Option<MixinRoute> {
    let note = match class {
        "ArrowRenderer" | "TippableArrowRenderer" | "SpectralArrowRenderer" | "ThrownTridentRenderer" | "ThrownItemRenderer" | "FireworkEntityRenderer" | "FallingBlockRenderer" | "TntRenderer" | "TntMinecartRenderer" => {
            "per-renderer pose hook (no hook turns, scales or replaces this vanilla renderer's drawing). Closest: `register_entity_renderers` \
             (replaces the drawing, but this build honours it only for content mods' thrown types and living types), `extract_entity_render_state` \
             (living entities only), `render_entity_models` (mobs, players, dragon, end crystal), `render_level_stage` (draws more, cannot hide \
             the vanilla model). Port the pose maths as tested code and write the GAPS.md entry"
        }
        "StuckInBodyLayer" | "ArrowLayer" | "BeeStingerLayer" => {
            "per stuck item hook (no hook poses or cancels the arrows/stingers stuck in a body). Closest: `register_entity_layers` \
             (adds a layer, cannot cancel vanilla's or reach its random points), `render_entity_models` (lists the body and model layers, \
             not the stuck items). Port the turn rule as tested code and write the GAPS.md entry"
        }
        _ => return None,
    };
    Some(MixinRoute::Gap(note.into()))
}

fn built_in_mixin_hooks(class: &str, method: &str, head: bool) -> Vec<&'static str> {
    match (class, method) {
        ("MinecraftServer", "tickServer") => vec!["server_tick"],
        ("TitleScreen" | "Screen", "init") if head => vec!["screen_init_pre"],
        ("LivingEntity", "hurt" | "actuallyHurt") => vec!["living_incoming_damage"],
        ("Minecraft", "tick") => vec![if head { "client_tick_pre" } else { "client_tick_post" }],
        ("Player" | "ServerPlayer", "tick") => vec![if head { "player_tick_pre" } else { "player_tick_post" }],
        ("ServerLevel", "tick") => vec![if head { "level_tick_pre" } else { "level_tick_post" }],
        ("Entity" | "LivingEntity" | "Mob", "tick") => vec![if head { "entity_tick_pre" } else { "entity_tick_post" }],
        _ => vec![],
    }
    .into_iter()
    .filter(|h| hooks::get(h).is_some())
    .collect()
}

/// The PORTING.md answer for a route; a hook route also files `from` under that hook's stub.
fn route_text(route: &MixinRoute, stubs: &mut BTreeMap<String, Vec<String>>, from: &str) -> String {
    match route {
        MixinRoute::Hooks(hs) => {
            for h in hs {
                stubs.entry(h.to_string()).or_default().push(from.to_owned());
            }
            let own = if hs.contains(&"play_sound") { " (the vanilla sound reaches `play_sound`; the mod's own sound is `ClientHost::play_local_sound`)" } else { "" };
            hs.iter().map(|h| format!("`{h}`")).collect::<Vec<_>>().join(", ") + own
        }
        MixinRoute::Host { horizon, note } => format!("host method `{horizon}`{}", note_suffix(note)),
        MixinRoute::Native { target, selector, note } => {
            let sel = if selector.is_empty() { String::new() } else { format!(", selector {selector}") };
            format!("no hook; suggested `[[native.mixin]] target = \"{target}\"{sel}`{}", note_suffix(note))
        }
        MixinRoute::NotNeeded(n) => format!("not needed in Horizon: {n}"),
        MixinRoute::Gap(n) => format!("Horizon gap: {n}"),
        // Only engine code names the member (no hook, host method or mod type does): nothing a mod can call.
        MixinRoute::Candidate(places) if !places.contains("crates/horizon-mod-vocab/") && !places.contains("crates/horizon-mod-api/") => {
            format!("Horizon gap: no hook or host method reaches it (only engine code handles it: {places}); a new hook or a `[[native.mixin]]` is needed")
        }
        MixinRoute::Candidate(places) => {
            // A candidate place that is a hook declaration names the hook: stub it, so the port starts from it.
            let hooks = candidate_hooks(places);
            for h in &hooks {
                stubs.entry(h.to_string()).or_default().push(from.to_owned());
            }
            let named = if hooks.is_empty() { String::new() } else { format!(" (hooks {})", hooks.iter().map(|h| format!("`{h}`")).collect::<Vec<_>>().join(", ")) };
            format!("candidate{named}, confirm with REA (`tools/rea_vanilla.py`): Horizon code that ports it: {places}")
        }
        MixinRoute::Shared(route) => format!("shared by another port, unverified, confirm with REA (`tools/rea_vanilla.py`): {route}"),
        MixinRoute::Unmapped => "no mapped hook: needs a native mixin or a lookup".to_owned(),
    }
}

/// One line of `META-INF/accesstransformer.cfg`: `public-f net.minecraft.Foo field_or_method()V`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AtLine {
    pub modifier: String,
    pub class: String,
    /// Empty for a whole class.
    pub member: String,
}

pub fn parse_access_transformer(text: &str) -> Vec<AtLine> {
    let mut out = vec![];
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut w = line.split_whitespace();
        let (Some(modifier), Some(class)) = (w.next(), w.next()) else { continue };
        if !["public", "protected", "private", "default"].iter().any(|m| modifier.starts_with(m)) {
            continue;
        }
        out.push(AtLine { modifier: modifier.to_owned(), class: class.to_owned(), member: w.next().unwrap_or("").to_owned() });
    }
    out
}

/// PORTING.md rows for access-transformer lines, routed through the same table as Mixins.
pub fn access_transformer_rows(lines: &[AtLine], mc: &str, stubs: &mut BTreeMap<String, Vec<String>>) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            let class = l.class.replace('.', "/");
            let method = l.member.split('(').next().unwrap_or("");
            let target = if method.is_empty() { l.class.clone() } else { format!("{}.{method}", l.class) };
            let route = mixin_route_in(mc, &class, &l.member, ""); // whole-class ATs key on `Class#`
            let text = route_text(&route, stubs, &format!("access transformer `{} {target}`", l.modifier));
            format!("access transformer `{} {target}` -> {text}", l.modifier)
        })
        .collect()
}

fn note_suffix(note: &str) -> String {
    if note.is_empty() { String::new() } else { format!(" ({note})") }
}

/// PORTING.md lines for the vanilla overrides and Mixins, and the hooks to stub.
pub fn behaviour(a: &Analysis, mc: &str) -> (Vec<String>, Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut stubs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut overrides = vec![];
    for o in &a.overrides {
        let simple = o.class.rsplit('/').next().unwrap_or(&o.class);
        let van = o.vanilla.rsplit('/').next().unwrap_or(&o.vanilla);
        let mut parts = vec![];
        for m in &o.methods {
            let text = match override_answer(&o.vanilla, m) {
                Answer::Hook(h) => {
                    let h: Vec<&&str> = h.iter().filter(|n| hooks::get(n).is_some()).collect();
                    for n in &h {
                        stubs
                            .entry(n.to_string())
                            .or_default()
                            .push(format!("`{simple}.{m}` (vanilla override)"));
                    }
                    if h.is_empty() {
                        "no Horizon answer yet".to_owned()
                    } else {
                        h.iter()
                            .map(|n| format!("`{}::{}`", hooks::get(n).unwrap().owner, n))
                            .collect::<Vec<_>>()
                            .join(" / ")
                    }
                }
                Answer::Data(d) => format!("data: {d}"),
                Answer::None(n) => n.to_owned(),
            };
            let extra = if m == "getRenderShape" && !o.render_shapes.is_empty() {
                format!(" (names {})", o.render_shapes.join(", "))
            } else {
                String::new()
            };
            parts.push(format!("`{m}` -> {text}{extra}"));
        }
        overrides.push(format!("`{simple}` (extends `{van}`): {}", parts.join("; ")));
    }
    let mut mixins = vec![];
    for m in &a.mixins {
        let simple = m.class.rsplit('/').next().unwrap_or(&m.class);
        let targets = m.targets.join(", ");
        let mut inj = vec![];
        let loader = !m.targets.is_empty() && m.targets.iter().all(|t| ["net/neoforged/", "net/fabricmc/"].iter().any(|p| t.replace('.', "/").starts_with(p)));
        // Neither the game nor the loader: a compatibility patch on another mod (Sodium, a library).
        let other_mod = !loader && !m.targets.is_empty() && m.targets.iter().all(|t| !["net/minecraft/", "com/mojang/"].iter().any(|p| t.replace('.', "/").starts_with(p)));
        for (i, (kind, method, at)) in m.injections.iter().enumerate() {
            let route = m
                .targets
                .iter()
                .map(|t| mixin_route_in(mc, t, method, at))
                .find(|r| *r != MixinRoute::Unmapped)
                .unwrap_or(MixinRoute::Unmapped);
            let post_target = m.targets.iter().any(|t| t.ends_with("/PostChain") || t.ends_with("/PostPass"));
            let post = format!("post effect (the mod draws through `PostChain`): `ClientViewClientHost::set_screen_post_effect(Some(&id))` draws the world through a `post_effect/<path>.json` chain the mod ships (`horizon-mod-porter api set_screen_post_effect`)");
            let text = if m.empty.get(i).copied().unwrap_or(false) {
                "empty handler: the Mixin does nothing, so there is nothing to port (check whether a Mixin plugin condition gates it)".to_owned()
            } else if loader && route == MixinRoute::Unmapped {
                "loader internal, not a vanilla member: Horizon has no such class, so port what the loader feature does (or leave it)".to_owned()
            } else if other_mod && route == MixinRoute::Unmapped {
                let owner = m.targets[0].replace('.', "/");
                let owner = owner.rsplit_once('/').map_or(owner.as_str(), |(pkg, _)| pkg).to_owned();
                format!("compatibility patch on another mod (`{owner}`): port it only with that mod, against its Horizon port")
            } else if matches!(kind.as_str(), "Accessor" | "Invoker") && route == MixinRoute::Unmapped {
                let what = if kind == "Accessor" { "accessor: use the Horizon read/write of" } else { "invoker: call the Horizon method that does" };
                let base = format!("{what} `{method}` (`horizon-mod-porter api {method}`) or a gap: Horizon has no such field or method to reach");
                if post_target { format!("{base}; {post}") } else { base }
            } else {
                let text = route_text(&route, &mut stubs, &format!("Mixin `{simple}` ({targets}.{method} {at})"));
                let render = method == "render" || method.starts_with("render(");
                if a.post_chain && render && m.targets.iter().any(|t| t.replace('.', "/").ends_with("/GameRenderer")) { format!("{post}; else {text}") } else { text }
            };
            // clientsort: `keyMapping.matches(event)` in the handler; the hooks give the raw key or button.
            let member = method.split('(').next().unwrap_or(method);
            let keys = if matches!(member, "keyPressed" | "mouseClicked") && a.key_mapping_mixins.contains(&m.class) && !m.empty.get(i).copied().unwrap_or(false) {
                "; it matches key mappings: compare the pressed key (`key`; a mouse `button` 0, 1, 2 is `key.mouse.left`, `.right`, `.middle`) with the binding, `host.mod_key(mod_id, id)` for the mod's own mapping (its saved key and modifiers), `host.all_keybinds()` for vanilla's and other mods'"
            } else {
                ""
            };
            inj.push(format!("{kind} `{method}`{} -> {text}{keys}", if at.is_empty() { String::new() } else { format!(" at {at}") }));
        }
        mixins.push(format!("`{simple}` targets `{targets}`: {}", inj.join("; ")));
    }
    mixins.extend(access_transformer_rows(&a.access_transformers, mc, &mut stubs));
    (overrides, mixins, stubs)
}

/// Source-art files no resource pack reads, removed from the carried `assets/`.
pub fn remove_junk(dir: &Path) -> Vec<String> {
    const JUNK: &[&str] = &[
        "psd", "xcf", "kra", "blend", "ase", "aseprite", "pdn", "afdesign", "svg", "bak", "db", "ds_store",
    ];
    let mut removed = vec![];
    fn walk(d: &Path, base: &Path, removed: &mut Vec<String>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, removed);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| JUNK.contains(&x.to_ascii_lowercase().as_str()))
                && fs::remove_file(&p).is_ok()
            {
                removed.push(p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
            }
        }
    }
    walk(&dir.join("assets"), dir, &mut removed);
    removed.sort();
    removed
}

/// The mods packed in `jar` whose classes its own classes name (a library the port has to link), written to `to`:
/// (Horizon mod id, jar). Not a Java library Loom gave generated metadata, a mod of another loader, nor Fabric API or a Mixin tool.
pub fn packed_libraries(jar: &Path, to: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut zip = archive::open(jar)?;
    let names = archive::names(&zip)?;
    let nested = nested_jars(&names);
    if nested.is_empty() {
        return Ok(vec![]);
    }
    let mut budget = Budget::archive();
    let mut refs = BTreeSet::new();
    for n in names.iter().filter(|n| n.ends_with(".class")) {
        if let Some(c) = archive::read(&mut zip, n, &mut budget, (1 << 24) - 1).ok().and_then(|b| horizon_port_pack::classes::parse(&b)) {
            refs.extend(c.refs);
        }
    }
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut out = vec![];
    for n in nested {
        let file = to.join(n.rsplit('/').next().unwrap_or(&n));
        fs::write(&file, archive::read(&mut zip, &n, &mut budget, archive::MAX_JAR)?).map_err(|e| format!("{}: {e}", file.display()))?;
        let Ok(mut inner) = archive::open(&file) else { continue };
        let brought = ["net/fabricmc/", "com/llamalad7/mixinextras/", "com/bawnorton/mixinsquared/", "me/fallenbreath/conditionalmixin/"];
        let used = archive::names(&inner)?.iter().filter_map(|c| c.strip_suffix(".class")).any(|c| refs.contains(c) && !brought.iter().any(|b| c.starts_with(b)));
        let generated = archive::read(&mut inner, "fabric.mod.json", &mut budget, 1 << 20).is_ok_and(|b| String::from_utf8_lossy(&b).contains("fabric-loom:generated"));
        let is_mod = horizon_port_pack::jar::read(&file).is_ok_and(|i| !i.mod_id.is_empty() && crate::analyze::loader_metadata(&i.loader).iter().any(|m| names.iter().any(|n| n == m)));
        if used && !generated && is_mod {
            out.push((crate::convert::mod_id(&file)?, file));
        }
    }
    Ok(out)
}

/// The jars packed inside: NeoForge's `META-INF/jarjar/`, Fabric's `META-INF/jars/`. Callers unpack them under
/// their own names, so one that could leave the folder is not listed.
pub fn nested_jars(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|n| {
            (n.starts_with("META-INF/jarjar/") || n.starts_with("META-INF/jars/")) && n.ends_with(".jar") && archive::safe_name(n)
        })
        .cloned()
        .collect()
}

/// Built-in packs the Java registers, pack folder -> enabled by default: Puzzles Lib's
/// `registerBuiltInPack(id, title, true)` and Fabric's `registerBuiltinResourcePack(id, container, DEFAULT_ENABLED)`.
/// The id is a literal or a constant whose initializer holds one (`id("name_tag_recipe")`).
pub fn builtin_pack_defaults(java: &[String]) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    let lits = |t: &str| t.split('"').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    for src in java {
        for call in ["registerBuiltInPack(", "registerBuiltinResourcePack("] {
            for (i, _) in src.match_indices(call) {
                let rest = &src[i + call.len()..];
                let (mut depth, mut args, mut cur) = (0, vec![], String::new());
                for c in rest.chars() {
                    match c {
                        '(' => depth += 1,
                        ')' if depth == 0 => break,
                        ')' => depth -= 1,
                        ',' if depth == 0 => {
                            args.push(std::mem::take(&mut cur));
                            continue;
                        }
                        _ => {}
                    }
                    cur.push(c);
                }
                args.push(cur);
                let (first, last) = (args[0].trim(), args.last().map_or("", |a| a.trim()));
                let mut names = lits(first);
                if names.is_empty() {
                    // a constant: `NAME = id("x");`
                    if let Some(d) = src.find(&format!("{first} = ")) {
                        names = lits(src[d..].split(';').next().unwrap_or(""));
                    }
                }
                if let Some(n) = names.last() {
                    let pack = n.rsplit([':', '/']).next().unwrap_or(n).to_owned();
                    out.insert(pack, last == "true" || last.contains("DEFAULT_ENABLED") || last.contains("ALWAYS_ENABLED"));
                }
            }
        }
    }
    out
}

/// Puzzles-style built-in packs carried with the data (`data/<ns>/datapacks/<pack>/`, `assets/<ns>/resourcepacks/<pack>/`):
/// a pack the Java enables by default is merged into the crate's own `data/` and `assets/` (files the
/// mod already has win); an optional or unknown one stays where it is. One PORTING.md line each.
pub fn builtin_packs(dir: &Path, java: &[String]) -> Vec<String> {
    let defaults = builtin_pack_defaults(java);
    let mut lines = vec![];
    for (root, kind) in [("data", "datapacks"), ("assets", "resourcepacks")] {
        for ns in fs::read_dir(dir.join(root)).into_iter().flatten().flatten() {
            let packs = ns.path().join(kind);
            for pack in fs::read_dir(&packs).into_iter().flatten().flatten().filter(|p| p.path().is_dir()) {
                let name = pack.file_name().to_string_lossy().into_owned();
                let rel = format!("{root}/{}/{kind}/{name}/", ns.file_name().to_string_lossy());
                match defaults.get(&name) {
                    Some(true) => {
                        let mut n = 0;
                        for sub in ["data", "assets"] {
                            n += merge_tree(&pack.path().join(sub), &dir.join(sub));
                        }
                        let _ = fs::remove_dir_all(pack.path());
                        lines.push(format!("`{rel}` (enabled by default in the original): merged into the crate's `data/` and `assets/` ({n} files)"));
                    }
                    Some(false) => lines.push(format!("`{rel}` (optional in the original, off by default): not loaded; copy its `data/`/`assets/` into the crate's to ship it on, or into a world's `datapacks/` to offer it")),
                    None => lines.push(format!("`{rel}`: not loaded; no `registerBuiltInPack` call for it found in the Java (decompile to decide), so whether the original enables it is unknown")),
                }
            }
            let _ = fs::remove_dir(&packs);
        }
    }
    lines
}

/// A pack of the mod's own that `add_pack_finders` in `src/lib.rs` registers.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    /// Its folder in the crate (`assets/m/resourcepacks/dark`).
    pub path: String,
    /// The `PackType`s it is one of.
    pub kinds: Vec<&'static str>,
    /// Its name on the pack screen, as Rust.
    pub title: String,
    /// Always on, below the player's packs; else the player turns it on.
    pub on: bool,
}

/// The text from each `"name"` or `"<ns>:name"` in `java` to the end of its statement, and the Java files it is in.
fn statements_naming<'a>(java: &'a [String], name: &str) -> (Vec<&'a str>, Vec<&'a String>) {
    let (mut after, mut files) = (vec![], vec![]);
    for src in java {
        let n = after.len();
        for (i, m) in src.match_indices(&format!("{name}\"")) {
            let before = src[..i].rsplit('"').next().unwrap_or("");
            if before.is_empty() || (before.ends_with(':') && !before.contains([' ', '\n'])) {
                after.push(src[i + m.len()..].split(';').next().unwrap_or(""));
            }
        }
        if after.len() > n {
            files.push(src);
        }
    }
    (after, files)
}

/// The first `Component` in `code` as the Rust of a `Text`: a literal, or a key of `lang` (`"m.pack." + name`, a variable
/// standing for the pack's `name`).
fn component(code: &str, name: &str, lang: &BTreeSet<String>) -> Option<String> {
    let (at, call) = ["Component.literal(", "Component.nullToEmpty(", "Component.translatable("].iter().filter_map(|c| Some((code.find(c)?, *c))).min()?;
    let arg = code[at + call.len()..].split([')', ',']).next()?.trim();
    if !call.contains("translatable") {
        return arg.strip_prefix('"')?.strip_suffix('"').map(|t| format!("Text::literal({})", crate::generate::quote(t)));
    }
    let key: String = arg.split('+').map(str::trim).map(|p| p.strip_prefix('"').and_then(|p| p.strip_suffix('"')).unwrap_or(name)).collect();
    lang.contains(&key).then(|| format!("Text::translate({}, vec![])", crate::generate::quote(&key)))
}

/// Copies the packs a Fabric jar holds at `resourcepacks/<name>/` (`ResourceLoader.registerBuiltinPack`) to the crate, and
/// reads their titles and whether they start on from the Java. With a line for PORTING.md each.
pub fn jar_packs(jar: &Path, dir: &Path, id: &str, java: &[String]) -> Result<(Vec<Pack>, Vec<String>), String> {
    let mut zip = crate::archive::open(jar)?;
    let mut budget = horizon_port_pack::entry::Budget::archive();
    let mut packs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for n in crate::archive::names(&zip)? {
        if let Some((pack, file)) = n.strip_prefix("resourcepacks/").and_then(|r| r.split_once('/')).filter(|(_, f)| !f.is_empty() && !f.ends_with('/')) {
            packs.entry(pack.to_owned()).or_default().push(file.to_owned());
        }
    }
    // Without its metadata neither game loads one.
    packs.retain(|_, files| files.iter().any(|f| f == "pack.mcmeta"));
    let lang: BTreeSet<String> = fs::read(dir.join(format!("assets/{id}/lang/en_us.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&b).ok())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let registers = |t: &&String| t.contains(".registerBuiltin");
    let calls = |files: &mut dyn Iterator<Item = &String>| -> String {
        files.flat_map(|t| t.split(".registerBuiltin").skip(1)).map(|r| r.split(';').next().unwrap_or("")).collect::<Vec<_>>().join("\n")
    };
    let default_on = |t: &str| (t.contains("DEFAULT_ENABLED") || t.contains("ALWAYS_ENABLED"), t.contains(".NORMAL"));
    let (mut out, mut lines) = (vec![], vec![]);
    let alone = packs.len() == 1;
    for (name, files) in packs {
        let has = |top: &str| files.iter().any(|f| f.starts_with(top));
        let mut kinds = vec![];
        if has("assets/") {
            kinds.push("ClientResources");
        }
        if has("data/") {
            kinds.push("ServerData");
        }
        let path = if has("data/") { format!("data/{id}/datapacks/{name}") } else { format!("assets/{id}/resourcepacks/{name}") };
        let mut left = 0;
        for f in &files {
            let to = format!("{path}/{f}");
            let bytes = crate::archive::read(&mut zip, &format!("resourcepacks/{name}/{f}"), &mut budget, horizon_mod_package::content::MAX_FILE)?;
            if horizon_mod_package::content::check_path(&to).and_then(|()| horizon_mod_package::content::check_bytes(&to, &bytes)).is_err() {
                left += 1;
                continue;
            }
            let to = dir.join(to);
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        // The statement that names the pack, then the registrations of its file, then all of them.
        let (statements, sources) = statements_naming(java, &name);
        let places = [statements.join("\n"), calls(&mut sources.into_iter().filter(registers)), calls(&mut java.iter())];
        let title = places.iter().find_map(|p| component(p, &name, &lang)).or_else(|| {
            let named: Vec<&String> = lang.iter().filter(|k| k.to_lowercase().starts_with("resourcepack.") && !["desc", "description"].iter().any(|d| k.ends_with(d))).collect();
            (alone && named.len() == 1).then(|| format!("Text::translate({}, vec![])", crate::generate::quote(named[0])))
        });
        let on = match places.iter().map(|p| default_on(p)).find(|x| *x != (false, false)) {
            Some((true, false)) => Some(true),
            Some((false, true)) => Some(false),
            // a helper with a flag (`optionalPack(id("x"), title, true)`)
            _ => statements.iter().find_map(|s| Some(s.trim_end().strip_suffix(')')?.rsplit(',').next()?.trim()).and_then(|a| a.parse().ok())),
        };
        let mut line = format!(
            "`resourcepacks/{name}/`: carried to `{path}/`, registered by `add_pack_finders` in `src/lib.rs`, {}",
            match on {
                Some(true) => "always on as the original enables it by default (Horizon has no pack that starts on and can be turned off)",
                Some(false) => "off until the player turns it on, as in the original",
                None => "off until the player turns it on; the Java read does not tell whether the original enables it by default: check, and set `on`",
            }
        );
        if title.is_none() {
            line += "; its title was not found in the Java: check it";
        }
        if left > 0 {
            line += &format!("; {left} files the game refuses (their name or kind) left out");
        }
        lines.push(line);
        out.push(Pack { path, kinds, title: title.unwrap_or_else(|| format!("Text::literal({})", crate::generate::quote(&name))), on: on == Some(true) });
    }
    Ok((out, lines))
}

/// Config file names Horizon's `ConfigPath::owned_by` would refuse to give the mod, each with the name to use: a name
/// must be `<id>.<ext>`, `<id>-<rest>`, `<id>_<digits>[.<ext>]` or under `<id>/` (the id matched without regard to
/// ASCII case). From the Java's string literals ending in a config extension, and names built from a stem
/// (`resolve(name + ".json")` in a class built as `new Helper("stem", ..)`). `java` is the mod's own code, no packed jar's.
pub fn refused_config_names(java: &[String], mod_id: &str) -> Vec<String> {
    const EXT: [&str; 8] = [".properties", ".toml", ".json", ".json5", ".cfg", ".conf", ".yml", ".yaml"];
    let mut out = BTreeSet::new();
    let mut flag = |name: &str, how: &str| {
        if name.len() > 4 && !name.contains([' ', '%', '{', '\\']) && !config_owned(name, mod_id) {
            out.insert(format!("`{name}` ({how}): Horizon's ConfigPath refuses it for `{mod_id}`; use `{}`", config_name_for(name, mod_id)));
        }
    };
    for src in java {
        // Library code shaded into the mod names its own files, not the mod's config.
        if src.lines().find_map(|l| l.trim().strip_prefix("package ")).is_some_and(|p| crate::porting::in_shaded(p.trim_end_matches(';'))) {
            continue;
        }
        let pieces: Vec<&str> = src.split('"').collect();
        // `configDir.resolve("<id>")` in the file: its other `.resolve("x.json")` calls are inside the mod's own folder.
        let own_folder = src.contains(&format!("resolve(\"{mod_id}\")"));
        for (i, lit) in pieces.iter().enumerate().skip(1).step_by(2) {
            if !EXT.iter().any(|e| lit.ends_with(e)) || lit.contains(':') || lit.starts_with("assets/") || lit.starts_with("data/") || names_a_resource(pieces[i - 1]) {
                continue; // a URL, a namespaced id or a resource path (`id("config/blockmap.json")`), not a config file
            }
            if own_folder && pieces[i - 1].ends_with(".resolve(") {
                continue;
            }
            let lit = lit.trim_start_matches("config/");
            if !lit.starts_with('.') {
                flag(lit, "a string in the Java");
                continue;
            }
            // `<param> + ".json"`: the stems the class's constructor is given elsewhere (`new Helper("stem"`).
            let Some(class) = src.split(" class ").nth(1).and_then(|r| r.split(|c: char| !(c.is_alphanumeric() || c == '_')).next()) else { continue };
            let call = format!("new {class}(\"");
            for other in java {
                for stem in other.split(call.as_str()).skip(1).filter_map(|r| r.split('"').next()) {
                    flag(&format!("{stem}{lit}"), &format!("`new {class}(\"{stem}\")` + `{lit}` in the Java"));
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Whether the statement a string literal sits in (the Java before its opening quote) builds a resource id with it.
fn names_a_resource(before: &str) -> bool {
    let stmt = before.rsplit([';', '{', '}']).next().unwrap_or(before);
    ["Identifier", "ResourceLocation", "withPath(", "withDefaultNamespace(", "fromNamespaceAndPath(", "getResource("].iter().any(|k| stmt.contains(k))
        || stmt.match_indices("id(").any(|(i, _)| !stmt[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// The libraries (`depdup::LIBRARY_ALIASES` ids) of `libs` whose packages only config-screen classes use (crystalglow: YACL
/// in `CrystalFXScreen` alone, its file read with Gson), with those classes: the crate builds without them until the screen
/// is ported. A library no Java file names, or the library's own (packed) classes, decide nothing.
pub fn screen_only_libraries(java: &[String], libs: &[String]) -> Vec<(String, Vec<String>)> {
    let class_of = |t: &str| t.split(" class ").nth(1).or_else(|| t.split(" interface ").nth(1)).and_then(|r| r.split(|c: char| !(c.is_alphanumeric() || c == '_')).next()).unwrap_or("").to_owned();
    let screen = |t: &str, c: &str| ["Screen", "ModMenu", "Gui"].iter().any(|k| c.contains(k)) || t.contains("implements ModMenuApi");
    libs.iter()
        .filter_map(|id| {
            let pkgs: Vec<String> = crate::depdup::LIBRARY_ALIASES.iter().filter(|(l, _)| l == id).flat_map(|(_, n)| n.iter().filter(|n| n.contains('/')).map(|n| n.replace('/', "."))).collect();
            let own = |t: &str| t.lines().find_map(|l| l.trim().strip_prefix("package ")).is_some_and(|p| pkgs.iter().any(|k| format!("{p}.").starts_with(k.as_str())));
            let users: Vec<&String> = java.iter().filter(|t| !own(t) && pkgs.iter().any(|k| t.contains(k.as_str()))).collect();
            let classes: Vec<String> = users.iter().map(|t| class_of(t)).collect();
            (!users.is_empty() && users.iter().zip(&classes).all(|(t, c)| screen(t, c))).then(|| (id.clone(), classes))
        })
        .collect()
}

/// How `src` reads the config folder (or a config library), if it does.
fn config_read(src: &str) -> Option<&'static str> {
    // The config folder built in steps counts too (custom_glow: `gameDirectory.toPath().resolve("config").resolve("x.json")`).
    const READS: [&str; 12] = ["getConfigDir(", "FMLPaths.CONFIGDIR", "getConfigFolder(", "AutoConfig.register(", "ConfigClassHandler", "MidnightConfig.init(", "resolve(\"config\")", "resolve(\"config/", "Paths.get(\"config\"", "Path.of(\"config\"", "new File(\"config\"", "new File(\"config/"];
    READS.into_iter().find(|k| src.contains(k)).map(|k| k.trim_end_matches('('))
}

/// Client code: a client entry point, or a class of a `client` package or importing the game's client classes.
fn client_code(src: &str) -> bool {
    ["ClientModInitializer", "onInitializeClient", "FMLClientSetupEvent", "Dist.CLIENT", "import net.minecraft.client."].iter().any(|k| src.contains(k))
        || src.lines().find_map(|l| l.trim().strip_prefix("package ")).is_some_and(|p| p.trim_end_matches(';').split('.').any(|s| s == "client"))
}

/// The files a mod's main entry point (Fabric's `onInitialize`, a `@Mod` class: client and dedicated server) reaches through
/// the mod's own classes, client code left out.
/// shortcut: by the names a file imports or uses from its package, not by calls; a `ServiceLoader` class is not reached.
fn reached_from_main(java: &[String]) -> BTreeSet<usize> {
    let words = |s: &str| -> BTreeSet<String> { s.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(str::to_owned).collect() };
    let package = |s: &str| s.lines().find_map(|l| l.trim().strip_prefix("package ")).map_or(String::new(), |p| p.trim_end_matches(';').to_owned());
    let class = |s: &str| {
        s.lines().filter(|l| !l.trim_start().starts_with(['*', '/']) && !l.trim_start().starts_with("import ")).find_map(|l| {
            let w: Vec<&str> = l.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
            w.windows(2).find(|p| ["class", "interface", "enum", "record"].contains(&p[0])).map(|p| p[1].to_owned())
        })
    };
    let by_name: BTreeMap<String, usize> = java.iter().enumerate().filter_map(|(i, s)| Some((format!("{}.{}", package(s), class(s)?), i))).collect();
    let client: Vec<bool> = java.iter().map(|s| client_code(s)).collect();
    let mut todo: Vec<usize> = (0..java.len()).filter(|&i| java[i].contains("void onInitialize()") && java[i].contains(" ModInitializer") || java[i].contains("@Mod(") && !java[i].contains("Dist.CLIENT")).collect();
    let mut seen = BTreeSet::new();
    while let Some(i) = todo.pop() {
        if !seen.insert(i) {
            continue;
        }
        let mut packages = vec![package(&java[i])];
        let mut next = vec![];
        for import in java[i].lines().filter_map(|l| l.trim().strip_prefix("import ")) {
            let mut name = import.trim_start_matches("static ").trim_end_matches(';');
            if let Some(p) = name.strip_suffix(".*") {
                packages.push(p.to_owned());
            }
            // `import a.B.Inner;` and `import static a.B.X;` name a member of `a.B`
            loop {
                next.extend(by_name.get(name));
                let Some((outer, _)) = name.rsplit_once('.') else { break };
                name = outer;
            }
        }
        for w in words(&java[i]) {
            next.extend(packages.iter().filter_map(|p| by_name.get(&format!("{p}.{w}"))));
        }
        todo.extend(next.into_iter().copied().filter(|&n| !client[n] && !seen.contains(&n)));
    }
    seen
}

/// How the config folder is read from the main entry point (`onInitialize`, `@Mod`: both sides, clientsort's
/// `clientsort-server.json`): `register` reads it through `cx.config_files()`.
pub fn main_config_read(java: &[String]) -> Option<&'static str> {
    reached_from_main(java).into_iter().find_map(|i| config_read(&java[i]))
}

/// Why a client mod needs its config read on the first client tick: its Java reads the config folder (or a config
/// library) from a client entry point, and `client_setup` refuses `host.config_files()` (it runs in the load phase).
/// A read the main entry point reaches is `main_config_read`'s.
pub fn client_config_read(java: &[String]) -> Option<String> {
    let client = java.iter().any(|s| ["ClientModInitializer", "onInitializeClient", "FMLClientSetupEvent"].iter().any(|k| s.contains(k)));
    let main = reached_from_main(java);
    let found = (0..java.len()).filter(|i| !main.contains(i)).find_map(|i| config_read(&java[i]))?;
    client.then(|| {
        format!("the client config the Java reads (`{found}`): `client_setup` refuses `host.config_files()`, so read it once here on the first tick (a `std::sync::Once` or a flag)")
    })
}

/// `ConfigPath::owned_by` of the fork, for a `/`-separated name.
fn config_owned(name: &str, mod_id: &str) -> bool {
    let (first, rest) = name.split_once('/').unwrap_or((name, ""));
    match first.get(..mod_id.len()).filter(|h| h.eq_ignore_ascii_case(mod_id)).map(|_| &first[mod_id.len()..]) {
        Some("") => true,
        Some(tail) => {
            let numbered = tail.strip_prefix('_').is_some_and(|t| {
                let d = t.split('.').next().unwrap_or(t);
                !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
            });
            rest.is_empty() && (tail.starts_with(['.', '-']) || numbered)
        }
        None => false,
    }
}

/// The name a refused config file becomes: its stem spelled as the mod id (`animated-mojang-logo.json` ->
/// `animated_mojang_logo.json`), a suffix after `-` (`fallingleaves2.json` -> `fallingleaves-2.json`), else under `<id>/`.
fn config_name_for(name: &str, mod_id: &str) -> String {
    let norm = name.to_ascii_lowercase().replace('-', "_");
    match norm.strip_prefix(mod_id).filter(|_| !name.contains('/')) {
        Some(tail) if tail.is_empty() || tail.starts_with('.') => format!("{mod_id}{}", &name[name.len() - tail.len()..]),
        Some(tail) => format!("{mod_id}-{}", name[name.len() - tail.len()..].trim_start_matches(['_', '-'])),
        None => format!("{mod_id}/{name}"),
    }
}

/// Copies the files under `from` into `to`, keeping files `to` already has; the count copied.
fn merge_tree(from: &Path, to: &Path) -> usize {
    let mut n = 0;
    for e in fs::read_dir(from).into_iter().flatten().flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            n += merge_tree(&src, &dst);
        } else if !dst.exists() && fs::create_dir_all(to).is_ok() && fs::copy(&src, &dst).is_ok() {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_jar_whose_name_leaves_the_folder_is_not_listed() {
        let names = ["META-INF/jars/lib.jar", r"META-INF/jars/..\..\evil.jar", "META-INF/jars/../evil.jar"].map(str::to_owned);
        assert_eq!(nested_jars(&names), ["META-INF/jars/lib.jar"]);
    }

    #[test]
    fn a_lang_key_alone_makes_no_creative_tab() {
        let t = crate::convert::Scratch::new("tab").unwrap();
        let decl = t.0.join("data/m/horizon/block/barrier.json");
        fs::create_dir_all(decl.parent().unwrap()).unwrap();
        fs::write(&decl, "{}").unwrap();
        let lang = vec!["itemGroup.m.general".to_owned()];
        let mut a = Analysis::default();
        assert_eq!(creative_tab(&t.0, "m", "M", &lang, &a), None);
        assert!(!t.0.join("data/m/horizon/creative_tab").exists());
        a.creative_tab = true;
        assert!(creative_tab(&t.0, "m", "M", &lang, &a).is_some());
        assert!(t.0.join("data/m/horizon/creative_tab/general.json").is_file());
    }

    #[test]
    fn access_transformer_lines_become_mixin_rows() {
        let at = parse_access_transformer("# comment
public net.minecraft.server.MinecraftServer tickServer(Ljava/util/function/BooleanSupplier;)V # why
public-f net.minecraft.world.level.block.Block foo
not an at line
");
        assert_eq!(at.len(), 2);
        assert_eq!(at[0].class, "net.minecraft.server.MinecraftServer");
        let mut stubs = BTreeMap::new();
        let rows = access_transformer_rows(&at, "1.21.1", &mut stubs);
        assert!(rows[0].starts_with("access transformer `public net.minecraft.server.MinecraftServer.tickServer` -> "), "{rows:?}");
        assert!(rows[1].contains("`public-f net.minecraft.world.level.block.Block.foo`") && rows[1].ends_with("no mapped hook: needs a native mixin or a lookup"), "{rows:?}");
        // A whole-class AT finds the table's `Class` row with an empty member.
        let whole = access_transformer_rows(&parse_access_transformer("public net.minecraft.client.model.geom.ModelPart\n"), "1.21.1", &mut stubs);
        assert!(whole[0].contains("-> not needed in Horizon: "), "{whole:?}");
    }

    #[test]
    fn default_enabled_builtin_packs_merge_into_data() {
        let java = vec![
            "class A { static final Identifier REC = id(\"name_tag_recipe\");\n void f(C context) { context.registerBuiltInPack(REC, Component.literal(\"Name Tag\"), true);\n context.registerBuiltInPack(id(\"map\"), Component.literal(\"Map\"), false); } }".to_owned(),
        ];
        let d = builtin_pack_defaults(&java);
        assert_eq!(d.get("name_tag_recipe"), Some(&true));
        assert_eq!(d.get("map"), Some(&false));
        let t = crate::convert::Scratch::new("packs").unwrap();
        let put = |p: &str| {
            let f = t.0.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, "{}").unwrap();
        };
        put("data/m/datapacks/name_tag_recipe/data/m/recipe/name_tag.json");
        put("data/m/datapacks/name_tag_recipe/pack.mcmeta");
        put("data/m/datapacks/map/data/minecraft/x/map.json");
        put("data/m/datapacks/other/data/m/y.json");
        let lines = builtin_packs(&t.0, &java);
        assert!(t.0.join("data/m/recipe/name_tag.json").is_file() && !t.0.join("data/m/datapacks/name_tag_recipe").exists());
        assert!(t.0.join("data/m/datapacks/map/data/minecraft/x/map.json").is_file() && !t.0.join("data/minecraft/x/map.json").exists());
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("name_tag_recipe/` (enabled by default") && l.contains("(1 files)")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("map/` (optional")) && lines.iter().any(|l| l.contains("other/`: not loaded")), "{lines:?}");
    }

    #[test]
    fn packs_of_a_fabric_jar_are_carried_and_registered() {
        use std::io::Write;
        let t = crate::convert::Scratch::new("jarpacks").unwrap();
        let jar = t.0.join("m.jar");
        let mut z = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
        let packs = ["dark", "loop_a", "helper", "data_too", "flag", "unnamed"];
        for p in packs {
            for f in ["pack.mcmeta", "assets/minecraft/textures/x.png"] {
                z.start_file(format!("resourcepacks/{p}/{f}"), zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"{}").unwrap();
            }
        }
        for f in ["resourcepacks/data_too/data/m/x.json", "resourcepacks/dark/Read Me.txt", "resourcepacks/no_meta/assets/m/x.json"] {
            z.start_file(f, zip::write::SimpleFileOptions::default()).unwrap();
        }
        z.finish().unwrap();
        fs::create_dir_all(t.0.join("assets/m/lang")).unwrap();
        fs::write(t.0.join("assets/m/lang/en_us.json"), r#"{"m.pack.loop_a":"A","m.pack.helper.name":"H"}"#).unwrap();
        let java: Vec<String> = [
            r#"class A { void f() { ResourceLoader.registerBuiltinPack(Identifier.fromNamespaceAndPath("m", "dark"), c, Component.literal("Dark!"), PackActivationType.DEFAULT_ENABLED); } }"#,
            r#"class B { void f() { for (String p : new String[]{"loop_a"}) { ResourceLoader.registerBuiltinPack(id(p), c, Component.translatable("m.pack." + p), PackActivationType.NORMAL); } } }"#,
            r#"class C { void f() { this.registerBuiltinPack("helper"); }
               void registerBuiltinPack(String id) { P.registerBuiltinResourcePack(rl(id), Component.translatable("m.pack." + id + ".name")); } }"#,
            r#"class D { void f() { optional(res("flag"), Component.nullToEmpty("Flag"), true); optional(D.res("data_too"), Component.nullToEmpty("Data"), false); } }"#,
        ]
        .map(str::to_owned)
        .to_vec();
        let (got, lines) = jar_packs(&jar, &t.0, "m", &java).unwrap();
        let find = |n: &str| got.iter().find(|p| p.path.ends_with(n)).unwrap();
        assert_eq!(got.len(), packs.len(), "{lines:?}");
        assert_eq!(*find("dark"), Pack { path: "assets/m/resourcepacks/dark".into(), kinds: vec!["ClientResources"], title: r#"Text::literal("Dark!")"#.into(), on: true });
        assert_eq!((find("loop_a").title.as_str(), find("loop_a").on), (r#"Text::translate("m.pack.loop_a", vec![])"#, false));
        assert_eq!(find("helper").title, r#"Text::translate("m.pack.helper.name", vec![])"#);
        assert!(find("flag").on && !find("data_too").on);
        assert_eq!((find("data_too").path.as_str(), &find("data_too").kinds), ("data/m/datapacks/data_too", &vec!["ClientResources", "ServerData"]));
        assert!(!find("unnamed").on && lines.iter().any(|l| l.contains("unnamed") && l.contains("does not tell")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("/dark/") && l.contains("1 files the game refuses")), "{lines:?}");
        assert!(t.0.join("assets/m/resourcepacks/dark/assets/minecraft/textures/x.png").is_file() && t.0.join("data/m/datapacks/data_too/data/m/x.json").is_file());
    }

    #[test]
    fn config_names_horizon_refuses_are_flagged() {
        let java = vec![
            "a(\"bv_extra.toml\"); b(\"bv-client.toml\"); c(\"bv.json5\"); d(\"bv/a.json\"); e(\"config/other.cfg\"); f(\"bvx/a.json\"); g(\"bv_1.properties\"); h(\"BV.cfg\");".to_owned(),
        ];
        let v = refused_config_names(&java, "bv");
        assert_eq!(v, [
            "`bv_extra.toml` (a string in the Java): Horizon's ConfigPath refuses it for `bv`; use `bv-extra.toml`",
            "`bvx/a.json` (a string in the Java): Horizon's ConfigPath refuses it for `bv`; use `bv/bvx/a.json`",
            "`other.cfg` (a string in the Java): Horizon's ConfigPath refuses it for `bv`; use `bv/other.cfg`",
        ]);
        // animated_mojang_logo (the jar's id has dashes) and fallingleaves (a stem passed to a helper class)
        let v = refused_config_names(&["x.resolve(\"animated-mojang-logo.json\")".to_owned()], "animated_mojang_logo");
        assert!(v[0].ends_with("use `animated_mojang_logo.json`"), "{v:?}");
        let java = vec![
            "public class GsonConfigHelper { GsonConfigHelper(String configName) { p = dir.resolve(configName + \".json\"); } }".to_owned(),
            "a = new GsonConfigHelper(\"fallingleaves2\", GSON); b = new GsonConfigHelper(\"fallingleaves\", GSON);".to_owned(),
        ];
        assert_eq!(refused_config_names(&java, "fallingleaves"), ["`fallingleaves2.json` (`new GsonConfigHelper(\"fallingleaves2\")` + `.json` in the Java): Horizon's ConfigPath refuses it for `fallingleaves`; use `fallingleaves-2.json`"]);
        // presencefootsteps: resource ids and a URL are no config files
        let java = vec!["Path dir = getConfigDir().resolve(\"presencefootsteps\"); c = new C(dir.resolve(\"userconfig.json\"));".to_owned()];
        assert!(refused_config_names(&java, "presencefootsteps").is_empty());
        assert_eq!(refused_config_names(&["x.resolve(\"userconfig.json\")".to_owned()], "presencefootsteps").len(), 1);
        let java = vec![
            "static final Identifier MAP = PresenceFootsteps.id(\"config/blockmap.json\"); String U = \"https://x.org/latest.json\"; a = ResourceLocation.fromNamespaceAndPath(ID,\n \"acoustics.json\"); c(\"pf.toml\");".to_owned(),
        ];
        assert_eq!(refused_config_names(&java, "presencefootsteps"), ["`pf.toml` (a string in the Java): Horizon's ConfigPath refuses it for `presencefootsteps`; use `presencefootsteps/pf.toml`"]);
    }

    #[test]
    fn config_names_of_packed_and_shaded_libraries_are_not_the_mods() {
        // skinlayers3d: 26 names of the packed sentry and trender, one of its own
        let t = crate::convert::Scratch::new("packed-config").unwrap();
        for (f, text) in [
            ("dev/m/ModBase.java", "package dev.m;\nclass ModBase { File f = new File(\"config\", \"skinlayers.json\"); }"),
            ("_jars/transition-1/dev/sentry/Loader.java", "package dev.sentry;\nclass Loader { String F = \"sentry.properties\"; }"),
            ("dev/m/kotlin_shaded/K.java", "package dev.m.kotlin_shaded;\nclass K { String F = \"kotlin-meta.json\"; }"),
        ] {
            let p = t.0.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let (java, own) = crate::registry::own_then_packed(&t.0);
        assert_eq!((java.len(), own), (3, 2));
        let v = refused_config_names(&java[..own], "skinlayers3d");
        assert!(v.len() == 1 && v[0].starts_with("`skinlayers.json`"), "{v:?}");
    }

    #[test]
    fn libraries_only_the_config_screen_uses_are_found() {
        let java = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let libs = vec!["yet_another_config_lib_v3".to_owned(), "cloth_config".to_owned()];
        // crystalglow: YACL in the screen only, Cloth nowhere
        let crystal = java(&["package me.c.config;\nimport dev.isxander.yacl3.api.YetAnotherConfigLib;\npublic class CrystalFXScreen { }", "package me.c;\nimport com.google.gson.Gson;\npublic class CrystalFXConfigManager { }", "package dev.isxander.yacl3.api;\npublic class YetAnotherConfigLib { }"]);
        assert_eq!(screen_only_libraries(&crystal, &libs), [("yet_another_config_lib_v3".to_owned(), vec!["CrystalFXScreen".to_owned()])]);
        // twod_projectiles: Cloth's AutoConfig in the config class too: kept
        let twod = java(&["package t;\nimport me.shedaniel.autoconfig.ConfigData;\npublic class TwoDProjectilesConfig implements ConfigData { }", "package t;\nimport me.shedaniel.autoconfig.AutoConfig;\npublic class ModMenuIntegration implements ModMenuApi { }"]);
        assert!(screen_only_libraries(&twod, &libs).is_empty());
    }

    #[test]
    fn a_client_config_is_read_on_the_first_tick() {
        let java = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
        let why = client_config_read(&java("class C implements ClientModInitializer { public void onInitializeClient() { Config.load(); } }", "p = FabricLoader.getInstance().getConfigDir().resolve(\"m.json\");")).unwrap();
        assert!(why.contains("`getConfigDir`") && why.contains("client_setup` refuses"), "{why}");
        assert_eq!(client_config_read(&java("class S implements ModInitializer {}", "getConfigDir()")), None, "a common mod's config is no client matter");
        assert_eq!(client_config_read(&java("ClientModInitializer", "nothing")), None);
        let steps = "static final Path FILE = Minecraft.getInstance().gameDirectory.toPath().resolve(\"config\").resolve(\"m.json\");";
        assert!(client_config_read(&java("class C implements ClientModInitializer {}", steps)).is_some_and(|w| w.contains("`resolve(\"config\")`")), "custom_glow's stepwise path");
        assert!(client_config_read(&java("ClientModInitializer", "new File(\"config/m.json\")")).is_some());
    }

    #[test]
    fn a_config_the_main_entry_point_reads_is_read_in_register() {
        let all = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // clientsort: `ClientSortFabric.onInitialize` -> `ClientSort.init` -> `ServerConfig`; the client's own `Config` stays on the tick
        let server = all(&[
            "package a;\nimport a.command.Commands;\npublic class SortFabric implements ModInitializer { public void onInitialize() { Sort.init(); } }",
            "package a;\nimport a.config.ServerConfig;\npublic class Sort { static void init() { ServerConfig.getAndSave(); } }",
            "package a.config;\npublic class ServerConfig { Path DIR = Services.getConfigDir(); }",
        ]);
        assert_eq!(main_config_read(&server), Some("getConfigDir"));
        assert_eq!(client_config_read(&server), None);
        let mut both = server.clone();
        both.extend(all(&[
            "package a.client;\npublic class SortFabric implements ClientModInitializer { public void onInitializeClient() { Config.load(); } }",
            "package a.client;\npublic class Config { Path DIR = Services.getConfigDir(); }",
        ]));
        assert_eq!(main_config_read(&both), Some("getConfigDir"));
        assert!(client_config_read(&both).is_some());
        // read by the client only, also when the main entry point names the client class
        let client = all(&[
            "package a;\nimport a.client.Config;\npublic class M implements ModInitializer { public void onInitialize() { if (client()) Config.load(); } }",
            &both[3],
            &both[4],
        ]);
        assert_eq!(main_config_read(&client), None);
        assert!(client_config_read(&client).is_some());
        let neo = all(&["package a;\n@Mod(\"m\")\npublic class M { M() { Path p = FMLPaths.CONFIGDIR.get(); } }"]);
        assert_eq!(main_config_read(&neo), Some("FMLPaths.CONFIGDIR"));
        // The first tick still reads it when only a client entry point does.
        assert_eq!(client_config_read(&neo), None);
    }

    #[test]
    fn tag_refs_find_both_spellings() {
        let v = json!({"ingredient": "#c:gems/ruby", "k": [{"tag": "c:dyes/red"}, "minecraft:stick", "#minecraft:logs"]});
        let mut out = vec![];
        tag_refs(&v, &mut out);
        out.sort();
        assert_eq!(out, ["c:dyes/red", "c:gems/ruby"]);
    }

    #[test]
    fn overrides_map_where_a_hook_exists() {
        let b = "net/minecraft/world/level/block/Block";
        assert!(matches!(override_answer(b, "onPlace"), Answer::Hook(["on_block_state_change"])));
        assert!(matches!(override_answer(b, "getSoundType"), Answer::Hook(["sound_type"])));
        for (class, method, hook) in [("inventory/AbstractContainerMenu", "quickMoveStack", "menu_quick_move"), ("inventory/Slot", "mayPlace", "menu_slot_rules"), ("entity/Entity", "startSeenByPlayer", "send_pairing_data")] {
            assert!(matches!(override_answer(&format!("net/minecraft/world/{class}"), method), Answer::Hook([h]) if *h == hook && hooks::get(hook).is_some()), "{method}");
        }
        assert!(matches!(override_answer("net/minecraft/world/entity/Entity", "addAdditionalSaveData"), Answer::Data(_)));
        assert_eq!(mixin_route("net/minecraft/server/MinecraftServer", "tickServer", "TAIL"), MixinRoute::Hooks(vec!["server_tick"]));
    }
}

#[cfg(test)]
mod mixin_table_tests {
    use super::*;

    const MINECRAFT: &str = "net/minecraft/client/Minecraft";

    #[test]
    fn the_hopper_table_adds_targets_and_the_built_in_ones_win() {
        assert_eq!(
            mixin_route("net/minecraft/world/entity/projectile/arrow/AbstractArrow", "onHitEntity", ""),
            MixinRoute::Hooks(vec!["projectile_impact"])
        );
        assert_eq!(mixin_route("net/minecraft/world/entity/Entity", "tick", "HEAD"), MixinRoute::Hooks(vec!["entity_tick_pre"]));
        assert_eq!(mixin_route("a/b/NoSuch", "nothing", ""), MixinRoute::Unmapped);
    }

    #[test]
    fn a_shared_row_is_an_unverified_route_with_its_issue() {
        let rows = parse_shared(
            "issue\trank\tclass\tmember\tmods_using\tkinds\tstatus\thorizon\tselector\tevidence\tnotes\n\
             7\tport:m\tnet/minecraft/world/A\tdoIt\t1\tinject\thook\tserver_tick\t\t\tper tick\n",
        );
        assert_eq!(rows.get("A#doIt").map(String::as_str), Some("hook server_tick: per tick (shared in issue 7)"));
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn a_candidate_hook_declaration_is_stubbed() {
        let mut stubs = BTreeMap::new();
        let route = MixinRoute::Candidate("crates/horizon-client/src/entities.rs:1017 fn can_merge; crates/horizon-mod-vocab/src/hooks/experience_orb_can_merge.rs:52 item".into());
        let text = route_text(&route, &mut stubs, "MixinOrb.canMerge");
        assert!(text.starts_with("candidate (hooks `experience_orb_can_merge`)"), "{text}");
        assert_eq!(stubs.get("experience_orb_can_merge").map(Vec::len), Some(1));
    }

    #[test]
    fn a_candidate_only_engine_code_handles_is_a_gap() {
        let mut stubs = BTreeMap::new();
        let route = MixinRoute::Candidate("crates/horizon-client-render/src/particles/explosions.rs:66 fn explosion".into());
        let text = route_text(&route, &mut stubs, "M.handleExplosion");
        assert!(text.starts_with("Horizon gap: no hook") && text.contains("explosions.rs:66"), "{text}");
        assert!(stubs.is_empty());
    }

    #[test]
    fn a_member_only_the_candidates_know_is_a_candidate_route() {
        match mixin_route("net/minecraft/world/level/block/DropperBlock", "dispenseFrom(Lnet/minecraft/server/level/ServerLevel;)V", "") {
            MixinRoute::Candidate(places) => assert!(places.contains("crates/"), "{places}"),
            other => panic!("expected a candidate, got {other:?}"),
        }
    }

    #[test]
    fn a_hook_row_of_the_fork_table_gives_its_hooks() {
        assert_eq!(
            mixin_route("net/minecraft/client/Camera", "move", ""),
            MixinRoute::Hooks(vec!["camera_pose", "camera_distance"])
        );
    }

    #[test]
    fn sound_invokes_the_local_player_tick_and_is_dedicated_server_have_porter_routes() {
        let hooks = |r: MixinRoute| match r {
            MixinRoute::Hooks(h) => h,
            other => panic!("expected hooks, got {other:?}"),
        };
        assert_eq!(hooks(mixin_route("net/minecraft/world/entity/LightningBolt", "tick", "INVOKE Level.playLocalSound")), ["play_sound"]);
        for invoked in ["setDayTime", "wakeUpAllPlayers", "resetWeatherCycle"] {
            assert_eq!(hooks(mixin_route("net/minecraft/server/level/ServerLevel", "tick(Ljava/util/function/BooleanSupplier;)V", &format!("INVOKE ServerLevel.{invoked}"))), ["sleep_finished_time"]);
        }
        assert_eq!(hooks(mixin_route("net/minecraft/server/level/ServerLevel", "tick", "TAIL")), ["level_tick_post"]);
        assert_eq!(hooks(mixin_route("net/minecraft/client/renderer/WeatherEffectRenderer", "tickRainParticles", "INVOKE ClientLevel.playLocalSound")), ["play_sound", "client_tick_post"]);
        assert_eq!(hooks(mixin_route("net/minecraft/client/player/LocalPlayer", "tick", "RETURN")), ["client_tick_post"]);
        assert_eq!(hooks(mixin_route("net/minecraft/client/player/LocalPlayer", "tick", "TAIL")), ["client_tick_post"]);
        assert!(matches!(mixin_route("net/minecraft/server/MinecraftServer", "isDedicatedServer", "HEAD"), MixinRoute::Host { horizon, .. } if horizon.contains("server_started") && horizon.contains("dedicated")));
        assert_eq!(crate::analyze::short_member("Lnet/minecraft/world/level/Level;playLocalSound(DDDLnet/minecraft/sounds/SoundEvent;)V"), "Level.playLocalSound");
        let mut stubs = BTreeMap::new();
        assert!(route_text(&MixinRoute::Hooks(vec!["play_sound"]), &mut stubs, "m").contains("play_local_sound"));
    }

    #[test]
    fn a_native_row_gives_the_target_path_for_a_native_mixin() {
        let target = "horizon_client::game::inventory_slots::Game<'_>::draw_slot_item";
        match mixin_route("net/minecraft/client/gui/screens/inventory/AbstractContainerScreen", "renderSlot", "HEAD") {
            MixinRoute::Native { target: t, .. } => assert_eq!(t, target),
            other => panic!("expected a native route, got {other:?}"),
        }
    }

    #[test]
    fn minecraft_tick_at_head_is_client_tick_pre_and_at_tail_post() {
        assert_eq!(mixin_route("net/minecraft/client/gui/Gui", "render", "HEAD"), MixinRoute::Hooks(vec!["register_gui_layers", "gui_layer_draw", "gui_layer_pre"]));
        assert_eq!(mixin_route("net/minecraft/server/packs/repository/ServerPacksSource", "createPackRepository", "RETURN"), MixinRoute::Hooks(vec!["data_pack_files"]));
        assert!(matches!(mixin_route("net/minecraft/client/gui/screens/inventory/AbstractContainerScreen", "renderFloatingItem", "HEAD"), MixinRoute::Gap(_)));
        // batch M: vanilla projectile, falling-block and TNT renderers and the stuck-arrow layer name the closest hooks
        for (c, m) in [("entity/ArrowRenderer", "submit"), ("entity/FallingBlockRenderer", "extractRenderState"), ("entity/TntRenderer", "submit"), ("entity/layers/StuckInBodyLayer", "submitStuckItem")] {
            match mixin_route(&format!("net/minecraft/client/renderer/{c}"), m, "HEAD") {
                MixinRoute::Gap(n) => assert!(n.contains("register_entity_") && n.contains("render_entity_models"), "{c}: {n}"),
                r => panic!("{c}: {r:?}"),
            }
        }
        assert_eq!(mixin_route(MINECRAFT, "tick", "HEAD"), MixinRoute::Hooks(vec!["client_tick_pre"]));
        assert_eq!(mixin_route(MINECRAFT, "tick", "TAIL"), MixinRoute::Hooks(vec!["client_tick_post"]));
        // The jar's injection target carries its descriptor.
        assert_eq!(mixin_route(MINECRAFT, "tick()V", "HEAD"), MixinRoute::Hooks(vec!["client_tick_pre"]));
        assert!(matches!(mixin_route(MINECRAFT, "pickBlock()V", "INVOKE"), MixinRoute::Hooks(h) if h.contains(&"interaction_key_mapping_triggered")));
    }

    #[test]
    fn a_1_21_1_name_resolves_through_the_alias_to_the_hopper_row() {
        assert_eq!(hopper_hooks("GuiGraphics", "renderItemDecorations"), ["item_decorations"]);
        assert_eq!(hopper_hooks("Camera", "setup"), ["camera_pose"]);
        assert_eq!(hopper_hooks(MINECRAFT.rsplit('/').next().unwrap(), "pickBlock"), ["interaction_key_mapping_triggered"]);
    }

    #[test]
    fn render_methods_find_their_26_x_extract_names() {
        let names = |c, m| aliases(c, m).map(|(c, m)| format!("{c}.{m}")).collect::<Vec<_>>();
        assert_eq!(names("ChatScreen", "render"), ["ChatScreen.extractRenderState", "ChatScreen.extract"]);
        assert_eq!(names("AbstractButton", "renderWidget")[0], "AbstractButton.extractWidgetRenderState");
        assert_eq!(names("Gui", "renderSlot"), ["Hud.extractSlot"]);
        assert!(names("Block", "renderer").is_empty());
        assert!(matches!(mixin_route("net/minecraft/client/gui/screens/ConnectScreen", "render", "INVOKE"), MixinRoute::Candidate(p) if p.contains("level_loading.rs")));
    }
}

#[cfg(test)]
mod mixin_names_tests {
    use super::*;

    #[test]
    fn a_1_20_1_named_target_finds_the_canonical_row() {
        let camera = "net/minecraft/client/Camera";
        assert_eq!(
            mixin_route_in("[1.20.1,1.21)", camera, "move(DDD)V", ""),
            MixinRoute::Hooks(vec!["camera_pose", "camera_distance"])
        );
        // a version with no file keeps the old behaviour
        assert_eq!(mixin_route_in("1.19.2", camera, "move", ""), mixin_route(camera, "move", ""));
    }

    #[test]
    fn a_renamed_member_reaches_the_canonical_row() {
        let tl = "net/minecraft/tags/TagLoader";
        assert_eq!(crate::mixin_names::translate("1.21.3", tl, "tryBuildTag(Ljava/util/Map;)V").map(|t| t.1).as_deref(), Some("build"));
        assert_eq!(mixin_route_in("1.21.3", tl, "tryBuildTag", ""), mixin_route(tl, "build", ""));
        assert_ne!(mixin_route_in("1.21.3", tl, "tryBuildTag", ""), MixinRoute::Unmapped);
        // the member is missing in 1.20.1's mappings: reported
        assert!(crate::mixin_names::missing_in("1.20.1").iter().any(|m| m.1 == "byType"));
    }

    #[test]
    fn a_row_keyed_by_a_newer_name_is_found() {
        // 1.21.11 maps AvatarRenderer back to 1.21.1's PlayerRenderer, which has no `<init>` row; the
        // table's row is keyed by the newer name.
        let r = mixin_route_in("1.21.11", "net/minecraft/client/renderer/entity/player/AvatarRenderer", "<init>", "");
        assert!(matches!(&r, MixinRoute::Hooks(h) if h.contains(&"register_entity_layers")), "{r:?}");
    }

    #[test]
    fn loader_internal_and_empty_mixins_are_labelled() {
        let mut a = Analysis::default();
        a.mixins.insert(crate::analyze::Mixin {
            class: "p/CapMixin".into(),
            targets: vec!["net/neoforged/neoforge/capabilities/CapabilityHooks".into()],
            injections: vec![("Inject".into(), "initCapabilities".into(), "HEAD".into())],
            empty: vec![false],
        });
        a.mixins.insert(crate::analyze::Mixin {
            class: "p/NopMixin".into(),
            targets: vec!["net/minecraft/world/level/block/Block".into()],
            injections: vec![("Inject".into(), "zzzNoSuchMethod".into(), "HEAD".into())],
            empty: vec![true],
        });
        let (_, mixins, _) = behaviour(&a, "1.21.1");
        assert!(mixins.iter().any(|m| m.contains("CapMixin") && m.contains("loader internal, not a vanilla member") && !m.contains("no mapped hook")), "{mixins:?}");
        assert!(mixins.iter().any(|m| m.contains("NopMixin") && m.contains("empty handler")), "{mixins:?}");
        a.mixins.insert(crate::analyze::Mixin {
            class: "p/SodiumMixin".into(),
            targets: vec!["net/caffeinemc/mods/sodium/client/render/chunk/compile/pipeline/BlockRenderer".into()],
            injections: vec![("Inject".into(), "renderModel".into(), "HEAD".into())],
            empty: vec![false],
        });
        let (_, mixins, _) = behaviour(&a, "1.21.1");
        assert!(mixins.iter().any(|m| m.contains("SodiumMixin") && m.contains("compatibility patch on another mod (`net/caffeinemc/mods/sodium/client/render/chunk/compile/pipeline`)")), "{mixins:?}");
    }

    #[test]
    fn input_mixins_that_match_key_mappings_name_the_binding_reads() {
        let mut a = Analysis::default();
        let screen = |class: &str| crate::analyze::Mixin {
            class: class.into(),
            targets: vec!["net/minecraft/client/gui/screens/inventory/AbstractContainerScreen".into()],
            injections: ["mouseClicked(Lnet/minecraft/client/input/MouseButtonEvent;Z)Z", "keyPressed", "render"].map(|m| ("Inject".to_owned(), m.to_owned(), "HEAD".to_owned())).into(),
            empty: vec![false; 3],
        };
        a.mixins.extend([screen("p/SortMixin"), screen("p/OtherMixin")]);
        a.key_mapping_mixins.insert("p/SortMixin".into());
        let (_, mixins, _) = behaviour(&a, "1.21.11");
        let row = |c: &str| mixins.iter().find(|m| m.contains(c)).unwrap();
        assert_eq!(row("SortMixin").matches("`host.mod_key(mod_id, id)`").count(), 2, "both input methods, not render: {}", row("SortMixin"));
        assert!(row("SortMixin").contains("`host.all_keybinds()`") && row("SortMixin").contains("`screen_key_pressed_pre`"));
        assert!(!row("OtherMixin").contains("mod_key"), "{}", row("OtherMixin"));
    }

    #[test]
    fn accessors_say_read_write_or_gap_and_post_effect_mixins_get_set_screen_post_effect() {
        let mut a = Analysis::default();
        a.mixins.insert(crate::analyze::Mixin {
            class: "p/PostChainAccessor".into(),
            targets: vec!["net/minecraft/client/renderer/PostChain".into()],
            injections: vec![("Accessor".into(), "zzzPasses".into(), String::new())],
            empty: vec![false],
        });
        a.mixins.insert(crate::analyze::Mixin {
            class: "p/GameRendererMixin".into(),
            targets: vec!["net/minecraft/client/renderer/GameRenderer".into()],
            injections: vec![("Inject".into(), "render".into(), "TAIL".into())],
            empty: vec![false],
        });
        let (_, mixins, _) = behaviour(&a, "1.21.11");
        let acc = mixins.iter().find(|m| m.contains("PostChainAccessor")).unwrap();
        assert!(acc.contains("Accessor `zzzPasses` -> accessor: use the Horizon read/write of `zzzPasses`") && acc.contains("or a gap"), "{acc}");
        let gr = mixins.iter().find(|m| m.contains("GameRendererMixin")).unwrap();
        assert!(!gr.contains("set_screen_post_effect"), "no PostChain in the mod: {gr}");
        a.post_chain = true;
        let (_, mixins, _) = behaviour(&a, "1.21.11");
        let gr = mixins.iter().find(|m| m.contains("GameRendererMixin")).unwrap();
        assert!(gr.contains("set_screen_post_effect") && gr.contains("render_frame_post"), "{gr}");
    }
}

#[cfg(test)]
mod addon_tests {
    #[test]
    fn an_addon_does_not_register_its_parents_recipe_types() {
        let t = crate::convert::Scratch::new("addon").unwrap();
        for (p, ty) in [("data/create/recipe/a.json", "create:milling"), ("data/addon/recipe/b.json", "addon:channeling")] {
            let f = t.0.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, format!("{{\"type\":\"{ty}\"}}")).unwrap();
        }
        let own = ["addon".to_string(), "create".to_string()];
        let owners = super::recipe_type_owners(&own, &["create".into(), "minecraft".into()], "addon");
        let (mine, foreign) = super::recipe_types(&t.0, &owners);
        assert_eq!(mine.keys().collect::<Vec<_>>(), ["addon:channeling"]);
        assert_eq!(foreign.keys().collect::<Vec<_>>(), ["create:milling"]);
    }
}

#[cfg(test)]
mod menu_name_tests {
    #[test]
    fn an_inner_class_menu_gets_a_packer_safe_file_name() {
        let t = crate::convert::Scratch::new("menu").unwrap();
        let mut a = crate::analyze::Analysis::default();
        a.menus.insert("a/b/BlockEntityAutoCrafter$InnerMenu".into());
        super::menus(&t.0, "tm", &a);
        assert!(t.0.join("data/tm/horizon/menu/block_entity_auto_crafter__inner.json").is_file());
    }
}

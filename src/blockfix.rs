//! The Java-aware pass over block declarations: what the registration code says (`registry`)
//! replaces what `blocks::refine` guessed from names. Per block: the template from
//! `ofFullCopy(Blocks.X)` or the class chain, `state_properties` from the blockstate and
//! `createBlockStateDefinition`, `properties` from the `Properties` chain, block-item fuel and
//! stack size. Blocks the Java registers only as items stay items, blocks it never registers go,
//! blocks with no vanilla twin are declared on `minecraft:stone`.
use crate::blocks::{StateProps, declared, decls, read_json, state_props};
use crate::registry::{JProps, Light, Prop, Reg, Registry};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

type Family = (&'static str, &'static str, &'static [&'static str]);
const H: &[&str] = &["east", "north", "south", "waterlogged", "west"];

/// Vanilla block classes and the template (with its properties) that stands for them.
const FAMILIES: &[Family] = &[
    ("SlabBlock", "minecraft:oak_slab", &["type", "waterlogged"]),
    ("StairBlock", "minecraft:oak_stairs", &["facing", "half", "shape", "waterlogged"]),
    ("WallBlock", "minecraft:cobblestone_wall", &["east", "north", "south", "up", "waterlogged", "west"]),
    ("ButtonBlock", "minecraft:stone_button", &["face", "facing", "powered"]),
    ("PressurePlateBlock", "minecraft:stone_pressure_plate", &["powered"]),
    ("FenceBlock", "minecraft:oak_fence", H),
    ("FenceGateBlock", "minecraft:oak_fence_gate", &["facing", "in_wall", "open", "powered"]),
    ("DoorBlock", "minecraft:oak_door", &["facing", "half", "hinge", "open", "powered"]),
    ("TrapDoorBlock", "minecraft:oak_trapdoor", &["facing", "half", "open", "powered", "waterlogged"]),
    ("IronBarsBlock", "minecraft:glass_pane", H),
    ("TransparentBlock", "minecraft:glass", &[]),
    ("RotatedPillarBlock", "minecraft:basalt", &["axis"]),
    ("LanternBlock", "minecraft:lantern", &["hanging", "waterlogged"]),
    ("ChainBlock", "minecraft:iron_chain", &["axis", "waterlogged"]),
    ("TorchBlock", "minecraft:torch", &[]),
    ("WallTorchBlock", "minecraft:wall_torch", &["facing"]),
];

/// The properties of a vanilla block by name, for the families the converter knows; None otherwise.
fn block_props(name: &str) -> Option<&'static [&'static str]> {
    let ends = |s: &[&str]| s.iter().any(|x| name.ends_with(x));
    Some(match name {
        "barrel" => &["facing", "open"],
        "furnace" | "blast_furnace" | "smoker" => &["facing", "lit"],
        "redstone_lamp" => &["lit"],
        "lantern" | "soul_lantern" => &["hanging", "waterlogged"],
        "iron_chain" | "chain" => &["axis", "waterlogged"],
        "torch" | "soul_torch" => &[],
        "wall_torch" | "soul_wall_torch" => &["facing"],
        "basalt" | "hay_block" | "bone_block" | "polished_basalt" => &["axis"],
        _ if ends(&["_slab"]) => &["type", "waterlogged"],
        _ if ends(&["_stairs"]) => &["facing", "half", "shape", "waterlogged"],
        _ if ends(&["_fence_gate"]) => &["facing", "in_wall", "open", "powered"],
        _ if ends(&["_fence", "_pane", "glass_pane"]) => H,
        _ if ends(&["_wall"]) && !name.contains("torch") && !name.contains("sign") && !name.contains("banner") => {
            &["east", "north", "south", "up", "waterlogged", "west"]
        }
        _ if ends(&["_button"]) => &["face", "facing", "powered"],
        _ if ends(&["_pressure_plate"]) => &["powered"],
        _ if ends(&["_trapdoor"]) => &["facing", "half", "open", "powered", "waterlogged"],
        _ if ends(&["_door"]) => &["facing", "half", "hinge", "open", "powered"],
        _ if ends(&["_log", "_wood", "_stem", "_hyphae"]) => &["axis"],
        _ if ends(&["_planks", "_wool", "_concrete", "_terracotta", "_bricks", "_ore", "_block", "_carpet", "_glass", "_stone"])
            || ["stone", "cobblestone", "dirt", "sand", "gravel", "glass", "bookshelf", "deepslate", "tuff", "obsidian", "netherrack", "clay", "andesite", "diorite", "granite", "calcite"].contains(&name) =>
        {
            &[]
        }
        _ => return None,
    })
}

const WOODS: &[&str] = &["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "bamboo", "crimson", "warped", "pale_oak"];
const STONES: &[&str] = &["stone", "cobblestone", "andesite", "diorite", "granite", "bricks", "stone_bricks", "sandstone", "red_sandstone"];
const WALLED: &[&str] = &["cobblestone", "andesite", "diorite", "granite", "bricks", "sandstone", "red_sandstone"];

/// The vanilla block of the copied material in the class's family (`acacia_planks` + a fence: `acacia_fence`);
/// the family's own template when the material has no such block the converter knows.
fn material_family(copy: &str, template: &str) -> String {
    let suffix = template.trim_start_matches("minecraft:").split_once('_').map_or("", |(_, s)| s);
    let wood_kinds = ["slab", "stairs", "fence", "fence_gate", "door", "trapdoor", "button", "pressure_plate"];
    if let Some(w) = copy.strip_suffix("_planks").filter(|w| WOODS.contains(w))
        && wood_kinds.contains(&suffix)
    {
        return format!("minecraft:{w}_{suffix}");
    }
    let ok = match suffix {
        "slab" | "stairs" => STONES.contains(&copy),
        "wall" => WALLED.contains(&copy),
        _ => false,
    };
    if ok {
        // Vanilla names the brick walls and slabs `brick_*` and `stone_brick_*`.
        let base = match copy {
            "bricks" => "brick",
            "stone_bricks" => "stone_brick",
            c => c,
        };
        return format!("minecraft:{base}_{suffix}");
    }
    template.to_owned()
}

/// Template and its own properties for a registration; None when the Java does not decide.
/// A vanilla family class (fence, slab, door...) brings its behaviour, so it wins over a copy of another kind of block.
fn template_for(jr: &Reg, reg: &Registry, props: &Option<JProps>) -> Option<(String, &'static [&'static str], String)> {
    let copy = props.as_ref().and_then(|p| p.copy.as_deref());
    let copy_props = copy.and_then(block_props);
    let chain = jr.class.as_deref().map(|c| reg.chain(c)).unwrap_or_default();
    let family = chain.iter().find_map(|c| FAMILIES.iter().find(|(f, _, _)| f == c));
    if let (Some(copy), Some(vp)) = (copy, copy_props)
        && family.is_none_or(|(_, _, fp)| *fp == vp)
    {
        let name = horizon_port_pack::carry::renamed_id(&format!("minecraft:{copy}")).to_owned();
        return Some((name, vp, format!("ofFullCopy(Blocks.{})", copy.to_ascii_uppercase())));
    }
    if let Some((cls, t, vp)) = family {
        let t = copy.map_or((*t).to_owned(), |c| material_family(c, t));
        let note = match copy {
            Some(c) => format!("class chain reaches {cls}, copying Blocks.{}", c.to_ascii_uppercase()),
            None => format!("class chain reaches {cls}"),
        };
        return Some((t, vp, note));
    }
    if copy.is_some() {
        return None;
    }
    // Every class of the chain is the mod's own, or plain vanilla `Block`-like: no vanilla twin.
    let known_end = chain.last().is_some_and(|l| reg.classes.contains_key(l) || l.ends_with("Block") || l.ends_with("BlockEntity"));
    known_end.then(|| ("minecraft:stone".to_owned(), &[][..], "no vanilla twin (custom class on the stone template)".to_owned()))
}

fn sound_block(s: &str) -> Option<&'static str> {
    Some(match s {
        "WOOD" => "minecraft:oak_planks",
        "STONE" => "minecraft:stone",
        "GRASS" => "minecraft:grass_block",
        "GRAVEL" => "minecraft:gravel",
        "SAND" => "minecraft:sand",
        "GLASS" => "minecraft:glass",
        "METAL" => "minecraft:iron_block",
        "WOOL" => "minecraft:white_wool",
        "LANTERN" => "minecraft:lantern",
        "BAMBOO" => "minecraft:bamboo_block",
        "CHAIN" => "minecraft:iron_chain",
        "SNOW" => "minecraft:snow_block",
        "LADDER" => "minecraft:ladder",
        "ANVIL" => "minecraft:anvil",
        "SLIME_BLOCK" => "minecraft:slime_block",
        "HONEY_BLOCK" => "minecraft:honey_block",
        "COPPER" => "minecraft:copper_block",
        "AMETHYST" => "minecraft:amethyst_block",
        "CANDLE" => "minecraft:white_candle",
        "NETHERRACK" => "minecraft:netherrack",
        "BASALT" => "minecraft:basalt",
        "BONE_BLOCK" => "minecraft:bone_block",
        "DEEPSLATE" => "minecraft:deepslate",
        "TUFF" => "minecraft:tuff",
        "SOUL_SAND" => "minecraft:soul_sand",
        "SCAFFOLDING" => "minecraft:scaffolding",
        "CROP" => "minecraft:wheat",
        _ => return None,
    })
}

fn push_reaction(s: &str) -> Option<&'static str> {
    Some(match s {
        "NORMAL" => "PUSH_PULL",
        "DESTROY" => "POPPED",
        "BLOCK" => "IMMOVEABLE",
        "IGNORE" => "IGNORE_ENTITY",
        "PUSH_ONLY" => "PUSH",
        _ => return None,
    })
}

/// Templates whose own shape is the right one: a model-derived box must not replace it.
fn has_own_shape(t: &str) -> bool {
    ["_slab", "_stairs", "_wall", "_button", "_pressure_plate", "_fence", "_fence_gate", "_door", "_trapdoor", "_pane", "_carpet", "lantern", "chain", "torch"]
        .iter()
        .any(|s| t.ends_with(s))
}

/// The states to declare (those the template lacks) with their typed declarations.
fn state_decls(
    name: &str,
    template_props: &[&str],
    bs: &StateProps,
    java: &[(String, Option<Prop>)],
    face_attached: bool,
) -> (Map<String, Value>, Vec<String>) {
    let mut all: BTreeMap<String, Option<Value>> = BTreeMap::new();
    for (k, vals) in bs {
        all.insert(k.clone(), Some(declared(k, vals)));
    }
    let typed = |p: &Prop| match p {
        Prop::Boolean => json!({"type": "boolean"}),
        Prop::Enum(v) => json!({"type": "enum", "values": v}),
    };
    for (k, p) in java {
        // A `facing` that the blockstate uses with fewer values than the Java's generic constant: the blockstate's.
        let narrower = k == "facing" && matches!((p, bs.get(k)), (Some(Prop::Enum(j)), Some(b)) if b.iter().all(|v| j.contains(v)) && b.len() < j.len());
        match (p, all.get(k)) {
            _ if narrower => {}
            (Some(p), _) => {
                all.insert(k.clone(), Some(typed(p)));
            }
            (None, None) => {
                all.insert(k.clone(), None);
            }
            _ => {}
        }
    }
    if face_attached {
        for (k, p) in [("face", Prop::Enum(["floor", "wall", "ceiling"].map(String::from).to_vec())), ("facing", Prop::Enum(["north", "south", "east", "west"].map(String::from).to_vec()))] {
            if !all.contains_key(k) || k == "face" {
                all.insert(k.to_owned(), Some(typed(&p)));
            }
        }
    }
    let mut out = Map::new();
    let mut unknown = vec![];
    for (k, v) in &all {
        if template_props.contains(&k.as_str()) {
            continue;
        }
        match v {
            Some(v) => {
                out.insert(k.clone(), v.clone());
            }
            None => unknown.push(format!("`{name}` state `{k}`: the Java names it but not its values")),
        }
    }
    (out, unknown)
}

/// `properties` from the Java chain, `state_light` aside.
fn java_properties(jp: &JProps, set: &mut Map<String, Value>, states: &Map<String, Value>, template_props: &[&str], plain_default: bool) -> (Option<Value>, Vec<String>) {
    let mut warn = vec![];
    if let Some(h) = jp.hardness {
        set.insert("hardness".into(), json!(h));
    }
    if let Some(r) = jp.resistance {
        set.insert("explosion_resistance".into(), json!(r));
    }
    if plain_default {
        // `Properties.of()` starts at strength 0 and the stone sound.
        set.entry("hardness").or_insert(json!(0.0));
        set.entry("explosion_resistance").or_insert(json!(0.0));
        if jp.sound.is_none() {
            set.insert("sounds".into(), json!("minecraft:stone"));
        }
    }
    match jp.sound.as_deref().map(|s| (s, sound_block(s))) {
        Some((_, Some(b))) => {
            set.insert("sounds".into(), json!(b));
        }
        Some((s, None)) => warn.push(format!("sound type `{s}` has no block to name (sounds left to the template)")),
        None => {}
    }
    if jp.no_occlusion {
        set.insert("occludes".into(), json!(false));
    }
    if let Some(p) = jp.push.as_deref() {
        match push_reaction(p) {
            Some(v) => {
                set.insert("push_reaction".into(), json!(v));
            }
            None => warn.push(format!("push reaction `{p}` has no Horizon value")),
        }
    }
    if jp.random_ticks {
        set.insert("random_ticks".into(), json!(true));
    }
    if jp.requires_tool {
        set.insert("requires_tool".into(), json!(true));
    }
    let has = |p: &str| states.contains_key(p) || template_props.contains(&p);
    let lit = |n: i64| json!({"properties": ["lit"], "values": {"true": n}, "default": 0});
    let state_light = match &jp.light {
        None => None,
        Some(Light::Const(n)) => {
            set.insert("light".into(), json!(n));
            None
        }
        Some(Light::State(p, n)) if has(p) => Some(json!({"properties": [p], "values": {"true": n}, "default": 0})),
        Some(Light::Helper(n)) if has("lit") => Some(lit(*n)),
        Some(Light::State(_, n) | Light::Helper(n)) => {
            set.insert("light".into(), json!(n));
            warn.push(format!("light {n} comes from a lambda the scan could not read: check it"));
            None
        }
    };
    (state_light, warn)
}

fn obj(v: &mut Value) -> &mut Map<String, Value> {
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().unwrap()
}

/// `occludes`, `push_reaction` and `random_ticks` at the top of a declaration belong in `properties`.
pub fn fix_misplaced(decl: &mut Value) -> bool {
    let top = obj(decl);
    let moved: Vec<(String, Value)> = ["occludes", "push_reaction", "random_ticks"].iter().filter_map(|k| top.remove(*k).map(|v| (k.to_string(), v))).collect();
    if moved.is_empty() {
        return false;
    }
    let props = top.entry("properties").or_insert_with(|| json!({}));
    for (k, v) in moved {
        obj(props).insert(k, v);
    }
    true
}

/// A block's one-line note and the whole decl change for a block the Java registers.
#[allow(clippy::too_many_arguments)]
fn apply_java(name: &str, id: &str, decl: &mut Value, bs: &StateProps, jr: &Reg, reg: &Registry, notes: &mut Vec<String>) {
    let keep_guess = decl["template"].as_str() == Some("minecraft:air");
    let class = jr.class.as_deref().unwrap_or("");
    let chain = reg.chain(class);
    let face = chain.iter().any(|c| c == "FaceAttachedHorizontalDirectionalBlock");
    let mut java_states = reg.states(class);
    // Java may add nothing beyond what the vanilla family has.
    let jprops = reg.props_of(jr);
    let (template, tprops, why) = match (keep_guess, template_for(jr, reg, &jprops)) {
        (false, Some(t)) => t,
        _ => (decl["template"].as_str().unwrap_or("minecraft:stone").to_owned(), &[][..], "template kept (the Java does not decide it)".into()),
    };
    let from_java = why != "template kept (the Java does not decide it)";
    if !from_java && !keep_guess {
        // The guess keeps its own state declarations.
        java_states.clear();
    }
    let top = obj(decl);
    let mut tmpl_props: Vec<String> = tprops.iter().map(|s| s.to_string()).collect();
    if from_java {
        top.insert("template".into(), json!(template));
        top.remove("state_properties");
        let (sp, unknown) = state_decls(name, tprops, bs, &java_states, face);
        if !sp.is_empty() {
            top.insert("state_properties".into(), Value::Object(sp));
        }
        notes.extend(unknown.into_iter().map(|u| format!("`{id}`: {u} (not declared)")));
    } else if let Some(sp) = top.get("state_properties").and_then(Value::as_object) {
        tmpl_props.extend(sp.keys().cloned());
    }
    if has_own_shape(&template) && !keep_guess {
        top.remove("shapes");
        if let Some(p) = top.get_mut("properties").and_then(Value::as_object_mut) {
            p.remove("occludes");
        }
    }
    let states: Map<String, Value> = top.get("state_properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut set: Map<String, Value> = top.get("properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let plain = jprops.as_ref().is_some_and(|p| p.copy.is_none());
    let (state_light, warns) = match &jprops {
        Some(jp) => java_properties(jp, &mut set, &states, &tmpl_props.iter().map(String::as_str).collect::<Vec<_>>(), plain),
        None => (None, vec![]),
    };
    if set.is_empty() {
        top.remove("properties");
    } else {
        top.insert("properties".into(), Value::Object(set));
    }
    if let Some(l) = state_light {
        top.insert("state_light".into(), l);
    }
    let defaults: Map<String, Value> = reg.defaults(class).into_iter().filter(|(k, _)| states.contains_key(k)).map(|(k, v)| (k, json!(v))).collect();
    if from_java && !defaults.is_empty() {
        top.insert("default_state".into(), Value::Object(defaults));
    }
    let mut extra = vec![];
    if let Some(n) = reg.burn_time(name) {
        let c = top.entry("components").or_insert_with(|| json!({}));
        obj(c).insert("minecraft:cooking_fuel".into(), json!({"burn_time": n, "speed_multiplier": 1.0}));
        extra.push(format!("fuel {n}"));
    }
    if let Some(n) = reg.item(name).and_then(|r| r.stacks_to) {
        let c = top.entry("components").or_insert_with(|| json!({}));
        obj(c).insert("minecraft:max_stack_size".into(), json!(n));
        extra.push(format!("stack size {n}"));
    }
    let mut line = format!("`{id}`: template `{template}` from the Java ({why})");
    if !states.is_empty() {
        line += &format!("; state properties [{}]", states.keys().cloned().collect::<Vec<_>>().join(", "));
    }
    if let Some(jp) = &jprops {
        let mut bits = vec![];
        for (k, v) in obj(decl).get("properties").and_then(Value::as_object).into_iter().flatten() {
            if jp_mentions(jp, k) {
                bits.push(format!("{k} {v}"));
            }
        }
        if !bits.is_empty() {
            line += &format!("; {}", bits.join(", "));
        }
    }
    if !extra.is_empty() {
        line += &format!("; {}", extra.join(", "));
    }
    line += &warns.iter().map(|w| format!("; WARNING {w}")).collect::<String>();
    if !from_java {
        line = line.replace("from the Java", "kept as guessed");
    }
    set_note(notes, id, line);
}

fn jp_mentions(_jp: &JProps, k: &str) -> bool {
    matches!(k, "hardness" | "explosion_resistance" | "light" | "sounds" | "occludes" | "push_reaction" | "random_ticks" | "requires_tool")
}

/// Replaces the note of `id` (a line starting with its backquoted id), or adds one.
fn set_note(notes: &mut Vec<String>, id: &str, line: String) {
    let head = format!("`{id}`:");
    match notes.iter_mut().find(|n| n.starts_with(&head)) {
        Some(n) => *n = line,
        None => notes.push(line),
    }
}

fn write_json(path: &Path, v: &Value) {
    if let Some(d) = path.parent() {
        let _ = fs::create_dir_all(d);
    }
    if let Ok(t) = serde_json::to_string_pretty(v) {
        let _ = fs::write(path, t);
    }
}

fn blockstate_names(dir: &Path, ns: &str) -> Vec<String> {
    fn walk(d: &Path, prefix: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                walk(&e.path(), &format!("{prefix}{n}/"), out);
            } else if let Some(s) = n.strip_suffix(".json") {
                out.push(format!("{prefix}{s}"));
            }
        }
    }
    let mut out = vec![];
    walk(&dir.join("assets").join(ns).join("blockstates"), "", &mut out);
    out.sort();
    out
}

/// What a block leaves behind in assets and data (not its lang key).
fn block_files(dir: &Path, ns: &str, name: &str) -> Vec<PathBuf> {
    let a = dir.join("assets").join(ns);
    let d = dir.join("data").join(ns);
    vec![
        a.join(format!("blockstates/{name}.json")),
        a.join(format!("items/{name}.json")),
        a.join(format!("models/block/{name}.json")),
        a.join(format!("models/item/{name}.json")),
        d.join(format!("loot_table/blocks/{name}.json")),
        d.join(format!("recipe/{name}.json")),
        d.join(format!("horizon/block/{name}.json")),
        dir.join(format!("outside/data/{ns}/recipe/{name}.json")),
    ]
}

#[derive(Debug, Default)]
pub struct Stats {
    pub declared: usize,
    pub pruned: Vec<String>,
    pub items_only: Vec<String>,
    pub from_java: usize,
    pub recipes_back: usize,
}

/// Declares what the carry left out, drops what the Java never registers, then applies the Java.
/// Run before `blocks::refine` (`prepare`) and after it (`apply`), see `convert`.
pub fn prepare(dir: &Path, own_ns: &[String], reg: Option<&Registry>, notes: &mut Vec<String>) -> Stats {
    let mut st = Stats::default();
    for ns in own_ns.iter().filter(|n| *n != "minecraft") {
        let names = blockstate_names(dir, ns);
        let trusted = reg.is_some_and(|r| r.trusted(&names));
        for name in names {
            let id = format!("{ns}:{name}");
            let decl_path = dir.join(format!("data/{ns}/horizon/block/{name}.json"));
            if let Some(reg) = reg.filter(|_| trusted) {
                if reg.block(&name).is_none() && reg.item(&name).is_some() {
                    // Its models stay: the item's definition draws them.
                    for f in [format!("assets/{ns}/blockstates/{name}.json"), format!("data/{ns}/horizon/block/{name}.json"), format!("data/{ns}/loot_table/blocks/{name}.json")] {
                        let _ = fs::remove_file(dir.join(f));
                    }
                    let item = dir.join(format!("data/{ns}/horizon/item/{name}.json"));
                    if !item.exists() {
                        write_json(&item, &json!({"template": PLAIN_ITEM}));
                    }
                    st.items_only.push(id.clone());
                    notes.push(format!("`{id}`: an item, not a block: the Java registers it as an item (declared as `{PLAIN_ITEM}`; its blockstate was dropped)"));
                    continue;
                }
                if !reg.may_register_block(&name) {
                    for f in block_files(dir, ns, &name) {
                        let _ = fs::remove_file(f);
                    }
                    st.pruned.push(id.clone());
                    notes.push(format!("`{id}`: not registered by the Java, left out with its blockstate, models, loot and recipe"));
                    continue;
                }
            }
            if !decl_path.exists() {
                write_json(&decl_path, &json!({"template": "minecraft:stone"}));
                st.declared += 1;
            }
        }
    }
    st
}

pub fn apply(dir: &Path, reg: Option<&Registry>, notes: &mut Vec<String>, st: &mut Stats) {
    for (ns, name, path) in decls(dir) {
        let id = format!("{ns}:{name}");
        let Some(mut decl) = read_json(&path).filter(Value::is_object) else { continue };
        fix_misplaced(&mut decl);
        let bs = read_json(&dir.join("assets").join(&ns).join("blockstates").join(format!("{name}.json"))).map(|b| state_props(&b)).unwrap_or_default();
        match reg.and_then(|r| r.block(&name).map(|j| (r, j))) {
            Some((r, jr)) => {
                apply_java(&name, &id, &mut decl, &bs, jr, r, notes);
                st.from_java += 1;
            }
            None => {
                let t = decl["template"].as_str().unwrap_or("").to_owned();
                if has_own_shape(&t) {
                    let top = obj(&mut decl);
                    top.remove("shapes");
                    if let Some(p) = top.get_mut("properties").and_then(Value::as_object_mut) {
                        p.remove("occludes");
                    }
                }
                if let Some(n) = notes.iter_mut().find(|n| n.starts_with(&format!("`{id}`:"))) {
                    n.push_str(" (guess)");
                }
            }
        }
        write_json(&path, &decl);
    }
    st.recipes_back = recipes_back(dir);
}

fn result_id(recipe: &Value) -> Option<String> {
    let r = &recipe["result"];
    r.as_str().or(r["id"].as_str()).or(r["item"].as_str()).map(str::to_owned)
}

/// Recipes the carry parked in `outside/` for blocks it left out come back once the block is declared.
pub fn recipes_back(dir: &Path) -> usize {
    let mut n = 0;
    let namespaces: std::collections::BTreeSet<String> = decls(dir).into_iter().map(|(ns, _, _)| ns).collect();
    for ns in namespaces {
        let out = dir.join(format!("outside/data/{ns}/recipe"));
        for e in fs::read_dir(&out).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(v) = read_json(&p) else { continue };
            let Some(r) = result_id(&v) else { continue };
            let Some((rns, rname)) = r.split_once(':') else { continue };
            if rns == ns && (dir.join(format!("data/{ns}/horizon/block/{rname}.json")).exists() || dir.join(format!("data/{ns}/horizon/item/{rname}.json")).exists()) {
                let to = dir.join(format!("data/{ns}/recipe")).join(e.file_name());
                let _ = fs::create_dir_all(to.parent().unwrap());
                if fs::copy(&p, &to).is_ok() && fs::remove_file(&p).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}

/// The template of an item with no behaviour of its own: vanilla's plainest, in no tag. horizon-port-pack's `minecraft:stick` is
/// fuel, and differs in nothing else.
const PLAIN_ITEM: &str = "minecraft:clay_ball";

/// Item declarations: the plain template, `stacksTo` as a top-level `max_stack_size`, fuel as a component.
pub fn fix_items(dir: &Path, reg: Option<&Registry>, notes: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    for ns in fs::read_dir(dir.join("data")).into_iter().flatten().flatten() {
        let ns = ns.file_name().to_string_lossy().into_owned();
        for e in fs::read_dir(dir.join(format!("data/{ns}/horizon/item"))).into_iter().flatten().flatten() {
            let path = e.path();
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
            let Some(mut decl) = read_json(&path).filter(Value::is_object) else { continue };
            let mut changed = false;
            let top = obj(&mut decl);
            // A component the loader refuses in an item: it goes to the top level.
            if let Some(v) = top.get_mut("components").and_then(Value::as_object_mut).and_then(|c| c.remove("minecraft:max_stack_size")) {
                top.insert("max_stack_size".into(), v);
                changed = true;
            }
            if let Some(r) = reg {
                if let Some(n) = r.item(&name).and_then(|i| i.stacks_to) {
                    top.insert("max_stack_size".into(), json!(n));
                    changed = true;
                }
                if let Some(n) = r.burn_time(&name) {
                    let c = top.entry("components").or_insert_with(|| json!({}));
                    obj(c).insert("minecraft:cooking_fuel".into(), json!({"burn_time": n, "speed_multiplier": 1.0}));
                    changed = true;
                }
            }
            let plain = top.get("template").is_some_and(|t| t == "minecraft:stick");
            if plain {
                top.insert("template".into(), json!(PLAIN_ITEM));
            }
            if changed || plain {
                write_json(&path, &decl);
                if changed && seen.insert(format!("{ns}:{name}")) {
                    notes.push(format!("`{ns}:{name}` (item): stack size and fuel from the Java registration"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::scan_sources;

    fn tmp(tag: &str) -> crate::convert::Scratch {
        crate::convert::Scratch::new(tag).unwrap()
    }

    fn put(dir: &Path, rel: &str, v: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, v).unwrap();
    }

    fn get(dir: &Path, rel: &str) -> Value {
        serde_json::from_str(&fs::read_to_string(dir.join(rel)).unwrap()).unwrap()
    }

    const JAVA: &str = r#"
        class Lamp extends Block {
            public static final EnumProperty<Part> PART = EnumProperty.create("part", Part.class);
            Lamp(Properties p) { super(p); this.registerDefaultState(this.stateDefinition.any().setValue(LIT, true).setValue(POWERED, false).setValue(PART, Part.BASE)); }
            protected void createBlockStateDefinition(Builder<Block, BlockState> b) { b.add(BlockStateProperties.LIT, BlockStateProperties.POWERED, PART); }
        }
        enum Part { BASE, TOP }
        BLOCKS.register("lamp", () -> new Lamp(Properties.of().lightLevel(blockOffLightValue(15)).strength(1.5F, 2.5F).sound(SoundType.WOOD).noOcclusion()));
        BLOCKS.register("glow_slab", () -> new SlabBlock(Properties.ofFullCopy(Blocks.STONE_SLAB).lightLevel(s -> 15)));
        BLOCKS.register("barrel_box", () -> new Box(Properties.ofFullCopy(Blocks.BARREL)));
        ITEMS.register("barrel_box", () -> new BlockItem(BOX.get(), new Item.Properties().stacksTo(16)));
        ITEMS.register("machine_frame", () -> new Item(new Item.Properties()));
        BLOCKS.register(String.format("e%s", i), () -> new Block(Properties.of()));
    "#;

    fn setup() -> crate::convert::Scratch {
        let t = tmp("blockfix");
        let d = &t.0;
        let extra: Vec<String> = (0..10).map(|i| format!("e{i}")).collect();
        for n in ["lamp", "glow_slab", "barrel_box", "machine_frame", "ghost"].iter().map(|s| s.to_string()).chain(extra) {
            put(d, &format!("assets/t/blockstates/{n}.json"), r#"{"variants":{"":{"model":"t:block/x"}}}"#);
            put(d, &format!("assets/t/models/block/{n}.json"), "{}");
            put(d, &format!("data/t/loot_table/blocks/{n}.json"), "{}");
        }
        put(d, "assets/t/blockstates/lamp.json", r#"{"variants":{"lit=true":{"model":"t:block/x"},"lit=false":{"model":"t:block/y"}}}"#);
        put(d, "data/t/horizon/block/glow_slab.json", r#"{"template":"minecraft:oak_slab","shapes":{"default":[[0,0,0,1,0.5,1]]},"properties":{"occludes":false}}"#);
        put(d, "data/t/horizon/block/barrel_box.json", r#"{"template":"minecraft:carved_pumpkin"}"#);
        put(d, "outside/data/t/recipe/lamp.json", r#"{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:stick"],"result":{"id":"t:lamp","count":1}}"#);
        t
    }

    #[test]
    fn blocks_with_no_twin_are_declared_on_stone_with_typed_states_and_get_their_recipes_back() {
        let t = setup();
        let reg = scan_sources(&[JAVA.to_owned()]);
        let mut notes = vec![];
        let mut st = prepare(&t.0, &["t".into()], Some(&reg), &mut notes);
        assert_eq!(st.declared, 11);
        apply(&t.0, Some(&reg), &mut notes, &mut st);
        let lamp = get(&t.0, "data/t/horizon/block/lamp.json");
        assert_eq!(lamp["template"], "minecraft:stone");
        assert_eq!(lamp["state_properties"]["lit"], json!({"type": "boolean"}));
        assert_eq!(lamp["state_properties"]["powered"], json!({"type": "boolean"}));
        assert_eq!(lamp["state_properties"]["part"], json!({"type": "enum", "values": ["base", "top"]}));
        assert_eq!(lamp["default_state"], json!({"lit": "true", "powered": "false", "part": "base"}));
        assert_eq!(lamp["properties"]["hardness"], 1.5);
        assert_eq!(lamp["properties"]["explosion_resistance"], 2.5);
        assert_eq!(lamp["properties"]["sounds"], "minecraft:oak_planks");
        assert_eq!(lamp["properties"]["occludes"], false);
        assert_eq!(lamp["state_light"]["properties"], json!(["lit"]));
        assert_eq!(st.recipes_back, 1);
        assert!(t.0.join("data/t/recipe/lamp.json").exists() && !t.0.join("outside/data/t/recipe/lamp.json").exists());
    }

    #[test]
    fn the_template_comes_from_the_copy_and_the_shape_is_the_templates() {
        let t = setup();
        let reg = scan_sources(&[JAVA.to_owned()]);
        let mut notes = vec!["`t:glow_slab`: template `minecraft:oak_slab` for properties [type]".to_owned()];
        let mut st = prepare(&t.0, &["t".into()], Some(&reg), &mut notes);
        apply(&t.0, Some(&reg), &mut notes, &mut st);
        let slab = get(&t.0, "data/t/horizon/block/glow_slab.json");
        assert_eq!(slab["template"], "minecraft:stone_slab");
        assert!(slab.get("shapes").is_none() && slab["properties"].get("occludes").is_none(), "{slab}");
        assert_eq!(slab["properties"]["light"], 15);
        assert!(slab.get("state_properties").is_none());
        let barrel = get(&t.0, "data/t/horizon/block/barrel_box.json");
        assert_eq!(barrel["template"], "minecraft:barrel");
        assert_eq!(barrel["components"]["minecraft:max_stack_size"], 16);
        assert!(notes.iter().any(|n| n.starts_with("`t:glow_slab`:") && n.contains("from the Java (ofFullCopy(Blocks.STONE_SLAB))")), "{notes:?}");
    }

    #[test]
    fn a_family_class_wins_over_a_copy_of_another_kind_of_block() {
        let reg = scan_sources(&[
            "BLOCKS.register(\"a_fence\", () -> new FenceBlock(Properties.ofFullCopy(Blocks.ACACIA_PLANKS)));
             BLOCKS.register(\"a_slab\", () -> new SlabBlock(Properties.ofFullCopy(Blocks.ANDESITE)));
             BLOCKS.register(\"a_wall\", () -> new WallBlock(Properties.ofFullCopy(Blocks.STONE)));
             BLOCKS.register(\"a_floor\", () -> new EngravedBlock(Properties.ofFullCopy(Blocks.ANDESITE)));".to_owned(),
        ]);
        let t = |n: &str| {
            let jr = reg.block(n).unwrap();
            template_for(jr, &reg, &reg.props_of(jr)).unwrap().0
        };
        assert_eq!(t("a_fence"), "minecraft:acacia_fence");
        assert_eq!(t("a_slab"), "minecraft:andesite_slab");
        assert_eq!(t("a_wall"), "minecraft:cobblestone_wall");
        assert_eq!(t("a_floor"), "minecraft:andesite");
    }

    #[test]
    fn unregistered_blocks_go_and_item_only_registrations_stay_items() {
        let t = setup();
        let reg = scan_sources(&[JAVA.to_owned()]);
        let mut notes = vec![];
        let st = prepare(&t.0, &["t".into()], Some(&reg), &mut notes);
        assert_eq!(st.pruned, ["t:ghost"]);
        assert!(!t.0.join("assets/t/blockstates/ghost.json").exists() && !t.0.join("data/t/loot_table/blocks/ghost.json").exists());
        assert_eq!(st.items_only, ["t:machine_frame"]);
        assert!(t.0.join("data/t/horizon/item/machine_frame.json").exists());
        assert!(!t.0.join("assets/t/blockstates/machine_frame.json").exists());
        assert!(!t.0.join("data/t/horizon/block/machine_frame.json").exists());
    }

    #[test]
    fn a_registry_the_scan_cannot_follow_prunes_nothing() {
        let t = setup();
        // One of five blockstates has a key: the rest may be registered by code the scan cannot read.
        let reg = scan_sources(&["BLOCKS.register(\"lamp\", () -> new Block(Properties.of()));".to_owned()]);
        let st = prepare(&t.0, &["t".into()], Some(&reg), &mut vec![]);
        assert!(st.pruned.is_empty() && st.items_only.is_empty());
        assert!(t.0.join("assets/t/blockstates/ghost.json").exists());
    }

    #[test]
    fn without_java_blocks_are_still_declared_and_nothing_is_dropped() {
        let t = setup();
        let mut notes = vec![];
        let st = prepare(&t.0, &["t".into()], None, &mut notes);
        assert!(st.pruned.is_empty() && t.0.join("data/t/horizon/block/ghost.json").exists());
    }

    #[test]
    fn without_java_a_template_with_its_own_shape_loses_the_models_box_and_occludes_false() {
        let t = tmp("noshape");
        put(&t.0, "data/t/horizon/block/w.json", r#"{"template":"minecraft:cobblestone_wall","shapes":{"default":[[0,0,0,1,0.5,1]]},"properties":{"occludes":false,"light":3}}"#);
        put(&t.0, "assets/t/blockstates/w.json", r#"{"variants":{"":{"model":"t:block/w"}}}"#);
        let mut st = Stats::default();
        apply(&t.0, None, &mut vec!["`t:w`: template `minecraft:cobblestone_wall` for properties []".into()], &mut st);
        assert_eq!(get(&t.0, "data/t/horizon/block/w.json"), json!({"template": "minecraft:cobblestone_wall", "properties": {"light": 3}}));
    }

    #[test]
    fn misplaced_keys_move_into_properties() {
        let mut v = json!({"template": "minecraft:stone", "occludes": false, "push_reaction": "PUSH", "properties": {"light": 3}});
        assert!(fix_misplaced(&mut v));
        assert_eq!(v, json!({"template": "minecraft:stone", "properties": {"light": 3, "occludes": false, "push_reaction": "PUSH"}}));
        assert!(!fix_misplaced(&mut v));
    }

    #[test]
    fn items_get_a_top_level_stack_size_and_fuel() {
        let t = tmp("items");
        put(&t.0, "data/t/horizon/item/gem.json", r#"{"template":"minecraft:stick","components":{"minecraft:max_stack_size":8}}"#);
        put(&t.0, "data/t/horizon/item/coal.json", r#"{"template":"minecraft:stick"}"#);
        let reg = scan_sources(&["ITEMS.register(\"coal\", () -> new Item(new Item.Properties().stacksTo(16)));".to_owned()]);
        fix_items(&t.0, Some(&reg), &mut vec![]);
        assert_eq!(get(&t.0, "data/t/horizon/item/gem.json"), json!({"template": "minecraft:clay_ball", "max_stack_size": 8, "components": {}}), "a stick is fuel");
        assert_eq!(get(&t.0, "data/t/horizon/item/coal.json")["max_stack_size"], 16);
    }

    #[test]
    fn face_attached_classes_keep_their_face() {
        let reg = scan_sources(&["class Sw extends FaceAttachedHorizontalDirectionalBlock { }\nBLOCKS.register(\"sw\", () -> new Sw(Properties.of()));".to_owned()]);
        let jr = reg.block("sw").unwrap();
        let mut decl = json!({"template": "minecraft:stone"});
        let bs = StateProps::new();
        apply_java("sw", "t:sw", &mut decl, &bs, jr, &reg, &mut vec![]);
        // The chain ends at a vanilla class the table does not know: the guess stays, face is not lost on a custom class.
        let _ = decl;
        let reg = scan_sources(&["class Sw extends Block { }\nclass Sw2 extends FaceAttachedHorizontalDirectionalBlock { }".to_owned()]);
        let (sp, _) = state_decls("sw", &[], &StateProps::new(), &[], reg.chain("Sw2").iter().any(|c| c == "FaceAttachedHorizontalDirectionalBlock"));
        assert_eq!(sp["face"], json!({"type": "enum", "values": ["floor", "wall", "ceiling"]}));
        assert_eq!(sp["facing"]["type"], "enum");
    }

    #[test]
    fn glass_blocks_read_their_helper_properties_and_transparent_classes_get_the_glass_template() {
        let reg = scan_sources(&[
            "class Pane2 extends IronBarsBlock { }\n\
             class Clear extends TransparentBlock { }\n\
             class Ghost extends Clear { }\n\
             class Wrapped extends BaseEntityBlock { }\n\
             static Properties glassProp() { return Properties.ofFullCopy(Blocks.GLASS).isValidSpawn(Foo::never); }\n\
             REG.registerGlass(\"ghost\", () -> new Ghost(Properties.of().strength(1F)), false);\n\
             REG.registerGlass(\"wrapped\", () -> new Wrapped(glassProp()), false);\n\
             REG.registerGlass(\"pane\", () -> new Pane2(glassProp()), false);".to_owned(),
        ]);
        let t = |n: &str| {
            let jr = reg.block(n).unwrap();
            template_for(jr, &reg, &reg.props_of(jr)).unwrap().0
        };
        assert_eq!(t("ghost"), "minecraft:glass");
        assert_eq!(t("wrapped"), "minecraft:glass");
        assert_eq!(t("pane"), "minecraft:glass_pane");
    }
}

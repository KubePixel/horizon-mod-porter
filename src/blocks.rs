//! Block declarations derived from the jar's own data, no code read beyond class names: the
//! blockstate's properties (vertical facing, axis, waterlogged...) choose a vanilla template that
//! has ALL of them (never one with fewer states) and declare what no template has; models give
//! shapes and invisibility; tags give the tool hint. Every guess is returned as a PORTING.md line.
use crate::analyze::{Analysis, BlockClass};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const H4: &[&str] = &["north", "south", "east", "west"];
const F6: &[&str] = &["north", "south", "east", "west", "up", "down"];
const ANY: &[&str] = &[];

type Props = &'static [(&'static str, &'static [&'static str])];

struct Cand {
    id: &'static str,
    props: Props,
    /// No vanilla behaviour of its own (stripping, interactions, survival checks).
    plain: bool,
}

const AGE: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7"];

const CANDS: &[Cand] = &[
    Cand { id: "minecraft:stone", props: &[], plain: true },
    Cand { id: "minecraft:basalt", props: &[("axis", &["x", "y", "z"])], plain: true },
    Cand { id: "minecraft:oak_slab", props: &[("type", ANY), ("waterlogged", ANY)], plain: false },
    Cand {
        id: "minecraft:oak_stairs",
        props: &[("facing", H4), ("half", ANY), ("shape", ANY), ("waterlogged", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:oak_door",
        props: &[("facing", H4), ("half", ANY), ("hinge", ANY), ("open", ANY), ("powered", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:oak_trapdoor",
        props: &[("facing", H4), ("half", ANY), ("open", ANY), ("powered", ANY), ("waterlogged", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:oak_fence",
        props: &[("east", ANY), ("north", ANY), ("south", ANY), ("waterlogged", ANY), ("west", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:glass_pane",
        props: &[("east", ANY), ("north", ANY), ("south", ANY), ("waterlogged", ANY), ("west", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:cobblestone_wall",
        props: &[("east", ANY), ("north", ANY), ("south", ANY), ("up", ANY), ("waterlogged", ANY), ("west", ANY)],
        plain: false,
    },
    Cand {
        id: "minecraft:oak_fence_gate",
        props: &[("facing", H4), ("in_wall", ANY), ("open", ANY), ("powered", ANY)],
        plain: false,
    },
    Cand { id: "minecraft:oak_button", props: &[("face", ANY), ("facing", H4), ("powered", ANY)], plain: false },
    Cand { id: "minecraft:oak_pressure_plate", props: &[("powered", ANY)], plain: false },
    Cand { id: "minecraft:carved_pumpkin", props: &[("facing", H4)], plain: true },
    Cand { id: "minecraft:end_rod", props: &[("facing", F6)], plain: true },
    Cand {
        id: "minecraft:waxed_lightning_rod",
        props: &[("facing", F6), ("powered", ANY), ("waterlogged", ANY)],
        plain: true,
    },
    Cand { id: "minecraft:furnace", props: &[("facing", H4), ("lit", ANY)], plain: false },
    Cand { id: "minecraft:redstone_lamp", props: &[("lit", ANY)], plain: false },
    Cand { id: "minecraft:heavy_core", props: &[("waterlogged", ANY)], plain: true },
    Cand { id: "minecraft:wheat", props: &[("age", AGE)], plain: false },
    Cand {
        id: "minecraft:oak_leaves",
        props: &[("distance", ANY), ("persistent", ANY), ("waterlogged", ANY)],
        plain: false,
    },
    Cand { id: "minecraft:oak_sapling", props: &[("stage", ANY)], plain: false },
];

pub(crate) type StateProps = BTreeMap<String, Vec<String>>;

fn add(out: &mut StateProps, k: &str, v: &str) {
    let e = out.entry(k.to_owned()).or_default();
    if !e.iter().any(|x| x == v) {
        e.push(v.to_owned());
    }
}

/// The properties a blockstate tests, with the values it names for each.
pub fn state_props(bs: &Value) -> StateProps {
    let mut out = StateProps::new();
    for key in bs["variants"].as_object().into_iter().flatten().map(|(k, _)| k) {
        for pair in key.split(',').filter(|p| !p.is_empty()) {
            if let Some((k, v)) = pair.split_once('=') {
                add(&mut out, k, v);
            }
        }
    }
    for part in bs["multipart"].as_array().into_iter().flatten() {
        let when = &part["when"];
        let mut conds = vec![when];
        for k in ["OR", "AND"] {
            conds.extend(when[k].as_array().into_iter().flatten());
        }
        for c in conds {
            for (k, v) in c.as_object().into_iter().flatten() {
                if k == "OR" || k == "AND" {
                    continue;
                }
                let s = v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string());
                for v in s.trim_start_matches('!').split('|') {
                    add(&mut out, k, v);
                }
            }
        }
    }
    out
}

/// Picks the template: returns it and the properties it lacks (to declare).
fn choose<'a>(name: &str, props: &'a StateProps) -> (&'static str, Vec<&'a str>) {
    type Score = (usize, usize, bool, bool, usize);
    let mut best: Option<(Score, &Cand, Vec<&str>)> = None;
    for (i, c) in CANDS.iter().enumerate() {
        let mut missing = vec![];
        let mut matched = 0;
        let mut ok = true;
        for (p, values) in props {
            match c.props.iter().find(|(n, _)| n == p) {
                Some((_, allowed)) => {
                    matched += 1;
                    ok &= allowed.is_empty() || values.iter().all(|v| allowed.contains(&v.as_str()));
                }
                None => missing.push(p.as_str()),
            }
        }
        if !ok {
            continue;
        }
        let extra = c.props.len() - matched;
        let kind = c.id.rsplit('_').next().unwrap_or(c.id);
        let hint = !name.ends_with(&format!("_{kind}"));
        // A template with vanilla behaviour is only worth it when it is exactly the block's kind.
        if !c.plain && hint && extra > 0 {
            continue;
        }
        let key = (missing.len(), extra, hint, !c.plain, i);
        if best.as_ref().is_none_or(|b| key < b.0) {
            best = Some((key, c, missing));
        }
    }
    let (_, c, missing) = best.expect("stone takes any properties by declaring them");
    (c.id, missing)
}

type Box6 = [f64; 6];

pub(crate) fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

/// A model's box in block units: `Some(None)` empty, `None` unknown.
fn model_box(assets: &Path, model: &str) -> Option<Option<Box6>> {
    let mut id = model.to_owned();
    for _ in 0..16 {
        let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
        if ns == "minecraft" {
            return match path {
                p if p.starts_with("block/cube") || p == "block/leaves" || p.starts_with("block/orientable") => {
                    Some(Some([0., 0., 0., 1., 1., 1.]))
                }
                "block/slab" => Some(Some([0., 0., 0., 1., 0.5, 1.])),
                "block/slab_top" => Some(Some([0., 0.5, 0., 1., 1., 1.])),
                "block/carpet" | "block/thin_block" => Some(Some([0., 0., 0., 1., 0.0625, 1.])),
                _ => None,
            };
        }
        let m = read_json(&assets.join(ns).join("models").join(format!("{path}.json")))?;
        if let Some(els) = m["elements"].as_array() {
            let mut b: Option<Box6> = None;
            for e in els {
                let (f, t) = (e["from"].as_array()?, e["to"].as_array()?);
                let mut v = [0.; 6];
                for i in 0..3 {
                    let (a, c) = (f.get(i)?.as_f64()? / 16., t.get(i)?.as_f64()? / 16.);
                    v[i] = a.min(c);
                    v[i + 3] = a.max(c);
                }
                b = Some(match b {
                    None => v,
                    Some(o) => std::array::from_fn(|i| if i < 3 { o[i].min(v[i]) } else { o[i].max(v[i]) }),
                });
            }
            return Some(b);
        }
        match m["parent"].as_str() {
            Some(p) => id = p.to_owned(),
            None => return Some(None),
        }
    }
    None
}

/// Rotates a box about the block's centre: `x` then `y`, in degrees, as blockstates do.
fn rotate(b: Box6, x: i64, y: i64) -> Box6 {
    let mut pts = vec![];
    for sx in [b[0], b[3]] {
        for sy in [b[1], b[4]] {
            for sz in [b[2], b[5]] {
                let mut p = (sx - 0.5, sy - 0.5, sz - 0.5);
                for _ in 0..(x.rem_euclid(360) / 90) {
                    p = (p.0, p.2, -p.1);
                }
                for _ in 0..(y.rem_euclid(360) / 90) {
                    p = (-p.2, p.1, p.0);
                }
                pts.push((p.0 + 0.5, p.1 + 0.5, p.2 + 0.5));
            }
        }
    }
    let f = |g: fn(&(f64, f64, f64)) -> f64, m: fn(f64, f64) -> f64, s: f64| pts.iter().map(g).fold(s, m);
    [
        f(|p| p.0, f64::min, 9.),
        f(|p| p.1, f64::min, 9.),
        f(|p| p.2, f64::min, 9.),
        f(|p| p.0, f64::max, -9.),
        f(|p| p.1, f64::max, -9.),
        f(|p| p.2, f64::max, -9.),
    ]
}

fn first_model(v: &Value) -> Option<&Value> {
    match v {
        Value::Array(a) => a.first(),
        o if o.is_object() => Some(o),
        _ => None,
    }
}

/// Every variant's key properties and box (`None` inside: empty model). `None` when a model is unknown.
type Variant = (BTreeMap<String, String>, Option<Box6>);

fn variant_boxes(assets: &Path, bs: &Value) -> Option<Vec<Variant>> {
    let mut out = vec![];
    let one = |key: &str, v: &Value| -> Option<Variant> {
        let v = first_model(v)?;
        let b = model_box(assets, v["model"].as_str()?)?;
        let b = b.map(|b| rotate(b, v["x"].as_i64().unwrap_or(0), v["y"].as_i64().unwrap_or(0)));
        let props = key
            .split(',')
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        Some((props, b))
    };
    if let Some(vs) = bs["variants"].as_object() {
        for (k, v) in vs {
            out.push(one(k, v)?);
        }
    } else if let Some(parts) = bs["multipart"].as_array() {
        // Parts that always apply give the outline; conditional ones (arms, connections) do not.
        for p in parts.iter().filter(|p| p.get("when").is_none()) {
            out.push(one("", &p["apply"])?);
        }
        if out.is_empty() {
            out.push(one("", &parts.first()?["apply"])?);
        }
    }
    Some(out)
}

fn same(a: &Option<Box6>, b: &Option<Box6>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6),
        (None, None) => true,
        _ => false,
    }
}

fn box_json(b: &Box6) -> Value {
    json!([[b[0], b[1], b[2], b[3], b[4], b[5]]])
}

/// The `shapes` declaration for the variants, or None when they are one full cube.
fn shapes(vars: &[Variant]) -> Option<(Value, bool)> {
    let first = vars.first()?.1?;
    let full = |b: &Box6| b.iter().zip([0., 0., 0., 1., 1., 1.]).all(|(x, y)| (x - y).abs() < 1e-6);
    if vars.iter().all(|v| same(&v.1, &Some(first))) {
        return (!full(&first)).then(|| (json!({"default": box_json(&first)}), true));
    }
    let names: BTreeSet<&String> = vars.iter().flat_map(|v| v.0.keys()).collect();
    let names: Vec<&String> = names.into_iter().collect();
    let mut subsets: Vec<Vec<&String>> = names.iter().map(|n| vec![*n]).collect();
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            subsets.push(vec![*a, *b]);
        }
    }
    for subset in subsets {
        let mut table: BTreeMap<String, Option<Box6>> = BTreeMap::new();
        let mut consistent = true;
        for (props, b) in vars {
            let Some(vals) = subset.iter().map(|s| props.get(*s).cloned()).collect::<Option<Vec<_>>>() else {
                consistent = false;
                break;
            };
            let key = vals.join(",");
            if table.get(&key).is_some_and(|o| !same(o, b)) {
                consistent = false;
                break;
            }
            table.insert(key, *b);
        }
        if consistent && table.values().all(Option::is_some) {
            let values: Map<String, Value> = table
                .iter()
                .map(|(k, b)| (k.clone(), box_json(&b.unwrap())))
                .collect();
            return Some((
                json!({"properties": subset, "values": values, "default": box_json(&first)}),
                true,
            ));
        }
    }
    Some((json!({"default": box_json(&first)}), true))
}

fn tag_has(root: &Path, tag: &str, id: &str) -> bool {
    read_json(&root.join(format!("data/minecraft/tags/block/{tag}.json")))
        .and_then(|v| {
            v["values"].as_array().map(|a| {
                a.iter().any(|e| e.as_str() == Some(id) || e["id"].as_str() == Some(id))
            })
        })
        .unwrap_or(false)
}

pub(crate) fn declared(name: &str, values: &[String]) -> Value {
    if values.iter().all(|v| v == "true" || v == "false") {
        return json!({"type": "boolean"});
    }
    let mut v: Vec<&String> = values.iter().collect();
    v.sort();
    let first = match name {
        "facing" => "north",
        "axis" => "y",
        _ => "",
    };
    if let Some(i) = v.iter().position(|s| s.as_str() == first) {
        let s = v.remove(i);
        v.insert(0, s);
    }
    json!({"type": "enum", "values": v})
}

pub(crate) fn decls(dir: &Path) -> Vec<(String, String, std::path::PathBuf)> {
    fn walk(d: &Path, prefix: &str, ns: &str, out: &mut Vec<(String, String, std::path::PathBuf)>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                walk(&e.path(), &format!("{prefix}{n}/"), ns, out);
            } else if let Some(s) = n.strip_suffix(".json") {
                out.push((ns.to_owned(), format!("{prefix}{s}"), e.path()));
            }
        }
    }
    let mut out = vec![];
    for ns in fs::read_dir(dir.join("data")).into_iter().flatten().flatten() {
        let name = ns.file_name().to_string_lossy().into_owned();
        walk(&ns.path().join("horizon/block"), "", &name, &mut out);
    }
    out.sort();
    out
}

/// Rewrites the carried block declarations under `dir`; returns one PORTING.md line per block.
pub fn refine(dir: &Path, analysis: &Analysis) -> Vec<String> {
    let assets = dir.join("assets");
    let mut notes = vec![];
    for (ns, name, path) in decls(dir) {
        let id = format!("{ns}:{name}");
        let Some(mut decl) = read_json(&path).filter(Value::is_object) else {
            continue;
        };
        let Some(bs) = read_json(&assets.join(&ns).join("blockstates").join(format!("{name}.json"))) else {
            continue;
        };
        let class: Option<&BlockClass> = analysis.blocks.get(name.rsplit('/').next().unwrap_or(&name));
        let mut props = state_props(&bs);
        let mut why: Vec<String> = vec![];
        if class.is_some_and(|c| c.waterlogged) && !props.contains_key("waterlogged") {
            add(&mut props, "waterlogged", "false");
            add(&mut props, "waterlogged", "true");
            why.push("waterlogged (class names WATERLOGGED)".into());
        }
        let boxes = variant_boxes(&assets, &bs);
        let invisible = class.is_some_and(|c| c.air)
            || boxes
                .as_ref()
                .is_some_and(|v| !v.is_empty() && v.iter().all(|b| b.1.is_none()));
        let obj = decl.as_object_mut().unwrap();
        let mut properties: Map<String, Value> = obj
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let (template, missing) = if invisible {
            ("minecraft:air", props.keys().map(String::as_str).collect())
        } else {
            choose(&name, &props)
        };
        obj.insert("template".into(), json!(template));
        obj.remove("state_properties");
        if !missing.is_empty() {
            let sp: Map<String, Value> = missing
                .iter()
                .map(|p| (p.to_string(), declared(p, &props[*p])))
                .collect();
            obj.insert("state_properties".into(), Value::Object(sp));
            why.push(format!("declares state properties [{}]", missing.join(", ")));
        }
        why.insert(
            0,
            format!(
                "template `{template}` for properties [{}]",
                props.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        );
        if invisible {
            obj.insert("item".into(), json!(false));
            properties.insert("render_shape".into(), json!("INVISIBLE"));
            why.push(if class.is_some_and(|c| c.air) {
                "air-like, no item (class extends AirBlock)".into()
            } else {
                "air-like, no item (its model is empty)".into()
            });
        } else if let Some((s, partial)) = boxes.as_deref().and_then(shapes) {
            obj.insert("shapes".into(), s);
            if partial {
                properties.insert("occludes".into(), json!(false));
                why.push("shape from its model's elements".into());
            }
        }
        if class.is_some_and(|c| c.invisible) && !invisible {
            properties.insert("render_shape".into(), json!("INVISIBLE"));
            properties.insert("occludes".into(), json!(false));
            why.push("draws nothing (its class's `getRenderShape` answers INVISIBLE)".into());
        }
        if class.is_some_and(|c| c.animated) {
            properties.insert("render_shape".into(), json!("ENTITYBLOCK_ANIMATED"));
            properties.insert("occludes".into(), json!(false));
            why.push("drawn by its renderer (class names ENTITYBLOCK_ANIMATED)".into());
        }
        let tool = ["pickaxe", "axe", "shovel", "hoe"]
            .iter()
            .find(|t| tag_has(dir, &format!("mineable/{t}"), &id));
        if let Some(t) = tool {
            why.push(format!("tool: {t} (mineable tag)"));
        }
        if ["needs_stone_tool", "needs_iron_tool", "needs_diamond_tool"]
            .iter()
            .any(|t| tag_has(dir, t, &id))
        {
            properties.insert("requires_tool".into(), json!(true));
            why.push("requires a tool (needs_* tag)".into());
        }
        if !properties.is_empty() {
            obj.insert("properties".into(), Value::Object(properties));
        }
        if let Ok(text) = serde_json::to_string_pretty(&decl) {
            let _ = fs::write(&path, text);
        }
        notes.push(format!("`{id}`: {}", why.join("; ")));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(v: &[(&str, &[&str])]) -> StateProps {
        v.iter()
            .map(|(k, vs)| (k.to_string(), vs.iter().map(|s| s.to_string()).collect()))
            .collect()
    }

    #[test]
    fn six_way_facing_never_takes_a_four_way_template() {
        let p = props(&[("facing", F6), ("waterlogged", &["false", "true"])]);
        assert_eq!(choose("hand_crank", &p), ("minecraft:waxed_lightning_rod", vec![]));
        let p = props(&[("facing", F6)]);
        assert_eq!(choose("sail", &p).0, "minecraft:end_rod");
        let p = props(&[("facing", F6), ("lit", &["true"])]);
        assert_eq!(choose("lamp", &p), ("minecraft:end_rod", vec!["lit"]));
    }

    #[test]
    fn axis_blocks_do_not_inherit_log_stripping() {
        assert_eq!(choose("shaft", &props(&[("axis", &["x", "y", "z"])])).0, "minecraft:basalt");
    }

    #[test]
    fn unknown_properties_are_declared_on_stone() {
        assert_eq!(choose("x", &props(&[("kind", &["a"])])), ("minecraft:stone", vec!["kind"]));
    }

    #[test]
    fn rotations_turn_the_box() {
        let up = [0.25, 0., 0.25, 0.75, 0.5, 0.75];
        let r = rotate(up, 180, 0);
        assert!((r[1] - 0.5).abs() < 1e-9 && (r[4] - 1.).abs() < 1e-9);
        let east = rotate([0., 0.25, 0.25, 0.5, 0.75, 0.75], 0, 90);
        assert!(east[2].abs() < 1e-9 && (east[5] - 0.5).abs() < 1e-9);
    }
}

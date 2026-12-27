//! `PORTING.md`: what was converted, every referenced loader API with its Horizon answer, and the
//! checklist of logic left to port. Also the summary over the mods of one zip.
use crate::generate::{self, Plan};
use horizon_port_pack::check::Check;

/// Where the logic to port comes from.
#[derive(Debug, Default)]
pub struct Logic {
    /// `--source`, `decompiled/`, or nothing (the class names only).
    pub from: String,
    /// The files (or classes) to port, one checklist line each.
    pub files: Vec<String>,
    /// The decompilation notice, when `decompiled/` was written.
    pub decompile_notice: Option<String>,
    /// What was done to the jar and where the source came from (remap, Parchment, fetched source).
    pub notes: Vec<String>,
    /// Lines of the Java to port (`decompiled/` or the source, packed jars left out); 0 without Java.
    pub java_lines: usize,
    /// Of those, the lines of files that draw on the client ([`java_measure`]).
    pub client_lines: usize,
}

/// The triage lane the size of the Java alone asks for (`small` up to 2,000 lines, `medium` up to 15,000): a mod of few
/// classes can still be thousands of lines (notenoughanimations: 26 animations, ~4,000 lines, is not `small`).
pub fn size_lane(java_lines: usize) -> &'static str {
    match java_lines {
        0 => "-",
        ..=2_000 => "small",
        ..=15_000 => "medium",
        _ => "large",
    }
}

/// Lines of the `.java` files under `root` (packed jars in `_jars/` left out), and the lines of those that draw on the
/// client: they import `net.minecraft.client.`, `com.mojang.blaze3d.`, `org.lwjgl.` or Fabric's client API.
pub fn java_measure(root: &std::path::Path) -> (usize, usize) {
    fn walk(dir: &std::path::Path, top: bool, out: &mut (usize, usize)) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if !(top && e.file_name() == "_jars") && !shaded_segment(&e.file_name().to_string_lossy()) {
                    walk(&p, false, out);
                }
            } else if p.extension().is_some_and(|x| x == "java")
                && e.file_name() != "package-info.java"
                && let Ok(t) = std::fs::read_to_string(&p)
            {
                let n = t.lines().count();
                out.0 += n;
                let client = ["net.minecraft.client.", "com.mojang.blaze3d.", "org.lwjgl.", "net.fabricmc.fabric.api.client."];
                if t.lines().any(|l| l.strip_prefix("import ").is_some_and(|i| client.iter().any(|c| i.trim_start_matches("static ").starts_with(c)))) {
                    out.1 += n;
                }
            }
        }
    }
    let mut out = (0, 0);
    walk(root, true, &mut out);
    out
}

/// A package segment of library code shaded into the mod (player_locator_plus: `sh.sit.plp.kotlin_shaded`, `ktoml_shaded`;
/// plain `kotlin`/`kotlinx`/`ktoml`, `shaded`, `shadow`): library code, not the mod's logic, so it is not sized,
/// listed or translated.
pub fn shaded_segment(seg: &str) -> bool {
    let s = seg.to_ascii_lowercase();
    ["kotlin", "kotlinx", "ktoml", "shaded", "shadow", "shadowed", "relocated", "libs_shaded"].contains(&s.as_str())
        || ["_shaded", "_shadedx", "_shadow", ".shaded"].iter().any(|t| s.ends_with(t))
}

/// Whether a `/`- or `.`-separated path or package lies in shaded library code ([`shaded_segment`]).
pub fn in_shaded(path: &str) -> bool {
    path.split(['/', '.']).any(shaded_segment)
}

/// The lane the work asks for and why: the larger of the size lane and the `todo!` lane (`small` up to 150 `todo!`s,
/// `medium` up to 1,500), then one lane up when most of the lines draw on the client (drawing counts 0% until a
/// screenshot proves it; wakes: 4,149 lines, 702 `todo!`, 72% client drawing, was taken for small).
pub fn work_lane(java_lines: usize, client_lines: usize, todos: Option<usize>) -> (&'static str, String) {
    const LANES: [&str; 3] = ["small", "medium", "large"];
    if java_lines == 0 {
        return ("-", "no Java".into());
    }
    let size = LANES.iter().position(|l| *l == size_lane(java_lines)).unwrap_or(0);
    let mut why = vec![format!("{java_lines} lines ({})", LANES[size])];
    let mut lane = size;
    if let Some(t) = todos {
        let by_todo = match t {
            ..=150 => 0,
            ..=1_500 => 1,
            _ => 2,
        };
        why.push(format!("{t} `todo!` ({})", LANES[by_todo]));
        lane = lane.max(by_todo);
    }
    let share = client_lines * 100 / java_lines;
    if client_lines * 2 > java_lines {
        why.push(format!("{share}% client drawing code (one lane up)"));
        lane = (lane + 1).min(2);
    } else if client_lines > 0 {
        why.push(format!("{share}% client drawing code"));
    }
    (LANES[lane], why.join(", "))
}

const COVERAGE: &str =
    "https://github.com/KubePixel/kuberizon/blob/main/docs/neoforge-events-coverage.md";
const PARITY: &str = "https://github.com/KubePixel/kuberizon/blob/main/docs/neoforge-parity.md";
const BOOK: &str = "https://github.com/KubePixel/kuberizon/tree/main/docs/modding/src";

/// `outside/` files counted per folder (three levels: `assets/<ns>/<folder>`); a folder of one file shows the file.
fn outside_summary(outside: &[String]) -> Vec<(String, usize)> {
    let mut by: std::collections::BTreeMap<String, Vec<&String>> = Default::default();
    for p in outside {
        let parts: Vec<&str> = p.split('/').collect();
        let key = if parts.len() > 3 { parts[..3].join("/") } else { p.clone() };
        by.entry(key).or_default().push(p);
    }
    by.into_iter().map(|(k, v)| if v.len() == 1 { (v[0].clone(), 1) } else { (k, v.len()) }).collect()
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}

/// What the converter found beyond the stubs; every guess is marked as one.
#[derive(Debug, Default)]
pub struct Findings {
    pub block_notes: Vec<String>,
    /// The Java registration code was read (source or decompiled), so block lines say what it decided.
    pub java_registry: bool,
    /// What the converter tidied or declared beyond the carry (assets, data, left-out blocks).
    pub fixes: Vec<String>,
    pub conv_tags: Vec<crate::extras::ConvTag>,
    pub recipe_own: std::collections::BTreeMap<String, usize>,
    pub recipe_foreign: std::collections::BTreeMap<String, usize>,
    pub recipe_classes: Vec<String>,
    pub tab: Option<String>,
    pub menus: Vec<String>,
    pub config: Vec<String>,
    pub overrides: Vec<String>,
    pub mixins: Vec<String>,
    pub light_values: Vec<i32>,
    pub nested: Vec<String>,
    pub nested_decompiled: bool,
    /// Packed jars with their own mod metadata: `` `id` version (`path`) `` each.
    pub nested_mods: Vec<String>,
    /// Structure processor types horizon-port-pack dropped, with the lists and pools that use them.
    pub dropped_processors: Vec<String>,
    /// Built-in data/resource packs (`extras::builtin_packs`): merged or left, one line each.
    pub builtin_packs: Vec<String>,
    /// Config file names the Java uses that Horizon's `ConfigPath` refuses for the mod.
    pub refused_configs: Vec<String>,
    pub junk: Vec<String>,
    /// The Minecraft version and loader the jar says it targets (horizon-port-pack's `JarInfo`).
    pub detected: String,
}

fn section(o: &mut String, title: &str, intro: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    *o += &format!("\n## {title}\n\n{intro}\n\n");
    for l in lines {
        *o += &format!("- {}\n", l.replace(char::is_control, " "));
    }
}

/// One checklist line per config name Horizon refuses even in the manifest's `config_files`: the rename is port work,
/// not an engine gap.
fn refused_config_checklist(refused: &[String]) -> String {
    refused.iter().map(|r| format!("- [ ] Config file renamed (Horizon refuses the Java's name; a port step, not a gap): {}\n", r.replace(char::is_control, " "))).collect()
}

/// The note of the `libraries.md` row whose Horizon mod id is `id` and whose status is `built-in` (horizon-port-pack or
/// the engine already handles that library: Moog's Structure Lib).
pub fn built_in_library(id: &str) -> Option<String> {
    library_status(id).filter(|(s, _)| s == "built-in").map(|(_, n)| n)
}

/// The status and note of the `libraries.md` row whose Horizon mod id is `id` (the dependency's `-` spelled `_`).
pub fn library_status(id: &str) -> Option<(String, String)> {
    let id = crate::depdup::library_id(id);
    include_str!("../docs/porting/libraries.md").lines().find_map(|l| {
        let f: Vec<&str> = l.split('|').map(str::trim).collect();
        (f.len() > 5 && f[3] == format!("`{id}`")).then(|| (f[4].to_owned(), f[5].to_owned()))
    })
}

/// A `Requires` entry with what its `libraries.md` row says to do.
fn requires_entry(d: &str) -> String {
    match library_status(d).map(|(s, _)| s).as_deref() {
        Some("built-in") => format!("{d} (built-in: no crate or `[dependencies]` entry)"),
        Some("not needed") => format!("{d} (library, not needed: no crate; call Horizon directly as its `docs/porting/libraries.md` row maps it)"),
        Some("not ported") => format!("{d} (library, not ported yet: `docs/porting/libraries.md`)"),
        _ => d.to_owned(),
    }
}

pub fn porting_md(plan: &Plan, check: &Check, logic: &Logic, outside: &[String], f: &Findings) -> String {
    let stubs = generate::stubs(plan);
    let name = if plan.name.is_empty() {
        &plan.id
    } else {
        &plan.name
    };
    let mut o = format!(
        "# Porting {}\n\nGenerated by horizon-mod-porter. Regenerate with `horizon-mod-porter convert <jar> --force`.\n\n",
        cell(name)
    );
    o += "## Identity\n\n| | |\n|---|---|\n";
    for (k, v) in [
        ("Mod id (Horizon)", plan.id.as_str()),
        ("Original id", &plan.original_id),
        ("Version", &plan.version),
        (
            "Loader",
            if plan.loader.is_empty() {
                "none (data/resource pack)"
            } else {
                &plan.loader
            },
        ),
        ("Minecraft (declared)", &plan.minecraft),
        ("Detected source", &f.detected),
        (
            "Licence",
            if plan.license.is_empty() {
                "not stated"
            } else {
                &plan.license
            },
        ),
        ("Authors", &plan.authors.join(", ")),
        ("Requires", &check.depends.iter().map(|d| requires_entry(d)).collect::<Vec<_>>().join(", ")),
        ("Source / home page", &plan.url),
        ("Description", &plan.description),
    ] {
        if !v.is_empty() {
            o += &format!("| {k} | {} |\n", cell(v));
        }
    }
    o += &format!(
        "\nHorizon's verdict on the jar alone: **{}**. {}\n",
        check.verdict.label(),
        cell(&check.summary)
    );
    if let Some(how) = built_in_library(&plan.original_id).or_else(|| built_in_library(&plan.id)) {
        o += &format!(
            "\n**Built-in library.** Horizon already runs this library (`docs/porting/libraries.md`, status `built-in`): {}\n\nNothing to port for what that covers, and its dependents need no crate or `[dependencies]` entry; the classes listed below are the Java behind it. Port only what the row lists as not ported, if a dependent needs it.\n",
            cell(&how)
        );
    } else if plan.library {
        o += "
**Library.** This mod has no blocks or items and other mods depend on it, so \"nothing to port\" is the wrong verdict: **port the surface its dependents use.** List the calls the dependents make (`horizon-mod-porter surface <its package> out/<dependent>...`), port only those (record the row in `docs/porting/libraries.md`), and keep the rest listed as not ported. The crate is in library shape: `standalone` is a default feature gating the `#[horizon_mod]` entry point, so a dependent uses it with `default-features = false` and the entry point is not linked twice (pitfalls entry 55).
";
    }
    if let Some(notice) = &logic.decompile_notice {
        o += &format!("\n## Decompiled code\n\n{notice}\n");
    }
    if !logic.notes.is_empty() {
        o += "\n## Names and source\n\n";
        for n in &logic.notes {
            o += &format!("- {}\n", cell(n));
        }
    }
    let c = &plan.content;
    o += "\n## Carried automatically\n\nUpgraded to 26.3 formats by horizon-port-pack and copied into `assets/` and `data/`:\n\n";
    for p in &check.ports {
        o += &format!("- {p}\n");
    }
    o += &format!(
        "\nRegistrations in `src/content.rs`: {} blocks and {} items (requested as keys in `register`), \
         {} blockstates, {} item definitions, {} loot tables, {} recipes, {} tags, {} translation keys.\n",
        c.blocks.len(),
        c.items.len(),
        c.blockstates.len(),
        c.item_models.len(),
        c.loot_tables.len(),
        c.recipes.len(),
        c.tags.len(),
        c.lang_keys.len()
    );
    if !check.skipped.is_empty() {
        o += "\nNot carried (needs code or has no Horizon equivalent yet):\n\n";
        for s in &check.skipped {
            o += &format!("- {}\n", cell(s));
        }
    }
    if !outside.is_empty() {
        o += &format!(
            "\n{} files are in `outside/` for review (other namespaces, or files the game would refuse); they are not packed:\n\n",
            outside.len()
        );
        for (dir, n) in outside_summary(outside) {
            o += &if n == 1 { format!("- `outside/{}`\n", cell(&dir)) } else { format!("- `outside/{}/` ({n} files)\n", cell(&dir)) };
        }
    }
    if !f.junk.is_empty() {
        o += &format!("\nNot carried (source art no resource pack reads): {}.\n", f.junk.iter().map(|j| format!("`{j}`")).collect::<Vec<_>>().join(", "));
    }
    section(
        &mut o,
        "Block declarations (derived from the jar's data)",
        if f.java_registry {
            "Lines saying `from the Java` were read from the registration code (`ofFullCopy`, the `Properties` chain, the class chain, `createBlockStateDefinition`): template, hardness, resistance, sound, light, occlusion, push reaction, random ticks, state properties, fuel and stack size. Lines marked `(guess)` or `kept as guessed` come from names, blockstates, models and tags only: check them against the original. Map colour and `getName` are not carried."
        } else {
            "Template, state properties, shapes and tool hints come from each block's blockstate, models and tags, and from block classes whose name matches the block. Everything here is a GUESS to check against the original: hardness, resistance, sounds, map colour and light level are in code and are not carried (a block keeps its template's). Run with `--decompile` or `--source` and the registration code is read instead."
        },
        &f.block_notes,
    );
    section(&mut o, "Tidied or declared by the converter", "Beyond the carry; check what matters to the port:", &f.fixes);
    if !f.light_values.is_empty() && !f.java_registry {
        o += &format!("\nThe classes set light levels in code (constant lambdas returning {:?}); which block each belongs to is not resolved, so no `light` was written.\n", f.light_values);
    }
    if !f.conv_tags.is_empty() {
        o += "\n## `c:` convention tags used\n\nHorizon has a built-in `c:` tag set; none is generated here. The mod's own `c:` tag files are carried into `data/c/tags/`. Check each tag exists in Horizon's set:\n\n| Tag | Files using it | Mod carries a tag file |\n|---|---:|---|\n";
        for t in &f.conv_tags {
            o += &format!("| `#{}` | {} | {} |\n", t.tag, t.uses, if t.carried { "yes" } else { "no" });
        }
    }
    if !f.recipe_own.is_empty() || !f.recipe_foreign.is_empty() || !f.recipe_classes.is_empty() {
        o += "\n## Recipe types and serializers\n\n";
        if !f.recipe_own.is_empty() {
            o += "The mod's own types are registered raw in `register` (`content::RECIPE_TYPES`: `register_recipe_type` + `register_raw_recipe_serializer`), so their carried files load; the machines read them with `host.recipes_of_type(..)`:\n\n";
            for (t, n) in &f.recipe_own {
                o += &format!("- `{t}`: {n} recipes\n");
            }
        }
        if !f.recipe_foreign.is_empty() {
            o += "\nTypes of other mods (their own port must register them):\n\n";
            for (t, n) in &f.recipe_foreign {
                o += &format!("- `{t}`: {n} recipes\n");
            }
        }
        if !f.recipe_classes.is_empty() {
            o += &format!("\nRecipe and serializer classes in the jar: {}.\n", f.recipe_classes.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", "));
        }
    }
    let mut decl = f.menus.clone();
    decl.extend(f.tab.clone());
    decl.extend(f.config.clone());
    section(&mut o, "Creative tab, menu and config declarations", "Generated from the jar's class names and lang keys; check each against the original.", &decl);
    section(
        &mut o,
        "Vanilla methods the classes override",
        "Each override with where it goes in Horizon (hooks are stubbed, commented out, in `src/lib.rs`):",
        &f.overrides,
    );
    section(&mut o, "Config file names Horizon refuses", "A mod may only write `<id>.<ext>`, `<id>-<rest>`, `<id>_<digits>[.<ext>]`, files under `<id>/` in `config/` (`ConfigPath::owned_by`, `<id>` being the Horizon id: dashes become `_`) and the plain file names its manifest lists in `config_files`; rename each of these as shown, in the port (it is not an engine gap; the checklist repeats each), and read the old name nowhere (URLs and resource ids such as `id(\"config/x.json\")` are not listed):", &f.refused_configs);
    section(
        &mut o,
        "Built-in packs",
        "Packs the original registers as built-in (Puzzles Lib `registerBuiltInPack`, Fabric `registerBuiltinResourcePack`):",
        &f.builtin_packs,
    );
    section(
        &mut o,
        "Mixins",
        "Targets and injections from the jar's `@Mixin` annotations:",
        &f.mixins,
    );
    if !f.dropped_processors.is_empty() {
        o += "\n## Structure processors dropped\n\nProcessor types written in Java with no data form in Horizon: horizon-port-pack took them out of their lists (the game refuses a list with a type it does not know, and every pool naming it). \
              A type a pool uses leaves those structures undecorated (no pillars, spawners or block swaps it would make); a type no pool uses changes nothing.\n\n";
        for d in &f.dropped_processors {
            o += &format!("- {d}\n");
        }
    }
    if !f.nested_mods.is_empty() {
        o += "\n## Dependencies packed in the jar\n\nSeparate mods or libraries (each has its own mod metadata), not this mod's code: never translated and not in the checklist (with `--decompile` their Java is in `decompiled/_jars/<name>/`, to read the calls this mod makes). \
              Port each once on its own (see `docs/porting/libraries.md` for ported ones) and depend on it; never copy it into this crate.\n\n";
        for n in &f.nested_mods {
            o += &format!("- {n}\n");
        }
    }
    if !f.nested.is_empty() {
        o += "\n## Libraries packed in the jar\n\n";
        for n in &f.nested {
            o += &format!("- `{n}`\n");
        }
        o += &if f.nested_decompiled {
            "\nDecompiled with the mod into `decompiled/_jars/<library>/`, one subfolder each (`translate` skips them).\n".to_owned()
        } else {
            "\nNot decompiled: run `convert --decompile` to get them in `decompiled/_jars/<library>/`.\n".to_owned()
        };
    }
    o += &format!(
        "\n## Referenced loader APIs\n\nFrom the jar's constant pools (no class body read), looked up in the hook catalog of Horizon `{}`. \
         Coverage across NeoForge: [{}]({COVERAGE}), [parity]({PARITY}).\n\n",
        crate::hooks::rev(),
        "events coverage"
    );
    if plan.neoforge.is_empty() && plan.fabric.is_empty() {
        o += "None: the jar references no NeoForge event, capability or extension method, and no Fabric API class.\n";
    } else {
        o += "| API | Coverage | Horizon | Stub |\n|---|---|---|---|\n";
        for (java, a) in &plan.neoforge {
            let stub = if a.stubs.is_empty() {
                "-".to_owned()
            } else {
                a.stubs
                    .iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            o += &format!(
                "| NeoForge `{java}` | {} | {} | {stub} |\n",
                a.coverage,
                cell(&a.horizon)
            );
        }
        for (class, (hooks, other)) in &plan.fabric {
            let (coverage, stub) = if hooks.is_empty() && !other.is_empty() {
                ("covered", "-".to_owned())
            } else if hooks.is_empty() {
                ("missing", "-".to_owned())
            } else {
                (
                    "hooked",
                    hooks
                        .iter()
                        .map(|h| format!("`{}`", h.name))
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            };
            o += &format!(
                "| {} `{class}` | {coverage} | {} | {stub} |\n",
                if crate::hooks::is_library(class.split('.').next().unwrap_or(class)) { "Library" } else { "Fabric API" },
                match (hooks.is_empty(), other.is_empty()) {
                    (true, true) => "look it up by behaviour".to_owned(),
                    (_, false) => format!("`{other}`"),
                    (false, true) => "hook counterparts".to_owned(),
                }
            );
        }
        let missing: Vec<&String> = plan
            .neoforge
            .iter()
            .filter(|(_, a)| matches!(a.coverage, "missing" | "no hook" | "not quite"))
            .map(|(n, _)| n)
            .collect();
        if !missing.is_empty() {
            o += "\n### Missing or partial\n\nNo hook does exactly what these did. Reproduce the behaviour with what exists (a nearby hook, a Part, data), or record it as a gap:\n\n";
            for n in missing {
                o += &format!("- `{n}`: {}\n", cell(&plan.neoforge[n].horizon));
            }
        }
    }
    if !check.code.examples.is_empty() {
        o += "\n## Behaviour the classes declare\n\nClasses with behaviour of their own and the vanilla methods they override (names only):\n\n";
        for (class, methods) in &check.code.examples {
            o += &format!("- `{}`: {}\n", cell(class), cell(&methods.join(", ")));
        }
    }
    o += "\n## Checklist\n\n";
    o += &format!("Port from: {}.\n\n", logic.from);
    if logic.java_lines > 0 {
        let (lane, why) = work_lane(logic.java_lines, logic.client_lines, None);
        o += &format!(
            "Size: **{} lines of Java** in {} files, lane `{lane}` by size and drawing ({why}; `translate` adds the `todo!` count in TRANSLATION.md; triage takes the larger of this and the lane of its classes, Mixins and unmapped APIs).\n\n",
            logic.java_lines,
            logic.files.len(),
        );
    }
    if !stubs.is_empty() {
        o += "The hook stubs below were matched by event or method NAME. A name match is not a route: check that the hook can do what the Java does before un-stubbing it (a feature with no route is a gap, not a port).\n\n";
    }
    for (hook, from) in stubs.values() {
        o += &format!(
            "- [ ] `{}::{}` ({})\n",
            hook.owner,
            hook.name,
            from.join(", ")
        );
    }
    for (java, a) in plan
        .neoforge
        .iter()
        .filter(|(_, a)| a.coverage == "mod API")
    {
        o += &format!("- [ ] `{java}` in `register` with {}\n", a.horizon);
    }
    o += &refused_config_checklist(&f.refused_configs);
    for f in &logic.files {
        let (path, note) = f.split_once('\t').unwrap_or((f, ""));
        o += &format!("- [ ] `{}`{}\n", cell(path), cell(note));
    }
    o += &format!(
        "- [ ] `cargo check` passes; behaviour matches the original\n- [ ] Built and played: `horizon-launcher native-build . --instance <instance> --trust-native-code`\n\n\
         Hook reference: the [modding book]({BOOK}) and each stub's doc link.\n"
    );
    o
}

/// One converted mod, for the summary of a zip.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub version: String,
    pub code: bool,
    pub carried: usize,
    pub apis: usize,
    pub covered: usize,
    pub layer: usize,
    /// [`Logic::java_lines`].
    pub java_lines: usize,
}

pub fn summary_md(
    title: &str,
    rows: &[Row],
    failed: &[(String, String)],
    not_included: &[String],
) -> String {
    let mut o = format!(
        "# Porting {}\n\nGenerated by horizon-mod-porter: one crate per mod, in dependency order (a mod after those it needs). \
         Each crate's own PORTING.md has the details.\n\n| # | Mod | Kind | Java lines (lane by size) | Carried files | Referenced APIs | Coverage | Crate |\n|---:|---|---|---:|---:|---:|---|---|\n",
        cell(title)
    );
    for (i, r) in rows.iter().enumerate() {
        let coverage = if r.apis == 0 {
            "-".to_owned()
        } else {
            format!("{}/{} with a Horizon answer", r.covered, r.apis)
        };
        o += &format!(
            "| {} | `{}` {} | {} | {} | {} | {} | {coverage} | [`{}/`]({}/PORTING.md) |\n",
            i + 1,
            r.id,
            cell(&r.version),
            if r.code { "code" } else { "data-only" },
            if r.java_lines == 0 { "-".to_owned() } else { format!("{} ({})", r.java_lines, size_lane(r.java_lines)) },
            r.carried,
            r.apis,
            r.id,
            r.id
        );
    }
    if !failed.is_empty() {
        o += "\n## Not converted\n\n";
        for (what, why) in failed {
            o += &format!("- `{}`: {}\n", cell(what), cell(why));
        }
    }
    if !not_included.is_empty() {
        o += "\n## Not included\n\nThe pack lists these but does not contain them. Pass `--fetch` to download them from Modrinth (by hash), or put the jars in a zip yourself.\n\n";
        for n in not_included {
            o += &format!("- `{}`\n", cell(n));
        }
    }
    o
}

#[cfg(test)]
mod size_tests {
    #[test]
    fn lanes_by_size_and_the_summary_shows_them() {
        use super::size_lane;
        assert_eq!([size_lane(0), size_lane(800), size_lane(4_000), size_lane(15_795)], ["-", "small", "medium", "large"]);
        let row = super::Row { id: "nea".into(), version: "1.0".into(), code: true, carried: 3, apis: 0, covered: 0, layer: 0, java_lines: 4_000 };
        assert!(super::summary_md("t", &[row], &[], &[]).contains("| 4000 (medium) |"));
    }

    #[test]
    fn todos_and_client_drawing_raise_the_lane() {
        use super::work_lane;
        assert_eq!(work_lane(800, 0, Some(40)).0, "small");
        assert_eq!(work_lane(800, 0, Some(400)).0, "medium", "many todo! in few lines");
        // wakes: medium by size and by todo!, mostly drawing: large
        let (lane, why) = work_lane(4_149, 2_978, Some(702));
        assert_eq!(lane, "large", "{why}");
        assert!(why.contains("702 `todo!` (medium)") && why.contains("71% client drawing code (one lane up)"), "{why}");
        assert_eq!(work_lane(800, 300, None).0, "small");
        let t = crate::convert::Scratch::new("measure").unwrap();
        std::fs::create_dir_all(t.0.join("a")).unwrap();
        std::fs::create_dir_all(t.0.join("_jars/lib")).unwrap();
        std::fs::write(t.0.join("a/R.java"), "import net.minecraft.client.gui.GuiGraphics;\nclass R {}\n").unwrap();
        std::fs::write(t.0.join("a/L.java"), "import java.util.List;\nclass L {\n}\n").unwrap();
        std::fs::write(t.0.join("_jars/lib/X.java"), "class X {}\n").unwrap();
        assert_eq!(super::java_measure(&t.0), (5, 2));
    }
}

#[cfg(test)]
mod built_in_tests {
    #[test]
    fn built_in_libraries_come_from_libraries_md() {
        assert!(super::built_in_library("moogs_structures").is_some_and(|n| n.contains("horizon-port-pack")));
        assert!(super::built_in_library("mcjtylib").is_none() && super::built_in_library("nothing").is_none());
        assert!(super::requires_entry("puzzleslib").contains("not needed") && super::requires_entry("architectury").contains("not needed"));
        assert_eq!(super::requires_entry("fabric-api"), "fabric-api");
    }

    #[test]
    fn each_refused_config_name_is_a_checklist_step() {
        let (_, v) = crate::extras::foreign_config_names(&["P = FabricLoader.getInstance().getConfigDir().resolve(\"fx/crystal.json\");".to_owned()], "crystalglow");
        assert_eq!(super::refused_config_checklist(&v), "- [ ] Config file renamed (Horizon refuses the Java's name; a port step, not a gap): `fx/crystal.json` (a string in the Java): Horizon's ConfigPath refuses it for `crystalglow`; use `crystalglow/fx/crystal.json`\n");
    }
}

#[cfg(test)]
mod outside_tests {
    #[test]
    fn outside_is_summarised_per_folder() {
        let files: Vec<String> = ["assets/mono/sounds/a/b.ogg", "assets/mono/sounds/c.ogg", "assets/mono/sounds.json", "assets/minecraft/config/x/y.json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            super::outside_summary(&files),
            vec![("assets/minecraft/config/x/y.json".to_string(), 1), ("assets/mono/sounds".to_string(), 2), ("assets/mono/sounds.json".to_string(), 1)]
        );
    }
}

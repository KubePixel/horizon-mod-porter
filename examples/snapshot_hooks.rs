//! Maintainer tool: rewrites `src/hooks.tsv`, the hook signatures the generated stubs copy.
//!
//! `cargo run --example snapshot_hooks -- <horizon checkout> <mod_api_generated.rs>`
//!
//! `mod_api_generated.rs` is what `horizon-mod-vocab`'s build script writes into its `OUT_DIR`
//! (build any crate that depends on `horizon-mod-api` from the checkout, then find
//! `target/debug/build/horizon-mod-vocab-*/out/mod_api_generated.rs`). The checkout must be the
//! commit in `src/horizon_rev.txt`, so the stubs match the API the generated crates pin.
use std::{collections::BTreeMap, fs, path::Path};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [root, generated] = &args[..] else {
        return Err("usage: snapshot_hooks <horizon checkout> <mod_api_generated.rs>".into());
    };
    let text = fs::read_to_string(generated).map_err(|e| format!("{generated}: {e}"))?;
    // Hook name -> declaration file, for the doc link.
    let hooks_dir = Path::new(root).join("crates/horizon-mod-vocab/src/hooks");
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(&hooks_dir).map_err(|e| format!("{}: {e}", hooks_dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut chunk = String::new();
        for line in source.lines() {
            chunk.push_str(line);
            if let Some(name) = line
                .trim_start()
                .strip_prefix("fn ")
                .and_then(|l| l.split('(').next())
            {
                files
                    .entry(name.to_owned())
                    .or_insert_with(|| (file.clone(), fabric(&chunk), neoforge(&chunk)));
                chunk.clear();
            }
        }
    }
    let mut out = String::from(
        "# trait\thook\tside\tdeclaration file\tfabric counterparts\tneoforge counterparts\tsignature with its default body\n",
    );
    let (mut current, mut side) = (None::<String>, String::new());
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("pub trait ") {
            let name = rest.split([':', ' ', '{']).next().unwrap_or_default();
            current = (name == "Hooks" || name.ends_with("Part")).then(|| name.to_owned());
            continue;
        }
        if line == "}" {
            current = None;
        }
        let Some(trait_name) = &current else { continue };
        if let Some(s) = line.strip_prefix("/// Side: ") {
            side = s.trim_end_matches('.').to_owned();
        }
        if let Some(rest) = line.strip_prefix("fn ") {
            let name = rest.split('(').next().unwrap_or_default();
            if name != "register" && line.ends_with('}') && files.contains_key(name) {
                let (file, fabric, neoforge) = &files[name];
                out += &format!(
                    "{trait_name}\t{name}\t{side}\t{file}\t{fabric}\t{neoforge}\t{line}\n"
                );
            }
            side.clear();
        }
    }
    let dest = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/hooks.tsv");
    fs::write(&dest, out).map_err(|e| format!("{}: {e}", dest.display()))?;
    println!("wrote {}", dest.display());
    Ok(())
}

/// The `fabric = ["A.B", ...]` counterparts of the `#[hook(...)]` in `chunk`, comma-joined.
fn fabric(chunk: &str) -> String {
    let Some(start) = chunk.find("fabric = [") else {
        return String::new();
    };
    let rest = &chunk[start + "fabric = [".len()..];
    let list = &rest[..rest.find(']').unwrap_or(rest.len())];
    let names: Vec<&str> = list
        .split(',')
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .collect();
    names.join(",")
}

/// The names of the `neoforge = "..."` label in `chunk` (notes in brackets dropped), comma-joined.
fn neoforge(chunk: &str) -> String {
    let Some(start) = chunk.find("neoforge = \"") else {
        return String::new();
    };
    let rest = &chunk[start + "neoforge = \"".len()..];
    let label = &rest[..rest.find('"').unwrap_or(rest.len())];
    let (mut plain, mut depth) = (String::new(), 0u32);
    for c in label.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let names: Vec<&str> = plain
        .split([',', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("none"))
        .collect();
    names.join(",")
}

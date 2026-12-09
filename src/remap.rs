//! Old jars to Mojang names. Forge/NeoForge 1.17-1.20.4 jars reference Minecraft by SRG member
//! names (`m_46859_`), Fabric/Quilt jars by intermediary names (`method_5773`). Before everything
//! else the jar is remapped to Mojang names: the mappings are downloaded (Mojang's official
//! mappings from piston-meta, MCPConfig from maven.minecraftforge.net or Fabric's intermediary from
//! maven.fabricmc.net, each hash-checked and cached), composed in memory (`mappings.rs`) and applied
//! by an open-source remapper run as `java -jar`: neoforged AutoRenamingTool (LGPL-2.1) for SRG,
//! FabricMC tiny-remapper (LGPL-3.0) for intermediary. Mojang's mappings are Mojang's, used locally;
//! the remapped jar stays in the out folder and is never committed.
use crate::{
    archive,
    mappings::{self, Official},
    net::{self, Check},
};
use horizon_port_pack::entry::Budget;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const ART_VERSION: &str = "2.0.18";
const ART_SHA256: &str = "64ece9706e5b111cebcb662d4eab56ba6b9b9b3b4bee1766382352fe02a6a7f3";
const TINY_VERSION: &str = "0.15.0";
const TINY_SHA256: &str = "ca93f562ab05daea928c7b89a355188c068d6154c9f7f485e8704dbaf35bfd44";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Srg,
    Intermediary,
}

/// `1.20.1` -> (1, 20, 1); `None` for anything that is not `1.x[.y]`.
pub fn version(mc: &str) -> Option<(u32, u32, u32)> {
    let mut it = mc.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    let (a, b) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    (mc.starts_with(|c: char| c.is_ascii_digit()) && a == 1).then_some((a, b, it.next().and_then(|p| p.parse().ok()).unwrap_or(0)))
}

/// Which names a jar carries, from its loader and Minecraft version (`None`: Mojang names already,
/// or not something this can remap).
pub fn needed(loader: &str, mc: &str) -> Option<Kind> {
    let (_, minor, patch) = version(mc)?;
    match loader {
        "forge" | "neoforge" if minor >= 17 && (minor, patch) < (20, 5) => Some(Kind::Srg),
        "fabric" | "quilt" if minor >= 14 => Some(Kind::Intermediary),
        _ => None,
    }
}

/// Whether the jar's Minecraft references are Mojang-named (so Parchment names apply).
pub fn mojang_named(loader: &str, mc: &str) -> bool {
    matches!(loader, "neoforge" | "forge")
        && version(mc).is_some_and(|(_, minor, patch)| (minor, patch) >= (20, 5))
}

pub struct Remapped {
    pub jar: PathBuf,
    pub kind: Kind,
    pub note: String,
}

fn tool(name: &str, url: &str, sha: &str) -> Result<PathBuf, String> {
    net::cached(name, url, &Check::Sha256(sha))
}

/// Mojang's client mappings (ProGuard text) for `mc`, cached.
pub fn mojang_mappings(mc: &str) -> Result<String, String> {
    let name = format!("mojang-{mc}-client.txt");
    if let Some(p) = crate::decompile::cache_dir().map(|d| d.join(&name)).filter(|p| p.is_file()) {
        return fs::read_to_string(p).map_err(|e| e.to_string());
    }
    let manifest: serde_json::Value = serde_json::from_str(&net::get_text(
        "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
    )?)
    .map_err(|e| e.to_string())?;
    let v = manifest["versions"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["id"] == mc))
        .ok_or(format!("Minecraft {mc} is not in Mojang's version manifest"))?;
    let (url, sha1) = (v["url"].as_str().unwrap_or_default(), v["sha1"].as_str().unwrap_or_default());
    let meta = net::get(url)?;
    if net::sha1(&meta) != sha1 {
        return Err(format!("{url}: does not match the manifest's sha1"));
    }
    let meta: serde_json::Value = serde_json::from_slice(&meta).map_err(|e| e.to_string())?;
    let d = &meta["downloads"]["client_mappings"];
    let (murl, msha) = (d["url"].as_str(), d["sha1"].as_str());
    let (Some(murl), Some(msha)) = (murl, msha) else {
        return Err(format!("Minecraft {mc} has no official (Mojang) mappings"));
    };
    let path = net::cached(&name, murl, &Check::Sha1(msha))?;
    fs::read_to_string(path).map_err(|e| e.to_string())
}

/// Fabric's intermediary (obf -> intermediary, tiny v2) for `mc`, hash-checked and cached.
pub fn intermediary(mc: &str) -> Result<Vec<mappings::TinyClass>, String> {
    let ijar = net::cached(
        &format!("intermediary-{mc}-v2.jar"),
        &format!("https://maven.fabricmc.net/net/fabricmc/intermediary/{mc}/intermediary-{mc}-v2.jar"),
        &Check::MavenSha1,
    )?;
    Ok(mappings::parse_tiny2(&net::zip_text(&ijar, "mappings/mappings.tiny")?))
}

fn latest(url: &str, prefix: &str) -> Result<String, String> {
    let xml = net::get_text(url)?;
    xml.split("<version>")
        .skip(1)
        .filter_map(|s| s.split("</version>").next())
        .filter(|v| v.starts_with(prefix) && v[prefix.len()..].chars().next().is_some_and(|c| c.is_ascii_digit()))
        .last()
        .map(str::to_owned)
        .ok_or(format!("no version starting {prefix} in {url}"))
}

fn srg_mappings(mc: &str) -> Result<(Vec<mappings::SrgClass>, String), String> {
    let base = "https://maven.minecraftforge.net/de/oceanlabs/mcp/mcp_config";
    let ver = latest(&format!("{base}/maven-metadata.xml"), &format!("{mc}-"))?;
    let zip = net::cached(
        &format!("mcp_config-{ver}.zip"),
        &format!("{base}/{ver}/mcp_config-{ver}.zip"),
        &Check::MavenSha1,
    )?;
    Ok((mappings::parse_tsrg2(&net::zip_text(&zip, "config/joined.tsrg")?), format!("MCPConfig {ver}")))
}

/// What the jar's classes declare and reference.
#[derive(Default)]
struct Scan {
    members: Vec<mappings::Member>,
    /// Classes the jar owns.
    own: std::collections::BTreeSet<String>,
}

fn scan_jar(jar: &Path) -> Result<Scan, String> {
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    let mut out = Scan::default();
    for name in archive::names(&zip)? {
        if name.ends_with(".class") && archive::safe_name(&name) {
            let bytes = archive::read(&mut zip, &name, &mut budget, 64 << 20)?;
            out.members.extend(mappings::class_members(&bytes).unwrap_or_default());
            if let Some(c) = crate::classfile::parse(&bytes) {
                out.own.insert(c.name);
            }
        }
    }
    Ok(out)
}

/// A class file with each constant-pool string passed through `f` (entries are length-prefixed and
/// nothing points into the pool by byte offset, so a string may change length). `None`: not a class file.
fn map_utf8(bytes: &[u8], f: impl Fn(&str) -> String) -> Option<Vec<u8>> {
    if bytes.get(..4)? != [0xCA, 0xFE, 0xBA, 0xBE] {
        return None;
    }
    let u2 = |at: usize| Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]) as usize);
    let count = u2(8)?;
    let mut out = bytes.get(..10)?.to_vec();
    let (mut at, mut i) = (10, 1);
    while i < count {
        let tag = *bytes.get(at)?;
        let len = match tag {
            1 => {
                let n = u2(at + 1)?;
                // Modified UTF-8 that is not plain UTF-8 (an encoded NUL) stays as it is.
                if let Ok(s) = std::str::from_utf8(bytes.get(at + 3..at + 3 + n)?) {
                    let new = f(s);
                    if new != s && new.len() <= 0xFFFF {
                        out.push(1);
                        out.extend((new.len() as u16).to_be_bytes());
                        out.extend(new.as_bytes());
                        (at, i) = (at + 3 + n, i + 1);
                        continue;
                    }
                }
                3 + n
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => 5,
            5 | 6 => 9,
            7 | 8 | 16 | 19 | 20 => 3,
            15 => 4,
            _ => return None,
        };
        out.extend(bytes.get(at..at + len)?);
        at += len;
        i += if matches!(tag, 5 | 6) { 2 } else { 1 };
    }
    out.extend(bytes.get(at..)?);
    Some(out)
}

/// Renames the intermediary ids tiny-remapper leaves in strings (Mixin targets on inherited members:
/// the stubs cannot place their owner) in every class of `jar`.
fn rename_leftover_ids(jar: &Path, names: &std::collections::HashMap<String, String>) -> Result<(), String> {
    use std::io::{Read, Write};
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", jar.display());
    let tmp = jar.with_extension("ids.jar");
    {
        let mut zin = zip::ZipArchive::new(fs::File::open(jar).map_err(|e| err(&e))?).map_err(|e| err(&e))?;
        let mut zout = zip::ZipWriter::new(fs::File::create(&tmp).map_err(|e| err(&e))?);
        for i in 0..zin.len() {
            let mut e = zin.by_index(i).map_err(|e| err(&e))?;
            let name = e.name().map_err(|x| err(&x))?.into_owned();
            if e.is_dir() {
                zout.add_directory(name, zip::write::SimpleFileOptions::default()).map_err(|e| err(&e))?;
                continue;
            }
            let mut buf = vec![];
            e.read_to_end(&mut buf).map_err(|e| err(&e))?;
            if name.ends_with(".class")
                && let Some(b) = map_utf8(&buf, |s| mappings::rename_ids(s, names))
            {
                buf = b;
            }
            zout.start_file(name, zip::write::SimpleFileOptions::default()).map_err(|e| err(&e))?;
            zout.write_all(&buf).map_err(|e| err(&e))?;
        }
        zout.finish().map_err(|e| err(&e))?;
    }
    fs::rename(&tmp, jar).map_err(|e| err(&e))
}

/// A class file with no code: `name extends Object` with the given native methods and fields.
fn stub_class(name: &str, members: &[(String, Option<String>)]) -> Vec<u8> {
    let mut cp: Vec<u8> = Vec::new();
    let mut n = 1u16;
    let mut idx = std::collections::HashMap::new();
    let mut utf = |s: &str, cp: &mut Vec<u8>, n: &mut u16| -> u16 {
        *idx.entry(s.to_owned()).or_insert_with(|| {
            cp.push(1);
            cp.extend((s.len() as u16).to_be_bytes());
            cp.extend(s.as_bytes());
            *n += 1;
            *n - 1
        })
    };
    let this_u = utf(name, &mut cp, &mut n);
    let obj_u = utf("java/lang/Object", &mut cp, &mut n);
    let class = |u: u16, cp: &mut Vec<u8>, n: &mut u16| {
        cp.push(7);
        cp.extend(u.to_be_bytes());
        *n += 1;
        *n - 1
    };
    let this_c = class(this_u, &mut cp, &mut n);
    let super_c = class(obj_u, &mut cp, &mut n);
    let obj_desc = utf("Ljava/lang/Object;", &mut cp, &mut n);
    let (mut fields, mut methods) = (vec![], vec![]);
    for (m, desc) in members {
        let mu = utf(m, &mut cp, &mut n);
        match desc {
            Some(d) if d.starts_with('(') => methods.push((mu, utf(d, &mut cp, &mut n))),
            // The real field type: the Mixin extension matches an accessor to its field by it.
            Some(d) => fields.push((mu, utf(d, &mut cp, &mut n))),
            None => fields.push((mu, obj_desc)),
        }
    }
    let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52];
    out.extend(n.to_be_bytes());
    out.extend(cp);
    for v in [0x0021u16, this_c, super_c, 0, fields.len() as u16] {
        out.extend(v.to_be_bytes());
    }
    for (a, b) in &fields {
        for v in [0x0001u16, *a, *b, 0] {
            out.extend(v.to_be_bytes());
        }
    }
    out.extend((methods.len() as u16).to_be_bytes());
    for (a, b) in &methods {
        for v in [0x0101u16, *a, *b, 0] {
            out.extend(v.to_be_bytes());
        }
    }
    out.extend(0u16.to_be_bytes());
    out
}

type Stubs = Vec<(String, Vec<(String, Option<String>)>)>;

/// The classes of a mapping text with their members, for stubs. TSRG: `A A` / `\tname desc moj` /
/// `\tname moj`; tiny v2: `c A moj` / `\tm\tdesc\tname\tmoj` / `\tf\tdesc\tname\tmoj`.
fn stubs_of(text: &str, tiny: bool) -> Stubs {
    let mut out: Stubs = vec![];
    for l in text.lines().skip(usize::from(tiny)) {
        if let Some(m) = l.strip_prefix('\t') {
            let p: Vec<&str> = m.split(if tiny { '\t' } else { ' ' }).collect();
            let Some((_, v)) = out.last_mut() else { continue };
            match (tiny, p.as_slice()) {
                (true, ["m", desc, name, _]) | (false, [name, desc, _]) if desc.starts_with('(') => {
                    v.push((name.to_string(), Some(desc.to_string())))
                }
                (true, ["f", desc, name, _]) => v.push((name.to_string(), Some(desc.to_string()))),
                (false, [name, _]) => v.push((name.to_string(), None)),
                _ => {}
            }
        } else if let Some(n) = l.split(if tiny { '\t' } else { ' ' }).nth(usize::from(tiny)) {
            out.push((n.to_owned(), vec![]));
        }
    }
    out
}

/// A library jar of code-less stubs for every class the mapping names that the jar does not own:
/// the remappers look up every class they map, and the Minecraft jar is not at hand.
fn stub_jar(classes: Stubs, scan: &Scan, to: &Path) -> Result<(), String> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(fs::File::create(to).map_err(|e| e.to_string())?);
    // A class or member the mapping names twice would be a duplicate the remappers refuse.
    let mut merged: std::collections::BTreeMap<String, Vec<(String, Option<String>)>> = Default::default();
    for (name, members) in classes {
        merged.entry(name).or_default().extend(members);
    }
    for (name, mut members) in merged.into_iter().filter(|(n, _)| !scan.own.contains(n)) {
        members.sort();
        members.dedup();
        w.start_file(format!("{name}.class"), zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        w.write_all(&stub_class(&name, &members)).map_err(|e| e.to_string())?;
    }
    w.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn java(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new("java")
        .args(args)
        .output()
        .map_err(|e| format!("running java (a JDK or JRE 17+ is needed to remap): {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "remapper failed: {}{}",
            String::from_utf8_lossy(&out.stderr).trim(),
            String::from_utf8_lossy(&out.stdout).lines().rev().take(5).collect::<Vec<_>>().join("\n")
        ))
    }
}

/// `tiny` with an identity line for every id of a tiny-remapper "unfixable conflict" (`METHODs owner/[id, id]desc -> name`
/// in its `log`) that `tiny` does not map in that class: the remapper then leaves it alone instead of naming it twice.
pub fn pin_conflicting_ids(tiny: &str, log: &str) -> String {
    let mut extra: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for l in log.lines().flat_map(|l| l.split("[WARN]")) {
        let l = l.trim();
        let Some(rest) = l.strip_prefix("METHODs ").or_else(|| l.strip_prefix("FIELDs ")) else { continue };
        let kind = if l.starts_with("METHODs") { "m" } else { "f" };
        let Some((owner, rest)) = rest.split_once("/[") else { continue };
        let Some((ids, rest)) = rest.split_once(']') else { continue };
        let desc = rest.split(" -> ").next().unwrap_or("").trim();
        for id in ids.split(',').map(str::trim) {
            if !tiny.contains(&format!("\t{desc}\t{id}\t")) {
                extra.entry(owner.to_owned()).or_default().push(format!("\t{kind}\t{desc}\t{id}\t{id}"));
            }
        }
    }
    if extra.is_empty() {
        return tiny.to_owned();
    }
    let mut out = String::new();
    for l in tiny.lines() {
        out.push_str(l);
        out.push('\n');
        if let Some(owner) = l.strip_prefix("c\t").and_then(|r| r.split('\t').next())
            && let Some(lines) = extra.remove(owner)
        {
            for x in lines {
                out.push_str(&x);
                out.push('\n');
            }
        }
    }
    for (owner, lines) in extra {
        out.push_str(&format!("c\t{owner}\t{owner}\n"));
        for x in lines {
            out.push_str(&x);
            out.push('\n');
        }
    }
    out
}

/// Debugging aid: a copy of the composed mapping where HORIZON_PORTER_KEEP_MAPPING points, made before the
/// remapper runs so a failed run can be read too.
fn keep_mapping(map: &Path) {
    if let Some(keep) = std::env::var_os("HORIZON_PORTER_KEEP_MAPPING") {
        let _ = fs::copy(map, keep);
    }
}

/// Remaps `jar` to Mojang names into `out_jar`, for `kind` and Minecraft `mc`.
pub fn remap(jar: &Path, out_jar: &Path, kind: Kind, mc: &str) -> Result<Remapped, String> {
    let official = Official::parse(&mojang_mappings(mc)?);
    let scan = scan_jar(jar)?;
    // Next to the output (not in the system temp folder: Java's zip file system needs to resolve
    // every parent of the files it opens, which some temp folders do not allow).
    let dir = out_jar.parent().ok_or("no output folder")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let scratch = crate::convert::Scratch(dir.join(format!(".work-{}", std::process::id())));
    fs::create_dir_all(&scratch.0).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(out_jar);
    let (a, b): (&std::ffi::OsStr, &std::ffi::OsStr) = (jar.as_os_str(), out_jar.as_os_str());
    let note = match kind {
        Kind::Srg => {
            let (srg, from) = srg_mappings(mc)?;
            let map = scratch.0.join("srg-to-mojang.tsrg");
            let tsrg = mappings::srg_to_mojang(&official, &srg, &scan.members);
            fs::write(&map, &tsrg).map_err(|e| e.to_string())?;
            keep_mapping(&map);
            let stubs = scratch.0.join("minecraft-stubs.jar");
            stub_jar(stubs_of(&tsrg, false), &scan, &stubs)?;
            let art = tool(
                &format!("AutoRenamingTool-{ART_VERSION}-all.jar"),
                &format!("https://maven.neoforged.net/releases/net/neoforged/AutoRenamingTool/{ART_VERSION}/AutoRenamingTool-{ART_VERSION}-all.jar"),
                ART_SHA256,
            )?;
            java(&["-jar".as_ref(), art.as_os_str(), "--input".as_ref(), a, "--output".as_ref(), b, "--map".as_ref(), map.as_os_str(), "--lib".as_ref(), stubs.as_os_str()])?;
            format!("SRG to Mojang names with AutoRenamingTool {ART_VERSION} (LGPL-2.1), {from}, Mojang official mappings for {mc}")
        }
        Kind::Intermediary => {
            let tiny = intermediary(mc)?;
            let map = scratch.0.join("intermediary-to-mojang.tiny");
            let text = mappings::intermediary_to_mojang(&official, &tiny, &scan.members);
            fs::write(&map, &text).map_err(|e| e.to_string())?;
            keep_mapping(&map);
            let stubs = scratch.0.join("minecraft-stubs.jar");
            stub_jar(stubs_of(&text, true), &scan, &stubs)?;
            let tr = tool(
                &format!("tiny-remapper-{TINY_VERSION}-fat.jar"),
                &format!("https://maven.fabricmc.net/net/fabricmc/tiny-remapper/{TINY_VERSION}/tiny-remapper-{TINY_VERSION}-fat.jar"),
                TINY_SHA256,
            )?;
            let run = || java(&["-jar".as_ref(), tr.as_os_str(), a, b, map.as_os_str(), "intermediary".as_ref(), "named".as_ref(), stubs.as_os_str(), "--ignoreConflicts".as_ref(), "--mixin".as_ref()]);
            let mut text = text;
            if let Err(e) = run() {
                // A jar built for an older 1.21.x asks for ids the newer version dropped; tiny-remapper then gives two
                // ids one name and aborts. Pin the ids the mapping does not name to themselves and try once more.
                let pinned = pin_conflicting_ids(&text, &e);
                if pinned == text {
                    return Err(e);
                }
                text = pinned;
                fs::write(&map, &text).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(out_jar);
                run()?;
            }
            rename_leftover_ids(out_jar, &mappings::id_names(&text))?;
            format!("intermediary to Mojang names with tiny-remapper {TINY_VERSION} (LGPL-3.0), Fabric intermediary {mc}, Mojang official mappings for {mc}")
        }
    };
    if !out_jar.is_file() {
        return Err("the remapper wrote no jar".into());
    }
    Ok(Remapped { jar: out_jar.to_owned(), kind, note })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_intermediary_ids_are_renamed_in_the_constant_pool() {
        let tiny = "tiny	2	0	intermediary	named
c	net/minecraft/class_1	net/minecraft/client/Screen
	m	(DDI)Z	method_25402	mouseClicked
	f	I	field_2776	leftPos
";
        let names = mappings::id_names(tiny);
        assert_eq!(
            mappings::rename_ids("method_25402(Lnet/minecraft/class_1;DDI)Z field_2776 xmethod_25402 method_9", &names),
            "mouseClicked(Lnet/minecraft/client/Screen;DDI)Z leftPos xmethod_25402 method_9"
        );
        let class = stub_class("p/Mixin", &[("method_25402".into(), Some("(DDI)Z".into())), ("field_2776".into(), Some("I".into()))]);
        let renamed = map_utf8(&class, |s| mappings::rename_ids(s, &names)).unwrap();
        let parsed = crate::classfile::parse(&renamed).expect("still a class file");
        assert_eq!(parsed.name, "p/Mixin");
        let text = String::from_utf8_lossy(&renamed);
        assert!(text.contains("mouseClicked") && text.contains("leftPos") && !text.contains("method_25402"), "{text}");
    }

    #[test]
    fn which_jars_need_remapping() {
        assert_eq!(needed("forge", "1.20.1"), Some(Kind::Srg));
        assert_eq!(needed("neoforge", "1.20.4"), Some(Kind::Srg));
        assert_eq!(needed("neoforge", "1.20.5"), None);
        assert_eq!(needed("neoforge", "1.21.1"), None);
        assert_eq!(needed("fabric", "1.21.1"), Some(Kind::Intermediary));
        assert_eq!(needed("quilt", "1.20.1"), Some(Kind::Intermediary));
        assert_eq!(needed("fabric", "26.1"), None);
        assert_eq!(needed("forge", ""), None);
        assert!(mojang_named("neoforge", "1.21.1") && !mojang_named("forge", "1.20.1"));
    }
}

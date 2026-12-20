//! What a jar's metadata says beyond horizon-port-pack's `JarInfo`: description, authors and
//! where its source or page is (`neoforge.mods.toml` / `mods.toml`, `fabric.mod.json`).
use crate::archive;
use horizon_port_pack::entry::{Budget, MAX_TEXT};
use std::path::Path;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Meta {
    pub description: String,
    pub authors: Vec<String>,
    /// The source repository, else the home page, as the metadata states it.
    pub url: String,
    pub issues: String,
    /// A key that names the source repository itself (`sourcesUrl`, `contact.sources`), else empty.
    pub sources: String,
    /// The Minecraft versions it declares it runs on (`[1.21.1,1.22)`, `~1.20.1`), as written.
    pub minecraft: String,
    /// `fabric.mod.json` names entrypoints or Mixin configs: the mod runs code, whatever its classes look like.
    pub entrypoints: bool,
    /// The metadata calls it a library (Mod Menu's `library` badge in `fabric.mod.json`).
    pub library: bool,
    /// `fabric.mod.json` `recommends` and `suggests` ids: optional dependencies (a library it links when present).
    pub recommends: Vec<String>,
    /// `fabric.mod.json` `"environment": "client"`: the mod runs on the client only.
    pub client_only: bool,
}

fn filled(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && !s.contains("${")).then(|| s.to_owned())
}

pub fn read(jar: &Path) -> Meta {
    let Ok(mut zip) = archive::open(jar) else {
        return Meta::default();
    };
    let mut budget = Budget::archive();
    let mut text = |name: &str| {
        let bytes = archive::read(&mut zip, name, &mut budget, MAX_TEXT).ok()?;
        String::from_utf8(bytes).ok()
    };
    if let Some(t) = text("META-INF/neoforge.mods.toml").or_else(|| text("META-INF/mods.toml")) {
        return mods_toml(&t);
    }
    if let Some(t) = text("fabric.mod.json").or_else(|| text("quilt.mod.json")) {
        return fabric(&t);
    }
    Meta::default()
}

/// The Minecraft version of a jar that declares no `minecraft` range, from its `pack.mcmeta` (a data pack in a
/// jar): `Some` replaces horizon-port-pack's guess (`""`: unknown). That guess reads a `lowcodefml` mods.toml's
/// `loaderVersion` (`[40,)`, Forge 40 = 1.18.2) as the Minecraft version and only `pack_format`, not 1.21.9's
/// `min_format` or `supported_formats`.
pub fn pack_minecraft(jar: &Path) -> Option<String> {
    let mut zip = archive::open(jar).ok()?;
    let mut budget = Budget::archive();
    let mut text = |name: &str| archive::read(&mut zip, name, &mut budget, MAX_TEXT).ok().and_then(|b| String::from_utf8(b).ok());
    let tomls = [text("META-INF/neoforge.mods.toml"), text("META-INF/mods.toml")];
    let fabric_json = text("fabric.mod.json").or_else(|| text("quilt.mod.json"));
    if tomls.iter().flatten().map(|t| mods_toml(t)).chain(fabric_json.as_deref().map(fabric)).any(|m| !m.minecraft.is_empty()) {
        return None;
    }
    let lowcode = tomls.iter().flatten().any(|t| toml::from_str::<toml::Table>(t).is_ok_and(|d| d.get("modLoader").and_then(|v| v.as_str()) == Some("lowcodefml")));
    match text("pack.mcmeta").as_deref().and_then(pack_min_format).and_then(horizon_port_pack::source::from_pack_format) {
        Some(v) => Some(v.to_string()),
        None => lowcode.then(String::new),
    }
}

/// The Minecraft version the other dependencies of a `fabric.mod.json` were built for, from their build suffixes
/// (`>=3.8.2+1.21.11-fabric`): for a jar that declares `"minecraft": "*"`. Only text after a `+` counts, so a
/// library's own `1.2.0` is never taken for Minecraft.
pub fn dep_minecraft(fabric_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&horizon_port_pack::jar::escape_string_controls(fabric_json)).ok()?;
    let mut text = String::new();
    for (id, range) in v["depends"].as_object().into_iter().chain(v["recommends"].as_object()).flatten() {
        if id == "minecraft" {
            continue;
        }
        for r in range.as_str().into_iter().chain(range.as_array().into_iter().flatten().filter_map(|x| x.as_str())) {
            r.split('+').skip(1).for_each(|s| text += &format!(" {s}"));
        }
    }
    crate::convert::version_hint(&text, "*")
}

/// [`dep_minecraft`] of a jar's `fabric.mod.json` (or `quilt.mod.json`).
pub fn jar_dep_minecraft(jar: &Path) -> Option<String> {
    let mut zip = archive::open(jar).ok()?;
    let mut budget = Budget::archive();
    let mut text = |name: &str| archive::read(&mut zip, name, &mut budget, MAX_TEXT).ok().and_then(|b| String::from_utf8(b).ok());
    dep_minecraft(&text("fabric.mod.json").or_else(|| text("quilt.mod.json"))?)
}

/// The Minecraft version Fabric Loom built a jar for (`Fabric-Minecraft-Version` in `META-INF/MANIFEST.MF`), else the first
/// packed jar's: a bundle (libjf: no classes, twelve packed modules, every `"minecraft": "*"`) names it nowhere else.
pub fn manifest_minecraft(jar: &Path) -> Option<String> {
    let mut zip = archive::open(jar).ok()?;
    let mut budget = Budget::archive();
    let names = archive::names(&zip).ok()?;
    let of = |text: &str| text.lines().find_map(|l| l.strip_prefix("Fabric-Minecraft-Version:")).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let own = archive::read(&mut zip, "META-INF/MANIFEST.MF", &mut budget, MAX_TEXT).ok().and_then(|b| of(&String::from_utf8_lossy(&b)));
    own.or_else(|| {
        crate::extras::nested_jars(&names).iter().find_map(|n| {
            let bytes = archive::read(&mut zip, n, &mut budget, archive::MAX_JAR).ok()?;
            let mut inner = horizon_port_pack::zip_intake::open(std::io::Cursor::new(bytes)).ok()?;
            let entry = inner.by_name("META-INF/MANIFEST.MF").ok()?;
            let size = entry.size();
            of(&String::from_utf8_lossy(&budget.read(entry, size, MAX_TEXT).ok()?))
        })
    })
}

/// The oldest data pack format a `pack.mcmeta` names: `pack_format`, else `min_format` (a number or
/// `[major, minor]`), else `supported_formats` (a number, `[min, max]` or `{"min_inclusive": ..}`).
pub fn pack_min_format(text: &str) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let p = &v["pack"];
    let first = |x: &serde_json::Value| x.as_u64().or_else(|| x[0].as_u64()).or_else(|| x["min_inclusive"].as_u64());
    p["pack_format"].as_u64().or_else(|| first(&p["min_format"])).or_else(|| first(&p["supported_formats"])).and_then(|n| u32::try_from(n).ok())
}

pub fn mods_toml(text: &str) -> Meta {
    let Ok(doc) = toml::from_str::<toml::Table>(text) else {
        return Meta::default();
    };
    let first = doc
        .get("mods")
        .and_then(|m| m.as_array())
        .and_then(|m| m.first());
    let get = |key: &str| {
        first
            .and_then(|m| m.get(key))
            .and_then(|v| v.as_str())
            .and_then(filled)
    };
    Meta {
        description: get("description").unwrap_or_default(),
        authors: get("authors")
            .map(|a| {
                a.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        url: get("displayURL").unwrap_or_default(),
        sources: ["sourcesUrl", "sourceUrl", "sourceURL", "sources", "source"]
            .iter()
            .find_map(|k| get(k).or_else(|| doc.get(*k).and_then(|v| v.as_str()).and_then(filled)))
            .unwrap_or_default(),
        issues: doc
            .get("issueTrackerURL")
            .and_then(|v| v.as_str())
            .and_then(filled)
            .unwrap_or_default(),
        minecraft: minecraft_range(&doc).unwrap_or_default(),
        entrypoints: false,
        library: false,
        recommends: vec![],
        client_only: false,
    }
}

pub fn fabric(text: &str) -> Meta {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&horizon_port_pack::jar::escape_string_controls(text)) else {
        return Meta::default();
    };
    let s = |v: &serde_json::Value| v.as_str().and_then(filled);
    let contact = &v["contact"];
    Meta {
        description: s(&v["description"]).unwrap_or_default(),
        authors: v["authors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| s(a).or_else(|| s(&a["name"])))
            .collect(),
        url: s(&contact["sources"])
            .or_else(|| s(&contact["homepage"]))
            .unwrap_or_default(),
        issues: s(&contact["issues"]).unwrap_or_default(),
        sources: s(&contact["sources"]).unwrap_or_default(),
        recommends: ["recommends", "suggests"].iter().filter_map(|k| v[*k].as_object()).flat_map(|o| o.keys().cloned()).collect(),
        client_only: v["environment"] == "client",
        library: v["custom"]["modmenu"]["badges"].as_array().is_some_and(|b| b.iter().any(|x| x == "library")),
        entrypoints: v["entrypoints"].as_object().is_some_and(|e| e.values().any(|l| l.as_array().is_some_and(|l| !l.is_empty())))
            || v["mixins"].as_array().is_some_and(|m| !m.is_empty()),
        minecraft: s(&v["depends"]["minecraft"])
            .or_else(|| {
                v["depends"]["minecraft"].as_array().map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(" || ")
                })
            })
            .unwrap_or_default(),
    }
}

/// The `versionRange` of the `minecraft` dependency in any `[[dependencies.<id>]]` table.
fn minecraft_range(doc: &toml::Table) -> Option<String> {
    let deps = doc.get("dependencies")?.as_table()?;
    deps.values()
        .filter_map(|v| v.as_array())
        .flatten()
        .find_map(|d| {
            (d.get("modId")?.as_str()? == "minecraft")
                .then(|| d.get("versionRange")?.as_str().and_then(filled))
                .flatten()
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mod_menu_library_badge_marks_a_library() {
        assert!(super::fabric(r#"{"id":"l","custom":{"modmenu":{"badges":["library"]}}}"#).library);
        assert!(!super::fabric(r#"{"id":"m"}"#).library);
        assert!(super::fabric(r#"{"id":"c","environment":"client"}"#).client_only && !super::fabric(r#"{"id":"c","environment":"*"}"#).client_only);
        assert_eq!(super::fabric(r#"{"id":"m","recommends":{"cloth-config":"*"}}"#).recommends, ["cloth-config"]);
        assert_eq!(super::fabric(r#"{"id":"m","recommends":{"a":"*"},"suggests":{"yet_another_config_lib_v3":"*"}}"#).recommends, ["a", "yet_another_config_lib_v3"]);
    }

    #[test]
    fn reads_both_loaders() {
        let m = super::mods_toml(
            "issueTrackerURL=\"https://x/issues\"\n[[mods]]\nmodId=\"a\"\ndescription='''Hi'''\nauthors=\"A, B\"\ndisplayURL=\"${url}\"\n[[dependencies.a]]\nmodId=\"minecraft\"\nversionRange=\"[1.21.1,1.22)\"\n",
        );
        assert_eq!(
            (m.description.as_str(), m.authors.len(), m.url.as_str()),
            ("Hi", 2, "")
        );
        assert_eq!(m.issues, "https://x/issues");
        assert_eq!(m.minecraft, "[1.21.1,1.22)");
        assert!(super::fabric(r#"{"entrypoints":{"main":["a.B"]}}"#).entrypoints && super::fabric(r#"{"mixins":["a.mixins.json"]}"#).entrypoints);
        assert!(!super::fabric(r#"{"entrypoints":{"main":[]}}"#).entrypoints);
        let f = super::fabric(
            r#"{"description":"D","authors":["A",{"name":"B"}],"contact":{"sources":"https://s"},"depends":{"minecraft":"~1.20.1"}}"#,
        );
        assert_eq!(f.authors, ["A", "B"]);
        assert_eq!(f.url, "https://s");
        assert_eq!(f.sources, "https://s");
        assert_eq!(f.minecraft, "~1.20.1");
        let any = r#"{"depends":{"minecraft":"*","fabricloader":">=0.16.5","somelib":">=1.2.0","yet_another_config_lib_v3":">=3.8.2+1.21.11-fabric","fabric-api":"*"}}"#;
        assert_eq!(super::dep_minecraft(any).as_deref(), Some("1.21.11"));
        assert_eq!(super::dep_minecraft(r#"{"depends":{"minecraft":"*","somelib":">=1.2.0"}}"#), None, "a library's own version is no Minecraft");
    }

    #[test]
    fn a_bundle_names_its_minecraft_in_a_packed_jars_manifest() {
        use std::io::Write;
        let t = crate::convert::Scratch::new("manifest-mc").unwrap();
        let zip = |files: &[(&str, Vec<u8>)]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (n, b) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let inner = zip(&[("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\r\nFabric-Minecraft-Version: 1.21.11\r\n".to_vec())]);
        let bundle = t.0.join("bundle.jar");
        std::fs::write(&bundle, zip(&[("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n".to_vec()), ("META-INF/jars/a.jar", inner)])).unwrap();
        assert_eq!(super::manifest_minecraft(&bundle).as_deref(), Some("1.21.11"));
        let own = t.0.join("own.jar");
        std::fs::write(&own, zip(&[("META-INF/MANIFEST.MF", b"Fabric-Minecraft-Version: 1.21.9\n".to_vec())])).unwrap();
        assert_eq!(super::manifest_minecraft(&own).as_deref(), Some("1.21.9"));
    }

    #[test]
    fn pack_formats_name_the_version() {
        assert_eq!(super::pack_min_format(r#"{"pack":{"min_format":48,"max_format":107}}"#), Some(48));
        assert_eq!(super::pack_min_format(r#"{"pack":{"min_format":[88,0]}}"#), Some(88));
        assert_eq!(super::pack_min_format(r#"{"pack":{"supported_formats":{"min_inclusive":41,"max_inclusive":61}}}"#), Some(41));
        assert_eq!(super::pack_min_format(r#"{"pack":{"pack_format":15,"supported_formats":[15,48]}}"#), Some(15));
        assert_eq!(super::pack_min_format(r#"{"pack":{}}"#), None);
    }
}

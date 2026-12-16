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
    }
}

//! `--decompile`: the jar's classes to Java with Vineflower (Apache-2.0), run as `java -jar`.
//! Vineflower is not bundled: it is downloaded once from Maven Central, checked against the
//! hashes pinned here, and cached; `--vineflower <jar>` uses a local copy instead.
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

pub const VERSION: &str = "1.12.0";
/// Maven Central's published `.sha256` and `.sha1` of `vineflower-1.12.0.jar`.
const SHA256: &str = "1dfcfe974395734fa467ce620661c7623d05ba83670de0529b1fbd63ff548b9d";
const SHA1: &str = "85570609a0a5941a7d2918b6260b209de810f66f";
const MAX: u64 = 64 << 20;

fn url() -> String {
    format!(
        "https://repo1.maven.org/maven2/org/vineflower/vineflower/{VERSION}/vineflower-{VERSION}.jar"
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `bytes` are the pinned Vineflower jar.
pub fn verified(bytes: &[u8]) -> bool {
    hex(&Sha256::digest(bytes)) == SHA256 && hex(&Sha1::digest(bytes)) == SHA1
}

/// The user's cache folder for this tool.
pub fn cache_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache")))
    };
    base.map(|b| b.join("horizon-mod-porter"))
}

/// The Vineflower jar to run: `explicit`, else the cached download (made on first use).
pub fn vineflower(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return path
            .is_file()
            .then(|| path.to_owned())
            .ok_or_else(|| format!("--vineflower {}: no such file", path.display()));
    }
    let dir = cache_dir().ok_or(
        "no cache folder (set LOCALAPPDATA, XDG_CACHE_HOME or HOME), or pass --vineflower <jar>",
    )?;
    let path = dir.join(format!("vineflower-{VERSION}.jar"));
    if fs::read(&path).is_ok_and(|b| verified(&b)) {
        return Ok(path);
    }
    eprintln!(
        "Downloading Vineflower {VERSION} (Apache-2.0) from Maven Central into {} ...",
        dir.display()
    );
    let response = ureq::get(&url())
        .call()
        .map_err(|e| format!("downloading {}: {e}", url()))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("downloading {}: {e}", url()))?;
    if !verified(&bytes) {
        return Err(format!(
            "{}: the download does not match the pinned SHA-256 {SHA256}; nothing was saved",
            url()
        ));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = path.with_extension("jar.part");
    fs::write(&part, &bytes)
        .and_then(|()| fs::rename(&part, &path))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The notice printed before decompiling and kept in PORTING.md.
pub fn notice(name: &str, license: &str, url: &str) -> String {
    let license = if license.is_empty() {
        "not stated in its metadata"
    } else {
        license
    };
    let source = if url.is_empty() {
        String::new()
    } else {
        format!(" Its metadata points to {url}.")
    };
    format!(
        "Decompiled code is the work of {name}'s author. You alone are responsible for having the right to use it: \
         check the mod's licence (its metadata says: {license}).{source} When the licence is open, prefer the \
         official source over decompiled code. Do not redistribute or publish `decompiled/`, and distribute a port \
         derived from it only as the author's licence or permission allows."
    )
}

/// Decompiles `jar` into `dest` (Java sources) with the Vineflower jar `vineflower`.
pub fn decompile(jar: &Path, dest: &Path, vineflower: &Path) -> Result<(), String> {
    match Command::new("java").arg("-version").output() {
        Ok(o) if o.status.success() => {}
        _ => {
            return Err(
                "--decompile needs Java 17 or newer: install a JDK or JRE and put `java` on PATH"
                    .into(),
            );
        }
    }
    let raw = dest.with_extension("vineflower-out");
    let _ = fs::remove_dir_all(&raw);
    fs::create_dir_all(&raw).map_err(|e| format!("{}: {e}", raw.display()))?;
    let out = Command::new("java")
        .arg("-jar")
        .arg(vineflower)
        .arg("--log-level=warn")
        .arg(jar)
        .arg(&raw)
        .output()
        .map_err(|e| format!("running java: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Vineflower failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    // A jar input comes out as a source jar in the folder, or as files: take either.
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    for entry in fs::read_dir(&raw).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|x| x == "jar" || x == "zip") {
            crate::archive::unpack(&path, dest)?;
        } else {
            copy_tree(&path, &dest.join(entry.file_name()))?;
        }
    }
    let _ = fs::remove_dir_all(&raw);
    Ok(())
}

/// Copies a file or folder tree.
pub fn copy_tree(from: &Path, to: &Path) -> Result<usize, String> {
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let mut n = 0;
        for e in fs::read_dir(from)
            .map_err(|e| format!("{}: {e}", from.display()))?
            .flatten()
        {
            n += copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(n)
    } else {
        fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
        Ok(1)
    }
}

/// Whether class files (`a/b/c.class` names) look ProGuard-obfuscated: most of the jar's own classes
/// have one- or two-letter lowercase names. Only a note in PORTING.md; decompiling goes on.
pub fn obfuscated(class_names: &[String]) -> Option<(usize, usize)> {
    let own: Vec<&str> = class_names
        .iter()
        .filter_map(|n| n.strip_suffix(".class"))
        .filter(|n| !n.starts_with("META-INF/") && !n.starts_with("net/minecraft/") && !n.starts_with("module-info"))
        .collect();
    let short = own
        .iter()
        .filter(|n| {
            let simple = n.rsplit('/').next().unwrap_or(n).split('$').next().unwrap_or("");
            (1..=2).contains(&simple.len()) && simple.bytes().all(|b| b.is_ascii_lowercase())
        })
        .count();
    (own.len() >= 8 && short * 2 >= own.len()).then_some((short, own.len()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn obfuscation_is_recognised_by_short_class_names() {
        let v = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut names: Vec<String> = (b'a'..=b'j').map(|c| format!("a/b/{}.class", c as char)).collect();
        assert_eq!(super::obfuscated(&names), Some((10, 10)));
        names.extend(v(&["com/ex/Main.class"; 1]));
        assert!(super::obfuscated(&names).is_some());
        assert_eq!(super::obfuscated(&v(&["com/ex/Block.class", "com/ex/Item.class"])), None);
    }

    #[test]
    fn a_tampered_jar_is_refused() {
        assert!(!super::verified(b"not vineflower"));
    }
}

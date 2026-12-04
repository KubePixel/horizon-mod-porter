//! Downloads for the optional steps (mappings, remapper jars, Parchment, source): bounded, hash
//! checked, cached in the user cache folder. Nothing downloaded is ever written into a repository.
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX: u64 = 512 << 20;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn sha1(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

pub fn get(url: &str) -> Result<Vec<u8>, String> {
    let r = ureq::get(url)
        .set("User-Agent", "horizon-mod-porter")
        .call()
        .map_err(|e| format!("downloading {url}: {e}"))?;
    let mut bytes = Vec::new();
    r.into_reader()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("downloading {url}: {e}"))?;
    if bytes.len() as u64 > MAX {
        return Err(format!("{url}: larger than {MAX} bytes"));
    }
    Ok(bytes)
}

pub fn get_text(url: &str) -> Result<String, String> {
    String::from_utf8(get(url)?).map_err(|e| format!("{url}: {e}"))
}

/// How a download is checked.
pub enum Check<'a> {
    Sha256(&'a str),
    Sha1(&'a str),
    /// The server's own `<url>.sha1` (Maven repositories publish it).
    MavenSha1,
}

fn ok(bytes: &[u8], check: &Check, url: &str) -> Result<bool, String> {
    Ok(match check {
        Check::Sha256(h) => sha256(bytes) == *h,
        Check::Sha1(h) => sha1(bytes) == *h,
        Check::MavenSha1 => {
            let want = get_text(&format!("{url}.sha1"))?;
            sha1(bytes) == want.split_whitespace().next().unwrap_or("")
        }
    })
}

/// `url`'s bytes, cached as `<cache>/<name>` after the hash check.
pub fn cached(name: &str, url: &str, check: &Check) -> Result<PathBuf, String> {
    let dir = crate::decompile::cache_dir()
        .ok_or("no cache folder (set LOCALAPPDATA, XDG_CACHE_HOME or HOME)")?;
    let path = dir.join(name);
    // A file is in the cache only after its hash check passed (saved via a .part rename).
    if path.is_file() {
        return Ok(path);
    }
    eprintln!("Downloading {url} ...");
    let bytes = get(url)?;
    if !ok(&bytes, check, url)? {
        return Err(format!(
            "{url}: the download does not match its published hash; nothing was saved"
        ));
    }
    save(&path, &bytes)?;
    Ok(path)
}

pub fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let part = path.with_extension("part");
    fs::write(&part, bytes)
        .and_then(|()| fs::rename(&part, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The text of one file inside a zip.
pub fn zip_text(zip: &Path, name: &str) -> Result<String, String> {
    let mut z = crate::archive::open(zip)?;
    let mut budget = horizon_port_pack::entry::Budget::archive();
    let b = crate::archive::read(&mut z, name, &mut budget, 256 << 20)?;
    String::from_utf8(b).map_err(|e| e.to_string())
}

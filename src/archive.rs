//! Reading zips safely: horizon-port-pack's bounded central directory (`zip_intake`) and entry
//! ceilings (`entry::Budget`), and names that stay inside the folder they are written to.
use horizon_port_pack::{entry::Budget, zip_intake};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// No mod jar is this large (horizon-port-pack's own ceiling for a fetched jar).
pub const MAX_JAR: u64 = 512 << 20;

pub type Zip = zip_intake::Archive<fs::File>;

pub fn open(path: &Path) -> Result<Zip, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    zip_intake::open(file).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn names(zip: &Zip) -> Result<Vec<String>, String> {
    zip.file_names()
        .map(|n| n.map(|n| n.into_owned()))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

/// A relative path inside an archive that cannot leave the folder it is unpacked into:
/// no `..`, no absolute or drive path, no backslash, no NUL.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|part| part != "..")
}

/// One entry's bytes, within `budget` and `cap`.
pub fn read(zip: &mut Zip, name: &str, budget: &mut Budget, cap: u64) -> Result<Vec<u8>, String> {
    let entry = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let declared = entry.size();
    budget
        .read(entry, declared, cap)
        .map_err(|e| format!("{name}: {e}"))
}

/// Unpacks every file of the archive at `path` into `dest`, refusing unsafe names.
pub fn unpack(path: &Path, dest: &Path) -> Result<Vec<PathBuf>, String> {
    let mut zip = open(path)?;
    let mut budget = Budget::archive();
    let mut written = Vec::new();
    for name in names(&zip)? {
        if !safe_name(&name) {
            return Err(format!(
                "{}: entry {name:?} would leave the folder it unpacks into",
                path.display()
            ));
        }
        if name.ends_with('/') {
            continue;
        }
        let bytes = read(
            &mut zip,
            &name,
            &mut budget,
            horizon_port_pack::entry::MAX_FILE,
        )?;
        let to = dest.join(&name);
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| format!("{}: {e}", dest.display()))?;
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        written.push(to);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    #[test]
    fn unsafe_names_are_refused() {
        for bad in ["../x", "a/../../x", "/etc/x", "C:/x", "a\\b", ""] {
            assert!(!super::safe_name(bad), "{bad}");
        }
        assert!(super::safe_name("com/example/A.java"));
        assert!(super::safe_name("a..b/c"));
    }
}

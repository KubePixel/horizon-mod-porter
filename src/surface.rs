//! `surface <library package> <crate>...`: what each dependent uses of a library, read from its Java
//! (`decompiled/`, else `source/` or `java-source/`; packed jars in `decompiled/_jars/` are left out).
//! One line per name: a class the dependent imports (files importing it), `Class.method()` calls,
//! `Class.FIELD` reads and `Class.EVENT.register()` registrations (occurrences), then `crate:count` per dependent.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn java_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if e.file_name() != "_jars" {
                java_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "java") {
            out.push(p);
        }
    }
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The library names one Java file uses: `(name, count)`.
pub fn uses(java: &str, package: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let mut classes = vec![];
    for l in java.lines().map(str::trim) {
        if let Some(i) = l.strip_prefix("import ").filter(|i| !i.starts_with("static ")) {
            let i = i.trim_end_matches(';').trim();
            if i.starts_with(&format!("{package}.")) && !i.ends_with('*') {
                let simple = i.rsplit('.').next().unwrap_or(i).to_owned();
                *out.entry(simple.clone()).or_default() += 1;
                classes.push(simple);
            }
        }
    }
    let body: String = java.lines().filter(|l| !l.trim_start().starts_with("import ") && !l.trim_start().starts_with("package ")).collect::<Vec<_>>().join("\n");
    for c in &classes {
        let pat = format!("{c}.");
        for (at, _) in body.match_indices(&pat) {
            if body[..at].chars().next_back().is_some_and(|p| ident(p) || p == '.') {
                continue;
            }
            let rest = &body[at + pat.len()..];
            let chain: Vec<&str> = rest.split('.').map(|s| &s[..s.find(|ch: char| !ident(ch)).unwrap_or(s.len())]).collect();
            let first = chain.first().copied().unwrap_or("");
            if first.is_empty() {
                continue;
            }
            let after = &rest[first.len()..];
            let key = if after.starts_with('(') {
                format!("{c}.{first}()")
            } else if after.starts_with(".register(") {
                format!("{c}.{first}.register()")
            } else if first.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') {
                format!("{c}.{first}")
            } else {
                continue;
            };
            *out.entry(key).or_default() += 1;
        }
    }
    out
}

/// The surface table: one line per name, `name<TAB>crate:n crate:n`, names sorted.
pub fn run(package: &str, crates: &[std::path::PathBuf]) -> Result<String, String> {
    let package = package.replace('/', ".").trim_end_matches('.').to_owned();
    let mut table: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for dir in crates {
        let id = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let java = ["decompiled", "source", "java-source"].iter().map(|s| dir.join(s)).find(|p| p.is_dir()).ok_or_else(|| {
            format!("{}: no decompiled/, source/ or java-source/ (convert it with --decompile)", dir.display())
        })?;
        let mut files = vec![];
        java_files(&java, &mut files);
        for f in files {
            let text = String::from_utf8_lossy(&fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).into_owned();
            for (name, n) in uses(&text, &package) {
                *table.entry(name).or_default().entry(id.clone()).or_default() += n;
            }
        }
    }
    Ok(table
        .into_iter()
        .map(|(name, by)| format!("{name}\t{}\n", by.into_iter().map(|(c, n)| format!("{c}:{n}")).collect::<Vec<_>>().join(" ")))
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn classes_calls_fields_and_registrations_are_counted() {
        let java = "package a;\nimport fuzs.puzzleslib.api.event.v1.entity.player.PlayerInteractEvents;\nimport fuzs.puzzleslib.api.core.v1.ModLoaderEnvironment;\nimport fuzs.puzzleslib.api.core.v1.utility.*;\nimport java.util.List;\n\
            class A { void f() { PlayerInteractEvents.USE_ENTITY.register(this::g); if (ModLoaderEnvironment.INSTANCE.isClient()) {} ModLoaderEnvironment.check(); ModLoaderEnvironment.check(); x.PlayerInteractEvents.no(); } }\n";
        let u = super::uses(java, "fuzs.puzzleslib");
        let got: Vec<String> = u.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(got, ["ModLoaderEnvironment=1", "ModLoaderEnvironment.INSTANCE=1", "ModLoaderEnvironment.check()=2", "PlayerInteractEvents=1", "PlayerInteractEvents.USE_ENTITY.register()=1"]);
    }

    #[test]
    fn dependents_are_listed_per_name_and_packed_jars_left_out() {
        let t = crate::convert::Scratch::new("surface").unwrap();
        for (id, n) in [("b", 2), ("a", 1)] {
            let d = t.0.join(id).join("decompiled/x");
            std::fs::create_dir_all(&d).unwrap();
            for i in 0..n {
                std::fs::write(d.join(format!("F{i}.java")), "import lib.pkg.Api;\nclass F { void f() { Api.call(); } }\n").unwrap();
            }
            let j = t.0.join(id).join("decompiled/_jars/lib/y");
            std::fs::create_dir_all(&j).unwrap();
            std::fs::write(j.join("G.java"), "import lib.pkg.Api;\nclass G { void f() { Api.call(); } }\n").unwrap();
        }
        let out = super::run("lib/pkg", &[t.0.join("b"), t.0.join("a")]).unwrap();
        assert_eq!(out, "Api\ta:1 b:2\nApi.call()\ta:1 b:2\n");
    }
}

//! `surface <library package> <crate>...`: what each dependent uses of a library, read from its Java
//! (`decompiled/`, else `source/` or `java-source/`; packed jars in `decompiled/_jars/` are left out).
//! One line per name: a class the dependent imports (files importing it), `Class.method()` static calls,
//! `Class#method()` instance calls (on a field, local or parameter declared with the library type),
//! `Class.FIELD` reads and `Class.EVENT.register()` registrations (occurrences), then `crate:count` per dependent.
use crate::archive;
use horizon_port_pack::entry::Budget;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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
    // Instance calls: a field, local or parameter declared with a library type (`ConfigInstance cfg`,
    // `Supplier<X> s` does not count), then `cfg.method(` anywhere in the file.
    let mut vars: BTreeMap<String, String> = BTreeMap::new();
    for c in &classes {
        for (at, _) in body.match_indices(c.as_str()) {
            if body[..at].chars().next_back().is_some_and(|p| ident(p) || p == '.') {
                continue;
            }
            let mut rest = &body[at + c.len()..];
            if rest.starts_with('<') {
                // `Holder<T> name`: skip the type arguments
                let mut depth = 0;
                let end = rest.char_indices().find(|&(_, ch)| {
                    depth += match ch { '<' => 1, '>' => -1, _ => 0 };
                    depth == 0
                });
                let Some((e, _)) = end else { continue };
                rest = &rest[e + 1..];
            }
            if !rest.starts_with(char::is_whitespace) {
                continue;
            }
            let rest = rest.trim_start();
            let name: String = rest.chars().take_while(|&ch| ident(ch)).collect();
            let after = rest[name.len()..].trim_start();
            if !name.is_empty() && name.chars().next().is_some_and(char::is_lowercase) && after.starts_with(['=', ';', ',', ')']) {
                vars.insert(name, c.clone());
            }
        }
    }
    for (var, c) in &vars {
        let pat = format!("{var}.");
        for (at, _) in body.match_indices(&pat) {
            if body[..at].chars().next_back().is_some_and(|p| ident(p) || p == '.') {
                continue;
            }
            let rest = &body[at + pat.len()..];
            let method: String = rest.chars().take_while(|&ch| ident(ch)).collect();
            if !method.is_empty() && rest[method.len()..].starts_with('(') {
                *out.entry(format!("{c}#{method}()")).or_default() += 1;
            }
        }
    }
    out
}

/// Whether a class of `jar` names a class of `package` (`a.b`): its constant pool holds `a/b/`.
fn names_package(jar: &Path, package: &str) -> Result<bool, String> {
    let path = format!("{}/", package.replace('.', "/")).into_bytes();
    let mut zip = archive::open(jar)?;
    let mut budget = Budget::archive();
    for name in archive::names(&zip)?.into_iter().filter(|n| n.ends_with(".class")) {
        // a class over the cap may name it
        if archive::read(&mut zip, &name, &mut budget, (1 << 24) - 1).map_or(true, |b| b.windows(path.len()).any(|w| w == path)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Where a dependent's Java is: `Ok(dir)` (the first of a crate's `decompiled/`, `source/` and `java-source/` with Java) or `Err(jar)` to
/// decompile (the input itself, or the crate's remapped jar `convert` left in `<out>/.remapped/<id>.jar`).
fn java_of(input: &Path) -> Result<Result<PathBuf, PathBuf>, String> {
    if input.is_file() {
        return Ok(Err(input.to_owned()));
    }
    let dirs: Vec<PathBuf> = ["decompiled", "source", "java-source"].iter().map(|s| input.join(s)).filter(|p| p.is_dir()).collect();
    let has_java = |d: &&PathBuf| {
        let mut files = vec![];
        java_files(d, &mut files);
        !files.is_empty()
    };
    if let Some(dir) = dirs.iter().find(has_java) {
        return Ok(Ok(dir.clone()));
    }
    let id = input.file_name().unwrap_or_default();
    let jar = input.parent().unwrap_or(Path::new(".")).join(".remapped").join(id).with_extension("jar");
    if jar.is_file() {
        return Ok(Err(jar));
    }
    if let Some(dir) = dirs.into_iter().next() {
        return Ok(Ok(dir));
    }
    Err(format!("{}: no decompiled/, source/ or java-source/, and no {}: give the mod's jar instead", input.display(), jar.display()))
}

/// The surface table: one line per name, `name<TAB>crate:n crate:n`, names sorted. A dependent is a crate or a jar;
/// a jar, or a crate without Java, is decompiled into a temporary folder first (library names need no remapping).
pub fn run(package: &str, crates: &[std::path::PathBuf]) -> Result<String, String> {
    // The first argument is a Java package; a jar or folder there would match nothing and print nothing.
    if Path::new(package).exists() || package.is_empty() || !package.chars().all(|c| c.is_alphanumeric() || "._$/".contains(c)) {
        return Err(format!(
            "`{package}` is not a Java package: surface takes the library's package first, then the dependents \
             (`surface me.shedaniel.clothconfig2 out/<dependent>...`; a library jar's package is the folder of its classes)"
        ));
    }
    let package = package.replace('/', ".").trim_end_matches('.').to_owned();
    let mut table: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let tmp = crate::convert::Scratch::new("surface")?;
    for (i, dir) in crates.iter().enumerate() {
        let (id, java) = match java_of(dir)? {
            Ok(java) => (dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), java),
            Err(jar) if !names_package(&jar, &package)? => continue,
            Err(jar) => {
                // A crate keeps its folder name; a jar is named by its mod id.
                let id = match dir.is_dir() {
                    true => dir.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    false => crate::convert::mod_id(&jar).unwrap_or_else(|_| jar.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
                };
                let to = tmp.0.join(i.to_string());
                eprintln!("decompiling {} for its surface...", jar.display());
                crate::decompile::decompile(&jar, &to, &crate::decompile::vineflower(None)?)?;
                (id, to)
            }
        };
        let mut files = vec![];
        java_files(&java, &mut files);
        for f in files {
            let text = String::from_utf8_lossy(&fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).into_owned();
            for (name, n) in uses(&text, &package) {
                *table.entry(name).or_default().entry(id.clone()).or_default() += n;
            }
        }
    }
    if table.is_empty() {
        eprintln!("no dependent imports a class of `{package}` (check the package name)");
    }
    Ok(table
        .into_iter()
        .map(|(name, by)| format!("{name}\t{}\n", by.into_iter().map(|(c, n)| format!("{c}:{n}")).collect::<Vec<_>>().join(" ")))
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_jar_as_the_package_is_refused() {
        let t = crate::convert::Scratch::new("surface-jar").unwrap();
        let jar = t.0.join("lib.jar");
        std::fs::write(&jar, b"x").unwrap();
        for bad in [jar.to_string_lossy().into_owned(), "lib-1.0.jar".into(), String::new()] {
            assert!(super::run(&bad, &[t.0.clone()]).unwrap_err().contains("not a Java package"), "{bad}");
        }
        std::fs::create_dir_all(t.0.join("dep/decompiled")).unwrap();
        assert_eq!(super::run("me.shedaniel.clothconfig2", &[t.0.join("dep")]).unwrap(), "");
    }

    #[test]
    fn a_jar_or_a_crate_without_java_is_decompiled() {
        let t = crate::convert::Scratch::new("surface-in").unwrap();
        let (krate, jar) = (t.0.join("out/m"), t.0.join("out/.remapped/m.jar"));
        std::fs::create_dir_all(&krate).unwrap();
        assert!(super::java_of(&krate).unwrap_err().contains("give the mod's jar"));
        std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
        std::fs::write(&jar, b"PK").unwrap();
        assert_eq!(super::java_of(&krate).unwrap(), Err(jar.clone()), "the remapped jar convert left");
        assert_eq!(super::java_of(&jar).unwrap(), Err(jar.clone()), "a jar given directly");
        std::fs::create_dir_all(krate.join("decompiled")).unwrap();
        std::fs::create_dir_all(krate.join("source")).unwrap();
        assert_eq!(super::java_of(&krate).unwrap(), Err(jar.clone()), "folders without Java");
        std::fs::write(krate.join("source/A.java"), "class A {}").unwrap();
        assert_eq!(super::java_of(&krate).unwrap(), Ok(krate.join("source")));
    }

    #[test]
    fn a_jar_that_does_not_name_the_package_is_not_decompiled() {
        let t = crate::convert::Scratch::new("surface-pool").unwrap();
        let jar = t.0.join("m.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        z.start_file("a/M.class", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, b"\xCA\xFE\xBA\xBE Llib/pkg/Api;").unwrap();
        z.finish().unwrap();
        assert!(super::names_package(&jar, "lib.pkg").unwrap());
        assert!(!super::names_package(&jar, "lib.pk").unwrap());
        assert_eq!(super::run("other.lib", &[jar]).unwrap(), "");
    }

    #[test]
    fn classes_calls_fields_and_registrations_are_counted() {
        let java = "package a;\nimport fuzs.puzzleslib.api.event.v1.entity.player.PlayerInteractEvents;\nimport fuzs.puzzleslib.api.core.v1.ModLoaderEnvironment;\nimport fuzs.puzzleslib.api.core.v1.utility.*;\nimport java.util.List;\n\
            class A { void f() { PlayerInteractEvents.USE_ENTITY.register(this::g); if (ModLoaderEnvironment.INSTANCE.isClient()) {} ModLoaderEnvironment.check(); ModLoaderEnvironment.check(); x.PlayerInteractEvents.no(); } }\n";
        let u = super::uses(java, "fuzs.puzzleslib");
        let got: Vec<String> = u.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(got, ["ModLoaderEnvironment=1", "ModLoaderEnvironment.INSTANCE=1", "ModLoaderEnvironment.check()=2", "PlayerInteractEvents=1", "PlayerInteractEvents.USE_ENTITY.register()=1"]);
    }

    #[test]
    fn instance_calls_on_library_typed_values_are_counted() {
        let java = "import io.gitlab.jfronny.libjf.config.api.v2.ConfigInstance;\nimport io.gitlab.jfronny.libjf.config.api.v2.dsl.DSL;\n\
            class A {\n   private final ConfigInstance config;\n   void f(ConfigInstance other, DSL.Defaulted d) {\n      config.write();\n      other.load();\n      other.load();\n      notConfig.write();\n      DSL.create(\"x\");\n   }\n}\n";
        let u = super::uses(java, "io.gitlab.jfronny.libjf");
        let got: Vec<String> = u.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(got, ["ConfigInstance=1", "ConfigInstance#load()=2", "ConfigInstance#write()=1", "DSL=1", "DSL.create()=1"]);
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

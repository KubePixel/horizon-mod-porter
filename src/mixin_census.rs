//! `mixin-census <jars-dir> --out <prefix>`: which Minecraft methods and fields the Mixins and access
//! transformers of a folder of jars touch. Only class files and text are read; nothing is run.
use crate::{archive, classfile};
use horizon_port_pack::entry::Budget;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MIXIN_ANN: &str = "Lorg/spongepowered/asm/mixin/Mixin;";
const EXAMPLES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    class: String,
    member: String,
    desc: String,
    kind: String,
    at: String,
}

#[derive(Default)]
struct Row {
    mods: BTreeSet<String>,
    injections: usize,
}

/// One member a Mixin annotation names.
struct Hit {
    kind: &'static str,
    member: String,
    desc: String,
    at: String,
}

/// One access-transformer line.
#[derive(Debug)]
pub struct AtLine {
    pub access: String,
    /// Internal name (`net/minecraft/world/entity/Entity`).
    pub class: String,
    /// Empty for a class-level line.
    pub member: String,
    /// `(I)V` for a method, empty for a field.
    pub desc: String,
}

#[derive(Default)]
pub struct Census {
    jars: usize,
    jars_mixin: usize,
    jars_at: usize,
    rows: BTreeMap<Key, Row>,
    other_classes: BTreeSet<String>,
    other_records: usize,
    unparsed: usize,
    unparsed_examples: Vec<String>,
}

/// Internal name of a Mixin or AT target. `None` for an empty or malformed name.
pub fn normalise_target(t: &str) -> Option<String> {
    let t = t.trim();
    let t = t
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(t);
    let t = t.replace('.', "/");
    if t.is_empty() || t.contains(['(', ';', ' ']) {
        None
    } else {
        Some(t)
    }
}

/// One line of `accesstransformer.cfg`; `Ok(None)` for a blank or comment-only line.
pub fn parse_at_line(line: &str) -> Result<Option<AtLine>, String> {
    let code = line.split('#').next().unwrap_or("").trim();
    if code.is_empty() {
        return Ok(None);
    }
    let t: Vec<&str> = code.split_whitespace().collect();
    if t.len() < 2 || t.len() > 3 {
        return Err(format!("expected `access class [member]`: {code}"));
    }
    let base = t[0].split(['-', '+']).next().unwrap_or("");
    let suffix_ok = t[0][base.len()..].chars().all(|c| matches!(c, '-' | '+' | 'f' | 'm'));
    if !matches!(base, "public" | "private" | "protected" | "default") || !suffix_ok {
        return Err(format!("unknown access `{}`", t[0]));
    }
    let class = t[1].replace('.', "/");
    if class.contains(['(', ';']) {
        return Err(format!("bad class `{}`", t[1]));
    }
    let (member, desc) = match t.get(2) {
        None => (String::new(), String::new()),
        Some(m) => match m.split_once('(') {
            Some(("", _)) => return Err(format!("no member name in `{m}`")),
            Some((name, rest)) => (name.to_owned(), format!("({rest}")),
            None => ((*m).to_owned(), String::new()),
        },
    };
    Ok(Some(AtLine {
        access: t[0].to_owned(),
        class,
        member,
        desc,
    }))
}

/// `neoforge.mods.toml` / `mods.toml`: the `file` of every `[[accessTransformers]]` table.
fn at_files_in_toml(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_at = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_at = t.starts_with("[[accessTransformers");
            continue;
        }
        let Some(rest) = t.strip_prefix("file").map(str::trim_start) else {
            continue;
        };
        let Some(v) = rest.strip_prefix('=').map(str::trim) else {
            continue;
        };
        if in_at
            && let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'')
            && let Some(end) = v[1..].find(q)
        {
            out.push(v[1..1 + end].to_owned());
        }
    }
    out
}

/// The annotation kind for a Mixin member annotation, or `None` for every other annotation.
fn kind_of(ty: &str) -> Option<&'static str> {
    let simple = ty.trim_end_matches(';').rsplit(['/', '$']).next().unwrap_or("");
    if ty == "Lorg/spongepowered/asm/mixin/Overwrite;" {
        return Some("overwrite");
    }
    if ty == "Lorg/spongepowered/asm/mixin/Shadow;" {
        return Some("shadow");
    }
    if ty == "Lorg/spongepowered/asm/mixin/Unique;" {
        return Some("unique");
    }
    if ty.starts_with("Lorg/spongepowered/asm/mixin/gen/") {
        return match simple {
            "Accessor" => Some("accessor"),
            "Invoker" => Some("invoker"),
            _ => None,
        };
    }
    if ty.starts_with("Lorg/spongepowered/asm/mixin/injection/") || ty.contains("mixinextras") {
        return match simple {
            "Inject" => Some("inject"),
            "Redirect" => Some("redirect"),
            "ModifyArg" => Some("modifyarg"),
            "ModifyArgs" => Some("modifyargs"),
            "ModifyVariable" => Some("modifyvariable"),
            "ModifyConstant" => Some("modifyconstant"),
            "ModifyExpressionValue" => Some("modifyexpressionvalue"),
            "ModifyReturnValue" => Some("modifyreturnvalue"),
            "WrapOperation" => Some("wrapoperation"),
            "WrapWithCondition" => Some("wrapwithcondition"),
            _ => None,
        };
    }
    None
}

/// `hurt(F)V` -> (`hurt`, `(F)V`); a bare name -> (name, empty).
fn split_method(s: &str) -> (String, String) {
    match s.find('(') {
        Some(i) => (s[..i].to_owned(), s[i..].to_owned()),
        None => (s.to_owned(), String::new()),
    }
}

/// `getSpeed` -> `speed` (Accessor without a value).
fn accessor_name(own: &str) -> String {
    let rest = own
        .strip_prefix("get")
        .or_else(|| own.strip_prefix("set"))
        .or_else(|| own.strip_prefix("is"))
        .unwrap_or(own);
    let mut c = rest.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => own.to_owned(),
    }
}

fn hits_for(a: &classfile::Annotation, own: &str, out: &mut Vec<Hit>) {
    let Some(kind) = kind_of(&a.ty) else {
        return;
    };
    let mut names: Vec<(String, String)> = Vec::new();
    match kind {
        "overwrite" | "shadow" | "unique" => names.push((own.to_owned(), String::new())),
        "accessor" | "invoker" => {
            let v = a.strings("value").join("");
            let name = match (v.is_empty(), kind) {
                (false, _) => v,
                (true, "accessor") => accessor_name(own),
                _ => own.to_owned(),
            };
            names.push((name, String::new()));
        }
        _ => {
            let methods = a.strings("method");
            if methods.is_empty() {
                names.push((own.to_owned(), String::new()));
            }
            names.extend(methods.iter().map(|m| split_method(m)));
        }
    }
    // `at` of an injector: its value and, when given, its target (`INVOKE Lnet/...;foo()V`).
    let at = a.nested("at").first().map_or(String::new(), |at| {
        let v = at.strings("value").join(",");
        let t = at.strings("target").join(",");
        if t.is_empty() { v } else { format!("{v} {t}") }
    });
    for (member, desc) in names {
        out.push(Hit { kind, member, desc, at: at.clone() });
    }
}

impl Census {
    fn add(&mut self, jar: &str, class: &str, hit: (&str, &str, &str, &str)) {
        let (member, desc, kind, at) = hit;
        if !(class.starts_with("net/minecraft/") || class.starts_with("com/mojang/")) {
            self.other_classes.insert(class.to_owned());
            self.other_records += 1;
            return;
        }
        let row = self
            .rows
            .entry(Key {
                class: class.to_owned(),
                member: member.to_owned(),
                desc: desc.to_owned(),
                kind: kind.to_owned(),
                at: at.to_owned(),
            })
            .or_default();
        row.mods.insert(jar.to_owned());
        row.injections += 1;
    }

    fn bad(&mut self, jar: &str, what: String) {
        self.unparsed += 1;
        if self.unparsed_examples.len() < EXAMPLES {
            self.unparsed_examples.push(format!("{jar}: {what}"));
        }
    }

    /// A Mixin class: its targets times its member annotations. Returns whether it is a Mixin.
    fn mixin(&mut self, jar: &str, c: &classfile::ClassFile) -> bool {
        let Some(ann) = c.annotations.iter().find(|a| a.ty == MIXIN_ANN) else {
            return false;
        };
        let mut targets: Vec<String> = ann
            .strings("value")
            .into_iter()
            .chain(ann.strings("targets"))
            .filter_map(|t| normalise_target(&t))
            .collect();
        targets.sort();
        targets.dedup();
        let mut hits = Vec::new();
        for m in &c.methods {
            for a in &m.annotations {
                hits_for(a, &m.name, &mut hits);
            }
        }
        for f in &c.fields {
            for a in &f.annotations {
                hits_for(a, &f.name, &mut hits);
            }
        }
        for t in &targets {
            for h in &hits {
                self.add(jar, t, (h.member.as_str(), h.desc.as_str(), h.kind, h.at.as_str()));
            }
        }
        true
    }

    fn jar(&mut self, path: &Path) {
        let jar = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        self.jars += 1;
        let mut zip = match archive::open(path) {
            Ok(z) => z,
            Err(e) => return self.bad(&jar, e),
        };
        let names = match archive::names(&zip) {
            Ok(n) => n,
            Err(e) => return self.bad(&jar, e),
        };
        let mut budget = Budget::archive();
        let mut has_mixin = false;
        for name in names
            .iter()
            .filter(|n| n.ends_with(".class") && !n.starts_with("META-INF/"))
        {
            match archive::read(&mut zip, name, &mut budget, (1 << 24) - 1) {
                Ok(bytes) => match classfile::parse(&bytes) {
                    Some(c) => has_mixin |= self.mixin(&jar, &c),
                    None => self.bad(&jar, format!("{name}: not a readable class file")),
                },
                Err(e) => self.bad(&jar, e),
            }
        }
        if has_mixin {
            self.jars_mixin += 1;
        }

        // Access transformers: the default file, plus the ones the mods.toml files name.
        let mut at_files: BTreeSet<String> = BTreeSet::new();
        if names.iter().any(|n| n == "META-INF/accesstransformer.cfg") {
            at_files.insert("META-INF/accesstransformer.cfg".into());
        }
        for toml in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            if !names.iter().any(|n| n == toml) {
                continue;
            }
            match archive::read(&mut zip, toml, &mut budget, 1 << 20) {
                Ok(bytes) => {
                    for f in at_files_in_toml(&String::from_utf8_lossy(&bytes)) {
                        let full = if names.contains(&f) { f } else { format!("META-INF/{f}") };
                        if names.contains(&full) {
                            at_files.insert(full);
                        } else {
                            self.bad(&jar, format!("{toml} names a missing AT file `{full}`"));
                        }
                    }
                }
                Err(e) => self.bad(&jar, e),
            }
        }
        let mut any_at = false;
        for file in at_files {
            let text = match archive::read(&mut zip, &file, &mut budget, 1 << 22) {
                Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                Err(e) => {
                    self.bad(&jar, e);
                    continue;
                }
            };
            for (n, line) in text.lines().enumerate() {
                match parse_at_line(line) {
                    Ok(None) => {}
                    Ok(Some(l)) => {
                        any_at = true;
                        self.add(&jar, &l.class, (l.member.as_str(), l.desc.as_str(), "at", l.access.as_str()));
                    }
                    Err(e) => self.bad(&jar, format!("{file}:{}: {e}", n + 1)),
                }
            }
        }
        if any_at {
            self.jars_at += 1;
        }
    }

    /// Distinct vanilla members, `@Unique` ones aside.
    fn members(&self) -> usize {
        self.rows.keys().filter(|k| k.kind != "unique").map(|k| (&k.class, &k.member)).collect::<BTreeSet<_>>().len()
    }

    /// `class<TAB>member<TAB>kinds<TAB>at` (1.21.1 names) of each member of a Minecraft `mc` jar that no row of the Mixin table has.
    fn missing(&self, mc: &str) -> Vec<String> {
        let mut out: BTreeMap<(String, String), (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
        // `@Unique` members are the mod's own; an access transformer's class line has no member (row `*`)
        for k in self.rows.keys().filter(|k| k.kind != "unique") {
            let member = if k.member.is_empty() { "*" } else { &k.member };
            if let Some(t) = crate::extras::missing_target(mc, &k.class, member) {
                let e = out.entry(t).or_default();
                e.0.insert(&k.kind);
                e.1.extend((!k.at.is_empty()).then_some(k.at.as_str()));
            }
        }
        let join = |s: BTreeSet<&str>, sep: &str| cell(&s.into_iter().collect::<Vec<_>>().join(sep));
        out.into_iter().map(|((c, m), (kinds, at))| format!("{}\t{}\t{}\t{}", cell(&c), cell(&m), join(kinds, ","), join(at, "; "))).collect()
    }

    /// The three output files, each named `<prefix>` plus its suffix.
    fn write(&self, prefix: &Path, folder: &Path) -> Result<String, String> {
        let mut rows: Vec<(&Key, &Row)> = self.rows.iter().collect();
        rows.sort_by(|a, b| {
            b.1.mods
                .len()
                .cmp(&a.1.mods.len())
                .then(b.1.injections.cmp(&a.1.injections))
                .then(a.0.cmp(b.0))
        });
        let mut tsv = String::from(
            "target_class\tmember\tdescriptor\tkind\tat\tmods_using\tmods\tinjections\n",
        );
        for (k, r) in &rows {
            tsv += &format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                cell(&k.class),
                cell(&k.member),
                cell(&k.desc),
                k.kind,
                cell(&k.at),
                r.mods.len(),
                r.mods.iter().map(|m| cell(m)).collect::<Vec<_>>().join(","),
                r.injections
            );
        }

        // Per class: mods touching it, distinct members.
        let mut classes: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
        for (k, r) in &self.rows {
            let e = classes.entry(k.class.as_str()).or_default();
            e.0.extend(r.mods.iter().map(String::as_str));
            if !k.member.is_empty() {
                e.1.insert(k.member.as_str());
            }
        }
        let mut class_rows: Vec<(&str, usize, usize)> = classes
            .iter()
            .map(|(c, (m, mem))| (*c, m.len(), mem.len()))
            .collect();
        class_rows.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(b.0)));
        let mut ctsv = String::from("target_class\tmods_using\tmembers\n");
        for (c, m, n) in &class_rows {
            ctsv += &format!("{}\t{m}\t{n}\n", cell(c));
        }

        // Per Class#member, across kinds, for the report.
        // (mods, kinds, injections) per (class, member).
        type MemberAgg<'a> = (BTreeSet<&'a str>, BTreeSet<&'a str>, usize);
        let mut members: BTreeMap<(&str, &str), MemberAgg> = BTreeMap::new();
        for (k, r) in &self.rows {
            if k.member.is_empty() {
                continue;
            }
            let e = members
                .entry((k.class.as_str(), k.member.as_str()))
                .or_default();
            e.0.extend(r.mods.iter().map(String::as_str));
            e.1.insert(k.kind.as_str());
            e.2 += r.injections;
        }
        let mut member_rows: Vec<_> = members.into_iter().collect();
        member_rows.sort_by(|a, b| {
            b.1.0
                .len()
                .cmp(&a.1.0.len())
                .then(b.1.2.cmp(&a.1.2))
                .then(a.0.cmp(&b.0))
        });

        let vanilla_targets: BTreeSet<&str> = self.rows.keys().map(|k| k.class.as_str()).collect();
        let mut md = String::new();
        md += "# Mixin census\n\n";
        md += &format!("- Jars scanned: {}\n", self.jars);
        md += &format!("- Jars with Mixins: {}\n", self.jars_mixin);
        md += &format!("- Jars with access transformers: {}\n", self.jars_at);
        md += &format!("- Distinct vanilla targets (net/minecraft, com/mojang): {}\n", vanilla_targets.len());
        md += &format!("- Distinct member rows: {}\n", self.rows.len());
        md += &format!(
            "- Records into other mods' classes: {} (distinct classes: {})\n",
            self.other_records,
            self.other_classes.len()
        );
        md += &format!("- Unparsed: {}\n", self.unparsed);
        for e in &self.unparsed_examples {
            md += &format!("  - {}\n", e.replace('\n', " "));
        }
        md += "\n## Top 200 members (Class#member, by mods using them)\n\n";
        md += "| # | Class#member | mods_using | kinds | injections |\n|---:|---|---:|---|---:|\n";
        for (i, ((c, m), (mods, kinds, inj))) in member_rows.iter().take(200).enumerate() {
            md += &format!(
                "| {} | `{c}#{m}` | {} | {} | {inj} |\n",
                i + 1,
                mods.len(),
                kinds.iter().copied().collect::<Vec<_>>().join(", ")
            );
        }
        md += "\n## Top 50 classes\n\n| # | Class | mods_using | members |\n|---:|---|---:|---:|\n";
        for (i, (c, m, n)) in class_rows.iter().take(50).enumerate() {
            md += &format!("| {} | `{c}` | {m} | {n} |\n", i + 1);
        }

        let tsv_path = with_suffix(prefix, ".tsv");
        let ctsv_path = with_suffix(prefix, "-classes.tsv");
        let md_path = with_suffix(prefix, ".md");
        for (p, body) in [(&tsv_path, tsv), (&ctsv_path, ctsv), (&md_path, md)] {
            fs::write(p, body).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        Ok(format!(
            "{}\n{}\n{}\n(folder {})",
            tsv_path.display(),
            ctsv_path.display(),
            md_path.display(),
            folder.display()
        ))
    }
}

/// Tabs and line breaks would break the TSV columns.
fn cell(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn with_suffix(prefix: &Path, suffix: &str) -> std::path::PathBuf {
    let mut s = prefix.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

/// `mixin-census --missing <jar|crate>`: the vanilla members the mod's Mixins and access transformers name that
/// `docs/porting/mixin-targets.tsv` has no row for, as TSV. A crate is read through the remapped jar `convert` left in
/// `<out>/.remapped/<id>.jar`; a jar with SRG or intermediary names is remapped first, as `convert` does.
pub fn missing(input: &Path) -> Result<String, String> {
    let is_crate = input.is_dir();
    let mut jar = input.to_owned();
    if is_crate {
        let dir = std::path::absolute(input).map_err(|e| e.to_string())?;
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        jar = dir.with_file_name(".remapped").join(format!("{id}.jar"));
        if !jar.is_file() {
            return Err(format!("{}: no {} (convert leaves one only for a remapped jar): give the mod's jar", input.display(), jar.display()));
        }
    }
    let info = horizon_port_pack::jar::read(&jar)?;
    let mc = if info.minecraft.is_empty() { crate::meta::manifest_minecraft(&jar).unwrap_or_default() } else { info.minecraft };
    let tmp = crate::convert::Scratch::new("census")?;
    if let Some(kind) = crate::remap::needed(&info.loader, &mc).filter(|_| !is_crate) {
        jar = crate::remap::remap(&jar, &tmp.0.join("remapped.jar"), kind, &mc)?.jar;
    }
    let mut census = Census::default();
    census.jar(&jar);
    if census.unparsed > 0 {
        eprintln!("{} entries not read: {}", census.unparsed, census.unparsed_examples.join("; "));
    }
    let rows = census.missing(&mc);
    Ok(format!("class\tmember\tkinds\tat\n{}# {} of {} members have no row in mixin-targets.tsv", rows.iter().map(|r| format!("{r}\n")).collect::<String>(), rows.len(), census.members()))
}

/// Census of every `.jar` in `dir`, written to `<out>.tsv`, `<out>-classes.tsv` and `<out>.md`.
/// Returns the paths written, one per line.
pub fn run(dir: &Path, out: &Path) -> Result<String, String> {
    let mut jars: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("jar"))
        })
        .collect();
    jars.sort();
    if jars.is_empty() {
        return Err(format!("no .jar files in {}", dir.display()));
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut census = Census::default();
    for (i, jar) in jars.iter().enumerate() {
        census.jar(jar);
        if (i + 1) % 50 == 0 {
            eprintln!("{} / {} jars", i + 1, jars.len());
        }
    }
    census.write(out, dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lists_only_members_without_a_row() {
        let mut c = Census::default();
        let known = "net/minecraft/server/MinecraftServer";
        for (class, hit) in [
            (known, ("tickServer", "", "inject", "HEAD")),
            (known, ("noSuchMember", "(I)V", "inject", "HEAD")),
            (known, ("noSuchMember", "", "redirect", "INVOKE x")),
            (known, ("mod$own", "", "unique", "")),
            ("me/other/Mod", ("f", "", "inject", "HEAD")),
        ] {
            c.add("m.jar", class, hit);
        }
        assert!(crate::extras::missing_target("1.21.1", known, "tickServer").is_none());
        assert_eq!(c.missing("1.21.1"), [format!("{known}\tnoSuchMember\tinject,redirect\tHEAD; INVOKE x")]);
        assert_eq!(c.members(), 2);
    }

    #[test]
    fn at_lines_and_target_names() {
        let f = parse_at_line("public-f net.minecraft.world.entity.Entity f_19853_ # level")
            .unwrap()
            .unwrap();
        assert_eq!(
            (f.access.as_str(), f.class.as_str(), f.member.as_str(), f.desc.as_str()),
            ("public-f", "net/minecraft/world/entity/Entity", "f_19853_", "")
        );
        let m = parse_at_line("public-f net.minecraft.Foo bar(I)V").unwrap().unwrap();
        assert_eq!((m.member.as_str(), m.desc.as_str()), ("bar", "(I)V"));
        assert!(matches!(parse_at_line("   # only a comment"), Ok(None)));
        assert!(parse_at_line("sideways net.minecraft.Foo").is_err());
        assert!(parse_at_line("public net.minecraft.Foo (I)V").is_err());

        assert_eq!(
            normalise_target("net.minecraft.world.entity.LivingEntity").as_deref(),
            Some("net/minecraft/world/entity/LivingEntity")
        );
        assert_eq!(normalise_target("Lnet/minecraft/Foo;").as_deref(), Some("net/minecraft/Foo"));
        assert_eq!(normalise_target("  "), None);
    }
}

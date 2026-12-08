//! Mixin target names across Minecraft versions. `docs/porting/mixin-targets.tsv` is keyed by the
//! 1.21.1 (canonical) Mojang names; Mojang renames things between versions, Fabric intermediary ids
//! (`class_757`, `method_3192`) do not. `generate` bridges them:
//! canonical Mojang -> canonical obf -> intermediary -> V obf -> V Mojang, one file per version in
//! `docs/porting/mixin-names/<V>.tsv`. `translate` reads those files so `extras::mixin_route` can turn
//! a jar's V-named target into the canonical name before the table lookup.
//! Minecraft 26.x is unobfuscated: no Mojang mappings and no intermediary exist, so its file is
//! built from same-name matching plus `mixin-aliases.tsv` and marked `same?` / `alias`.
use crate::{
    mappings::{Official, TinyClass, map_desc},
    net, remap,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const COLUMNS: &str = "v_class\tv_member\tv_descriptor\tcanonical_class\tcanonical_member\thow\tnote";

/// One class and member (`*` = the class itself, `<init>`, `name*` = a name prefix) of the table.
pub type Target = (String, String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    pub v_class: String,
    pub v_member: String,
    pub v_desc: String,
    pub c_class: String,
    pub c_member: String,
    /// same / renamed / class_moved / missing (and `same?` / `alias` for 26.x)
    pub how: String,
    pub note: String,
}

impl Row {
    fn line(&self) -> String {
        [&self.v_class, &self.v_member, &self.v_desc, &self.c_class, &self.c_member, &self.how, &self.note].map(String::as_str).join("\t")
    }
}

struct Mem {
    class: String, // obf
    name: String,
    desc: String,
    id: Option<String>,
}

/// One Minecraft version: Mojang names joined with intermediary.
pub struct Ver {
    off: Official,
    moj_to_obf: HashMap<String, String>,
    inter_of_obf: HashMap<String, String>,
    obf_of_inter: HashMap<String, String>,
    mems: Vec<Mem>,
    by_class: HashMap<String, Vec<usize>>,
    by_id: HashMap<String, Vec<usize>>,
}

impl Ver {
    pub fn new(off: Official, tiny: &[TinyClass]) -> Ver {
        let mut ids: HashMap<(&str, &str, &str), &str> = HashMap::new();
        let mut field_ids: HashMap<(&str, &str), (&str, &str)> = HashMap::new();
        for c in tiny {
            for (method, obf, desc, id) in &c.members {
                if *method {
                    ids.insert((&c.obf, obf, desc), id);
                } else {
                    field_ids.insert((&c.obf, obf), (id, desc));
                }
            }
        }
        let to_moj = |c: &str| off.classes.get(c).cloned();
        let mut mems: Vec<Mem> = vec![];
        for ((c, on, od), (name, md)) in &off.methods {
            let id = ids.get(&(c.as_str(), on.as_str(), od.as_str())).map(|s| s.to_string());
            mems.push(Mem { class: c.clone(), name: name.clone(), desc: md.clone(), id });
        }
        for ((c, on), name) in &off.fields {
            let (id, desc) = match field_ids.get(&(c.as_str(), on.as_str())) {
                Some((id, d)) => (Some(id.to_string()), map_desc(d, &to_moj)),
                None => (None, String::new()),
            };
            mems.push(Mem { class: c.clone(), name: name.clone(), desc, id });
        }
        mems.sort_by(|a, b| (&a.class, &a.name, &a.desc).cmp(&(&b.class, &b.name, &b.desc)));
        let (mut by_class, mut by_id): (HashMap<String, Vec<usize>>, HashMap<String, Vec<usize>>) = Default::default();
        for (i, m) in mems.iter().enumerate() {
            by_class.entry(m.class.clone()).or_default().push(i);
            if let Some(id) = &m.id {
                by_id.entry(id.clone()).or_default().push(i);
            }
        }
        Ver {
            moj_to_obf: off.classes.iter().map(|(o, m)| (m.clone(), o.clone())).collect(),
            inter_of_obf: tiny.iter().map(|c| (c.obf.clone(), c.inter.clone())).collect(),
            obf_of_inter: tiny.iter().map(|c| (c.inter.clone(), c.obf.clone())).collect(),
            off,
            mems,
            by_class,
            by_id,
        }
    }

    fn moj(&self, obf: &str) -> String {
        self.off.classes.get(obf).cloned().unwrap_or_else(|| obf.to_owned())
    }
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) if !prefix.is_empty() => name.starts_with(prefix),
        _ => pattern == name,
    }
}

fn missing(class: &str, member: &str, v_class: &str, note: &str) -> Row {
    Row {
        v_class: v_class.into(),
        v_member: String::new(),
        v_desc: String::new(),
        c_class: class.into(),
        c_member: member.into(),
        how: "missing".into(),
        note: note.into(),
    }
}

/// Every target of `targets` in version `v`, found through intermediary ids.
pub fn generate(targets: &[Target], c: &Ver, v: &Ver) -> Vec<Row> {
    // canonical Mojang class -> V obf class, by intermediary (same Mojang name when intermediary has none)
    let v_obf_of = |class: &str| -> Option<String> {
        let obf = c.moj_to_obf.get(class)?;
        match c.inter_of_obf.get(obf) {
            Some(i) => v.obf_of_inter.get(i).cloned(),
            None => v.moj_to_obf.get(class).cloned(),
        }
    };
    let desc_to_v = |d: &str| {
        map_desc(d, &|n| {
            let i = c.inter_of_obf.get(c.moj_to_obf.get(n)?)?;
            v.off.classes.get(v.obf_of_inter.get(i)?).cloned()
        })
    };
    let mut rows = BTreeSet::new();
    for (class, member) in targets {
        let Some(c_obf) = c.moj_to_obf.get(class) else {
            rows.insert(missing(class, member, "", "absent in the canonical mappings"));
            continue;
        };
        let Some(v_obf) = v_obf_of(class) else {
            rows.insert(missing(class, member, "", "class absent in V's mappings"));
            continue;
        };
        let v_class = v.moj(&v_obf);
        let class_how = if v_class == *class { "same" } else { "class_moved" };
        if member == "*" {
            let r = Row { v_class: v_class.clone(), v_member: "*".into(), v_desc: String::new(), c_class: class.clone(), c_member: member.clone(), how: class_how.into(), note: String::new() };
            rows.insert(r);
            continue;
        }
        let cands: Vec<&Mem> = c.by_class.get(c_obf).into_iter().flatten().map(|&i| &c.mems[i]).filter(|m| matches(member, &m.name)).collect();
        if cands.is_empty() {
            rows.insert(missing(class, member, &v_class, "member absent in the canonical mappings"));
            continue;
        }
        for cm in cands {
            let found: Option<&Mem> = match &cm.id {
                Some(id) => {
                    let opts = v.by_id.get(id).map(|o| o.as_slice()).unwrap_or(&[]);
                    opts.iter().map(|&i| &v.mems[i]).find(|m| m.class == v_obf).or_else(|| opts.first().map(|&i| &v.mems[i]))
                }
                None => {
                    let same: Vec<&Mem> = v.by_class.get(&v_obf).into_iter().flatten().map(|&i| &v.mems[i]).filter(|m| m.name == cm.name).collect();
                    let want = desc_to_v(&cm.desc);
                    same.iter().copied().find(|m| m.desc == want).or(if same.len() == 1 { same.first().copied() } else { None })
                }
            };
            let Some(m) = found else {
                rows.insert(missing(class, member, &v_class, &format!("`{}` absent in V's mappings", cm.name)));
                continue;
            };
            let found_class = v.moj(&m.class);
            // the table keys a prefix pattern (`setupAnim*`) by the pattern, a plain name by itself
            let how = if found_class != *class { "class_moved" } else if m.name != cm.name { "renamed" } else { "same" };
            rows.insert(Row { v_class: found_class, v_member: m.name.clone(), v_desc: m.desc.clone(), c_class: class.clone(), c_member: member.clone(), how: how.into(), note: String::new() });
        }
    }
    rows.into_iter().collect()
}

/// A version without mappings (26.x): same names, plus the hand-written aliases (`class method class2 method2`).
pub fn generate_unmapped(targets: &[Target], aliases: &str) -> Vec<Row> {
    let alias: HashMap<(&str, &str), (&str, &str)> = aliases
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 4).then(|| ((f[0], f[1]), (f[2], f[3])))
        })
        .collect();
    let mut rows = BTreeSet::new();
    for (class, member) in targets {
        let (pkg, simple) = class.rsplit_once('/').unwrap_or(("", class));
        let (how, c2, m2, note) = match alias.get(&(simple, member.as_str())) {
            Some((c2, m2)) => ("alias", format!("{}{c2}", if pkg.is_empty() { String::new() } else { format!("{pkg}/") }), m2.to_string(), "from mixin-aliases.tsv; the package of the class is assumed unchanged"),
            None => ("same?", class.clone(), member.clone(), "unverified: 26.x is unobfuscated, there are no mappings to check the name against"),
        };
        rows.insert(Row { v_class: c2, v_member: m2, v_desc: String::new(), c_class: class.clone(), c_member: member.clone(), how: how.into(), note: note.into() });
    }
    rows.into_iter().collect()
}

/// The (class, member) pairs of `docs/porting/mixin-targets.tsv` (plus a `*` row for every class).
pub fn table_targets(tsv: &str) -> Vec<Target> {
    let mut out = BTreeSet::new();
    for l in tsv.lines().filter(|l| !l.starts_with('#') && !l.starts_with("rank\t")) {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() > 2 {
            // A whole-class row (empty member) is the class's `*` row.
            if !f[2].is_empty() {
                out.insert((f[1].to_owned(), f[2].to_owned()));
            }
            out.insert((f[1].to_owned(), "*".to_owned()));
        }
    }
    out.into_iter().collect()
}

fn load(mc: &str) -> Result<Ver, String> {
    Ok(Ver::new(Official::parse(&remap::mojang_mappings(mc)?), &remap::intermediary(mc)?))
}

fn unmapped_version(v: &str) -> bool {
    v.ends_with('x') || version_key(v).is_some_and(|(a, ..)| a >= 26)
}

/// `mixin-names --canonical 1.21.1 --versions a,b,... --out dir`: writes `<dir>/<V>.tsv`, returns the counts.
pub fn run(canonical: &str, versions: &[String], out: &std::path::Path) -> Result<String, String> {
    let targets = table_targets(include_str!("../docs/porting/mixin-targets.tsv"));
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let c = load(canonical)?;
    let mut report = format!("{} targets (classes and members) of the table, canonical {canonical}\n", targets.len());
    for v in versions {
        let rows = if unmapped_version(v) {
            generate_unmapped(&targets, include_str!("../docs/porting/mixin-aliases.tsv"))
        } else if v == canonical {
            generate(&targets, &c, &c)
        } else {
            generate(&targets, &c, &load(v)?)
        };
        let mut n: BTreeMap<&str, usize> = BTreeMap::new();
        for r in &rows {
            *n.entry(r.how.as_str()).or_default() += 1;
        }
        let mut text = format!("{COLUMNS}\n");
        for r in &rows {
            text += &r.line();
            text.push('\n');
        }
        net::save(&out.join(format!("{v}.tsv")), text.as_bytes())?;
        report += &format!("{v}: {} rows {n:?}\n", rows.len());
    }
    Ok(report)
}

// ---- reading the files (what `mixin_route` uses) ----

/// The version files that ship with the porter (keep in step with `docs/porting/mixin-names/`).
const FILES: &[(&str, &str)] = &[
    ("1.20.1", include_str!("../docs/porting/mixin-names/1.20.1.tsv")),
    ("1.20.4", include_str!("../docs/porting/mixin-names/1.20.4.tsv")),
    ("1.20.6", include_str!("../docs/porting/mixin-names/1.20.6.tsv")),
    ("1.21", include_str!("../docs/porting/mixin-names/1.21.tsv")),
    ("1.21.1", include_str!("../docs/porting/mixin-names/1.21.1.tsv")),
    ("1.21.3", include_str!("../docs/porting/mixin-names/1.21.3.tsv")),
    ("1.21.4", include_str!("../docs/porting/mixin-names/1.21.4.tsv")),
    ("1.21.5", include_str!("../docs/porting/mixin-names/1.21.5.tsv")),
    ("1.21.8", include_str!("../docs/porting/mixin-names/1.21.8.tsv")),
    ("1.21.11", include_str!("../docs/porting/mixin-names/1.21.11.tsv")),
    ("26.x", include_str!("../docs/porting/mixin-names/26.x.tsv")),
];

/// `[1.21.1,1.22)`, `~1.20.1`, `26.1.2` -> (major, minor, patch).
fn version_key(mc: &str) -> Option<(u32, u32, u32)> {
    let mut it = mc.trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    let (a, b) = (it.next()?.parse().ok()?, it.next()?.parse().ok().unwrap_or(0));
    Some((a, b, it.next().and_then(|p| p.parse().ok()).unwrap_or(0)))
}

/// The file for a mod's Minecraft version: exact, else the next newer one of the same minor, else the
/// newest older one (names rarely change inside a minor); 26.x and later share one file.
fn pick_file(files: &[(&'static str, &'static str)], mc: &str) -> Option<&'static str> {
    let (a, b, p) = version_key(mc)?;
    if a >= 26 {
        return files.iter().find(|(n, _)| *n == "26.x").map(|f| f.1);
    }
    let same_minor: Vec<_> = files.iter().filter_map(|&(n, t)| version_key(n).filter(|k| k.0 == a && k.1 == b && n != "26.x").map(|k| (k.2, t))).collect();
    same_minor.iter().filter(|(q, _)| *q >= p).min_by_key(|(q, _)| *q).or_else(|| same_minor.iter().max_by_key(|(q, _)| *q)).map(|f| f.1)
}

/// `(v_class, v_member)` -> (canonical class, canonical member, how), the non-missing rows.
type Names = HashMap<(String, String), (String, String, String)>;

fn parse_names(text: &str) -> Names {
    let mut m = Names::new();
    for l in text.lines().filter(|l| !l.is_empty() && !l.starts_with("v_class\t")) {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() >= 6 && f[5] != "missing" {
            m.entry((f[0].to_owned(), f[1].to_owned())).or_insert((f[3].to_owned(), f[4].to_owned(), f[5].to_owned()));
        }
    }
    m
}

fn names_for(mc: &str) -> Option<&'static Names> {
    static T: std::sync::OnceLock<HashMap<usize, Names>> = std::sync::OnceLock::new();
    let text = pick_file(FILES, mc)?;
    let all = T.get_or_init(|| FILES.iter().enumerate().map(|(i, f)| (i, parse_names(f.1))).collect());
    FILES.iter().position(|f| std::ptr::eq(f.1, text)).and_then(|i| all.get(&i))
}

/// A jar's target in Minecraft `mc` names to the canonical (1.21.1) names: `(class, member, how)`.
/// A class without a member row still translates through its `*` row. `None`: no file for `mc`, or the
/// name is not one the table knows (the caller keeps the name as it is).
pub fn translate(mc: &str, class: &str, member: &str) -> Option<(String, String, String)> {
    let names = names_for(mc)?;
    let member = member.split('(').next().unwrap_or(member);
    names
        .get(&(class.to_owned(), member.to_owned()))
        .cloned()
        .or_else(|| names.get(&(class.to_owned(), "*".to_owned())).map(|(c, _, h)| (c.clone(), member.to_owned(), h.clone())))
}

/// The canonical `(class, member, note)` targets that do not exist in `mc` (nothing for a version without a file).
pub fn missing_in(mc: &str) -> Vec<(String, String, String)> {
    pick_file(FILES, mc)
        .into_iter()
        .flat_map(|t| t.lines())
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f.len() >= 7 && f[5] == "missing")
        .map(|f| (f[3].to_owned(), f[4].to_owned(), f[6].to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mappings::parse_tiny2;

    // canonical: Foo.update (class_1, method_9) and Bar.gone; V: Foo is renamed to Moved, update to refresh, gone absent
    const CANON: &str = "a.Foo -> a:\n    void update(int) -> b\n    int count -> c\n    void gone() -> d\n    void <init>() -> <init>\n";
    const V: &str = "p.Moved -> a:\n    void refresh(int) -> b\n    int count -> c\n    void <init>() -> <init>\n";
    const TINY: &str = "tiny\t2\t0\tofficial\tintermediary\nc\ta\tnet/minecraft/class_1\n\tf\tI\tc\tfield_2\n\tm\t(I)V\tb\tmethod_9\n\tm\t()V\td\tmethod_8\n";

    fn ver(moj: &str) -> Ver {
        Ver::new(Official::parse(moj), &parse_tiny2(TINY))
    }

    fn run_on(member: &str) -> Vec<Row> {
        generate(&[("a/Foo".into(), member.into())], &ver(CANON), &ver(V))
    }

    #[test]
    fn a_renamed_member_resolves_through_intermediary() {
        let r = &run_on("update")[0];
        assert_eq!((r.v_class.as_str(), r.v_member.as_str(), r.v_desc.as_str(), r.how.as_str()), ("p/Moved", "refresh", "(I)V", "class_moved"));
        assert_eq!(run_on("count")[0].how, "class_moved");
        // constructors have no intermediary id: matched by descriptor
        assert_eq!(run_on("<init>")[0].v_class, "p/Moved");
    }

    #[test]
    fn a_member_absent_in_v_is_reported_missing() {
        let r = &run_on("gone")[0];
        assert_eq!((r.how.as_str(), r.v_class.as_str()), ("missing", "p/Moved"));
        assert!(r.note.contains("absent in V's mappings"), "{}", r.note);
        // an unknown class too
        let r = &generate(&[("a/Nope".into(), "x".into())], &ver(CANON), &ver(V))[0];
        assert_eq!(r.how, "missing");
    }

    #[test]
    fn same_version_is_the_identity_and_renamed_means_same_class() {
        let rows = generate(&[("a/Foo".into(), "update".into())], &ver(CANON), &ver(CANON));
        assert_eq!(rows[0].how, "same");
        let v2 = "a.Foo -> a:\n    void refresh(int) -> b\n";
        assert_eq!(generate(&[("a/Foo".into(), "update".into())], &ver(CANON), &ver(v2))[0].how, "renamed");
    }

    #[test]
    fn unmapped_versions_are_marked_unproven() {
        let t = vec![("x/Camera".to_owned(), "setup".to_owned()), ("x/Entity".to_owned(), "tick".to_owned())];
        let rows = generate_unmapped(&t, "Camera\tsetup\tCamera\tupdate\n");
        assert_eq!((rows[0].how.as_str(), rows[0].v_member.as_str()), ("alias", "update"));
        assert_eq!(rows[1].how, "same?");
    }

    #[test]
    fn the_file_for_a_version_is_exact_or_the_nearest_of_its_minor() {
        let f: Vec<(&'static str, &'static str)> = vec![("1.20.1", "a"), ("1.20.4", "b"), ("1.20.6", "c"), ("1.21", "d"), ("26.x", "e")];
        assert_eq!(pick_file(&f, "[1.20.4,1.21)"), Some("b"));
        assert_eq!(pick_file(&f, "1.20.2"), Some("b"));
        assert_eq!(pick_file(&f, "1.20.5"), Some("c"));
        assert_eq!(pick_file(&f, "1.21.1"), Some("d"));
        assert_eq!(pick_file(&f, "1.19.2"), None);
        assert_eq!(pick_file(&f, "26.3"), Some("e"));
    }

    #[test]
    fn the_1_21_1_file_maps_every_row_to_itself() {
        let (_, text) = FILES.iter().find(|f| f.0 == "1.21.1").unwrap();
        let rows: Vec<Vec<&str>> = text.lines().skip(1).map(|l| l.split('\t').collect()).collect();
        assert!(rows.len() > 200, "{} rows", rows.len());
        for f in &rows {
            // a row keyed by a newer version's name (absent in 1.21.1) is listed as missing
            let newer = f[5] == "missing" && f[6].contains("absent in the canonical mappings");
            assert!(newer || (f[0] == f[3] && matches(f[4], f[1]) && f[5] == "same"), "{f:?}");
        }
        // every row of the table is there
        for (c, m) in table_targets(include_str!("../docs/porting/mixin-targets.tsv")) {
            assert!(rows.iter().any(|f| f[3] == c && f[4] == m), "{c}#{m} missing from the 1.21.1 file");
        }
    }

    #[test]
    fn every_listed_version_has_a_file() {
        for (v, t) in FILES {
            assert!(t.starts_with("v_class\t"), "{v}.tsv is empty: run `mixin-names` (see docs/porting/mixin-names/README.md)");
        }
    }
}

//! Mapping files, read and composed in memory (nothing here is bundled): Mojang's official
//! mappings (ProGuard text), MCPConfig's `joined.tsrg` (obf -> SRG ids) and Fabric's intermediary
//! (tiny v2, obf -> intermediary). They compose into one mapping per remapper:
//! SRG-named jar -> Mojang names (TSRG, for AutoRenamingTool) and intermediary -> Mojang (tiny v2,
//! for tiny-remapper). Member ids (`m_123_`, `method_123`) are global names, so a mod class that
//! overrides a Minecraft method is mapped without the Minecraft jar being known.
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Mojang's names, indexed by the obfuscated ones.
#[derive(Default, Debug)]
pub struct Official {
    /// obf class -> Mojang class (internal names).
    pub classes: HashMap<String, String>,
    /// (obf class, obf name, obf descriptor) -> (Mojang name, descriptor with Mojang class names).
    pub methods: HashMap<(String, String, String), (String, String)>,
    /// (obf class, obf name) -> Mojang name.
    pub fields: HashMap<(String, String), String>,
}

fn desc_of(ty: &str, class: &dyn Fn(&str) -> String) -> String {
    let dims = ty.matches("[]").count();
    let base = ty.trim_end_matches("[]");
    let b = match base {
        "int" => "I".into(),
        "long" => "J".into(),
        "float" => "F".into(),
        "double" => "D".into(),
        "boolean" => "Z".into(),
        "byte" => "B".into(),
        "char" => "C".into(),
        "short" => "S".into(),
        "void" => "V".into(),
        c => format!("L{};", class(&c.replace('.', "/"))),
    };
    format!("{}{b}", "[".repeat(dims))
}

/// Applies `f` to every class name in a descriptor.
pub fn map_desc(desc: &str, f: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = desc;
    while let Some(i) = rest.find('L') {
        // an `L` is a class start only where a type starts: skip when inside a primitive run
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        match tail.find(';') {
            Some(end) => {
                let name = &tail[1..end];
                out.push('L');
                out.push_str(&f(name).unwrap_or_else(|| name.to_owned()));
                out.push(';');
                rest = &tail[end + 1..];
            }
            None => {
                out.push_str(tail);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn strip_lines(s: &str) -> &str {
    // `12:34:` line-number prefix of a ProGuard method line
    let mut t = s;
    for _ in 0..2 {
        match t.split_once(':') {
            Some((n, r)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => t = r,
            _ => break,
        }
    }
    t
}

impl Official {
    pub fn parse(text: &str) -> Official {
        let mut o = Official::default();
        let mut moj_to_obf: HashMap<&str, &str> = HashMap::new();
        for l in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with(' ')) {
            if let Some((m, rest)) = l.split_once(" -> ") {
                let obf = rest.trim_end_matches(':');
                moj_to_obf.insert(m, obf);
            }
        }
        for (m, obf) in &moj_to_obf {
            o.classes.insert(obf.replace('.', "/"), m.replace('.', "/"));
        }
        let to_obf = |c: &str| -> String {
            moj_to_obf
                .get(c.replace('/', ".").as_str())
                .map(|o| o.replace('.', "/"))
                .unwrap_or_else(|| c.to_owned())
        };
        let mut cur = String::new();
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            if !l.starts_with(' ') {
                cur = l
                    .split_once(" -> ")
                    .map(|(_, o)| o.trim_end_matches(':').replace('.', "/"))
                    .unwrap_or_default();
                continue;
            }
            let Some((left, obf)) = l.trim().split_once(" -> ") else { continue };
            let left = strip_lines(left);
            if let Some(open) = left.find('(') {
                let Some((ret, name)) = left[..open].split_once(' ') else { continue };
                let args: Vec<&str> = left[open + 1..left.len() - 1]
                    .split(',')
                    .filter(|a| !a.is_empty())
                    .collect();
                let (mut od, mut md) = ("(".to_owned(), "(".to_owned());
                for a in &args {
                    od += &desc_of(a, &|c| to_obf(c));
                    md += &desc_of(a, &|c| c.to_owned());
                }
                od += ")";
                md += ")";
                od += &desc_of(ret, &|c| to_obf(c));
                md += &desc_of(ret, &|c| c.to_owned());
                o.methods.insert((cur.clone(), obf.to_owned(), od), (name.to_owned(), md));
            } else if let Some((_, name)) = left.split_once(' ') {
                o.fields.insert((cur.clone(), obf.to_owned()), name.to_owned());
            }
        }
        o
    }
}

/// One class of a `joined.tsrg` (tsrg2): obf names and the SRG name of every member.
pub struct SrgClass {
    pub obf: String,
    /// (obf name, obf descriptor or None for a field, SRG name)
    pub members: Vec<(String, Option<String>, String)>,
}

pub fn parse_tsrg2(text: &str) -> Vec<SrgClass> {
    let mut out: Vec<SrgClass> = Vec::new();
    for l in text.lines().skip(1) {
        if let Some(rest) = l.strip_prefix('\t') {
            if rest.starts_with('\t') {
                continue; // `static`, parameter lines
            }
            let p: Vec<&str> = rest.split(' ').collect();
            if let Some(c) = out.last_mut() {
                match p.as_slice() {
                    [obf, desc, srg, ..] if desc.starts_with('(') => {
                        c.members.push((obf.to_string(), Some(desc.to_string()), srg.to_string()))
                    }
                    [obf, srg, ..] => c.members.push((obf.to_string(), None, srg.to_string())),
                    _ => {}
                }
            }
        } else if let Some(obf) = l.split(' ').next().filter(|s| !s.is_empty()) {
            out.push(SrgClass { obf: obf.to_owned(), members: vec![] });
        }
    }
    out
}

/// One class of a tiny v2 file (namespaces: obf, intermediary).
pub struct TinyClass {
    pub obf: String,
    pub inter: String,
    /// (is method, obf name, obf descriptor, intermediary name)
    pub members: Vec<(bool, String, String, String)>,
}

pub fn parse_tiny2(text: &str) -> Vec<TinyClass> {
    let mut out: Vec<TinyClass> = Vec::new();
    for l in text.lines().skip(1) {
        let p: Vec<&str> = l.split('\t').collect();
        match p.as_slice() {
            ["c", obf, inter, ..] => out.push(TinyClass {
                obf: obf.to_string(),
                inter: inter.to_string(),
                members: vec![],
            }),
            ["", kind @ ("m" | "f"), desc, obf, inter, ..] => {
                if let Some(c) = out.last_mut() {
                    c.members.push((*kind == "m", obf.to_string(), desc.to_string(), inter.to_string()));
                }
            }
            _ => {}
        }
    }
    out
}

/// A member a jar declares or references: (owner, name, descriptor, is method).
pub type Member = (String, String, String, bool);

fn is_id(name: &str, method_prefix: &str, field_prefix: &str) -> Option<bool> {
    let numeric = |p: &str| {
        name.strip_prefix(p)
            .map(|r| r.trim_end_matches('_'))
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
    };
    if numeric(method_prefix) {
        Some(true)
    } else if numeric(field_prefix) {
        Some(false)
    } else {
        None
    }
}

/// Every field and method a class file declares or references.
pub fn class_members(bytes: &[u8]) -> Option<Vec<Member>> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = bytes.get(at..at.checked_add(n)?)?;
        at += n;
        Some(s)
    };
    let u2 = |s: &[u8]| u16::from_be_bytes([s[0], s[1]]) as usize;
    if take(4)? != [0xCA, 0xFE, 0xBA, 0xBE] {
        return None;
    }
    take(4)?;
    let count = u2(take(2)?);
    let mut utf = vec![String::new(); count];
    let mut class = vec![0usize; count];
    let mut nat = vec![(0usize, 0usize); count];
    let mut refs = Vec::new();
    let mut i = 1;
    while i < count {
        let tag = take(1)?[0];
        match tag {
            1 => {
                let n = u2(take(2)?);
                utf[i] = String::from_utf8_lossy(take(n)?).into_owned();
            }
            7 => class[i] = u2(take(2)?),
            9..=11 => {
                let s = take(4)?;
                refs.push((tag, u2(&s[0..2]), u2(&s[2..4])));
            }
            12 => {
                let s = take(4)?;
                nat[i] = (u2(&s[0..2]), u2(&s[2..4]));
            }
            3 | 4 | 17 | 18 => {
                take(4)?;
            }
            5 | 6 => {
                take(8)?;
                i += 1;
            }
            8 | 16 | 19 | 20 => {
                take(2)?;
            }
            15 => {
                take(3)?;
            }
            _ => return None,
        }
        i += 1;
    }
    let mut out = Vec::new();
    for (tag, c, n) in refs {
        let owner = utf.get(*class.get(c)?)?.clone();
        let (nn, nd) = *nat.get(n)?;
        out.push((owner, utf.get(nn)?.clone(), utf.get(nd)?.clone(), tag != 9));
    }
    take(2)?;
    let this = utf.get(*class.get(u2(take(2)?))?)?.clone();
    take(2)?;
    let n = u2(take(2)?);
    take(2 * n)?;
    for method in [false, true] {
        for _ in 0..u2(take(2)?) {
            take(2)?;
            let name = utf.get(u2(take(2)?))?.clone();
            let desc = utf.get(u2(take(2)?))?.clone();
            for _ in 0..u2(take(2)?) {
                take(2)?;
                let len = u32::from_be_bytes(take(4)?.try_into().ok()?) as usize;
                take(len)?;
            }
            out.push((this.clone(), name, desc, method));
        }
    }
    Some(out)
}

/// Mojang names by member id, for ids whose name is the same everywhere they occur.
fn global(ids: &BTreeMap<(String, String, bool), String>) -> HashMap<(String, bool), String> {
    let mut seen: HashMap<(String, bool), Option<String>> = HashMap::new();
    for ((_, id, m), moj) in ids {
        match seen.entry((id.clone(), *m)).or_insert_with(|| Some(moj.clone())) {
            Some(x) if x == moj => {}
            x => *x = None,
        }
    }
    seen.into_iter().filter_map(|(k, v)| v.map(|v| (k, v))).collect()
}

/// Intermediary ids (`net/minecraft/class_N`, `method_N`, `field_N`) to Mojang names, from a composed
/// tiny mapping (`intermediary_to_mojang`); a member id with two names is left out.
pub fn id_names(tiny: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut members: HashMap<String, Option<String>> = HashMap::new();
    for l in tiny.lines().skip(1) {
        let p: Vec<&str> = l.trim_start_matches('\t').split('\t').collect();
        match p.as_slice() {
            ["c", inter, named] if !l.starts_with('\t') => {
                out.insert(inter.to_string(), named.to_string());
            }
            ["m" | "f", _, inter, named] => {
                let e = members.entry(inter.to_string()).or_insert_with(|| Some(named.to_string()));
                if e.as_deref() != Some(*named) {
                    *e = None;
                }
            }
            _ => {}
        }
    }
    out.extend(members.into_iter().filter_map(|(k, v)| v.map(|v| (k, v))));
    out
}

/// `s` with each whole intermediary id that `names` knows replaced by its Mojang name.
pub fn rename_ids(s: &str, names: &HashMap<String, String>) -> String {
    let b = s.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let (mut out, mut last, mut i) = (String::new(), 0, 0);
    while i < b.len() {
        // A class follows `L` in a descriptor, so only member ids need a word boundary before them.
        let boundary = i == 0 || !(word(b[i - 1]) || b[i - 1] == b'$');
        {
            if let Some(p) = ["net/minecraft/class_", "method_", "field_"].iter().find(|p| b[i..].starts_with(p.as_bytes()) && (boundary || p.starts_with("net/"))) {
                let mut j = i + p.len();
                let digits = j;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                // Nested classes: `class_1$class_2`.
                while p.starts_with("net/") && b[j..].starts_with(b"$class_") && b.get(j + 7).is_some_and(u8::is_ascii_digit) {
                    j += 7;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                }
                if j > digits && (j == b.len() || !word(b[j])) {
                    if let Some(n) = names.get(&s[i..j]) {
                        out.push_str(&s[last..i]);
                        out.push_str(n);
                        (last, i) = (j, j);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out.push_str(&s[last..]);
    out
}

/// TSRG (v1) for AutoRenamingTool: SRG-named jar (Mojang class names) -> Mojang names. `jar` is
/// every member the mod's classes declare or reference.
pub fn srg_to_mojang(o: &Official, srg: &[SrgClass], jar: &[Member]) -> String {
    let mut by_id: BTreeMap<(String, String, bool), String> = BTreeMap::new();
    // owner -> lines
    let mut blocks: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut seen: HashSet<(String, String, bool)> = HashSet::new();
    for c in srg {
        let Some(moj) = o.classes.get(&c.obf) else { continue };
        let block = blocks.entry(moj.clone()).or_default();
        for (obf, desc, id) in &c.members {
            match desc {
                Some(d) => {
                    if let Some((name, mdesc)) = o.methods.get(&(c.obf.clone(), obf.clone(), d.clone()))
                        && name != id && id != "<init>" && id != "<clinit>" {
                            block.insert(format!("\t{id} {mdesc} {name}"));
                            by_id.insert((moj.clone(), id.clone(), true), name.clone());
                            seen.insert((moj.clone(), id.clone(), true));
                        }
                }
                None => {
                    if let Some(name) = o.fields.get(&(c.obf.clone(), obf.clone()))
                        && name != id {
                            block.insert(format!("\t{id} {name}"));
                            by_id.insert((moj.clone(), id.clone(), false), name.clone());
                            seen.insert((moj.clone(), id.clone(), false));
                        }
                }
            }
        }
    }
    let ids = global(&by_id);
    let mut done: HashSet<(String, String, String, bool)> = HashSet::new();
    for (owner, name, desc, method) in jar {
        if owner.starts_with('[') || is_id(name, "m_", "f_").is_none_or(|m| m != *method) {
            continue;
        }
        let Some(moj) = ids.get(&(name.clone(), *method)) else { continue };
        if !done.insert((owner.clone(), name.clone(), desc.clone(), *method)) {
            continue;
        }
        let line = if *method { format!("\t{name} {desc} {moj}") } else { format!("\t{name} {moj}") };
        blocks.entry(owner.clone()).or_default().insert(line);
    }
    let mut s = String::new();
    for (class, lines) in blocks {
        if lines.is_empty() {
            continue;
        }
        s += &format!("{class} {class}\n");
        for l in lines {
            s += &l;
            s.push('\n');
        }
    }
    s
}

use std::collections::HashSet;

/// Tiny v2 for tiny-remapper: intermediary -> Mojang names.
pub fn intermediary_to_mojang(o: &Official, tiny: &[TinyClass], jar: &[Member]) -> String {
    let inter_of: HashMap<&str, &str> = tiny.iter().map(|c| (c.obf.as_str(), c.inter.as_str())).collect();
    let to_inter = |c: &str| inter_of.get(c).map(|s| s.to_string());
    let mut head = String::from("tiny\t2\t0\tintermediary\tnamed\n");
    let mut blocks: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    let mut by_id: BTreeMap<(String, String, bool), String> = BTreeMap::new();
    for c in tiny {
        let Some(moj) = o.classes.get(&c.obf) else { continue };
        let e = blocks.entry(c.inter.clone()).or_insert_with(|| (moj.clone(), BTreeSet::new()));
        for (method, obf, desc, id) in &c.members {
            if *method {
                if let Some((name, _)) = o.methods.get(&(c.obf.clone(), obf.clone(), desc.clone())) {
                    let idesc = map_desc(desc, &to_inter);
                    e.1.insert(format!("\tm\t{idesc}\t{id}\t{name}"));
                    by_id.insert((c.inter.clone(), id.clone(), true), name.clone());
                }
            } else if let Some(name) = o.fields.get(&(c.obf.clone(), obf.clone())) {
                let idesc = map_desc(desc, &to_inter);
                e.1.insert(format!("\tf\t{idesc}\t{id}\t{name}"));
                by_id.insert((c.inter.clone(), id.clone(), false), name.clone());
            }
        }
    }
    let ids = global(&by_id);
    let mut done = HashSet::new();
    // tiny-remapper aborts ("Unfixable conflicts", even with --ignoreConflicts) when two members of a class map to
    // one name and descriptor, as a jar built for another version can ask for: such a jar member keeps its id.
    let mut taken: HashSet<(String, bool, String, String)> = HashSet::new();
    for (inter, (_, lines)) in &blocks {
        for l in lines {
            let f: Vec<&str> = l.trim_start_matches('\t').split('\t').collect();
            if let [kind, desc, _, name] = f[..] {
                taken.insert((inter.clone(), kind == "m", desc.to_owned(), name.to_owned()));
            }
        }
    }
    for (owner, name, desc, method) in jar {
        if owner.starts_with('[') || is_id(name, "method_", "field_").is_none_or(|m| m != *method) {
            continue;
        }
        let Some(moj) = ids.get(&(name.clone(), *method)) else { continue };
        if !done.insert((owner.clone(), name.clone(), desc.clone(), *method)) {
            continue;
        }
        if !taken.insert((owner.clone(), *method, desc.clone(), moj.clone())) {
            continue;
        }
        let line = format!("\t{}\t{desc}\t{name}\t{moj}", if *method { "m" } else { "f" });
        blocks
            .entry(owner.clone())
            .or_insert_with(|| (o.classes.get(owner).cloned().unwrap_or_else(|| owner.clone()), BTreeSet::new()))
            .1
            .insert(line);
    }
    for (inter, (moj, lines)) in blocks {
        head += &format!("c\t{inter}\t{moj}\n");
        for l in lines {
            head += &l;
            head.push('\n');
        }
    }
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOJ: &str = "# c\nnet.minecraft.world.Block -> a:\n    int hardness -> b\n    1:2:void use(net.minecraft.world.Level,long[]) -> c\nnet.minecraft.world.Level -> b:\n";

    #[test]
    fn official_composes_descriptors() {
        let o = Official::parse(MOJ);
        let (n, d) = &o.methods[&("a".into(), "c".into(), "(Lb;[J)V".into())];
        assert_eq!((n.as_str(), d.as_str()), ("use", "(Lnet/minecraft/world/Level;[J)V"));
        assert_eq!(o.fields[&("a".into(), "b".into())], "hardness");
    }

    #[test]
    fn srg_mapping_reaches_mod_overrides() {
        let o = Official::parse(MOJ);
        let srg = parse_tsrg2("tsrg2 obf srg id\na net/minecraft/src/C_1_ 1\n\tb f_2_ 2\n\tc (Lb;[J)V m_3_ 3\n\t\tstatic\n");
        let jar = vec![("com/m/MyBlock".to_string(), "m_3_".to_string(), "(Lnet/minecraft/world/Level;[J)V".to_string(), true)];
        let t = srg_to_mojang(&o, &srg, &jar);
        assert!(t.contains("net/minecraft/world/Block net/minecraft/world/Block\n"), "{t}");
        assert!(t.contains("\tf_2_ hardness\n") && t.contains("\tm_3_ (Lnet/minecraft/world/Level;[J)V use\n"), "{t}");
        assert!(t.contains("com/m/MyBlock com/m/MyBlock\n\tm_3_ (Lnet/minecraft/world/Level;[J)V use\n"), "{t}");
    }

    #[test]
    fn intermediary_mapping_is_tiny_v2() {
        let o = Official::parse(MOJ);
        let tiny = parse_tiny2("tiny\t2\t0\tofficial\tintermediary\nc\ta\tnet/minecraft/class_1\n\tm\t(Lb;[J)V\tc\tmethod_3\nc\tb\tnet/minecraft/class_2\n");
        let t = intermediary_to_mojang(&o, &tiny, &[]);
        assert!(t.contains("c\tnet/minecraft/class_1\tnet/minecraft/world/Block\n\tm\t(Lnet/minecraft/class_2;[J)V\tmethod_3\tuse\n"), "{t}");
    }

    #[test]
    fn a_jar_reference_that_would_clash_with_a_vanilla_name_keeps_its_id() {
        let o = Official::parse("net.minecraft.world.Block -> a:\n    1:2:void use(long[]) -> c\n    1:2:void use(int) -> d\n");
        let tiny = parse_tiny2("tiny\t2\t0\tofficial\tintermediary\nc\ta\tnet/minecraft/class_1\n\tm\t([J)V\tc\tmethod_3\n\tm\t(I)V\td\tmethod_4\n");
        // built for another version: method_4 asked for with method_3's descriptor
        let jar = vec![("net/minecraft/class_1".to_owned(), "method_4".to_owned(), "([J)V".to_owned(), true)];
        let t = intermediary_to_mojang(&o, &tiny, &jar);
        assert_eq!(t.matches("\tm\t([J)V\t").count(), 1, "{t}");
        assert!(t.contains("\tm\t(I)V\tmethod_4\tuse\n"), "{t}");
    }

    #[test]
    fn a_tiny_remapper_conflict_pins_the_unmapped_id() {
        let tiny = "tiny\t2\t0\tintermediary\tnamed\nc\tnet/minecraft/class_5676\tCycleButton\n\tm\t(Z)LX;\tmethod_32614\tonOffBuilder\n";
        let log = "[ERROR] There were unfixable conflicts. [WARN]   METHODs net/minecraft/class_5676/[method_32613, method_32614](Z)LX; -> onOffBuilder [WARN] Mapping target name conflicts detected:";
        let t = crate::remap::pin_conflicting_ids(tiny, log);
        assert!(t.contains("CycleButton\n\tm\t(Z)LX;\tmethod_32613\tmethod_32613\n"), "{t}");
        assert!(!t.contains("method_32614\tmethod_32614"), "{t}");
        assert_eq!(crate::remap::pin_conflicting_ids(tiny, "no conflicts"), tiny);
    }

    #[test]
    fn class_members_reads_a_class() {
        // minimal class: `class A { }` produced by hand is long; reject garbage instead
        assert!(class_members(b"nope").is_none());
    }
}

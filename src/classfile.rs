//! A small class-file reader for what horizon-port-pack's `classes::parse` leaves out: method
//! descriptors and bodies (to read constant `int` lambdas), annotations (Mixin targets) and every
//! string of the constant pool. Nothing is run or decompiled; a malformed class yields `None`.
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Class(String),
    Enum(String),
    Annotation(Annotation),
    Array(Vec<Value>),
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    /// The descriptor (`Lorg/spongepowered/asm/mixin/Mixin;`).
    pub ty: String,
    pub pairs: Vec<(String, Value)>,
}

impl Annotation {
    /// The strings under `key` (a single string or an array of them).
    pub fn strings(&self, key: &str) -> Vec<String> {
        fn collect(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::Str(s) | Value::Enum(s) => out.push(s.clone()),
                Value::Class(c) => out.push(c.trim_start_matches('L').trim_end_matches(';').into()),
                Value::Array(a) => a.iter().for_each(|v| collect(v, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for (k, v) in &self.pairs {
            if k == key {
                collect(v, &mut out);
            }
        }
        out
    }

    pub fn nested(&self, key: &str) -> Vec<&Annotation> {
        let mut out = Vec::new();
        for (k, v) in &self.pairs {
            if k != key {
                continue;
            }
            match v {
                Value::Annotation(a) => out.push(a),
                Value::Array(a) => out.extend(a.iter().filter_map(|v| match v {
                    Value::Annotation(a) => Some(a),
                    _ => None,
                })),
                _ => {}
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct Method {
    pub name: String,
    pub desc: String,
    pub access: u16,
    pub code: Option<Vec<u8>>,
    pub annotations: Vec<Annotation>,
}

impl Method {
    /// The `int` a method returns when its whole body is `push constant; ireturn`.
    pub fn constant_int(&self) -> Option<i32> {
        match self.code.as_deref()? {
            [op @ 0x03..=0x08, 0xac] => Some(*op as i32 - 3),
            [0x10, b, 0xac] => Some(*b as i8 as i32),
            [0x11, h, l, 0xac] => Some(i16::from_be_bytes([*h, *l]) as i32),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Field {
    pub name: String,
    pub desc: String,
    pub annotations: Vec<Annotation>,
}

#[derive(Debug, Clone, Default)]
pub struct ClassFile {
    pub name: String,
    /// Class access flags (`0x0400` is abstract).
    pub access: u16,
    pub superclass: String,
    pub interfaces: Vec<String>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    pub annotations: Vec<Annotation>,
    /// Every Utf8 entry of the constant pool (names, descriptors, string constants).
    pub utf8: BTreeSet<String>,
    /// The fields and methods the constant pool names, as (owner class, member name).
    pub members: BTreeSet<(String, String)>,
}

struct R<'a> {
    b: &'a [u8],
    at: usize,
}

impl R<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn u1(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u2(&mut self) -> Option<u16> {
        let s = self.take(2)?;
        Some(u16::from_be_bytes([s[0], s[1]]))
    }
    fn u4(&mut self) -> Option<u32> {
        let s = self.take(4)?;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
}

enum Entry {
    None,
    Utf8(String),
    Class(u16),
    /// A field or method reference: class index, name-and-type index.
    Member(u16, u16),
    /// A name and type: name index.
    NameType(u16),
}

fn value(r: &mut R, cp: &[Entry], depth: u8) -> Option<Value> {
    if depth > 16 {
        return None;
    }
    let utf8 = |i: u16| match cp.get(i as usize) {
        Some(Entry::Utf8(s)) => Some(s.clone()),
        _ => None,
    };
    Some(match r.u1()? {
        b's' => Value::Str(utf8(r.u2()?)?),
        b'c' => Value::Class(utf8(r.u2()?)?),
        b'e' => {
            r.u2()?;
            Value::Enum(utf8(r.u2()?)?)
        }
        b'@' => Value::Annotation(annotation(r, cp, depth + 1)?),
        b'[' => {
            let n = r.u2()?;
            Value::Array((0..n).map(|_| value(r, cp, depth + 1)).collect::<Option<_>>()?)
        }
        b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' => {
            r.u2()?;
            Value::Other
        }
        _ => return None,
    })
}

fn annotation(r: &mut R, cp: &[Entry], depth: u8) -> Option<Annotation> {
    let utf8 = |i: u16| match cp.get(i as usize) {
        Some(Entry::Utf8(s)) => Some(s.clone()),
        _ => None,
    };
    let ty = utf8(r.u2()?)?;
    let n = r.u2()?;
    let mut pairs = Vec::new();
    for _ in 0..n {
        let k = utf8(r.u2()?)?;
        pairs.push((k, value(r, cp, depth)?));
    }
    Some(Annotation { ty, pairs })
}

fn annotations(body: &[u8], cp: &[Entry]) -> Option<Vec<Annotation>> {
    let mut r = R { b: body, at: 0 };
    let n = r.u2()?;
    (0..n).map(|_| annotation(&mut r, cp, 0)).collect()
}

pub fn parse(bytes: &[u8]) -> Option<ClassFile> {
    let mut r = R { b: bytes, at: 0 };
    if r.u4()? != 0xCAFEBABE {
        return None;
    }
    r.u4()?;
    let count = r.u2()? as usize;
    let mut cp: Vec<Entry> = Vec::with_capacity(count);
    cp.push(Entry::None);
    while cp.len() < count {
        match r.u1()? {
            1 => {
                let n = r.u2()? as usize;
                cp.push(Entry::Utf8(String::from_utf8_lossy(r.take(n)?).into_owned()));
            }
            7 => cp.push(Entry::Class(r.u2()?)),
            9..=11 => cp.push(Entry::Member(r.u2()?, r.u2()?)),
            12 => {
                cp.push(Entry::NameType(r.u2()?));
                r.u2()?;
            }
            3 | 4 | 17 | 18 => {
                r.take(4)?;
                cp.push(Entry::None);
            }
            5 | 6 => {
                r.take(8)?;
                cp.push(Entry::None);
                cp.push(Entry::None);
            }
            8 | 16 | 19 | 20 => {
                r.take(2)?;
                cp.push(Entry::None);
            }
            15 => {
                r.take(3)?;
                cp.push(Entry::None);
            }
            _ => return None,
        }
    }
    let utf8 = |i: u16| match cp.get(i as usize) {
        Some(Entry::Utf8(s)) => Some(s.clone()),
        _ => None,
    };
    let class = |i: u16| match cp.get(i as usize) {
        Some(Entry::Class(n)) => utf8(*n),
        _ => None,
    };
    let access = r.u2()?;
    let name = class(r.u2()?)?;
    let sup = r.u2()?;
    let superclass = if sup == 0 { String::new() } else { class(sup)? };
    let n = r.u2()?;
    let interfaces = (0..n)
        .map(|_| class(r.u2()?))
        .collect::<Option<Vec<_>>>()?;
    let mut fields = Vec::new();
    for _ in 0..r.u2()? {
        r.u2()?;
        let mut f = Field {
            name: utf8(r.u2()?)?,
            desc: utf8(r.u2()?)?,
            ..Field::default()
        };
        for _ in 0..r.u2()? {
            let attr = utf8(r.u2()?)?;
            let len = r.u4()? as usize;
            let body = r.take(len)?;
            if attr == "RuntimeVisibleAnnotations" || attr == "RuntimeInvisibleAnnotations" {
                f.annotations.extend(annotations(body, &cp).unwrap_or_default());
            }
        }
        fields.push(f);
    }
    let mut methods = Vec::new();
    for _ in 0..r.u2()? {
        let access = r.u2()?;
        let mut m = Method {
            name: utf8(r.u2()?)?,
            desc: utf8(r.u2()?)?,
            access,
            ..Method::default()
        };
        for _ in 0..r.u2()? {
            let attr = utf8(r.u2()?)?;
            let len = r.u4()? as usize;
            let body = r.take(len)?;
            match attr.as_str() {
                "Code" if body.len() >= 8 => {
                    let n = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
                    m.code = body.get(8..8 + n).map(<[u8]>::to_vec);
                }
                "RuntimeVisibleAnnotations" | "RuntimeInvisibleAnnotations" => {
                    m.annotations.extend(annotations(body, &cp).unwrap_or_default());
                }
                _ => {}
            }
        }
        methods.push(m);
    }
    let mut anns = Vec::new();
    for _ in 0..r.u2()? {
        let attr = utf8(r.u2()?)?;
        let len = r.u4()? as usize;
        let body = r.take(len)?;
        if attr == "RuntimeVisibleAnnotations" || attr == "RuntimeInvisibleAnnotations" {
            anns.extend(annotations(body, &cp).unwrap_or_default());
        }
    }
    let members = cp
        .iter()
        .filter_map(|e| match e {
            Entry::Member(c, nt) => match cp.get(*nt as usize) {
                Some(Entry::NameType(n)) => Some((class(*c)?, utf8(*n)?)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let utf8 = cp
        .into_iter()
        .filter_map(|e| match e {
            Entry::Utf8(s) => Some(s),
            _ => None,
        })
        .collect();
    Some(ClassFile {
        name,
        access,
        superclass,
        interfaces,
        fields,
        methods,
        annotations: anns,
        utf8,
        members,
    })
}

//! CTSEMETA, the self-describing container of every Serious Engine 3 resource: a type table, then objects
//! written member by member as the table says. Objects are indexed in one pass and decoded when asked for.

use std::collections::HashMap;

use crate::read::Reader;

/// Nesting deeper than this is a damaged type table, not a real class.
const MAX_DEPTH: usize = 64;
/// Object ids of a null reference.
pub const NULL: u32 = u32::MAX;

#[derive(Debug)]
enum Type {
    /// A plain value of this many bytes; `name` says how to read it.
    Prim {
        name: String,
        size: usize,
    },
    Alias(u32),
    Enum(usize),
    /// A pointer, `Ptr<T>` or `Handle<T>`: an object id.
    Ref,
    Fixed {
        element: u32,
        count: usize,
    },
    /// `CStaticArray<T>` (`STAR`) or `CStaticStackArray<T>` (`SSAR`).
    Array {
        element: u32,
        marker: [u8; 4],
    },
    /// `CDynamicContainer<T>`: object ids.
    Container,
    Struct {
        name: String,
        parent: Option<u32>,
        members: Vec<(String, u32)>,
    },
    /// A class the file names but does not describe.
    External(String),
}

/// A decoded value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Int(i64),
    Float(f64),
    Text(String),
    Ref(u32),
    Bytes(&'a [u8]),
    List(Vec<Value<'a>>),
    /// Members as `Class.member`, base class first.
    Struct(Vec<(String, Value<'a>)>),
}

impl<'a> Value<'a> {
    /// The member `Class.member` of a struct.
    pub fn get(&self, member: &str) -> Option<&Value<'a>> {
        match self {
            Value::Struct(m) => m.iter().find(|(k, _)| k == member).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The members of a struct in order.
    pub fn members(&self) -> &[(String, Value<'a>)] {
        match self {
            Value::Struct(m) => m,
            _ => &[],
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn float(&self) -> Option<f64> {
        match self {
            Value::Float(v) => Some(*v),
            Value::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }

    /// The object a reference names, `None` when null.
    pub fn id(&self) -> Option<u32> {
        match self {
            Value::Ref(id) if *id != NULL => Some(*id),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Value<'a>] {
        match self {
            Value::List(v) => v,
            _ => &[],
        }
    }

    /// The numbers of a struct of floats, such as a `Vector3f` or `Color3f`.
    pub fn floats(&self) -> Vec<f64> {
        match self {
            Value::Struct(m) => m.iter().filter_map(|(_, v)| v.float()).collect(),
            Value::List(v) => v.iter().filter_map(Value::float).collect(),
            _ => Vec::new(),
        }
    }
}

pub struct Meta<'a> {
    data: &'a [u8],
    pub files: Vec<String>,
    types: HashMap<u32, Type>,
    /// Objects that live in another file: their file and type.
    pub external: HashMap<u32, (u32, u32)>,
    /// Objects of this file: their type and where their data starts.
    objects: HashMap<u32, (u32, usize)>,
    sizes: std::cell::RefCell<HashMap<u32, Option<usize>>>,
}

fn text(r: &mut Reader) -> Result<String, String> {
    let n = r.u32()? as usize;
    Ok(String::from_utf8_lossy(r.bytes(n)?).into_owned())
}

fn tag(r: &mut Reader, want: &[u8; 4]) -> Result<(), String> {
    let at = r.at();
    let got = r.bytes(4)?;
    if got != want {
        return Err(format!("expected {} at byte {at}, found {}", String::from_utf8_lossy(want), String::from_utf8_lossy(got)));
    }
    Ok(())
}

/// The count of a fixed array, written at the end of its type name: `FLOAT[3]`.
fn fixed_count(name: &str) -> Option<usize> {
    name.strip_suffix(']')?.rsplit_once('[')?.1.parse().ok()
}

impl<'a> Meta<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, String> {
        let mut r = Reader::new(data);
        if r.bytes(8)? != b"CTSEMETA" {
            return Err("not a Serious Engine resource".into());
        }
        r.u32()?;
        let version = r.u32()?;
        if !(8..=10).contains(&version) {
            return Err(format!("resource format {version} is not supported"));
        }
        text(&mut r)?;
        if r.peek(4) == Some(b"MSGS") {
            r.skip(4)?;
            for _ in 0..r.u32()? {
                text(&mut r)?;
            }
        }
        tag(&mut r, b"INFO")?;
        r.skip(20)?;
        tag(&mut r, b"RFIL")?;
        let mut files = Vec::new();
        for _ in 0..r.count(12)? {
            r.skip(8)?;
            files.push(text(&mut r)?);
        }
        tag(&mut r, b"IDNT")?;
        for _ in 0..r.count(8)? {
            r.skip(4)?;
            text(&mut r)?;
        }
        tag(&mut r, b"EXTY")?;
        let mut types = HashMap::new();
        for _ in 0..r.count(8)? {
            let id = r.u32()?;
            types.insert(id, Type::External(text(&mut r)?));
        }
        tag(&mut r, b"INTY")?;
        let n = r.count(8)?;
        let mut read = 0;
        while read < n {
            match r.bytes(4)? {
                b"ADIM" => {
                    let k = r.count(4)?;
                    r.skip(k * 4)?;
                }
                b"DTTY" => {
                    let id = r.u32()?;
                    let name = text(&mut r)?;
                    types.insert(id, Self::dtty(&mut r, name)?);
                    read += 1;
                }
                other => return Err(format!("bad type tag {} at byte {}", String::from_utf8_lossy(other), r.at() - 4)),
            }
        }
        tag(&mut r, b"EXOB")?;
        let mut external = HashMap::new();
        let entry = if version >= 10 { 20 } else { 16 };
        for _ in 0..r.count(entry)? {
            let id = r.u32()?;
            let file = r.u32()?;
            r.skip(entry - 12)?;
            external.insert(id, (file, r.u32()?));
        }
        tag(&mut r, b"OBTY")?;
        let k = r.count(8)?;
        r.skip(k * 8)?;
        tag(&mut r, b"EDTY")?;
        let k = r.count(8)?;
        r.skip(k * 8)?;
        let mut meta = Meta { data, files, types, external, objects: HashMap::new(), sizes: Default::default() };
        tag(&mut r, b"OBJS")?;
        meta.index(&mut r)?;
        tag(&mut r, b"EDOB")?;
        meta.index(&mut r)?;
        Ok(meta)
    }

    fn dtty(r: &mut Reader<'_>, name: String) -> Result<Type, String> {
        let kind = r.u32()?;
        if r.peek_at(8, 4) == Some(b"STMB") {
            r.u32()?;
            let parent = r.u32()?;
            r.skip(4)?;
            let mut members = Vec::new();
            for _ in 0..r.count(8)? {
                let m = text(r)?;
                members.push((m, r.u32()?));
            }
            return Ok(Type::Struct { name, parent: (parent != NULL).then_some(parent), members });
        }
        let a = r.u32()?;
        Ok(match (kind, a) {
            (1, 0) => {
                let size = r.u32()? as usize;
                r.u32()?;
                Type::Prim { name, size }
            }
            (1, 13) => Type::Alias(r.u32()?),
            (0, 1) => Type::Enum(r.u32()? as usize),
            (0, 2 | 11 | 12) => {
                r.u32()?;
                Type::Ref
            }
            (0, 4) => Type::Fixed { element: r.u32()?, count: fixed_count(&name).ok_or_else(|| format!("fixed array {name} has no length"))? },
            (0, 6) => Type::Array { element: r.u32()?, marker: *b"STAR" },
            (0, 7) => Type::Array { element: r.u32()?, marker: *b"SSAR" },
            (0, 8) => {
                r.u32()?;
                Type::Container
            }
            _ => return Err(format!("type {name} has an unknown form {kind}/{a}")),
        })
    }

    fn index(&mut self, r: &mut Reader<'a>) -> Result<(), String> {
        for _ in 0..r.count(8)? {
            let id = r.u32()?;
            let tid = r.u32()?;
            let at = r.at();
            self.value(r, tid, false, 0)?;
            self.objects.insert(id, (tid, at));
        }
        Ok(())
    }

    /// The name of a type, such as `CStaticModelEntity`.
    pub fn type_name(&self, tid: u32) -> &str {
        match self.types.get(&tid) {
            Some(Type::Struct { name, .. } | Type::Prim { name, .. } | Type::External(name)) => name,
            _ => "",
        }
    }

    /// The class of an object of this file or an external one.
    pub fn class_of(&self, id: u32) -> &str {
        match self.objects.get(&id).map(|o| o.0).or_else(|| self.external.get(&id).map(|e| e.1)) {
            Some(t) => self.type_name(t),
            None => "",
        }
    }

    /// The file an external object lives in.
    pub fn file_of(&self, id: u32) -> Option<&str> {
        let (file, _) = self.external.get(&id)?;
        self.files.get(*file as usize).map(String::as_str)
    }

    /// Ids of every object of this file whose class is `class`.
    pub fn of_class(&self, class: &str) -> Vec<u32> {
        let mut ids: Vec<u32> = self.objects.iter().filter(|(_, (t, _))| self.type_name(*t) == class).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids
    }

    /// An object of this file, decoded.
    pub fn object(&self, id: u32) -> Option<Value<'a>> {
        let (tid, at) = *self.objects.get(&id)?;
        let mut r = Reader::new(self.data);
        r.seek(at).ok()?;
        self.value(&mut r, tid, true, 0).ok().flatten()
    }

    /// Members of a class and its bases, base first.
    fn chain(&self, tid: u32) -> Vec<(&str, &str, u32)> {
        let mut seq = Vec::new();
        let mut at = Some(tid);
        while let Some(Type::Struct { name, parent, members }) = at.and_then(|t| self.types.get(&t)) {
            if seq.len() >= MAX_DEPTH {
                break;
            }
            seq.push((name.as_str(), members));
            at = *parent;
        }
        seq.iter().rev().flat_map(|(class, members)| members.iter().map(move |(m, t)| (*class, m.as_str(), *t))).collect()
    }

    /// Bytes every value of `tid` takes, when that never changes.
    fn fixed_size(&self, tid: u32, depth: usize) -> Option<usize> {
        if let Some(s) = self.sizes.borrow().get(&tid) {
            return *s;
        }
        let size = if depth > MAX_DEPTH {
            None
        } else {
            match self.types.get(&tid)? {
                Type::Prim { name, size } => (!matches!(name.as_str(), "CString" | "CTransString")).then_some(*size),
                Type::Alias(t) => self.fixed_size(*t, depth + 1),
                Type::Enum(size) => Some(*size),
                Type::Ref => Some(4),
                Type::Fixed { element, count } => self.fixed_size(*element, depth + 1).and_then(|s| s.checked_mul(*count)),
                Type::Array { .. } | Type::Container => None,
                Type::Struct { name, .. } if name == "CMetaHandle" => Some(4),
                Type::Struct { name, .. } if name == "CTransString" => None,
                Type::Struct { .. } => self.chain(tid).iter().try_fold(0usize, |s, (_, _, t)| s.checked_add(self.fixed_size(*t, depth + 1)?)),
                Type::External(name) => external_size(name),
            }
        };
        self.sizes.borrow_mut().insert(tid, size);
        size
    }

    /// Reads a value of type `tid`, or only steps over it when `build` is false.
    fn value(&self, r: &mut Reader<'a>, tid: u32, build: bool, depth: usize) -> Result<Option<Value<'a>>, String> {
        if depth > MAX_DEPTH {
            return Err("values nest too deeply".into());
        }
        if !build && let Some(size) = self.fixed_size(tid, 0) {
            r.skip(size)?;
            return Ok(None);
        }
        let ty = self.types.get(&tid).ok_or_else(|| format!("unknown type {tid}"))?;
        let v = match ty {
            Type::Prim { name, size } => match name.as_str() {
                "CString" => Value::Text(text(r)?),
                "CTransString" => trans(r)?,
                _ => prim(r, name, *size)?,
            },
            Type::External(name) => match name.as_str() {
                "CString" => Value::Text(text(r)?),
                _ => prim(r, name, external_size(name).ok_or_else(|| format!("external type {name} is stored by value"))?)?,
            },
            Type::Alias(t) => return self.value(r, *t, build, depth + 1),
            Type::Enum(size) => prim(r, "ULONG", *size)?,
            Type::Ref => Value::Ref(r.u32()?),
            Type::Fixed { element, count } => {
                let mut out = Vec::new();
                for _ in 0..*count {
                    out.extend(self.value(r, *element, build, depth + 1)?);
                }
                Value::List(out)
            }
            Type::Array { element, marker } => {
                tag(r, marker)?;
                let n = r.count(0)?;
                if let Some(size) = self.fixed_size(*element, 0) {
                    if size == 0 && n > 1 << 20 {
                        return Err(format!("an array of {n} empty values"));
                    }
                    let bytes = r.bytes(n.checked_mul(size).ok_or("array too large")?)?;
                    if !build {
                        return Ok(None);
                    }
                    if self.type_name(*element) == "UBYTE" {
                        return Ok(Some(Value::Bytes(bytes)));
                    }
                    let mut sub = Reader::new(bytes);
                    let mut out = Vec::with_capacity(n.min(1 << 16));
                    for _ in 0..n {
                        out.extend(self.value(&mut sub, *element, true, depth + 1)?);
                    }
                    Value::List(out)
                } else {
                    let mut out = Vec::new();
                    for _ in 0..n {
                        out.extend(self.value(r, *element, build, depth + 1)?);
                    }
                    Value::List(out)
                }
            }
            Type::Container => {
                tag(r, b"DCON")?;
                let n = r.count(4)?;
                let mut out = Vec::with_capacity(n.min(1 << 16));
                for _ in 0..n {
                    out.push(Value::Ref(r.u32()?));
                }
                Value::List(out)
            }
            Type::Struct { name, .. } if name == "CMetaHandle" => Value::Ref(r.u32()?),
            Type::Struct { name, .. } if name == "CTransString" => trans(r)?,
            Type::Struct { .. } => {
                let mut out = Vec::new();
                for (class, member, t) in self.chain(tid) {
                    if let Some(v) = self.value(r, t, build, depth + 1)? {
                        out.push((format!("{class}.{member}"), v));
                    }
                }
                Value::Struct(out)
            }
        };
        Ok(build.then_some(v))
    }
}

/// A translatable text: `DTRS`, the key, then the text.
fn trans<'a>(r: &mut Reader<'a>) -> Result<Value<'a>, String> {
    tag(r, b"DTRS")?;
    let key = text(r)?;
    let shown = text(r)?;
    Ok(Value::Text(if shown.is_empty() { key } else { shown }))
}

fn external_size(name: &str) -> Option<usize> {
    Some(match name {
        "UBYTE" | "SBYTE" => 1,
        "UWORD" | "SWORD" => 2,
        "ULONG" | "SLONG" | "FLOAT" | "INDEX" | "BOOL" | "IDENT" | "COLOR" | "PIX" => 4,
        "DOUBLE" | "SQUAD" | "UQUAD" => 8,
        "CMetaHandle" => 4,
        _ => return None,
    })
}

fn prim<'a>(r: &mut Reader<'a>, name: &str, size: usize) -> Result<Value<'a>, String> {
    let b = r.bytes(size)?;
    let mut raw = [0u8; 8];
    for (d, s) in raw.iter_mut().zip(b) {
        *d = *s;
    }
    Ok(match (name, size) {
        ("FLOAT", 4) => Value::Float(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]).into()),
        ("DOUBLE", 8) => Value::Float(f64::from_le_bytes(raw)),
        ("SLONG" | "INDEX" | "PIX", 4) => Value::Int(i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]).into()),
        ("SWORD", 2) => Value::Int(i16::from_le_bytes([raw[0], raw[1]]).into()),
        ("SBYTE", 1) => Value::Int(i8::from_le_bytes([raw[0]]).into()),
        ("SQUAD", 8) => Value::Int(i64::from_le_bytes(raw)),
        _ => Value::Int(u64::from_le_bytes(raw) as i64),
    })
}

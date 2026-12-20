//! The IDL: a JSON description of a program's interface, from which
//! clients are generated. docs/clients.md describes it:
//!
//! ```json
//! { "name": "counter", "version": "0.1.0",
//!   "instructions": [
//!     { "name": "increment", "discriminator": [0],
//!       "accounts": [{ "name": "counter", "writable": true, "signer": false }],
//!       "args": [{ "name": "amount", "type": "u64" }] } ],
//!   "accounts": [
//!     { "name": "Counter", "layout": "c", "fields": [{ "name": "count", "type": "u64" }] } ],
//!   "errors": [{ "code": 1, "name": "NotOneAccount", "msg": "..." }] }
//! ```
//!
//! Two dialects are read: the one above, written by hand, and the one the
//! compiler writes from a program's declarations (`"idl": "rattle/0.1"`,
//! described in rattlec's docs/IDL.md), which gives the discriminator as
//! a number, account sizes and field offsets explicitly, and may have
//! `{ "ref": "Name" }` fields (8-byte references). Unknown fields are
//! ignored, so either can grow.
//!
//! Account data can also hold structs in place, `{ "defined": "Name" }`
//! naming one of `layouts` (each with its `size`, `align` and fields'
//! offsets, as the compiler writes them), and `{ "list": [T, N] }`, a
//! `List<T, N>`: a u32 length, then N slots of `T` from offset 4 (8 when
//! `T` aligns to 8), the first length of them in use.
//!
//! Types: u8, u16, u32, u64, u128, i8, i16, i32, i64, i128 (two's
//! complement), bool, pubkey, `{ "bytes": N }`, and `{ "array": [T, N] }`;
//! for instruction arguments also `"bytes"` (`&[u8]`, `Vec<u8>`),
//! `"string"`, `{ "option": T }`, `{ "vec": T }` and `{ "defined": "S" }`
//! (a struct listed in `types`). Instruction data is the discriminator's
//! bytes, then each argument as Borsh encodes it: integers little-endian,
//! packed; a length or count as a u32 before bytes, strings and vecs; an
//! option's 0 or 1 before its value. Account data starts with the account type's
//! discriminator (if any), then its fields by `layout`: "c" (Rattle's
//! `#[repr(C)]`: integers aligned to their size, at most 8; bytes and
//! bools to 1) or "packed".

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    U8,
    U16,
    U32,
    U64,
    U128,
    I8,
    I16,
    I32,
    I64,
    I128,
    Bool,
    Pubkey,
    Bytes(usize),
    /// `[T; N]`: N elements, one after another.
    Array(Box<Ty>, usize),
    /// A reference to another struct: 8 bytes, an address.
    Ref(String),
    /// Arguments only: `&[u8]` or `Vec<u8>`, a u32 length then the bytes.
    VarBytes,
    /// Arguments only: `&str`, a u32 length then UTF-8.
    Str,
    /// Arguments only: `Option<T>`, a 0 or 1 byte, then a `T` after a 1.
    Option(Box<Ty>),
    /// Arguments only: `Vec<T>`, a u32 count, then the elements.
    Vec(Box<Ty>),
    /// Arguments only: a struct of `types`, its fields in order, packed.
    Defined(String),
    /// Account data only: `List<T, N>`, a u32 length, then N slots of `T`
    /// (see `List::first`), the first length of them in use.
    List(Box<Ty>, usize),
    /// Account data only: a struct of `layouts`, held in place.
    Held { name: String, size: usize, align: usize },
}

impl Ty {
    fn parse(v: &Value) -> Result<Ty, String> {
        if let Some(n) = v.get("bytes") {
            let n = n.as_u64().filter(|&n| n > 0 && n <= 10_240).ok_or("`bytes` needs a length from 1 to 10240")?;
            return Ok(Ty::Bytes(n as usize));
        }
        if let Some(a) = v.get("array") {
            let pair = a.as_array().filter(|p| p.len() == 2).ok_or("`array` needs [type, length]")?;
            let n = pair[1].as_u64().filter(|&n| n > 0 && n <= 10_240).ok_or("an `array` needs a length from 1 to 10240")?;
            return Ok(Ty::Array(Box::new(Ty::parse(&pair[0])?), n as usize));
        }
        if let Some(l) = v.get("list") {
            let pair = l.as_array().filter(|p| p.len() == 2).ok_or("`list` needs [type, capacity]")?;
            let n = pair[1].as_u64().filter(|&n| n > 0 && n <= 10_240).ok_or("a `list` needs a capacity from 1 to 10240")?;
            return Ok(Ty::List(Box::new(Ty::parse(&pair[0])?), n as usize));
        }
        if let Some(r) = v.get("ref") {
            return Ok(Ty::Ref(r.as_str().ok_or("`ref` needs a struct's name")?.to_string()));
        }
        if let Some(t) = v.get("option") {
            return Ok(Ty::Option(Box::new(Ty::parse(t)?)));
        }
        if let Some(t) = v.get("vec") {
            return Ok(Ty::Vec(Box::new(Ty::parse(t)?)));
        }
        if let Some(d) = v.get("defined") {
            // The compiler writes a name; Anchor's dialect, `{ "name": .. }`.
            let name = d.as_str().or(d.get("name").and_then(Value::as_str)).ok_or("`defined` needs a struct's name")?;
            return Ok(Ty::Defined(name.to_string()));
        }
        Ok(match v.as_str().ok_or(format!("a type is a name or {{\"bytes\": N}}, not {v}"))? {
            "u8" => Ty::U8,
            "u16" => Ty::U16,
            "u32" => Ty::U32,
            "u64" => Ty::U64,
            "u128" => Ty::U128,
            "i8" => Ty::I8,
            "i16" => Ty::I16,
            "i32" => Ty::I32,
            "i64" => Ty::I64,
            "i128" => Ty::I128,
            "bool" => Ty::Bool,
            "pubkey" => Ty::Pubkey,
            "bytes" => Ty::VarBytes,
            "string" => Ty::Str,
            other => return Err(format!("unknown type `{other}`: use u8..u128, i8..i128, bool, pubkey, {{\"bytes\": N}}, {{\"array\": [T, N]}}, or for arguments bytes, string, {{\"option\": T}}, {{\"vec\": T}} or {{\"defined\": \"Name\"}}")),
        })
    }

    /// Whether every value takes the same number of bytes (and the type can
    /// be an account's or an event's field).
    pub fn fixed(&self) -> bool {
        match self {
            Ty::VarBytes | Ty::Str | Ty::Option(_) | Ty::Vec(_) | Ty::Defined(_) => false,
            Ty::Array(t, _) | Ty::List(t, _) => t.fixed(),
            _ => true,
        }
    }

    /// The size in bytes of a fixed-size type (see `fixed`).
    pub fn size(&self) -> usize {
        match self {
            Ty::VarBytes | Ty::Str | Ty::Option(_) | Ty::Vec(_) | Ty::Defined(_) => panic!("{} has no fixed size", self.rust()),
            Ty::U8 | Ty::I8 | Ty::Bool => 1,
            Ty::U16 | Ty::I16 => 2,
            Ty::U32 | Ty::I32 => 4,
            Ty::U64 | Ty::I64 | Ty::Ref(_) => 8,
            Ty::U128 | Ty::I128 => 16,
            Ty::Pubkey => 32,
            Ty::Bytes(n) => *n,
            Ty::Array(t, n) => t.size() * n,
            Ty::List(t, n) => {
                let a = self.align();
                (Ty::list_first(t) + t.size() * n).div_ceil(a) * a
            }
            Ty::Held { size, .. } => *size,
        }
    }

    /// Where a `List<t, N>`'s first slot starts, after its u32 length: 4,
    /// or 8 when `t` aligns to 8.
    pub fn list_first(t: &Ty) -> usize {
        if t.align() >= 8 { 8 } else { 4 }
    }

    /// Whether it's a signed integer.
    pub fn signed(&self) -> bool {
        matches!(self, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::I128)
    }

    /// The type as Rattle spells it.
    pub fn rust(&self) -> String {
        match self {
            Ty::U8 => "u8".into(),
            Ty::U16 => "u16".into(),
            Ty::U32 => "u32".into(),
            Ty::U64 => "u64".into(),
            Ty::U128 => "u128".into(),
            Ty::I8 => "i8".into(),
            Ty::I16 => "i16".into(),
            Ty::I32 => "i32".into(),
            Ty::I64 => "i64".into(),
            Ty::I128 => "i128".into(),
            Ty::Bool => "bool".into(),
            Ty::Pubkey => "Pubkey".into(),
            Ty::Bytes(n) => format!("[u8; {n}]"),
            Ty::Array(t, n) => format!("[{}; {n}]", t.rust()),
            Ty::Ref(s) => format!("&{s}"),
            Ty::VarBytes => "&[u8]".into(),
            Ty::Str => "&str".into(),
            Ty::Option(t) => format!("Option<{}>", t.rust()),
            Ty::Vec(t) => format!("Vec<{}>", t.rust()),
            Ty::Defined(s) => format!("&{s}"),
            Ty::List(t, n) => format!("List<{}, {n}>", t.rust()),
            Ty::Held { name, .. } => name.clone(),
        }
    }

    pub fn align(&self) -> usize {
        match self {
            Ty::U16 | Ty::I16 => 2,
            Ty::U32 | Ty::I32 => 4,
            Ty::U64 | Ty::U128 | Ty::I64 | Ty::I128 | Ty::Ref(_) => 8,
            Ty::Array(t, _) => t.align(),
            Ty::List(t, _) => t.align().max(4),
            Ty::Held { align, .. } => *align,
            _ => 1,
        }
    }
}

#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
}

#[derive(Debug)]
pub struct AccountMeta {
    pub name: String,
    pub writable: bool,
    pub signer: bool,
    /// The address the account must have, in base58, if the IDL fixes it.
    pub address: Option<String>,
    /// The seeds of the program address the account must be, if declared.
    pub seeds: Option<Vec<Seed>>,
    /// `#[init]`: the instruction makes it its type (all zeros before).
    pub init: bool,
    /// `#[init(payer = p)]`: the program creates it, paid by account `p`.
    pub payer: Option<String>,
    /// With `payer`: the bytes it's created with.
    pub space: Option<u64>,
    /// `#[close(to = d)]`: closed once the instruction succeeds, its
    /// lamports to account `d`.
    pub close: Option<String>,
    /// `#[has_one(f)]`: fields of its data that hold these accounts' keys.
    pub has_one: Vec<String>,
    /// `#[realloc(..)]`: resized as it loads.
    pub realloc: Option<Realloc>,
}

/// An account's `#[realloc(space = N, payer = p, zero)]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Realloc {
    pub payer: String,
    pub space: Option<u64>,
    pub zero: bool,
}

/// An `#[event]`: logged by `emit!` as its 8-byte discriminator, then its
/// fields packed, little-endian.
#[derive(Debug)]
pub struct Event {
    pub name: String,
    pub discriminator: Vec<u8>,
    pub fields: Vec<Field>,
}

impl Event {
    /// Each field's offset in the logged bytes, after the discriminator.
    pub fn offsets(&self) -> Vec<usize> {
        let mut at = self.discriminator.len();
        self.fields
            .iter()
            .map(|f| {
                let o = at;
                at += f.ty.size();
                o
            })
            .collect()
    }

    pub fn size(&self) -> usize {
        self.discriminator.len() + self.fields.iter().map(|f| f.ty.size()).sum::<usize>()
    }
}

/// Codes of the compiler's generated checks that every `#[accounts]`
/// program shares, and their meanings, for IDLs older than the checks
/// (compiler 0.3.0 added these): a client knows them either way.
pub const GENERATED_ERRORS: &[(u32, &str, &str)] = &[
    (2015, "AccountInUse", "An account to create already has data or an owner other than the system program."),
    (2016, "CloseIntoItself", "An account to close is also the one to receive its lamports."),
    (2017, "HasOneMismatch", "A field `#[has_one(..)]` names doesn't hold the key of the account of that name."),
    (2018, "ConstraintFailed", "An account's `#[constraint(..)]` doesn't hold."),
    (2019, "ReallocTooLarge", "An account would grow by more than 10,240 bytes in one instruction, or shrink below its type."),
];

/// A seed of a declared program address.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Seed {
    /// These bytes (a string's).
    Const(String),
    /// The key of the instruction's account of this name.
    Account(String),
    /// The instruction's argument of this name, as its bytes in the data
    /// (little-endian).
    Arg(String),
}

#[derive(Debug)]
pub struct Instruction {
    pub name: String,
    pub discriminator: Vec<u8>,
    pub accounts: Vec<AccountMeta>,
    pub args: Vec<Field>,
}

#[derive(Debug)]
pub struct AccountType {
    pub name: String,
    pub packed: bool,
    pub discriminator: Vec<u8>,
    pub fields: Vec<Field>,
    /// Offsets and size as the IDL states them (the compiler's dialect);
    /// otherwise worked out from the layout.
    pub stated: Option<(Vec<usize>, usize)>,
}

#[derive(Debug)]
pub struct ErrorCode {
    pub code: u32,
    pub name: String,
    pub msg: String,
}

/// A struct account data holds in place (`layouts` in the IDL): its
/// fields at their offsets from the struct's start.
#[derive(Debug)]
pub struct Layout {
    pub name: String,
    pub size: usize,
    pub align: usize,
    pub fields: Vec<Field>,
    pub offsets: Vec<usize>,
}

/// A struct that instruction arguments name with `{ "defined": .. }`.
#[derive(Debug)]
pub struct TypeDef {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Debug)]
pub struct Idl {
    pub name: String,
    pub version: String,
    pub instructions: Vec<Instruction>,
    pub accounts: Vec<AccountType>,
    pub events: Vec<Event>,
    pub errors: Vec<ErrorCode>,
    pub types: Vec<TypeDef>,
    pub layouts: Vec<Layout>,
}

/// The struct names a type uses through `defined`, at any depth.
fn defined_names<'a>(t: &'a Ty, out: &mut Vec<&'a str>) {
    match t {
        Ty::Defined(n) => out.push(n),
        Ty::Option(t) | Ty::Vec(t) | Ty::Array(t, _) | Ty::List(t, _) => defined_names(t, out),
        _ => {}
    }
}

/// Whether a type has a `List` or a held struct anywhere, which only
/// account data can.
fn held(t: &Ty) -> bool {
    match t {
        Ty::List(..) | Ty::Held { .. } => true,
        Ty::Option(t) | Ty::Vec(t) | Ty::Array(t, _) => held(t),
        _ => false,
    }
}

/// In account data, `defined` names a struct of `layouts`, held in place.
fn hold(t: Ty, sizes: &[(String, usize, usize)], what: &str) -> Result<Ty, String> {
    Ok(match t {
        Ty::Defined(n) => {
            let (_, size, align) = sizes.iter().find(|(name, ..)| *name == n).ok_or(format!("`{what}` holds a `{n}`, which `layouts` doesn't list"))?;
            Ty::Held { name: n, size: *size, align: *align }
        }
        Ty::Array(t, n) => Ty::Array(Box::new(hold(*t, sizes, what)?), n),
        Ty::List(t, n) => Ty::List(Box::new(hold(*t, sizes, what)?), n),
        t => t,
    })
}

/// Refuses a field of an account or event whose size varies.
fn fixed_fields(fields: &[Field], what: &str) -> Result<(), String> {
    match fields.iter().find(|f| !f.ty.fixed()) {
        Some(f) => Err(format!("`{what}`'s field `{}` is {}, which only an instruction argument can be", f.name, f.ty.rust())),
        None => Ok(()),
    }
}

fn ident(v: Option<&Value>, what: &str) -> Result<String, String> {
    let s = v.and_then(Value::as_str).ok_or(format!("{what} needs a name"))?;
    let ok = s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok { Ok(s.to_string()) } else { Err(format!("`{s}` isn't a usable name for {what}: letters, digits and `_`")) }
}

fn list<'a>(v: &'a Value, key: &str) -> Result<Vec<&'a Value>, String> {
    match v.get(key) {
        None => Ok(vec![]),
        Some(Value::Array(a)) => Ok(a.iter().collect()),
        Some(_) => Err(format!("`{key}` must be a list")),
    }
}

fn bytes(v: Option<&Value>, what: &str) -> Result<Vec<u8>, String> {
    match v {
        None | Some(Value::Null) => Ok(vec![]),
        // The compiler's dialect: one byte.
        Some(Value::Number(n)) => n.as_u64().filter(|&b| b < 256).map(|b| vec![b as u8]).ok_or(format!("{what}'s discriminator must be a byte")),
        Some(Value::Array(a)) => a.iter().map(|b| b.as_u64().filter(|&b| b < 256).map(|b| b as u8).ok_or(format!("{what}'s discriminator must be bytes"))).collect(),
        Some(_) => Err(format!("{what}'s discriminator must be a list of bytes")),
    }
}

/// An optional account name, as `payer`, `close` and the like give one.
fn name_of(v: Option<&Value>, ix: &str, what: &str) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        some => ident(some, &format!("`{ix}`'s {what}")).map(Some),
    }
}

fn fields(v: &Value, key: &str, what: &str) -> Result<Vec<Field>, String> {
    list(v, key)?
        .into_iter()
        .map(|f| Ok(Field { name: ident(f.get("name"), &format!("a field of {what}"))?, ty: Ty::parse(f.get("type").ok_or(format!("a field of {what} needs a type"))?)? }))
        .collect()
}

impl Idl {
    pub fn parse(text: &str) -> Result<Idl, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        let name = v.get("name").and_then(Value::as_str).ok_or("the IDL needs a `name`")?.to_string();
        let version = v.get("version").or(v.get("idl")).and_then(Value::as_str).unwrap_or("0.0.0").to_string();
        let mut instructions = vec![];
        for ix in list(&v, "instructions")? {
            let n = ident(ix.get("name"), "an instruction")?;
            let accounts = list(ix, "accounts")?
                .into_iter()
                .map(|a| {
                    Ok(AccountMeta {
                        name: ident(a.get("name"), &format!("an account of `{n}`"))?,
                        writable: a.get("writable").and_then(Value::as_bool).unwrap_or(false),
                        signer: a.get("signer").and_then(Value::as_bool).unwrap_or(false),
                        address: match a.get("address") {
                            None | Some(Value::Null) => None,
                            Some(Value::String(s)) if s.len() >= 32 && s.len() <= 44 && s.chars().all(|c| c.is_ascii_alphanumeric() && !"0OIl".contains(c)) => Some(s.clone()),
                            Some(other) => return Err(format!("`{n}`: an account's address must be base58, not {other}")),
                        },
                        seeds: match a.get("seeds") {
                            None | Some(Value::Null) => None,
                            Some(Value::Array(ss)) => Some(
                                ss.iter()
                                    .map(|s| match (s.get("const").and_then(Value::as_str), s.get("account").and_then(Value::as_str), s.get("arg").and_then(Value::as_str)) {
                                        (Some(c), None, None) => Ok(Seed::Const(c.to_string())),
                                        (None, Some(acc), None) => Ok(Seed::Account(acc.to_string())),
                                        (None, None, Some(arg)) => Ok(Seed::Arg(arg.to_string())),
                                        _ => Err(format!("`{n}`: a seed is {{\"const\": \"text\"}}, {{\"account\": \"name\"}} or {{\"arg\": \"name\"}}, not {s}")),
                                    })
                                    .collect::<Result<Vec<_>, String>>()?,
                            ),
                            Some(other) => return Err(format!("`{n}`: an account's seeds must be a list, not {other}")),
                        },
                        init: a.get("init").and_then(Value::as_bool).unwrap_or(false),
                        payer: name_of(a.get("payer"), &n, "payer")?,
                        space: a.get("space").and_then(Value::as_u64),
                        close: name_of(a.get("close"), &n, "close")?,
                        has_one: match a.get("hasOne") {
                            None | Some(Value::Null) => vec![],
                            Some(Value::Array(fs)) => fs.iter().map(|f| ident(Some(f), &format!("a hasOne of `{n}`"))).collect::<Result<_, _>>()?,
                            Some(other) => return Err(format!("`{n}`: hasOne must be a list of names, not {other}")),
                        },
                        realloc: match a.get("realloc") {
                            None | Some(Value::Null) => None,
                            Some(r) => Some(Realloc {
                                payer: name_of(r.get("payer"), &n, "realloc's payer")?.ok_or(format!("`{n}`: realloc needs a payer"))?,
                                space: r.get("space").and_then(Value::as_u64),
                                zero: r.get("zero").and_then(Value::as_bool).unwrap_or(false),
                            }),
                        },
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let args = fields(ix, "args", &n)?;
            for acc in &accounts {
                let named = acc.payer.iter().chain(&acc.close).chain(&acc.has_one).chain(acc.realloc.iter().map(|r| &r.payer));
                for other in named {
                    if !accounts.iter().any(|o| &o.name == other) {
                        return Err(format!("`{n}`: `{}` names `{other}`, which isn't one of its accounts", acc.name));
                    }
                }
                for s in acc.seeds.iter().flatten() {
                    match s {
                        Seed::Account(name) if !accounts.iter().any(|o| &o.name == name) => {
                            return Err(format!("`{n}`: `{}`'s seeds name `{name}`, which isn't one of its accounts", acc.name));
                        }
                        Seed::Arg(name) if !args.iter().any(|f| &f.name == name) => {
                            return Err(format!("`{n}`: `{}`'s seeds name the argument `{name}`, which it doesn't have", acc.name));
                        }
                        _ => {}
                    }
                }
            }
            instructions.push(Instruction { discriminator: bytes(ix.get("discriminator"), &n)?, args, accounts, name: n });
        }
        for (i, a) in instructions.iter().enumerate() {
            for b in &instructions[i + 1..] {
                let n = a.discriminator.len().min(b.discriminator.len());
                if a.discriminator[..n] == b.discriminator[..n] {
                    return Err(format!("instructions `{}` and `{}` have discriminators one can't tell apart", a.name, b.name));
                }
            }
        }
        // Held structs first: account fields name them.
        let raw = list(&v, "layouts")?;
        let mut sizes: Vec<(String, usize, usize)> = vec![];
        for l in &raw {
            // Named by its path from the root, `m::Inner`.
            let n = l.get("name").and_then(Value::as_str).ok_or("a layout needs a name")?;
            for part in n.split("::") {
                ident(Some(&Value::from(part)), "a layout")?;
            }
            let n = n.to_string();
            if sizes.iter().any(|(m, ..)| *m == n) {
                return Err(format!("two layouts are named `{n}`"));
            }
            let size = l.get("size").and_then(Value::as_u64).ok_or(format!("layout `{n}` needs a `size`"))? as usize;
            let align = l.get("align").and_then(Value::as_u64).filter(|a| a.is_power_of_two() && *a <= 16).ok_or(format!("layout `{n}` needs an `align` of 1, 2, 4, 8 or 16"))? as usize;
            if sizes.iter().any(|(m, ..)| m.replace("::", "_") == n.replace("::", "_")) {
                return Err(format!("layouts `{n}` and another would have one name in a client"));
            }
            sizes.push((n, size, align));
        }
        let mut layouts = vec![];
        for (l, (n, size, align)) in raw.iter().zip(&sizes) {
            let fs = fields(l, "fields", n)?.into_iter().map(|f| Ok(Field { ty: hold(f.ty, &sizes, &f.name)?, name: f.name })).collect::<Result<Vec<_>, String>>()?;
            fixed_fields(&fs, n)?;
            let offsets = list(l, "fields")?.iter().map(|f| f.get("offset").and_then(Value::as_u64).map(|o| o as usize)).collect::<Option<Vec<_>>>().ok_or(format!("layout `{n}`: every field needs an `offset`"))?;
            if fs.iter().zip(&offsets).any(|(f, o)| o + f.ty.size() > *size) {
                return Err(format!("layout `{n}`: a field runs past its size"));
            }
            layouts.push(Layout { name: n.clone(), size: *size, align: *align, fields: fs, offsets });
        }
        // A struct can't hold itself in place.
        for l in &layouts {
            let mut todo = vec![l.name.as_str()];
            let mut seen: Vec<&str> = vec![];
            while let Some(n) = todo.pop() {
                let Some(def) = layouts.iter().find(|d| d.name == n) else { continue };
                for f in &def.fields {
                    let mut t = &f.ty;
                    while let Ty::Array(e, _) | Ty::List(e, _) = t {
                        t = e;
                    }
                    if let Ty::Held { name, .. } = t {
                        if *name == l.name {
                            return Err(format!("the layout `{}` holds itself", l.name));
                        }
                        if !seen.contains(&name.as_str()) {
                            seen.push(name);
                            todo.push(name);
                        }
                    }
                }
            }
        }
        let mut accounts = vec![];
        for a in list(&v, "accounts")? {
            let n = ident(a.get("name"), "an account type")?;
            let packed = match a.get("layout").and_then(Value::as_str).unwrap_or("c") {
                "c" => false,
                "packed" => true,
                other => return Err(format!("`{n}`: layout `{other}` is neither \"c\" nor \"packed\"")),
            };
            let fields = fields(a, "fields", &n)?.into_iter().map(|f| Ok(Field { ty: hold(f.ty, &sizes, &f.name)?, name: f.name })).collect::<Result<Vec<_>, String>>()?;
            fixed_fields(&fields, &n)?;
            let offsets: Vec<Option<usize>> = list(a, "fields")?.iter().map(|f| f.get("offset").and_then(Value::as_u64).map(|o| o as usize)).collect();
            let stated = match (a.get("size").and_then(Value::as_u64), offsets.iter().all(Option::is_some)) {
                (Some(size), true) => {
                    let offsets: Vec<usize> = offsets.into_iter().flatten().collect();
                    let size = size as usize;
                    if fields.iter().zip(&offsets).any(|(f, o)| o + f.ty.size() > size) {
                        return Err(format!("`{n}`: a field runs past its size"));
                    }
                    Some((offsets, size))
                }
                (None, _) if offsets.iter().all(Option::is_none) => None,
                _ => return Err(format!("`{n}`: give `size` and every field's `offset`, or neither")),
            };
            accounts.push(AccountType { discriminator: bytes(a.get("discriminator"), &n)?, fields, packed, stated, name: n });
        }
        let mut events = vec![];
        for e in list(&v, "events")? {
            let name = ident(e.get("name"), "an event")?;
            let discriminator = bytes(e.get("discriminator"), &name)?;
            if discriminator.len() != 8 {
                return Err(format!("event `{name}` needs an 8-byte discriminator"));
            }
            let fs = fields(e, "fields", &name)?;
            fixed_fields(&fs, &name)?;
            events.push(Event { fields: fs, discriminator, name });
        }
        for (i, a) in events.iter().enumerate() {
            if events[i + 1..].iter().any(|b| b.discriminator == a.discriminator) {
                return Err(format!("two events share `{}`'s discriminator", a.name));
            }
        }
        let mut errors = vec![];
        for e in list(&v, "errors")? {
            let name = ident(e.get("name"), "an error")?;
            let code = e.get("code").and_then(Value::as_u64).filter(|&c| c <= u32::MAX as u64).ok_or(format!("error `{name}` needs a code"))? as u32;
            errors.push(ErrorCode { code, name, msg: e.get("msg").and_then(Value::as_str).unwrap_or("").to_string() });
        }
        let mut types: Vec<TypeDef> = vec![];
        for d in list(&v, "types")? {
            let name = ident(d.get("name"), "a type")?;
            if types.iter().any(|t| t.name == name) {
                return Err(format!("two types are named `{name}`"));
            }
            types.push(TypeDef { fields: fields(d, "fields", &name)?, name });
        }
        let all_args = instructions.iter().flat_map(|ix| ix.args.iter()).chain(types.iter().flat_map(|t| t.fields.iter()));
        for f in all_args {
            if held(&f.ty) {
                return Err(format!("`{}`: a `list` or a held struct can only be in account data", f.name));
            }
            let mut used = vec![];
            defined_names(&f.ty, &mut used);
            if let Some(missing) = used.into_iter().find(|n| !types.iter().any(|t| t.name == *n)) {
                return Err(format!("`{}` is a `{missing}`, which `types` doesn't list", f.name));
            }
        }
        // A struct can't hold itself, directly or through others: its
        // encoding would never end.
        for t in &types {
            let mut seen = vec![t.name.as_str()];
            let mut todo: Vec<&str> = vec![t.name.as_str()];
            while let Some(n) = todo.pop() {
                let Some(def) = types.iter().find(|d| d.name == n) else { continue };
                for f in &def.fields {
                    let mut used = vec![];
                    defined_names(&f.ty, &mut used);
                    for u in used {
                        if u == t.name {
                            return Err(format!("the type `{}` contains itself", t.name));
                        }
                        if !seen.contains(&u) {
                            seen.push(u);
                            todo.push(u);
                        }
                    }
                }
            }
        }
        Ok(Idl { name, version, instructions, accounts, events, errors, types, layouts })
    }
}

impl AccountType {
    /// Each field's offset in the account's data, after the discriminator.
    pub fn offsets(&self) -> Vec<usize> {
        // The compiler states offsets within the type, which follows the
        // discriminator in the account's data.
        if let Some((offsets, _)) = &self.stated {
            return offsets.iter().map(|o| o + self.discriminator.len()).collect();
        }
        let mut at = self.discriminator.len();
        self.fields
            .iter()
            .map(|f| {
                if !self.packed {
                    let a = f.ty.align();
                    at = at.div_ceil(a) * a;
                }
                let o = at;
                at += f.ty.size();
                o
            })
            .collect()
    }

    /// The size in bytes, the discriminator included; a "c" layout rounds
    /// up to its largest alignment.
    pub fn size(&self) -> usize {
        if let Some((_, size)) = &self.stated {
            return size + self.discriminator.len();
        }
        let end = self.offsets().last().map(|o| o + self.fields.last().unwrap().ty.size()).unwrap_or(self.discriminator.len());
        if self.packed {
            return end;
        }
        let align = self.fields.iter().map(|f| f.ty.align()).max().unwrap_or(1);
        end.div_ceil(align) * align
    }
}

/// An IDL with one of everything, for tests.
pub const SAMPLE: &str = r#"{
  "name": "demo", "version": "1.2.3",
  "instructions": [
    { "name": "swap_exact", "discriminator": [2],
      "accounts": [{ "name": "user", "writable": true, "signer": true }, { "name": "pool", "writable": true }],
      "args": [{ "name": "amount_in", "type": "u64" }, { "name": "a_to_b", "type": "bool" }, { "name": "who", "type": "pubkey" }] },
    { "name": "init", "discriminator": [1] }
  ],
  "accounts": [
    { "name": "Pool", "fields": [{ "name": "bump", "type": "u8" }, { "name": "reserve", "type": "u64" }, { "name": "mint", "type": "pubkey" }, { "name": "k", "type": "u128" }] },
    { "name": "Packed", "layout": "packed", "discriminator": [9, 9], "fields": [{ "name": "a", "type": "u8" }, { "name": "b", "type": "u32" }] }
  ],
  "errors": [{ "code": 6, "name": "Slippage", "msg": "less out than \"min\"" }]
}"#;

/// What compiler 0.3.0 writes for `#[init(payer)]`, `#[close]`, `#[has_one]`,
/// `#[realloc]` and `#[event]`.
pub const V3_SAMPLE: &str = r#"{ "idl": "rattle/0.1", "name": "x",
      "instructions": [
        { "name": "open", "discriminator": 0, "args": [], "accounts": [
          { "name": "payer", "signer": true, "writable": true },
          { "name": "vault", "writable": true, "owner": "program", "data": "Vault", "init": true, "payer": "payer", "space": 72, "seeds": [{ "const": "vault" }, { "account": "payer" }] },
          { "name": "system", "address": "11111111111111111111111111111111" } ] },
        { "name": "shut", "discriminator": 1, "args": [], "accounts": [
          { "name": "authority", "signer": true, "writable": true },
          { "name": "vault", "writable": true, "data": "Vault", "close": "authority", "hasOne": ["authority"] } ] },
        { "name": "grow", "discriminator": 2, "args": [], "accounts": [
          { "name": "payer", "signer": true, "writable": true },
          { "name": "vault", "writable": true, "data": "Vault", "realloc": { "payer": "payer", "space": 200, "zero": true } } ] } ],
      "accounts": [{ "name": "Vault", "discriminator": [1,2,3,4,5,6,7,8], "size": 8, "fields": [{ "name": "amount", "type": "u64", "offset": 0 }] }],
      "events": [{ "name": "Opened", "discriminator": [166, 172, 97, 9, 77, 76, 189, 109], "fields": [
        { "name": "vault", "type": "pubkey" }, { "name": "amount", "type": "u64" }, { "name": "flag", "type": "bool" }, { "name": "tag", "type": { "bytes": 4 } } ] }],
      "errors": [] }"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_lays_out() {
        let idl = Idl::parse(SAMPLE).unwrap();
        assert_eq!(idl.instructions.len(), 2);
        assert_eq!(idl.accounts[0].offsets(), vec![0, 8, 16, 48]);
        assert_eq!(idl.accounts[0].size(), 64);
        assert_eq!(idl.accounts[1].offsets(), vec![2, 3]);
        assert_eq!(idl.accounts[1].size(), 7);
    }

    /// The compiler's dialect, as rattlec's docs/IDL.md shows it.
    const COMPILER: &str = r#"{
      "idl": "rattle/0.1", "name": "amm",
      "instructions": [{ "name": "swap_x", "discriminator": 1,
        "accounts": [{ "name": "user", "signer": true, "writable": false },
                     { "name": "pool", "signer": false, "writable": true, "owner": "program", "data": "Pool", "discriminator": null }],
        "args": [{ "name": "amount_in", "type": "u64" }, { "name": "min_out", "type": "u64" }] }],
      "accounts": [{ "name": "Pool", "size": 32, "fields": [
        { "name": "initialized", "type": "u64", "offset": 0 }, { "name": "reserve_x", "type": "u64", "offset": 8 },
        { "name": "next", "type": { "ref": "Pool" }, "offset": 16 }, { "name": "tag", "type": { "bytes": 4 }, "offset": 24 }] }],
      "errors": [{ "code": 6000, "name": "Slippage" }],
      "encoding": { "instruction": "..." }
    }"#;

    #[test]
    fn reads_the_compilers_idl() {
        let idl = Idl::parse(COMPILER).unwrap();
        assert_eq!(idl.version, "rattle/0.1");
        assert_eq!(idl.instructions[0].discriminator, vec![1]);
        assert!(idl.instructions[0].accounts[0].signer);
        assert_eq!(idl.instructions[0].accounts[1].address, None);
        let pool = &idl.accounts[0];
        assert_eq!((pool.offsets(), pool.size()), (vec![0, 8, 16, 24], 32));
        // With a type discriminator, as every Account<T> has: the type
        // follows its 8 bytes.
        let with = COMPILER.replace(r#""name": "Pool", "size": 32,"#, r#""name": "Pool", "discriminator": [1, 2, 3, 4, 5, 6, 7, 8], "size": 32,"#);
        let pool = &Idl::parse(&with).unwrap().accounts[0];
        assert_eq!((pool.offsets(), pool.size()), (vec![8, 16, 24, 32], 40));
        assert_eq!(pool.fields[2].ty, Ty::Ref("Pool".into()));
        assert_eq!((idl.errors[0].code, idl.errors[0].msg.as_str()), (6000, ""));
        let bad = COMPILER.replace(r#""offset": 24"#, r#""offset": 30"#);
        assert!(Idl::parse(&bad).unwrap_err().contains("runs past"));
    }

    #[test]
    fn reads_signed_integers_and_arrays() {
        let text = r#"{ "name": "s", "instructions": [{ "name": "mv", "discriminator": 3, "args": [{ "name": "d", "type": "i64" }, { "name": "s", "type": "i8" }] }],
          "accounts": [{ "name": "A", "fields": [{ "name": "x", "type": "i16" }, { "name": "ws", "type": { "array": ["u64", 3] } }, { "name": "m", "type": { "array": [{ "array": ["i32", 2] }, 2] } }] }] }"#;
        let idl = Idl::parse(text).unwrap();
        assert_eq!(idl.instructions[0].args[0].ty, Ty::I64);
        let a = &idl.accounts[0];
        assert_eq!(a.fields[1].ty, Ty::Array(Box::new(Ty::U64), 3));
        assert_eq!((a.offsets(), a.size()), (vec![0, 8, 32], 48));
        assert_eq!(a.fields[2].ty.rust(), "[[i32; 2]; 2]");
    }

    use super::V3_SAMPLE as V3;

    #[test]
    fn reads_the_0_3_0_keys_and_events() {
        let idl = Idl::parse(V3).unwrap();
        let v = &idl.instructions[0].accounts[1];
        assert_eq!((v.init, v.payer.as_deref(), v.space), (true, Some("payer"), Some(72)));
        let v = &idl.instructions[1].accounts[1];
        assert_eq!((v.close.as_deref(), v.has_one.clone()), (Some("authority"), vec!["authority".to_string()]));
        let v = &idl.instructions[2].accounts[1];
        assert_eq!(v.realloc, Some(Realloc { payer: "payer".into(), space: Some(200), zero: true }));
        let e = &idl.events[0];
        assert_eq!((e.offsets(), e.size()), (vec![8, 40, 48, 49], 53));
        for (bad, want) in [
            (V3.replace(r#""close": "authority""#, r#""close": "nobody""#), "nobody"),
            (V3.replace(r#""hasOne": ["authority"]"#, r#""hasOne": ["ghost"]"#), "ghost"),
            (V3.replace("[166, 172, 97, 9, 77, 76, 189, 109]", "[1, 2]"), "8-byte"),
        ] {
            let err = Idl::parse(&bad).unwrap_err();
            assert!(err.contains(want), "{err}");
        }
    }

    #[test]
    fn refuses_bad_idls() {
        for (text, want) in [
            ("{", "not valid JSON"),
            ("{}", "needs a `name`"),
            (r#"{"name":"a","instructions":[{"name":"x","discriminator":[1]},{"name":"y","discriminator":[1,2]}]}"#, "can't tell apart"),
            (r#"{"name":"a","instructions":[{"name":"x","args":[{"name":"q","type":"f64"}]}]}"#, "unknown type `f64`"),
            (r#"{"name":"a","instructions":[{"name":"bad name"}]}"#, "isn't a usable name"),
            (r#"{"name":"a","accounts":[{"name":"A","layout":"weird"}]}"#, "neither"),
        ] {
            let e = Idl::parse(text).err().unwrap();
            assert!(e.contains(want), "{text}: {e}");
        }
    }
}

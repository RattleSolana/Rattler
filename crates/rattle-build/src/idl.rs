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
//! Types: u8, u16, u32, u64, u128, bool, pubkey, and `{ "bytes": N }`.
//! Instruction data is the discriminator's bytes, then each argument
//! little-endian, packed. Account data starts with the account type's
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
    Bool,
    Pubkey,
    Bytes(usize),
}

impl Ty {
    fn parse(v: &Value) -> Result<Ty, String> {
        if let Some(n) = v.get("bytes") {
            let n = n.as_u64().filter(|&n| n > 0 && n <= 10_240).ok_or("`bytes` needs a length from 1 to 10240")?;
            return Ok(Ty::Bytes(n as usize));
        }
        Ok(match v.as_str().ok_or(format!("a type is a name or {{\"bytes\": N}}, not {v}"))? {
            "u8" => Ty::U8,
            "u16" => Ty::U16,
            "u32" => Ty::U32,
            "u64" => Ty::U64,
            "u128" => Ty::U128,
            "bool" => Ty::Bool,
            "pubkey" => Ty::Pubkey,
            other => return Err(format!("unknown type `{other}`: use u8, u16, u32, u64, u128, bool, pubkey or {{\"bytes\": N}}")),
        })
    }

    pub fn size(&self) -> usize {
        match self {
            Ty::U8 | Ty::Bool => 1,
            Ty::U16 => 2,
            Ty::U32 => 4,
            Ty::U64 => 8,
            Ty::U128 => 16,
            Ty::Pubkey => 32,
            Ty::Bytes(n) => *n,
        }
    }

    pub fn align(&self) -> usize {
        match self {
            Ty::U16 => 2,
            Ty::U32 => 4,
            Ty::U64 | Ty::U128 => 8,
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
}

#[derive(Debug)]
pub struct ErrorCode {
    pub code: u32,
    pub name: String,
    pub msg: String,
}

#[derive(Debug)]
pub struct Idl {
    pub name: String,
    pub version: String,
    pub instructions: Vec<Instruction>,
    pub accounts: Vec<AccountType>,
    pub errors: Vec<ErrorCode>,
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
        None => Ok(vec![]),
        Some(Value::Array(a)) => a.iter().map(|b| b.as_u64().filter(|&b| b < 256).map(|b| b as u8).ok_or(format!("{what}'s discriminator must be bytes"))).collect(),
        Some(_) => Err(format!("{what}'s discriminator must be a list of bytes")),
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
        let version = v.get("version").and_then(Value::as_str).unwrap_or("0.0.0").to_string();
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
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            instructions.push(Instruction { discriminator: bytes(ix.get("discriminator"), &n)?, args: fields(ix, "args", &n)?, accounts, name: n });
        }
        for (i, a) in instructions.iter().enumerate() {
            for b in &instructions[i + 1..] {
                let n = a.discriminator.len().min(b.discriminator.len());
                if a.discriminator[..n] == b.discriminator[..n] {
                    return Err(format!("instructions `{}` and `{}` have discriminators one can't tell apart", a.name, b.name));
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
            accounts.push(AccountType { discriminator: bytes(a.get("discriminator"), &n)?, fields: fields(a, "fields", &n)?, packed, name: n });
        }
        let mut errors = vec![];
        for e in list(&v, "errors")? {
            let name = ident(e.get("name"), "an error")?;
            let code = e.get("code").and_then(Value::as_u64).filter(|&c| c <= u32::MAX as u64).ok_or(format!("error `{name}` needs a code"))? as u32;
            errors.push(ErrorCode { code, name, msg: e.get("msg").and_then(Value::as_str).unwrap_or("").to_string() });
        }
        Ok(Idl { name, version, instructions, accounts, errors })
    }
}

impl AccountType {
    /// Each field's offset in the account's data, after the discriminator.
    pub fn offsets(&self) -> Vec<usize> {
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

    /// The size in bytes; a "c" layout rounds up to its largest alignment.
    pub fn size(&self) -> usize {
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

    #[test]
    fn refuses_bad_idls() {
        for (text, want) in [
            ("{", "not valid JSON"),
            ("{}", "needs a `name`"),
            (r#"{"name":"a","instructions":[{"name":"x","discriminator":[1]},{"name":"y","discriminator":[1,2]}]}"#, "can't tell apart"),
            (r#"{"name":"a","instructions":[{"name":"x","args":[{"name":"q","type":"i64"}]}]}"#, "unknown type `i64`"),
            (r#"{"name":"a","instructions":[{"name":"bad name"}]}"#, "isn't a usable name"),
            (r#"{"name":"a","accounts":[{"name":"A","layout":"weird"}]}"#, "neither"),
        ] {
            let e = Idl::parse(text).err().unwrap();
            assert!(e.contains(want), "{text}: {e}");
        }
    }
}

//! `rattle client`: turns a program's IDL into a TypeScript client.
//! The IDL itself is parsed and described in the rattle-build crate
//! (crates/rattle-build/src/idl.rs) and in docs/clients.md.

use rattle_build::idl::{AccountMeta, AccountType, Event, Idl, Instruction, Layout, Seed, Ty, TypeDef, GENERATED_ERRORS};
use crate::Opts;
use std::fmt::Write as _;

fn ts_type(t: &Ty) -> String {
    match t {
        Ty::U8 | Ty::U16 | Ty::U32 | Ty::I8 | Ty::I16 | Ty::I32 => "number".into(),
        Ty::U64 | Ty::U128 | Ty::I64 | Ty::I128 | Ty::Ref(_) => "bigint".into(),
        Ty::Bool => "boolean".into(),
        Ty::Pubkey => "PublicKey".into(),
        Ty::Bytes(_) => "Uint8Array".into(),
        Ty::Array(t, _) => format!("{}[]", ts_type(t)),
        Ty::VarBytes => "Uint8Array".into(),
        Ty::Str => "string".into(),
        Ty::Option(t) => format!("{} | null", ts_type(t)),
        Ty::Vec(t) => match **t {
            Ty::Option(_) => format!("({})[]", ts_type(t)),
            _ => format!("{}[]", ts_type(t)),
        },
        Ty::Defined(n) => pascal(n),
        Ty::List(t, _) => format!("{}[]", ts_type(t)),
        Ty::Held { name, .. } => held_name(name),
    }
}

/// A held struct's TypeScript name: a path's `::` as `_` (as in Anchor's
/// IDL), then Pascal case, so `m::Inner` is `MInner`.
fn held_name(name: &str) -> String {
    pascal(&name.replace("::", "_"))
}

/// A TypeScript expression reading a `t` from `data` at the byte offset
/// `at` (an expression); `depth` names nested arrays' indexes apart.
fn read_expr(t: &Ty, at: &str, depth: usize) -> String {
    match t {
        Ty::Bool => format!("data[{at}] !== 0"),
        Ty::Pubkey => format!("new PublicKey(data.slice({at}, {at} + 32))"),
        Ty::Bytes(n) => format!("data.slice({at}, {at} + {n})"),
        Ty::U64 | Ty::U128 | Ty::Ref(_) => format!("readUint(data, {at}, {})", t.size()),
        Ty::I64 | Ty::I128 => format!("readInt(data, {at}, {})", t.size()),
        Ty::I8 | Ty::I16 | Ty::I32 => format!("Number(readInt(data, {at}, {}))", t.size()),
        Ty::Array(e, n) => {
            let i = format!("i{depth}");
            format!("Array.from({{ length: {n} }}, (_, {i}) => {})", read_expr(e, &format!("{at} + {i} * {}", e.size()), depth + 1))
        }
        Ty::List(e, n) => {
            let o = format!("o{depth}");
            format!("readList(data, {at}, {n}, {}, {}, ({o}) => {})", Ty::list_first(e), e.size(), read_expr(e, &o, depth + 1))
        }
        Ty::Held { name, .. } => format!("read{}(data, {at})", held_name(name)),
        t => format!("Number(readUint(data, {at}, {}))", t.size()),
    }
}

fn camel(s: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in s.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn pascal(s: &str) -> String {
    let c = camel(s);
    let mut chars = c.chars();
    chars.next().map(|f| f.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn encode(ty: &Ty, v: &str) -> String {
    match ty {
        Ty::Bool => format!("Uint8Array.of({v} ? 1 : 0)"),
        Ty::Pubkey => format!("{v}.toBytes()"),
        Ty::Bytes(n) => format!("fixed({v}, {n})"),
        Ty::Array(e, n) => format!("concat(fixedArray({v}, {n}).map((x) => {}))", encode(e, "x")),
        Ty::VarBytes => format!("borshBytes({v})"),
        Ty::Str => format!("borshBytes(utf8Bytes({v}))"),
        Ty::Option(e) => format!("borshOption({v}, (x) => {})", encode(e, "x")),
        Ty::Vec(e) => format!("borshVec({v}, (x) => {})", encode(e, "x")),
        Ty::Defined(n) => format!("encode{}({v})", pascal(n)),
        t if t.signed() => format!("int({v}, {})", t.size()),
        t => format!("uint({v}, {})", t.size()),
    }
}

fn decoder(w: &mut String, a: &AccountType) {
    let p = pascal(&a.name);
    let size = a.size();
    let _ = writeln!(w, "export interface {p} {{");
    for f in &a.fields {
        let _ = writeln!(w, "  {}: {};", camel(&f.name), ts_type(&f.ty));
    }
    let _ = writeln!(w, "}}\n");
    let _ = writeln!(w, "/** The size of {} `{}` in bytes{}. */", article(&a.name), a.name, if a.packed { ", packed" } else { "" });
    let _ = writeln!(w, "export const {}_SIZE = {size};\n", a.name.to_uppercase());
    if !a.discriminator.is_empty() {
        let d = a.discriminator.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        let _ = writeln!(w, "/** The 8 bytes {} `{}` account's data starts with, telling its type. */", article(&a.name), a.name);
        let _ = writeln!(w, "export const {}_DISCRIMINATOR = Uint8Array.of({d});\n", a.name.to_uppercase());
    }
    let _ = writeln!(w, "/** Reads {} `{}` from an account's data. */", article(&a.name), a.name);
    let _ = writeln!(w, "export function decode{p}(data: Uint8Array): {p} {{");
    let _ = writeln!(w, "  if (data.length < {size}) throw new RangeError(`{} {} needs {size} bytes, got ${{data.length}}`);", article(&a.name), a.name);
    if !a.discriminator.is_empty() {
        let d = a.discriminator.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        let _ = writeln!(w, "  if (![{d}].every((b, i) => data[i] === b)) throw new Error(\"not {} {}: wrong discriminator\");", article(&a.name), a.name);
    }
    let _ = writeln!(w, "  return {{");
    for (f, o) in a.fields.iter().zip(a.offsets()) {
        let _ = writeln!(w, "    {}: {},", camel(&f.name), read_expr(&f.ty, &o.to_string(), 0));
    }
    let _ = writeln!(w, "  }};");
    let _ = writeln!(w, "}}\n");
    let _ = writeln!(w, "/** Fetches the account at `address` and reads it as a `{}`; null if there's no account. */", a.name);
    let _ = writeln!(w, "export async function fetch{p}(connection: Connection, address: PublicKey, programId?: PublicKey): Promise<{p} | null> {{");
    let _ = writeln!(w, "  const info = await connection.getAccountInfo(address);");
    let _ = writeln!(w, "  if (!info) return null;");
    let _ = writeln!(w, "  if (programId && !info.owner.equals(programId)) throw new Error(`${{address.toBase58()}} isn't owned by the program`);");
    let _ = writeln!(w, "  return decode{p}(info.data);");
    let _ = writeln!(w, "}}\n");
}

/// The TypeScript client for an IDL. It needs @solana/web3.js (and the
/// `buffer` package it brings).
pub fn typescript(idl: &Idl) -> String {
    let mut o = String::new();
    let w = &mut o;
    let _ = writeln!(w, "// The {} program's client, generated by `rattle client` from its IDL", idl.name);
    let _ = writeln!(w, "// (version {}). Regenerate it rather than edit it.\n", idl.version);
    let _ = writeln!(w, "import {{ type Connection, PublicKey, TransactionInstruction }} from \"@solana/web3.js\";");
    let _ = writeln!(w, "import {{ Buffer }} from \"buffer\";\n");
    w.push_str(
        r#"// Little-endian encoding, as Rattle programs read their data.
function uint(v: number | bigint, size: number): Uint8Array {
  let x = BigInt(v);
  if (x < 0n || x >= 1n << BigInt(8 * size)) throw new RangeError(`${v} doesn't fit in ${size} bytes`);
  const out = new Uint8Array(size);
  for (let i = 0; i < size; i++) {
    out[i] = Number(x & 0xffn);
    x >>= 8n;
  }
  return out;
}

function readUint(data: Uint8Array, at: number, size: number): bigint {
  let x = 0n;
  for (let i = size - 1; i >= 0; i--) x = (x << 8n) | BigInt(data[at + i]);
  return x;
}

// Signed integers: two's complement.
function int(v: number | bigint, size: number): Uint8Array {
  const x = BigInt(v);
  const half = 1n << BigInt(8 * size - 1);
  if (x < -half || x >= half) throw new RangeError(`${v} doesn't fit in ${size} signed bytes`);
  return uint(x < 0n ? x + 2n * half : x, size);
}

function readInt(data: Uint8Array, at: number, size: number): bigint {
  const x = readUint(data, at, size);
  const half = 1n << BigInt(8 * size - 1);
  return x >= half ? x - 2n * half : x;
}

function fixedArray<T>(items: T[], size: number): T[] {
  if (items.length !== size) throw new RangeError(`expected ${size} items, got ${items.length}`);
  return items;
}

function fixed(bytes: Uint8Array, size: number): Uint8Array {
  if (bytes.length !== size) throw new RangeError(`expected ${size} bytes, got ${bytes.length}`);
  return bytes;
}

function concat(parts: Uint8Array[]): Buffer {
  return Buffer.concat(parts.map((p) => Buffer.from(p)));
}

// Borsh's variable-length values: a u32 length or count first; an
// option's 0 (none) or 1 (then the value).
function utf8Bytes(s: string): Uint8Array {
  return new TextEncoder().encode(s);
}

function borshBytes(bytes: Uint8Array): Buffer {
  return concat([uint(bytes.length, 4), bytes]);
}

function borshVec<T>(items: T[], each: (x: T) => Uint8Array): Buffer {
  return concat([uint(items.length, 4), ...items.map(each)]);
}

// A `List<T, N>` in account data: a u32 length, then N slots from
// `first`, the first length of them in use.
function readList<T>(data: Uint8Array, at: number, capacity: number, first: number, size: number, read: (at: number) => T): T[] {
  const length = Number(readUint(data, at, 4));
  if (length > capacity) throw new RangeError(`a list of at most ${capacity} says it holds ${length}`);
  return Array.from({ length }, (_, i) => read(at + first + i * size));
}

function borshOption<T>(v: T | null | undefined, some: (x: T) => Uint8Array): Uint8Array {
  return v === null || v === undefined ? Uint8Array.of(0) : concat([Uint8Array.of(1), some(v)]);
}

"#,
    );
    for l in &idl.layouts {
        layout(w, l, idl);
    }
    for d in &idl.types {
        type_def(w, d, idl);
    }
    let finders = finders(idl);
    for (key, f) in finders.iter().filter(|(k, _)| k.0.is_empty()) {
        finder(w, f, key, idl);
    }
    for (key, f) in finders.iter().filter(|(k, _)| !k.0.is_empty()) {
        finder(w, f, key, idl);
    }
    for ix in &idl.instructions {
        let p = pascal(&ix.name);
        let derived = derivable(ix);
        let _ = writeln!(w, "/** The accounts `{}` takes, in order. */", ix.name);
        let _ = writeln!(w, "export interface {p}Accounts {{");
        for a in &ix.accounts {
            let flags = format!("{}{}{}", if a.writable { "writable" } else { "read-only" }, if a.signer { ", signer" } else { "" }, notes(a));
            match &a.address {
                // Fixed by the program: optional, filled in when left out.
                Some(addr) => {
                    let _ = writeln!(w, "  {}?: PublicKey; // {flags}; must be {addr}", camel(&a.name));
                }
                // A program address the client can derive: optional too.
                None if derived.contains(&a.name) => {
                    let _ = writeln!(w, "  {}?: PublicKey; // {flags}; derived from its seeds when left out", camel(&a.name));
                }
                None => {
                    let _ = writeln!(w, "  {}: PublicKey; // {flags}", camel(&a.name));
                }
            }
        }
        let _ = writeln!(w, "}}\n");
        let _ = writeln!(w, "export interface {p}Args {{");
        for f in &ix.args {
            let _ = writeln!(w, "  {}: {};", camel(&f.name), ts_type(&f.ty));
        }
        let _ = writeln!(w, "}}\n");
        let _ = writeln!(w, "/** Builds a `{}` instruction. */", ix.name);
        let _ = writeln!(w, "export function {}(programId: PublicKey, accounts: {p}Accounts, args: {p}Args): TransactionInstruction {{", camel(&ix.name));
        let mut parts = vec![format!("Uint8Array.of({})", ix.discriminator.iter().map(u8::to_string).collect::<Vec<_>>().join(", "))];
        parts.extend(ix.args.iter().map(|f| encode(&f.ty, &format!("args.{}", camel(&f.name)))));
        let _ = writeln!(w, "  const data = concat([{}]);", parts.join(", "));
        // Each account's key, in an order where seeds come before the
        // addresses derived from them.
        for name in resolution_order(ix, &derived) {
            let a = ix.accounts.iter().find(|a| a.name == name).expect("an account of the instruction");
            let given = format!("accounts.{}", camel(&a.name));
            let value = match (&a.address, &a.seeds) {
                (Some(addr), _) => format!("{given} ?? new PublicKey({})", js_string(addr)),
                (None, Some(seeds)) if derived.contains(&a.name) => {
                    let f = &finders[&finder_key(&ix.name, &a.name, seeds, &finders)];
                    let mut args: Vec<String> = seed_accounts(seeds).iter().map(|s| format!("{}: k{}", camel(s), pascal(s))).collect();
                    args.extend(seed_args(seeds).iter().map(|s| format!("{}: args.{}", camel(s), camel(s))));
                    if args.is_empty() {
                        format!("{given} ?? {f}(programId)[0]")
                    } else {
                        format!("{given} ?? {f}(programId, {{ {} }})[0]", args.join(", "))
                    }
                }
                _ => given,
            };
            let _ = writeln!(w, "  const k{} = {value};", pascal(&a.name));
        }
        let _ = writeln!(w, "  const keys = [");
        for a in &ix.accounts {
            let _ = writeln!(w, "    {{ pubkey: k{}, isWritable: {}, isSigner: {} }},", pascal(&a.name), a.writable, a.signer);
        }
        let _ = writeln!(w, "  ];");
        let _ = writeln!(w, "  return new TransactionInstruction({{ programId, keys, data }});");
        let _ = writeln!(w, "}}\n");
    }
    for a in &idl.accounts {
        decoder(w, a);
    }
    events(w, &idl.events);
    let _ = writeln!(w, "/** The program's error codes: a failed transaction's `Custom(code)`. */");
    let _ = writeln!(w, "export const ERRORS: Record<number, {{ name: string; msg: string }}> = {{");
    for e in &idl.errors {
        let _ = writeln!(w, "  {}: {{ name: {}, msg: {} }},", e.code, js_string(&e.name), js_string(&e.msg));
    }
    // The compiler's newer generated checks, for an IDL written before them.
    let has_accounts = idl.errors.iter().any(|e| (2000..3000).contains(&e.code));
    for (code, name, msg) in GENERATED_ERRORS {
        if has_accounts && !idl.errors.iter().any(|e| e.code == *code) {
            let _ = writeln!(w, "  {code}: {{ name: {}, msg: {} }},", js_string(name), js_string(msg));
        }
    }
    let _ = writeln!(w, "}};\n");
    w.push_str(
        r#"/** The error behind a custom program error code, if the program has it. */
export function errorFor(code: number): { name: string; msg: string } | undefined {
  return ERRORS[code];
}

/**
 * The program error behind a failed transaction, from whatever web3.js
 * threw or returned: a SendTransactionError, a `{ InstructionError: [i,
 * { Custom: n }] }` status, or a message with "custom program error: 0x..".
 * Returns the code and, if the program declares it, its name and message.
 */
export function explainError(e: unknown): { code: number; name?: string; msg?: string } | undefined {
  const seen = new Set<unknown>();
  const find = (v: any): number | undefined => {
    if (v == null || seen.has(v)) return undefined;
    if (typeof v === "string") {
      const m = /custom program error: (0x[0-9a-f]+|\d+)/i.exec(v) ?? /Custom\((\d+)\)/.exec(v);
      return m ? Number(m[1]) : undefined;
    }
    if (typeof v !== "object") return undefined;
    seen.add(v);
    if (typeof v.Custom === "number") return v.Custom;
    for (const key of ["transactionError", "InstructionError", "err", "value", "message", "cause"]) {
      const found = find(v[key]);
      if (found !== undefined) return found;
    }
    if (Array.isArray(v)) for (const x of v) {
      const found = find(x);
      if (found !== undefined) return found;
    }
    return undefined;
  };
  const code = find(e);
  return code === undefined ? undefined : { code, ...ERRORS[code] };
}
"#,
    );
    o
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["idl", "out"], &["ts", "strict", "require-proofs"])?;
    if (o.has("strict") || o.has("require-proofs")) && o.get("idl").is_some() {
        return Err("this policy needs a source build. Omit --idl to use the project's IDL".into());
    }
    let (text, out_path) = if let Some(path) = o.get("idl") {
        let out = match o.get("out") {
            Some(out) => out.into(),
            None => {
                let project = crate::compile::build(&o, true)?;
                project.root.join("target/client").join(format!("{}.ts", project.name))
            }
        };
        let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the IDL {path}: {e}"))?;
        (text, out)
    } else {
        let (project, text) = crate::compile::with_idl(&o, true)?;
        let out = o.get("out").map(Into::into)
            .unwrap_or_else(|| project.root.join("target/client").join(format!("{}.ts", project.name)));
        (text, out)
    };
    let idl = Idl::parse(&text).map_err(|e| format!("the IDL: {e}"))?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&out_path, typescript(&idl)).map_err(|e| format!("can't write {}: {e}", out_path.display()))?;
    let n = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
    println!(
        "wrote {} ({}, {}, {}, {})",
        crate::style::shown(&out_path),
        n(idl.instructions.len(), "instruction"),
        n(idl.accounts.len(), "account type"),
        n(idl.events.len(), "event"),
        n(idl.errors.len(), "error")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_typescript() {
        let ts = typescript(&Idl::parse(rattle_build::idl::SAMPLE).unwrap());
        for want in [
            "export function swapExact(programId: PublicKey, accounts: SwapExactAccounts, args: SwapExactArgs)",
            "concat([Uint8Array.of(2), uint(args.amountIn, 8), Uint8Array.of(args.aToB ? 1 : 0), args.who.toBytes()])",
            "const kUser = accounts.user;",
            "{ pubkey: kUser, isWritable: true, isSigner: true },",
            "export const POOL_SIZE = 64;",
            "k: readUint(data, 48, 16),",
            "bump: Number(readUint(data, 0, 1)),",
            "mint: new PublicKey(data.slice(16, 16 + 32)),",
            "not a Packed: wrong discriminator",
            r#"6: { name: "Slippage", msg: "less out than \"min\"" },"#,
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
        let fixed = rattle_build::idl::SAMPLE.replace(r#"{ "name": "pool", "writable": true }"#, r#"{ "name": "pool", "writable": true, "address": "11111111111111111111111111111111" }"#);
        let ts = typescript(&Idl::parse(&fixed).unwrap());
        for want in [
            "  pool?: PublicKey; // writable; must be 11111111111111111111111111111111",
            r#"const kPool = accounts.pool ?? new PublicKey("11111111111111111111111111111111");"#,
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
    }
}

/// What the IDL says an account's attributes do, for its comment.
fn notes(a: &AccountMeta) -> String {
    let mut out = String::new();
    match (&a.payer, a.init) {
        (Some(p), _) => {
            let _ = write!(out, "; created by the program, paid by {}", camel(p));
            if let Some(n) = a.space {
                let _ = write!(out, " ({n} bytes)");
            }
        }
        (None, true) => out.push_str("; initialized by the instruction (all zeros before)"),
        _ => {}
    }
    for f in &a.has_one {
        let _ = write!(out, "; its {} must be {}'s key", camel(f), camel(f));
    }
    if let Some(r) = &a.realloc {
        match r.space {
            Some(n) => {
                let _ = write!(out, "; resized to {n} bytes, {} paying", camel(&r.payer));
            }
            None => {
                let _ = write!(out, "; resized, {} paying", camel(&r.payer));
            }
        }
    }
    if let Some(d) = &a.close {
        let _ = write!(out, "; closed after the instruction, its lamports to {}", camel(d));
    }
    out
}

/// Event types, their decoders, and `eventsFromLogs`.
fn events(w: &mut String, events: &[Event]) {
    if events.is_empty() {
        return;
    }
    for e in events {
        let p = pascal(&e.name);
        let upper = e.name.to_uppercase();
        let d = e.discriminator.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        let _ = writeln!(w, "/** The `{}` event, as `emit!` logs it. */", e.name);
        let _ = writeln!(w, "export interface {p}Event {{");
        for f in &e.fields {
            let _ = writeln!(w, "  {}: {};", camel(&f.name), ts_type(&f.ty));
        }
        let _ = writeln!(w, "}}\n");
        let _ = writeln!(w, "export const {upper}_EVENT_DISCRIMINATOR = Uint8Array.of({d});\n");
        let _ = writeln!(w, "/** Reads a `{}` event from its logged bytes (discriminator first). */", e.name);
        let _ = writeln!(w, "export function decode{p}Event(data: Uint8Array): {p}Event {{");
        let _ = writeln!(w, "  if (data.length !== {}) throw new RangeError(`a {} event is {} bytes, got ${{data.length}}`);", e.size(), e.name, e.size());
        let _ = writeln!(w, "  if (![{d}].every((b, i) => data[i] === b)) throw new Error(\"not a {} event: wrong discriminator\");", e.name);
        let _ = writeln!(w, "  return {{");
        for (f, o) in e.fields.iter().zip(e.offsets()) {
            let _ = writeln!(w, "    {}: {},", camel(&f.name), read_expr(&f.ty, &o.to_string(), 0));
        }
        let _ = writeln!(w, "  }};");
        let _ = writeln!(w, "}}\n");
    }
    let union: Vec<String> = events.iter().map(|e| format!("{{ name: {}; data: {}Event }}", js_string(&e.name), pascal(&e.name))).collect();
    let _ = writeln!(w, "/** Any of the program's events, by name. */");
    let _ = writeln!(w, "export type ProgramEvent = {};\n", union.join(" | "));
    let _ = writeln!(w, "/** Reads an event from its logged bytes; undefined if no event of the program's starts so. */");
    let _ = writeln!(w, "export function decodeEvent(data: Uint8Array): ProgramEvent | undefined {{");
    for e in events {
        let _ = writeln!(w, "  if ({}_EVENT_DISCRIMINATOR.every((b, i) => data[i] === b)) return {{ name: {}, data: decode{}Event(data) }};", e.name.to_uppercase(), js_string(&e.name), pascal(&e.name));
    }
    let _ = writeln!(w, "  return undefined;");
    let _ = writeln!(w, "}}\n");
    w.push_str(
        r#"/**
 * The program's events in a transaction's logs, in order: each `emit!` is
 * a "Program data: " line of Base64. With `programId`, only the lines
 * logged while that program was running, not programs it called (which
 * may log their own data); without it, any line that decodes.
 */
export function eventsFromLogs(logs: readonly string[], programId?: PublicKey): ProgramEvent[] {
  const id = programId?.toBase58();
  const running: string[] = [];
  const out: ProgramEvent[] = [];
  for (const line of logs) {
    const invoke = /^Program (\S+) invoke \[\d+\]$/.exec(line);
    if (invoke) {
      running.push(invoke[1]);
      continue;
    }
    if (/^Program \S+ (success$|failed)/.test(line)) {
      running.pop();
      continue;
    }
    if (!line.startsWith("Program data: ")) continue;
    if (id !== undefined && running[running.length - 1] !== id) continue;
    const bytes = Buffer.concat(line.slice("Program data: ".length).split(" ").map((s) => Buffer.from(s, "base64")));
    const event = decodeEvent(bytes);
    if (event) out.push(event);
  }
  return out;
}

"#,
    );
}

/// "a" or "an", for a name in the generated comments and messages.
fn article(name: &str) -> &'static str {
    match name.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

type FinderKey = (String, String, Vec<Seed>);

/// The address finders to generate: one per account name and seeds, named
/// `find<Account>Address`; when two instructions give one name different
/// seeds, the later ones are named for the instruction too (the key's first
/// part is then the instruction's name).
fn finders(idl: &Idl) -> std::collections::BTreeMap<FinderKey, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut by_name: std::collections::BTreeMap<String, Vec<Seed>> = std::collections::BTreeMap::new();
    for ix in &idl.instructions {
        for a in &ix.accounts {
            let Some(seeds) = &a.seeds else { continue };
            match by_name.get(&a.name) {
                None => {
                    by_name.insert(a.name.clone(), seeds.clone());
                    out.insert((String::new(), a.name.clone(), seeds.clone()), format!("find{}Address", pascal(&a.name)));
                }
                Some(s) if s == seeds => {}
                Some(_) => {
                    out.insert((ix.name.clone(), a.name.clone(), seeds.clone()), format!("find{}{}Address", pascal(&ix.name), pascal(&a.name)));
                }
            }
        }
    }
    out
}

fn finder_key(ix: &str, name: &str, seeds: &[Seed], finders: &std::collections::BTreeMap<FinderKey, String>) -> FinderKey {
    let shared = (String::new(), name.to_string(), seeds.to_vec());
    if finders.contains_key(&shared) {
        shared
    } else {
        (ix.to_string(), name.to_string(), seeds.to_vec())
    }
}

fn seed_accounts(seeds: &[Seed]) -> Vec<&str> {
    seeds
        .iter()
        .filter_map(|s| match s {
            Seed::Account(a) => Some(a.as_str()),
            _ => None,
        })
        .collect()
}

fn seed_args(seeds: &[Seed]) -> Vec<&str> {
    seeds
        .iter()
        .filter_map(|s| match s {
            Seed::Arg(a) => Some(a.as_str()),
            _ => None,
        })
        .collect()
}

/// The type of instruction argument `name`, from the instruction (of the
/// finder's key, or the first that has the seeds) that declares it.
fn arg_type<'a>(key: &FinderKey, idl: &'a Idl, name: &str) -> &'a Ty {
    idl.instructions
        .iter()
        .filter(|ix| key.0.is_empty() || ix.name == key.0)
        .filter(|ix| ix.accounts.iter().any(|a| a.name == key.1 && a.seeds.as_deref() == Some(&key.2[..])))
        .flat_map(|ix| ix.args.iter())
        .find(|f| f.name == name)
        .map(|f| &f.ty)
        .expect("the IDL checks an argument seed names an argument")
}

fn finder(w: &mut String, f: &str, key: &FinderKey, idl: &Idl) {
    let (name, seeds) = (&key.1, &key.2);
    let shown: Vec<String> = seeds
        .iter()
        .map(|s| match s {
            Seed::Const(c) => js_string(c),
            Seed::Account(a) => a.clone(),
            Seed::Arg(a) => format!("args.{a}"),
        })
        .collect();
    let _ = writeln!(w, "/** `{name}`'s address, the program's for the seeds ({}), and its bump. */", shown.join(", "));
    let mut fields: Vec<String> = seed_accounts(seeds).iter().map(|a| format!("{}: PublicKey", camel(a))).collect();
    fields.extend(seed_args(seeds).iter().map(|a| format!("{}: {}", camel(a), ts_type(arg_type(key, idl, a)))));
    if fields.is_empty() {
        let _ = writeln!(w, "export function {f}(programId: PublicKey): [PublicKey, number] {{");
    } else {
        let _ = writeln!(w, "export function {f}(programId: PublicKey, seeds: {{ {} }}): [PublicKey, number] {{", fields.join("; "));
    }
    let parts: Vec<String> = seeds
        .iter()
        .map(|s| match s {
            Seed::Const(c) => format!("new TextEncoder().encode({})", js_string(c)),
            Seed::Account(a) => format!("seeds.{}.toBytes()", camel(a)),
            Seed::Arg(a) => seed_bytes(arg_type(key, idl, a), &format!("seeds.{}", camel(a))),
        })
        .collect();
    let _ = writeln!(w, "  return PublicKey.findProgramAddressSync([{}], programId);", parts.join(", "));
    let _ = writeln!(w, "}}\n");
}

/// A seed from an argument: its bytes as encoded, except that bytes and
/// strings go without their length, as the program hashes them.
fn seed_bytes(ty: &Ty, v: &str) -> String {
    match ty {
        Ty::VarBytes => v.to_string(),
        Ty::Str => format!("utf8Bytes({v})"),
        t => encode(t, v),
    }
}

/// A struct argument's interface and encoder: its fields in order, packed.
fn type_def(w: &mut String, d: &TypeDef, idl: &Idl) {
    let p = pascal(&d.name);
    // An account type of the same name already has the interface.
    if !idl.accounts.iter().any(|a| pascal(&a.name) == p) {
        let _ = writeln!(w, "export interface {p} {{");
        for f in &d.fields {
            let _ = writeln!(w, "  {}: {};", camel(&f.name), ts_type(&f.ty));
        }
        let _ = writeln!(w, "}}\n");
    }
    let _ = writeln!(w, "/** {} `{}` as an instruction argument: its fields in order, packed (Borsh). */", capital(article(&d.name)), d.name);
    let _ = writeln!(w, "export function encode{p}(v: {p}): Buffer {{");
    let parts: Vec<String> = d.fields.iter().map(|f| encode(&f.ty, &format!("v.{}", camel(&f.name)))).collect();
    let _ = writeln!(w, "  return concat([{}]);", parts.join(", "));
    let _ = writeln!(w, "}}\n");
}

/// A held struct's interface (unless an account type or an argument struct
/// of the name has it) and its reader.
fn layout(w: &mut String, l: &Layout, idl: &Idl) {
    let p = held_name(&l.name);
    if !idl.accounts.iter().any(|a| pascal(&a.name) == p) && !idl.types.iter().any(|d| pascal(&d.name) == p) {
        let _ = writeln!(w, "export interface {p} {{");
        for f in &l.fields {
            let _ = writeln!(w, "  {}: {};", camel(&f.name), ts_type(&f.ty));
        }
        let _ = writeln!(w, "}}\n");
    }
    let _ = writeln!(w, "/** Reads {} `{}` held in account data at `at` ({} bytes). */", article(&l.name), l.name, l.size);
    let _ = writeln!(w, "function read{p}(data: Uint8Array, at: number): {p} {{");
    let _ = writeln!(w, "  return {{");
    for (f, o) in l.fields.iter().zip(&l.offsets) {
        let _ = writeln!(w, "    {}: {},", camel(&f.name), read_expr(&f.ty, &format!("at + {o}"), 0));
    }
    let _ = writeln!(w, "  }};");
    let _ = writeln!(w, "}}\n");
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The instruction's seeded accounts whose seeds all resolve from its other
/// accounts (directly, or through other derivable ones).
fn derivable(ix: &Instruction) -> Vec<String> {
    let mut known: Vec<String> = ix.accounts.iter().filter(|a| a.seeds.is_none()).map(|a| a.name.clone()).collect();
    let mut out = Vec::new();
    loop {
        let next = ix.accounts.iter().find(|a| {
            !known.contains(&a.name) && a.address.is_none() && a.seeds.as_ref().is_some_and(|s| seed_accounts(s).iter().all(|n| known.iter().any(|k| k == n)))
        });
        match next {
            Some(a) => {
                known.push(a.name.clone());
                out.push(a.name.clone());
            }
            None => return out,
        }
    }
}

/// Every account's name, in an order where a derived address comes after
/// the accounts its seeds name.
fn resolution_order(ix: &Instruction, derived: &[String]) -> Vec<String> {
    let mut order: Vec<String> = ix.accounts.iter().filter(|a| !derived.contains(&a.name)).map(|a| a.name.clone()).collect();
    order.extend(derived.iter().cloned());
    order
}

#[cfg(test)]
mod v3_tests {
    use super::*;

    #[test]
    fn notes_attributes_decodes_events_and_knows_the_new_errors() {
        let idl = Idl::parse(&rattle_build::idl::V3_SAMPLE.replace(r#""errors": []"#, r#""errors": [{ "code": 2000, "name": "NotEnoughAccounts" }]"#)).unwrap();
        let ts = typescript(&idl);
        for want in [
            "vault?: PublicKey; // writable; created by the program, paid by payer (72 bytes); derived from its seeds when left out",
            "vault: PublicKey; // writable; its authority must be authority's key; closed after the instruction, its lamports to authority",
            "vault: PublicKey; // writable; resized to 200 bytes, payer paying",
            "export interface OpenedEvent {",
            "export function decodeOpenedEvent(data: Uint8Array): OpenedEvent {",
            "if (data.length !== 53)",
            "vault: new PublicKey(data.slice(8, 8 + 32)),",
            "amount: readUint(data, 40, 8),",
            "flag: data[48] !== 0,",
            "tag: data.slice(49, 49 + 4),",
            r#"export type ProgramEvent = { name: "Opened"; data: OpenedEvent };"#,
            "export function eventsFromLogs(logs: readonly string[], programId?: PublicKey): ProgramEvent[]",
            r#"2015: { name: "AccountInUse","#,
            r#"2019: { name: "ReallocTooLarge","#,
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
    }
}

#[cfg(test)]
mod type_tests {
    use super::*;

    #[test]
    fn encodes_and_reads_signed_integers_and_arrays() {
        let idl = Idl::parse(r#"{ "name": "s", "instructions": [{ "name": "mv", "discriminator": 3, "args": [{ "name": "delta", "type": "i64" }, { "name": "small", "type": "i8" }] }],
          "accounts": [{ "name": "A", "fields": [{ "name": "x", "type": "i16" }, { "name": "ws", "type": { "array": ["u64", 3] } }] }] }"#).unwrap();
        let ts = typescript(&idl);
        for want in [
            "  delta: bigint;",
            "  small: number;",
            "int(args.delta, 8), int(args.small, 1)",
            "  ws: bigint[];",
            "x: Number(readInt(data, 0, 2)),",
            "ws: Array.from({ length: 3 }, (_, i0) => readUint(data, 8 + i0 * 8, 8)),",
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
    }
}

#[cfg(test)]
mod seed_tests {
    use super::*;

    const IDL: &str = r#"{
      "name": "v", "version": "0.1.0",
      "instructions": [
        { "name": "create", "discriminator": [0], "args": [], "accounts": [
          { "name": "admin", "signer": true, "writable": true },
          { "name": "pool", "writable": true, "seeds": [{ "const": "pool" }, { "account": "mint_a" }, { "account": "mint_b" }] },
          { "name": "authority", "seeds": [{ "const": "authority" }, { "account": "pool" }] },
          { "name": "mint_a" }, { "name": "mint_b" },
          { "name": "config", "seeds": [{ "const": "config" }] } ] },
        { "name": "other", "discriminator": [1], "args": [{ "name": "id", "type": "u64" }], "accounts": [
          { "name": "config", "seeds": [{ "const": "settings" }] },
          { "name": "maker" },
          { "name": "escrow", "seeds": [{ "const": "escrow" }, { "account": "maker" }, { "arg": "id" }] } ] }
      ],
      "accounts": [], "errors": []
    }"#;

    #[test]
    fn derives_seeded_accounts_in_dependency_order() {
        let idl = Idl::parse(IDL).unwrap();
        let ts = typescript(&idl);
        assert!(ts.contains("export function findPoolAddress(programId: PublicKey, seeds: { mintA: PublicKey; mintB: PublicKey }): [PublicKey, number]"), "{ts}");
        assert!(ts.contains("export function findConfigAddress(programId: PublicKey): [PublicKey, number]"), "{ts}");
        // The same name with other seeds gets the instruction's name.
        assert!(ts.contains("export function findOtherConfigAddress(programId: PublicKey)"), "{ts}");
        assert!(ts.contains("new TextEncoder().encode(\"settings\")"), "{ts}");
        // The pool before the authority, whose seeds name it.
        let pool = ts.find("const kPool = accounts.pool ?? findPoolAddress(programId, { mintA: kMintA, mintB: kMintB })[0];").unwrap();
        let authority = ts.find("const kAuthority = accounts.authority ?? findAuthorityAddress(programId, { pool: kPool })[0];").unwrap();
        assert!(pool < authority);
        assert!(ts.contains("pool?: PublicKey; // writable; derived from its seeds when left out"));
        // An argument seed: its little-endian bytes, from the builder's args.
        assert!(ts.contains("export function findEscrowAddress(programId: PublicKey, seeds: { maker: PublicKey; id: bigint }): [PublicKey, number]"), "{ts}");
        assert!(ts.contains("uint(seeds.id, 8)"), "{ts}");
        assert!(ts.contains("const kEscrow = accounts.escrow ?? findEscrowAddress(programId, { maker: kMaker, id: args.id })[0];"), "{ts}");
    }

    #[test]
    fn refuses_seeds_naming_a_missing_account() {
        let bad = IDL.replace(r#"{ "account": "mint_b" }"#, r#"{ "account": "nobody" }"#);
        let err = Idl::parse(&bad).unwrap_err();
        assert!(err.contains("nobody"), "{err}");
        let bad = IDL.replace(r#"{ "arg": "id" }"#, r#"{ "arg": "nope" }"#);
        assert!(Idl::parse(&bad).unwrap_err().contains("nope"));
    }
    /// The Borsh argument types: what the compiler's IDL writes for them.
    const ARGS: &str = r#"{ "idl": "rattle/0.1", "name": "args",
      "instructions": [{ "name": "go", "discriminator": 7,
        "accounts": [{ "name": "spot", "signer": false, "writable": false, "seeds": [{ "const": "spot" }, { "arg": "label" }, { "arg": "blob" }] }],
        "args": [{ "name": "label", "type": "string" }, { "name": "blob", "type": "bytes" },
                 { "name": "maybe", "type": { "option": { "defined": "Params" } } },
                 { "name": "legs", "type": { "vec": { "defined": "Leg" } } },
                 { "name": "nested", "type": { "vec": { "option": "u64" } } },
                 { "name": "id", "type": { "bytes": 4 } }] }],
      "types": [{ "name": "Params", "fields": [{ "name": "fee", "type": "u16" }, { "name": "owner", "type": "pubkey" }] },
                { "name": "Leg", "fields": [{ "name": "price", "type": "u64" }, { "name": "side", "type": "bool" }] }] }"#;

    #[test]
    fn encodes_borsh_arguments() {
        let idl = Idl::parse(ARGS).unwrap();
        let ts = typescript(&idl);
        for want in [
            "export interface Params {\n  fee: number;\n  owner: PublicKey;\n}",
            "export function encodeParams(v: Params): Buffer {\n  return concat([uint(v.fee, 2), v.owner.toBytes()]);",
            "export function encodeLeg(v: Leg): Buffer {\n  return concat([uint(v.price, 8), Uint8Array.of(v.side ? 1 : 0)]);",
            "  label: string;\n  blob: Uint8Array;\n  maybe: Params | null;\n  legs: Leg[];\n  nested: (bigint | null)[];\n  id: Uint8Array;",
            "borshBytes(utf8Bytes(args.label)), borshBytes(args.blob), borshOption(args.maybe, (x) => encodeParams(x)), borshVec(args.legs, (x) => encodeLeg(x)), borshVec(args.nested, (x) => borshOption(x, (x) => uint(x, 8))), fixed(args.id, 4)",
            // Seeds hash a string's or bytes' contents, without the length.
            "[new TextEncoder().encode(\"spot\"), utf8Bytes(seeds.label), seeds.blob]",
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
    }

    #[test]
    fn refuses_what_borsh_arguments_cant_be() {
        let missing = ARGS.replace(r#"{ "vec": { "defined": "Leg" } }"#, r#"{ "vec": { "defined": "Nope" } }"#);
        assert!(Idl::parse(&missing).unwrap_err().contains("Nope"));
        let itself = ARGS.replace(r#"{ "name": "side", "type": "bool" }"#, r#"{ "name": "next", "type": { "option": { "defined": "Leg" } } }"#);
        assert!(Idl::parse(&itself).unwrap_err().contains("contains itself"));
        // An account's data has a fixed layout: no strings there.
        let account = ARGS.replace(r#""types": ["#, r#""accounts": [{ "name": "Note", "fields": [{ "name": "text", "type": "string" }] }], "types": ["#);
        assert!(Idl::parse(&account).unwrap_err().contains("only an instruction argument"), "{:?}", Idl::parse(&account).err());
        // Anchor's spelling of `defined` reads too.
        let anchor = ARGS.replace(r#"{ "defined": "Leg" }"#, r#"{ "defined": { "name": "Leg" } }"#);
        assert!(Idl::parse(&anchor).is_ok());
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;

    /// The compiler's IDL of a program whose account holds structs in place
    /// and `List`s (its own test's `Book`), read and turned into readers.
    const BOOK: &str = r#"
mod m {
    #[repr(C)]
    pub struct Inner { pub a: u64 }
}
#[repr(C)]
struct Order { price: u64, size: u32, bid: bool }
#[repr(C, packed)]
struct Leg { a: u64, b: bool }
#[repr(C)]
struct Book { tag: u8, orders: List<Order, 3>, legs: List<Leg, 2>, best: Order, pair: [Leg; 2], admins: [Pubkey; 2], xs: List<u64, 2>, ins: List<m::Inner, 1> }
#[accounts]
struct Use { #[writable] book: Account<Book> }
#[instruction(0)]
fn f(a: &Use) -> u64 { a.book.orders.push_zeroed().price = 1; a.book.ins.push_zeroed().a = 2; 0 }
"#;

    #[test]
    fn reads_lists_and_structs_held_in_place() {
        let text = rattle_build::rattlec::idl_files("p.rt", BOOK, &mut |_| None, "p").unwrap();
        let idl = Idl::parse(&text).unwrap();
        let book = &idl.accounts[0];
        // The sizes worked out from the types agree with the stated offsets.
        let sizes: Vec<usize> = book.fields.iter().map(|f| f.ty.size()).collect();
        let offsets = book.offsets();
        for i in 0..sizes.len() - 1 {
            assert!(offsets[i] + sizes[i] <= offsets[i + 1], "{} overlaps the next", book.fields[i].name);
        }
        assert_eq!(&sizes[1..3], &[56, 24]);
        assert_eq!(book.size(), 8 + 232);
        let ts = typescript(&idl);
        for want in [
            "export interface Order {",
            "export interface MInner {",
            "  orders: Order[];",
            "  best: Order;",
            "  pair: Leg[];",
            "  ins: MInner[];",
            "orders: readList(data, 16, 3, 8, 16, (o0) => readOrder(data, o0)),",
            "legs: readList(data, 72, 2, 4, 9, (o0) => readLeg(data, o0)),",
            "best: readOrder(data, 96),",
            "pair: Array.from({ length: 2 }, (_, i0) => readLeg(data, 112 + i0 * 9)),",
            "xs: readList(data, 200, 2, 8, 8, (o0) => readUint(data, o0, 8)),",
            "ins: readList(data, 224, 1, 8, 8, (o0) => readMInner(data, o0)),",
            "function readOrder(data: Uint8Array, at: number): Order {",
            "    size: Number(readUint(data, at + 8, 4)),",
            "    bid: data[at + 12] !== 0,",
            "    b: data[at + 8] !== 0,",
        ] {
            assert!(ts.contains(want), "missing {want}\n{ts}");
        }
    }

    #[test]
    fn refuses_what_held_structs_cant_be() {
        let refused = |idl: &str, why: &str| {
            let e = Idl::parse(idl).unwrap_err();
            assert!(e.contains(why), "{e}");
        };
        let account = |field: &str, layouts: &str| format!(r#"{{ "name": "p", "accounts": [{{ "name": "A", "fields": [{{ "name": "x", "type": {field} }}] }}], "layouts": [{layouts}] }}"#);
        refused(&account(r#"{ "defined": "Nope" }"#, ""), "`layouts` doesn't list");
        refused(&account(r#"{ "list": ["u8", 0] }"#, ""), "capacity from 1");
        let me = r#"{ "name": "S", "size": 8, "align": 8, "fields": [{ "name": "s", "type": { "defined": "S" }, "offset": 0 }] }"#;
        refused(&account(r#"{ "defined": "S" }"#, me), "holds itself");
        let past = r#"{ "name": "S", "size": 4, "align": 4, "fields": [{ "name": "a", "type": "u64", "offset": 0 }] }"#;
        refused(&account(r#"{ "defined": "S" }"#, past), "runs past its size");
        refused(r#"{ "name": "p", "instructions": [{ "name": "f", "discriminator": 0, "args": [{ "name": "l", "type": { "list": ["u8", 2] } }] }] }"#, "only be in account data");
        let two = r#"{ "name": "m::S", "size": 1, "align": 1, "fields": [] }, { "name": "m_S", "size": 1, "align": 1, "fields": [] }"#;
        refused(&account(r#""u8""#, two), "one name in a client");
    }
}

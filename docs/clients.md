# Clients and the IDL

A program's IDL describes its interface: instructions, their accounts and
arguments, its account types and its errors. The compiler writes it from
the program's declarations, to `target/idl/<name>.json` (`rattle idl`
prints it); a program that parses its input by hand keeps an `idl.json`,
which `rattle build` checks and copies there. `rattle client` turns it into
a TypeScript client.

The `idl`, `client`, `test --ts` and `bench` commands use the interface
from the current build. They fail if the program has no instructions and
no project `idl.json`, even when an older interface remains in `target/idl`.
`rattle client --strict` requires a source build. An explicit `--idl` file
contains no evidence about source warnings.

```console
rattle client                      # target/client/<name>.ts
rattle client --idl x.json --out src/x.ts
rattle idl --format anchor > anchor-idl.json
```

`rattle idl --format anchor` gives the IDL in Anchor's format (spec
0.1.0), from the compiler, with the program's address from its keypair:
for Codama, Anchor's TypeScript client, and the tools built on them.

## The client

For `@solana/web3.js` (1.x). For each instruction, a function returning a
`TransactionInstruction`, with typed accounts and arguments:

```ts
import { increment, fetchCounter, explainError } from "./target/client/my-counter.ts";

const ix = increment(programId, { counter, authority: wallet.publicKey }, { amount: 5n });
const c = await fetchCounter(connection, counter, programId); // null if there's no account
console.log(c?.count);

try {
  await sendAndConfirmTransaction(connection, new Transaction().add(ix), [wallet]);
} catch (e) {
  console.log(explainError(e)); // { code: 6000, name: "NotTheAuthority", msg: ... }
}
```

For every account type there's `decodeX(data)` and `fetchX(connection,
address, programId?)`; with `programId`, an account owned by another program
is refused. `explainError` finds the program's error code in whatever
web3.js threw (a `SendTransactionError`, an `InstructionError` status, or a
message) and adds the name the program gave it: from its `#[error]` enum, or
one of the generated checks' codes (`MissingSignature`, `WrongOwner`, ...).
`errorFor(code)` looks one up directly; each error's `msg` is the doc
comment on its `#[error]` variant (or what a generated check means).

For every declared program address there's `find<Account>Address(programId,
seeds)`, returning the address and its bump, and an instruction leaves
such an account optional: left out, it's derived from the IDL's seeds
(after any seeded account its own seeds name):

```ts
const [vault] = findVaultAddress(programId, { owner: wallet.publicKey });
const ix = withdraw(programId, { owner: wallet.publicKey }, { lamports: 1_000_000n }); // vault filled in
```

Events (`#[event]` structs a program logs with `emit!`) come back from a
transaction's logs, typed:

```ts
const tx = await connection.getTransaction(signature, { maxSupportedTransactionVersion: 0 });
for (const e of eventsFromLogs(tx!.meta!.logMessages!, programId)) {
  if (e.name === "Incremented") console.log(e.data.count);
}
```

Each `emit!` is a `Program data: ` log line of Base64. `eventsFromLogs`
follows the `invoke`/`success` lines, so with `programId` it keeps only
the lines logged while that program was running, not by programs it
called. There's also `decodeEvent(bytes)` and, per event,
`decode<Event>Event(bytes)` and its `<EVENT>_EVENT_DISCRIMINATOR`. Logs
can be truncated (at 10 KB), so an indexer that must not miss an event
should also read the accounts.

`u8`–`u32` and `i8`–`i32` are `number`s, the wider integers `bigint`s,
`pubkey` is a `PublicKey`, `bool` a `boolean`, bytes a `Uint8Array`, and
an array a JS array of its element's type. Instruction arguments can also
be a `string`, variable-length bytes (`Uint8Array`), an `Option<T>` (`T |
null`), a `Vec<T>` (a JS array) and a struct (an object of its fields; the
client exports its interface and `encode<Struct>(value)`), encoded as Borsh
encodes them, which is how the program decodes them. Encoding refuses
values that don't fit rather than truncating them. Names become camelCase.

## The IDL format

```json
{
  "name": "my-counter",
  "version": "0.1.0",
  "instructions": [
    {
      "name": "increment",
      "discriminator": [1],
      "accounts": [
        { "name": "counter", "writable": true, "data": "Counter", "hasOne": ["authority"] },
        { "name": "authority", "signer": true }
      ],
      "args": [{ "name": "amount", "type": "u64" }]
    }
  ],
  "accounts": [
    { "name": "Counter", "layout": "c",
      "fields": [{ "name": "authority", "type": "pubkey" }, { "name": "count", "type": "u64" }] }
  ],
  "events": [
    { "name": "Incremented", "discriminator": [/* 8 bytes */],
      "fields": [{ "name": "counter", "type": "pubkey" }, { "name": "count", "type": "u64" }] }
  ],
  "errors": [{ "code": 6000, "name": "NotTheAuthority", "msg": "Only the counter's authority may add to it." }]
}
```

* **Instruction data** is the discriminator's bytes, then each argument in
  order as Borsh encodes it: integers little-endian, with no padding; bytes,
  strings and vecs after a u32 length or count; an option as 0, or 1 and
  the value; a struct as its fields in order. The program refuses (code
  101) data that is too short, too long or malformed. Discriminators must tell
  instructions apart (none may be a prefix of another).
* **Accounts** are listed in the order the program reads them; `writable`
  and `signer` default to false. What the compiler checks or does to an
  account is noted, and the generated client says so in each account's
  comment: `init` (made the type, from zeros), `payer` and `space` (created
  by the program, paid by that account), `close` (closed afterwards, its
  lamports to that account), `hasOne` (fields holding those accounts'
  keys), `realloc` (`{ payer, space, zero }`).
* **Types**: `u8`–`u128`, `i8`–`i128`, `bool`, `pubkey`,
  `{ "bytes": N }` and `{ "array": [T, N] }`; for instruction arguments
  also `"bytes"` (`&[u8]`, `Vec<u8>`), `"string"` (`&str`),
  `{ "option": T }`, `{ "vec": T }` and `{ "defined": "Name" }`, a struct
  that the IDL's `types` lists (`{ "name", "fields" }`). A seed from a
  bytes or string argument is its contents, without the length.
* **Account types**: an optional `discriminator` (bytes at the start), then
  the fields. `"layout": "c"` (the default) matches a `#[repr(C)]` struct in
  Rattle: each integer aligned to its size, at most 8; `pubkey`, bytes and
  `bool` aligned to 1; the size rounded up to the largest alignment.
  `"packed"` matches `#[repr(C, packed)]`.
* **Held structs and lists** (account data only, from the compiler):
  `{ "defined": "Name" }` is a struct held in place, which the IDL's
  `layouts` lists with its `size`, `align` and fields' offsets (a struct
  from a module by its path, `m::Inner`, which the client calls `MInner`);
  `{ "list": [T, N] }` is a `List<T, N>`, a u32 length, then N slots
  from offset 4 (8 when `T` aligns to 8). The client reads a held struct
  as an object, and a list as an array of the slots in use; a stored
  length past N is refused with a `RangeError` rather than read past the
  list. `clients/held` checks them against a program in Solana's VM.
* **Events**: an 8-byte discriminator, then the fields packed in order,
  little-endian, with no padding.
* **Errors**: the codes a program returns, as a failed transaction's
  `Custom(code)`. A client generated from an older IDL still knows the
  checks compiler 0.3.0 added (2015–2019).

## Where the IDL comes from

* **From the compiler**, when the program declares its instructions
  (`#[accounts]` and `#[instruction(N)]`; see [Accounts](accounts.md)).
  `rattle build` writes it, and a project's idl.json, if any, is not used.
  This IDL (`"idl": "rattle/0.1"`, described in rattlec's docs/IDL.md)
  states each account type's size and field offsets, gives the
  discriminator as a number, and says what is checked on each account. An
  account whose address it fixes (`#[address(..)]`, such as the system
  program) is optional in the client, which fills it in.
* **By hand**, in idl.json, for programs that parse their input
  themselves, in the format above. Keep it in step with the program; the
  project's tests are where a mismatch shows.

`rattle client` reads both. See [Framework and compiler](framework-vs-compiler.md).

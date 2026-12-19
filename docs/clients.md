# Clients and the IDL

A project's `idl.json` describes its interface: instructions, their
accounts and arguments, its account types and its error codes.
`rattle build` checks it and copies it to `target/idl/<name>.json`;
`rattle client` turns it into a TypeScript client.

```console
rattle client                      # target/client/<name>.ts
rattle client --idl x.json --out src/x.ts
```

## The client

For `@solana/web3.js` (1.x). For each instruction, a function returning a
`TransactionInstruction`, with typed accounts and arguments:

```ts
import { increment, decodeCounter, errorFor } from "./target/client/my-counter.ts";

const ix = increment(programId, { counter, authority: wallet.publicKey }, { amount: 5n });
const c = decodeCounter((await connection.getAccountInfo(counter))!.data);
console.log(c.count, c.authority.toBase58());
errorFor(5);  // { name: "WrongAuthority", msg: "only the counter's authority may add to it" }
```

`u8`–`u32` are `number`s, `u64` and `u128` are `bigint`s, `pubkey` is a
`PublicKey`, `bool` a `boolean`, bytes a `Uint8Array`. Encoding refuses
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
        { "name": "counter", "writable": true },
        { "name": "authority", "signer": true }
      ],
      "args": [{ "name": "amount", "type": "u64" }]
    }
  ],
  "accounts": [
    { "name": "Counter", "layout": "c",
      "fields": [{ "name": "authority", "type": "pubkey" }, { "name": "count", "type": "u64" }] }
  ],
  "errors": [{ "code": 5, "name": "WrongAuthority", "msg": "only the counter's authority may add to it" }]
}
```

* **Instruction data** is the discriminator's bytes, then each argument in
  order, little-endian, with no padding. Discriminators must tell
  instructions apart (none may be a prefix of another).
* **Accounts** are listed in the order the program reads them; `writable`
  and `signer` default to false.
* **Types**: `u8`, `u16`, `u32`, `u64`, `u128`, `bool`, `pubkey`, and
  `{ "bytes": N }`.
* **Account types**: an optional `discriminator` (bytes at the start), then
  the fields. `"layout": "c"` (the default) matches a `#[repr(C)]` struct in
  Rattle: each integer aligned to its size, at most 8; `pubkey`, bytes and
  `bool` aligned to 1; the size rounded up to the largest alignment.
  `"packed"` matches `#[repr(C, packed)]`.
* **Errors**: the codes a program returns, as a failed transaction's
  `Custom(code)`.

Today the IDL is written by hand next to the program, and kept in step with
it by the project's tests. The compiler is gaining declarations from which
it will write the IDL itself; when it does, `rattle build` will use that
and this format will follow it. See [Framework and compiler](framework-vs-compiler.md).

// Every kind of instruction argument, encoded by the generated client and
// decoded by the program in litesvm: the program logs what it read, and
// the logs must be what rattlec's own tests expect from the same values,
// encoded there by the `borsh` crate. `everything`'s bytes must also be
// exactly that test's (everything.hex).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { PublicKey, TransactionInstruction } from "@solana/web3.js";
import { everything, keys, options, structs, vecs } from "./client.ts";
import { funded, send, setup } from "./harness.ts";

const k = (n: number) => new PublicKey(new Uint8Array(32).fill(n));
const params = { fee: 30, amount: 1n << 40n, open: true, tag: Uint8Array.of(7, 8, 9) };

function logged(r: ReturnType<typeof send>): string[] {
  assert.ok(r.ok, r.ok ? "" : `${r.message}\n${r.logs.join("\n")}`);
  return r.logs.filter((l) => l.startsWith("Program log: ")).map((l) => l.slice("Program log: ".length));
}

test("pubkey, [u8; N], bytes and string", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const owner = new Uint8Array(32);
  owner[0] = 9;
  owner[31] = 200;
  const ix = keys(programId, {}, { owner: new PublicKey(owner), seed: Uint8Array.of(1, 2, 3, 4), memo: Uint8Array.of(104, 105), name: "héllo" });
  assert.deepEqual(logged(send(svm, ix, [payer])), ["0x9, 0xc8, 0x4, 0x2, 0x6", "héllo", "hi"]);
});

test("options, some and none", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const some = options(programId, {}, { x: 5n, k: k(3), s: "ann", b: true });
  assert.deepEqual(logged(send(svm, some, [payer])), ["0x5, 0x1, 0x1, 0x1, 0x0", "0x3, 0x20, 0x0, 0x0, 0x0", "ann"]);
  const none = options(programId, {}, { x: null, k: null, s: null, b: null });
  assert.deepEqual(logged(send(svm, none, [payer])), ["0x4d, 0x0, 0x0, 0x0, 0x0", "no name"]);
});

test("struct arguments, and an optional one", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const maybe = { fee: 5, amount: 6n, open: false, tag: new Uint8Array(3) };
  const ix = structs(programId, {}, { p: params, pair: { a: 11, b: 12 }, maybe });
  assert.deepEqual(logged(send(svm, ix, [payer])), ["0x1e, 0x10000000000, 0x1, 0x9, 0x18", "0xb, 0xc, 0x0, 0x0, 0x0", "0x5, 0x6, 0x0, 0x0, 0x0"]);
});

test("vectors of integers, packed structs, keys, bools and bytes", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const legs = [{ price: 10n, side: true }, { price: 20n, side: false }, { price: 5n, side: true }];
  const ix = vecs(programId, {}, { xs: [1n, 2n, 3n], legs, keys: [k(4), k(6)], flags: [true, false], raw: new Uint8Array(300).fill(1), last: -2 });
  assert.deepEqual(logged(send(svm, ix, [payer])), ["0x3, 0x6, 0x3, 0xf, 0x2", "0x6, 0x2, 0x12c, 0xfffffffffffffffe, 0x0"]);
  const empty = vecs(programId, {}, { xs: [], legs: [], keys: [], flags: [], raw: new Uint8Array(0), last: 0 });
  assert.deepEqual(logged(send(svm, empty, [payer])), ["0x0, 0x0, 0x0, 0x0, 0x0"]);
});

test("everything: the borsh crate's bytes exactly, and the program reads them", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const legs = [{ price: 10n, side: true }, { price: 20n, side: false }];
  const args = { owner: k(1), seed: Uint8Array.of(1, 2, 3, 4), memo: Uint8Array.of(104, 105), name: "héllo", x: 5n, p: params, legs, keys: [k(4)], flag: null };
  const ix = everything(programId, {}, args);
  const hex = readFileSync(new URL("./everything.hex", import.meta.url), "utf8").trim();
  assert.equal(Buffer.from(ix.data).toString("hex"), hex);
  assert.deepEqual(logged(send(svm, ix, [payer])), ["0x1, 0x4, 0x2, 0x6, 0x5", "0x1e, 0x10000000000, 0x1, 0x2, 0x14", "0x4, 0x1, 0x9, 0x0, 0x0", "héllo"]);
  // One byte more, or one less, and the program refuses the data.
  for (const data of [Buffer.concat([ix.data, Uint8Array.of(0)]), ix.data.subarray(0, ix.data.length - 1)]) {
    const r = send(svm, new TransactionInstruction({ programId, keys: [], data }), [payer]);
    assert.equal(r.ok, false);
    assert.equal(!r.ok && r.code, 101);
  }
});

test("the client refuses values that don't fit before sending", () => {
  const { programId } = setup();
  assert.throws(() => keys(programId, {}, { owner: k(1), seed: Uint8Array.of(1, 2, 3), memo: new Uint8Array(0), name: "" }), /expected 4 bytes/);
  assert.throws(() => structs(programId, {}, { p: { ...params, fee: 70000 }, pair: { a: 1, b: 2 }, maybe: null }), /doesn't fit/);
});

// Account data holding structs in place and `List`s, written by the
// program in litesvm and read back by the generated client's decoder.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { BOOK_DISCRIMINATOR, BOOK_SIZE, cancel, decodeBook, leg, place } from "./client.ts";
import { account, funded, send, setAccount, setup } from "./harness.ts";

function book() {
  const { svm, programId } = setup();
  const user = funded(svm);
  const key = Keypair.generate().publicKey;
  const data = new Uint8Array(BOOK_SIZE);
  data.set(BOOK_DISCRIMINATOR);
  setAccount(svm, key, { lamports: 1_000_000_000n, owner: programId, data });
  const run = (ix: Parameters<typeof send>[1]) => {
    const r = send(svm, ix, [user]);
    assert.ok(r.ok, r.ok ? "" : `${r.message}\n${r.logs.join("\n")}`);
  };
  return { svm, programId, user, key, run, read: () => decodeBook(account(svm, key)!.data) };
}

test("lists of structs and of keys, and an array of structs", () => {
  const { programId, user, key, run, read } = book();
  const accounts = { user: user.publicKey, book: key };
  for (const [price, size] of [[10n, 1], [30n, 2], [20n, 3]] as const) run(place(programId, accounts, { price, size }));
  let b = read();
  assert.deepEqual(b.orders, [
    { price: 10n, size: 1, side: true },
    { price: 30n, size: 2, side: true },
    { price: 20n, size: 3, side: true },
  ]);
  assert.equal(b.makers.length, 1);
  assert.ok(b.makers[0].equals(user.publicKey));
  assert.deepEqual(b.best.map((o) => o.price), [30n, 10n]);
  assert.deepEqual(b.xs, [10n, 30n, 20n]);
  run(cancel(programId, accounts, { i: 0n }));
  b = read();
  assert.deepEqual(b.orders.map((o) => o.price), [20n, 30n]);
});

test("a list of packed structs, a struct from a module and a list of them", () => {
  const { programId, user, key, run, read } = book();
  const accounts = { user: user.publicKey, book: key };
  run(leg(programId, accounts, { x: 7n, b: true }));
  run(leg(programId, accounts, { x: 1n << 40n, b: false }));
  const b = read();
  assert.deepEqual(b.legs, [{ a: 7n, b: true }, { a: 1n << 40n, b: false }]);
  assert.deepEqual(b.inner, { a: 1n << 40n });
  assert.deepEqual(b.ins, [{ a: 8n }, { a: (1n << 40n) + 1n }]);
  assert.deepEqual(b.orders, []);
});

test("a stored length past the list's capacity is refused", () => {
  const { svm, programId, key } = book();
  const data = new Uint8Array(BOOK_SIZE);
  data.set(BOOK_DISCRIMINATOR);
  // `orders`' length, right after the 8-byte discriminator and `admin`.
  data[8 + 32] = 5;
  setAccount(svm, key, { lamports: 1_000_000_000n, owner: programId, data });
  assert.throws(() => decodeBook(account(svm, key)!.data), /at most 4 says it holds 5/);
});

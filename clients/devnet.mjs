// Drives a deployed counter (from `rattle new --template counter`) on a
// cluster with nothing but its generated client:
//
//   node --experimental-strip-types devnet.mjs <client.ts> <program-id> <payer.json> [rpc-url]
//
// Creates a counter, adds 5 and 7, reads it back, and checks that someone
// else can't add to it.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { Connection, Keypair, PublicKey, Transaction, sendAndConfirmTransaction } from "@solana/web3.js";

const [clientPath, programArg, payerPath, url = "https://api.devnet.solana.com"] = process.argv.slice(2);
if (!payerPath) {
  console.error("usage: devnet.mjs <client.ts> <program-id> <payer.json> [rpc-url]");
  process.exit(2);
}
const client = await import(resolve(clientPath));
const programId = new PublicKey(programArg);
const payer = Keypair.fromSecretKey(Uint8Array.from(JSON.parse(readFileSync(payerPath, "utf8"))));
const connection = new Connection(url, "confirmed");

async function send(ix, ...signers) {
  return sendAndConfirmTransaction(connection, new Transaction().add(ix), [payer, ...signers], { commitment: "confirmed" });
}

const counter = Keypair.generate();
console.log("counter", counter.publicKey.toBase58());
console.log("initialize", await send(client.initialize(programId, { counter: counter.publicKey, payer: payer.publicKey }, {}), counter));
for (const amount of [5n, 7n]) {
  console.log(`increment ${amount}`, await send(client.increment(programId, { counter: counter.publicKey, authority: payer.publicKey }, { amount })));
}

const info = await connection.getAccountInfo(counter.publicKey, "confirmed");
assert.ok(info.owner.equals(programId));
const c = client.decodeCounter(info.data);
assert.equal(c.count, 12n);
assert.deepEqual([...c.authority], [...payer.publicKey.toBytes()]);
console.log("count", c.count, "authority", new PublicKey(c.authority).toBase58());

const stranger = Keypair.generate();
try {
  await send(client.increment(programId, { counter: counter.publicKey, authority: stranger.publicKey }, { amount: 1n }), stranger);
  assert.fail("a stranger added to the counter");
} catch (e) {
  const hex = /custom program error: 0x([0-9a-f]+)/i.exec(String(e))?.[1];
  assert.ok(hex, String(e));
  const code = parseInt(hex, 16);
  assert.equal(code, 6000, String(e));
  console.log("a stranger is refused:", code, client.errorFor(code) ?? "(the program's own code)");
}
console.log("all good on", url);

// The escrow through its generated client, in litesvm: a maker offers
// tokens of mint A for an amount of mint B, a taker pays, and the vault and
// escrow close; a taker who pays into their own account is refused.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { decodeEscrow, findEscrowAddress, make, take } from "./client.ts";
import { account, ata, funded, putMint, putTokenAccount, send, setup, tokenAmount } from "./harness.ts";

test("make, then take: each gets what they asked for", () => {
  const { svm, programId } = setup();
  const maker = funded(svm);
  const taker = funded(svm);
  const [mintA, mintB] = [Keypair.generate().publicKey, Keypair.generate().publicKey];
  putMint(svm, mintA, Keypair.generate().publicKey);
  putMint(svm, mintB, Keypair.generate().publicKey);
  const [makerA, makerB, takerA, takerB] = [0, 1, 2, 3].map(() => Keypair.generate().publicKey);
  putTokenAccount(svm, makerA, mintA, maker.publicKey, 500n);
  putTokenAccount(svm, makerB, mintB, maker.publicKey, 0n);
  putTokenAccount(svm, takerA, mintA, taker.publicKey, 0n);
  putTokenAccount(svm, takerB, mintB, taker.publicKey, 1_000n);

  // The escrow's address comes from ("escrow", maker, id): the client derives it.
  const id = 7n;
  const [escrow] = findEscrowAddress(programId, { maker: maker.publicKey, id });
  const vault = ata(escrow, mintA);
  const made = send(svm, make(programId, { maker: maker.publicKey, mintA, mintB, makerA, vault }, { id, offer: 500n, want: 300n }), [maker]);
  assert.ok(made.ok, made.ok ? "" : made.message);
  assert.equal(decodeEscrow(account(svm, escrow)!.data).want, 300n);
  assert.equal(tokenAmount(svm, vault), 500n);

  // Paying the price into the taker's own B account instead of the maker's.
  const cheat = send(svm, take(programId, { taker: taker.publicKey, escrow, maker: maker.publicKey, takerA, takerB, makerB: takerB, vault }, {}), [taker]);
  assert.equal(cheat.ok, false);

  const took = send(svm, take(programId, { taker: taker.publicKey, escrow, maker: maker.publicKey, takerA, takerB, makerB, vault }, {}), [taker]);
  assert.ok(took.ok, took.ok ? "" : took.message);
  assert.equal(tokenAmount(svm, takerA), 500n);
  assert.equal(tokenAmount(svm, makerB), 300n);
  assert.equal(account(svm, escrow), null, "the escrow is closed");
  assert.equal(account(svm, vault), null, "and so is the vault");
});

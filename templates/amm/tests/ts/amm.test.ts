// The pool through its generated client, in litesvm: create it, deposit,
// swap at the constant-product price; a swap asking too much is refused.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { create, decodePool, deposit, findAuthorityAddress, findPoolAddress, swap } from "./client.ts";
import { account, ata, funded, putMint, putTokenAccount, send, setup, tokenAmount } from "./harness.ts";

/** The swap's price, worked out independently: a 0.3% fee rounded up, then the product rounded down. */
function expectedOut(amountIn: bigint, reserveIn: bigint, reserveOut: bigint): bigint {
  const fee = (amountIn * 30n + 9_999n) / 10_000n;
  const after = amountIn - fee;
  return (reserveOut * after) / (reserveIn + after);
}

test("deposit, then swap at the pool's price", () => {
  const { svm, programId } = setup();
  const admin = funded(svm);
  const [mintA, mintB] = [Keypair.generate().publicKey, Keypair.generate().publicKey];
  putMint(svm, mintA, Keypair.generate().publicKey);
  putMint(svm, mintB, Keypair.generate().publicKey);

  // The pool and its authority are program addresses; the vaults are the authority's associated accounts.
  const [pool] = findPoolAddress(programId, { admin: admin.publicKey, mintA, mintB });
  const [authority] = findAuthorityAddress(programId, { pool });
  const [vaultA, vaultB] = [ata(authority, mintA), ata(authority, mintB)];
  const made = send(svm, create(programId, { admin: admin.publicKey, mintA, mintB, vaultA, vaultB }, {}), [admin]);
  assert.ok(made.ok, made.ok ? "" : made.message);
  assert.ok(decodePool(account(svm, pool)!.data).admin.equals(admin.publicKey));

  const [adminA, adminB] = [Keypair.generate().publicKey, Keypair.generate().publicKey];
  putTokenAccount(svm, adminA, mintA, admin.publicKey, 1_000_000n);
  putTokenAccount(svm, adminB, mintB, admin.publicKey, 1_000_000n);
  const dep = send(svm, deposit(programId, { admin: admin.publicKey, pool, adminA, adminB, vaultA, vaultB }, { amountA: 100_000n, amountB: 200_000n }), [admin]);
  assert.ok(dep.ok, dep.ok ? "" : dep.message);

  const user = funded(svm);
  const [userA, userB] = [Keypair.generate().publicKey, Keypair.generate().publicKey];
  putTokenAccount(svm, userA, mintA, user.publicKey, 10_000n);
  putTokenAccount(svm, userB, mintB, user.publicKey, 0n);
  const want = expectedOut(1_000n, 100_000n, 200_000n);
  const accounts = { user: user.publicKey, pool, userIn: userA, userOut: userB, vaultIn: vaultA, vaultOut: vaultB };

  const greedy = send(svm, swap(programId, accounts, { amountIn: 1_000n, minOut: want + 1n, aToB: true }), [user]);
  assert.equal(!greedy.ok && greedy.name, "Slippage");

  const r = send(svm, swap(programId, accounts, { amountIn: 1_000n, minOut: want, aToB: true }), [user]);
  assert.ok(r.ok, r.ok ? "" : r.message);
  assert.equal(tokenAmount(svm, userB), want);
  assert.equal(tokenAmount(svm, vaultA), 101_000n);
});

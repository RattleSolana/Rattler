// The staking pool through its generated client, in litesvm: two stakers
// share 10 reward tokens a second by stake, and only claim their own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair, PublicKey } from "@solana/web3.js";
import { LiteSVM } from "litesvm";
import { claim, createPool, findAuthorityAddress, findPoolAddress, findStakeAddress, fund, open, stake } from "./client.ts";
import { ata, funded, putMint, putTokenAccount, send, setup, tokenAmount } from "./harness.ts";

function setTime(svm: LiteSVM, unix: bigint): void {
  const c = svm.getClock();
  c.unixTimestamp = unix;
  svm.setClock(c);
}

test("rewards are shared by stake and time", () => {
  const { svm, programId } = setup();
  const t0 = svm.getClock().unixTimestamp;
  const admin = funded(svm);
  const [stakeMint, rewardMint] = [Keypair.generate().publicKey, Keypair.generate().publicKey];
  putMint(svm, stakeMint, Keypair.generate().publicKey);
  putMint(svm, rewardMint, Keypair.generate().publicKey);
  const [pool] = findPoolAddress(programId, { admin: admin.publicKey, stakeMint, rewardMint });
  const [authority] = findAuthorityAddress(programId, { pool });
  const stakeVault = ata(authority, stakeMint);
  const rewardVault = ata(authority, rewardMint);
  const made = send(svm, createPool(programId, { admin: admin.publicKey, stakeMint, rewardMint, stakeVault, rewardVault }, { rewardRate: 10n, cooldown: 100n }), [admin]);
  assert.ok(made.ok, made.ok ? "" : made.message);

  const adminRewards = Keypair.generate().publicKey;
  putTokenAccount(svm, adminRewards, rewardMint, admin.publicKey, 1_000_000n);
  const f = send(svm, fund(programId, { funder: admin.publicKey, pool, from: adminRewards, rewardVault }, { amount: 1_000_000n }), [admin]);
  assert.ok(f.ok, f.ok ? "" : f.message);

  // Each staker: an open stake account and token accounts of both mints.
  const stakers = [100n, 300n].map(() => {
    const key = funded(svm);
    const s = Keypair.generate().publicKey;
    const r = Keypair.generate().publicKey;
    putTokenAccount(svm, s, stakeMint, key.publicKey, 1_000n);
    putTokenAccount(svm, r, rewardMint, key.publicKey, 0n);
    const o = send(svm, open(programId, { owner: key.publicKey, pool }, {}), [key]);
    assert.ok(o.ok, o.ok ? "" : o.message);
    return { key, s, r };
  });
  const [alice, bob] = stakers;
  const stakeAs = (who: typeof alice, amount: bigint) =>
    send(svm, stake(programId, { owner: who.key.publicKey, pool, from: who.s, stakeVault }, { amount }), [who.key]);
  const claimAs = (who: typeof alice, owner: PublicKey) =>
    send(svm, claim(programId, { owner: who.key.publicKey, pool, stake: findStakeAddress(programId, { pool, owner })[0], to: who.r, rewardVault }, {}), [who.key]);

  assert.ok(stakeAs(alice, 100n).ok);
  setTime(svm, t0 + 100n); // alice alone: 1,000
  assert.ok(stakeAs(bob, 300n).ok);
  setTime(svm, t0 + 200n); // 1,000 more, a quarter to alice

  // Bob can't claim through alice's stake: its address is ("stake", pool, alice).
  const stolen = claimAs(bob, alice.key.publicKey);
  assert.equal(!stolen.ok && stolen.code, 2008);

  assert.ok(claimAs(alice, alice.key.publicKey).ok);
  assert.ok(claimAs(bob, bob.key.publicKey).ok);
  assert.equal(tokenAmount(svm, alice.r), 1_250n);
  assert.equal(tokenAmount(svm, bob.r), 750n);
});

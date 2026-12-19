// vesting through its generated client, in litesvm: what a frontend does.
// The client decodes the grant's tranches, a `List` of structs held in the
// account, into an array.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { addTranche, claim, create, decodeGrant, findGrantAddress, revoke } from "./client.ts";
import { TOKEN_PROGRAM, account, ata, funded, putMint, putTokenAccount, send, setup, tokenAmount } from "./harness.ts";

test("a grant's tranches: added, claimed once unlocked, the rest revoked", () => {
  const { svm, programId } = setup();
  const grantor = funded(svm);
  const beneficiary = funded(svm);
  const mint = Keypair.generate().publicKey;
  putMint(svm, mint, grantor.publicKey);
  const from = ata(grantor.publicKey, mint);
  const to = ata(beneficiary.publicKey, mint);
  putTokenAccount(svm, from, mint, grantor.publicKey, 1_000n);
  putTokenAccount(svm, to, mint, beneficiary.publicKey, 0n);

  // The grant's address comes from its seeds: the client fills it in.
  const [grant] = findGrantAddress(programId, { grantor: grantor.publicKey, beneficiary: beneficiary.publicKey, mint });
  const vault = ata(grant, mint);
  const ok = (r: ReturnType<typeof send>) => assert.ok(r.ok, r.ok ? "" : r.message);
  ok(send(svm, create(programId, { grantor: grantor.publicKey, beneficiary: beneficiary.publicKey, mint, vault, tokenProgram: TOKEN_PROGRAM }, {}), [grantor]));
  for (const [unlockSlot, amount] of [[10n, 100n], [20n, 200n]]) {
    ok(send(svm, addTranche(programId, { grantor: grantor.publicKey, grant, mint, from, vault, tokenProgram: TOKEN_PROGRAM }, { unlockSlot, amount }), [grantor]));
  }

  const pay = { grant, mint, vault, tokenProgram: TOKEN_PROGRAM };
  svm.warpToSlot(5n);
  let r = send(svm, claim(programId, { ...pay, beneficiary: beneficiary.publicKey, to }, {}), [beneficiary]);
  assert.equal(!r.ok && r.name, "NothingToClaim");
  svm.warpToSlot(15n);
  ok(send(svm, claim(programId, { ...pay, beneficiary: beneficiary.publicKey, to }, {}), [beneficiary]));
  ok(send(svm, revoke(programId, { ...pay, grantor: grantor.publicKey, to: from }, {}), [grantor]));
  assert.equal(tokenAmount(svm, to), 100n);
  assert.equal(tokenAmount(svm, from), 900n);

  const g = decodeGrant(account(svm, grant)!.data);
  assert.deepEqual(g.tranches, [
    { unlockSlot: 10n, amount: 100n, state: 1 },
    { unlockSlot: 20n, amount: 200n, state: 2 },
  ]);
  assert.equal(g.deposited, 300n);
  assert.equal(g.claimed + g.revoked, g.deposited);

  // Someone else's signature on the grantor's grant.
  r = send(svm, revoke(programId, { ...pay, grantor: beneficiary.publicKey, to }, {}), [beneficiary]);
  assert.equal(!r.ok && r.name, "NotTheGrantor");
});

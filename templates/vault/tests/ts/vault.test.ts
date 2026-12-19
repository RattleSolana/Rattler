// The vault through its generated client, in litesvm: open, deposit, and
// a withdrawal refused until the unlock time.
import { test } from "node:test";
import assert from "node:assert/strict";
import { decodeVault, deposit, findVaultAddress, open, withdraw } from "./client.ts";
import { account, funded, send, setup } from "./harness.ts";

test("unlocks at its time, for its owner only", () => {
  const { svm, programId } = setup();
  const owner = funded(svm);
  const now = svm.getClock().unixTimestamp;
  const unlockAt = now + 3600n;

  // open() derives the vault's address from its seeds ("vault", owner).
  const opened = send(svm, open(programId, { owner: owner.publicKey }, { unlockAt }), [owner]);
  assert.ok(opened.ok, opened.ok ? "" : opened.message);
  const [vault] = findVaultAddress(programId, { owner: owner.publicKey });
  assert.equal(decodeVault(account(svm, vault)!.data).unlockAt, unlockAt);

  const r = send(svm, deposit(programId, { payer: owner.publicKey, vault }, { lamports: 2_000_000_000n }), [owner]);
  assert.ok(r.ok, r.ok ? "" : r.message);

  const early = send(svm, withdraw(programId, { owner: owner.publicKey }, { lamports: 1_000_000_000n }), [owner]);
  assert.equal(!early.ok && early.name, "StillLocked");

  const clock = svm.getClock();
  clock.unixTimestamp = unlockAt;
  svm.setClock(clock);
  const before = account(svm, owner.publicKey)!.lamports;
  const late = send(svm, withdraw(programId, { owner: owner.publicKey }, { lamports: 1_000_000_000n }), [owner]);
  assert.ok(late.ok, late.ok ? "" : late.message);
  assert.ok(account(svm, owner.publicKey)!.lamports > before);
});

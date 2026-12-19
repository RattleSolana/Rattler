// The token through its generated client, in litesvm: the program creates
// its mint, opens holders' accounts and mints; only the admin may mint.
import { test } from "node:test";
import assert from "node:assert/strict";
import { create, decodeConfig, findConfigAddress, findMintAddress, mint, open, transfer } from "./client.ts";
import { account, ata, funded, programData, send, setUpgradeAuthority, setup, tokenAmount } from "./harness.ts";

test("the admin mints, holders transfer, no one else mints", () => {
  const { svm, programId } = setup();
  const admin = funded(svm);
  // The admin deployed the program: only its upgrade authority may create.
  setUpgradeAuthority(svm, programId, admin.publicKey);
  const stranger = funded(svm);
  const early = send(svm, create(programId, { admin: stranger.publicKey, program: programId, programData: programData(programId) }, { decimals: 6 }), [stranger]);
  assert.equal(!early.ok && early.name, "NotTheUpgradeAuthority");
  // Seeded accounts (config, mint, authority) are derived by the client.
  const made = send(svm, create(programId, { admin: admin.publicKey, program: programId, programData: programData(programId) }, { decimals: 6 }), [admin]);
  assert.ok(made.ok, made.ok ? "" : made.message);
  const [config] = findConfigAddress(programId);
  assert.ok(decodeConfig(account(svm, config)!.data).admin.equals(admin.publicKey));

  const [mintKey] = findMintAddress(programId);
  const alice = funded(svm);
  const bob = funded(svm);
  for (const who of [alice, bob]) {
    // A separate payer: an account may be passed only once.
    const payer = funded(svm);
    const r = send(svm, open(programId, { payer: payer.publicKey, tokenAccount: ata(who.publicKey, mintKey), owner: who.publicKey }, {}), [payer]);
    assert.ok(r.ok, r.ok ? "" : r.message);
  }

  const minted = send(svm, mint(programId, { admin: admin.publicKey, destination: ata(alice.publicKey, mintKey) }, { amount: 1_000n }), [admin]);
  assert.ok(minted.ok, minted.ok ? "" : minted.message);
  const sent = send(svm, transfer(programId, { source: ata(alice.publicKey, mintKey), destination: ata(bob.publicKey, mintKey), owner: alice.publicKey }, { amount: 400n }), [alice]);
  assert.ok(sent.ok, sent.ok ? "" : sent.message);
  assert.equal(tokenAmount(svm, ata(alice.publicKey, mintKey)), 600n);
  assert.equal(tokenAmount(svm, ata(bob.publicKey, mintKey)), 400n);

  const stolen = send(svm, mint(programId, { admin: bob.publicKey, destination: ata(bob.publicKey, mintKey) }, { amount: 1n }), [bob]);
  assert.equal(!stolen.ok && stolen.name, "NotTheAdmin");
});

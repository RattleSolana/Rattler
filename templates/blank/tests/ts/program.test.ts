// {{name}} through its generated client, in litesvm: what a frontend does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { add, decodeTally, findTallyAddress, open, sub } from "./client.ts";
import { account, funded, send, setup } from "./harness.ts";

test("opens a tally, adds and takes off; only its admin", () => {
  const { svm, programId } = setup();
  const admin = funded(svm);
  // The tally's address comes from its seeds: the client fills it in.
  const opened = send(svm, open(programId, { admin: admin.publicKey }, {}), [admin]);
  assert.ok(opened.ok, opened.ok ? "" : opened.message);
  const [tally] = findTallyAddress(programId, { admin: admin.publicKey });
  for (const ix of [add(programId, { admin: admin.publicKey, tally }, { amount: 10n }), sub(programId, { admin: admin.publicKey, tally }, { amount: 4n })]) {
    const r = send(svm, ix, [admin]);
    assert.ok(r.ok, r.ok ? "" : r.message);
  }
  assert.equal(decodeTally(account(svm, tally)!.data).value, 6n);

  const stranger = funded(svm);
  const r = send(svm, sub(programId, { admin: stranger.publicKey, tally }, { amount: 1n }), [stranger]);
  assert.equal(!r.ok && r.name, "NotTheAdmin");
});

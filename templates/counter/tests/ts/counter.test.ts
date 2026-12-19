// The counter through its generated client, in litesvm.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { decodeCounter, eventsFromLogs, increment, initialize } from "./client.ts";
import { account, funded, send, setup } from "./harness.ts";

test("counts, and only the authority adds", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const counter = Keypair.generate();
  const made = send(svm, initialize(programId, { counter: counter.publicKey, payer: payer.publicKey }, {}), [payer, counter]);
  assert.ok(made.ok, made.ok ? "" : made.message);

  for (const amount of [5n, 7n]) {
    const r = send(svm, increment(programId, { counter: counter.publicKey, authority: payer.publicKey }, { amount }), [payer]);
    assert.ok(r.ok, r.ok ? "" : r.message);
    // The Incremented event `increment` emits, from the transaction's logs.
    const [event, ...more] = eventsFromLogs(r.logs, programId);
    assert.equal(more.length, 0);
    assert.equal(event.name, "Incremented");
    assert.ok(event.data.counter.equals(counter.publicKey));
    assert.equal(event.data.count, amount === 5n ? 5n : 12n);
  }
  const c = decodeCounter(account(svm, counter.publicKey)!.data);
  assert.equal(c.count, 12n);
  assert.ok(c.authority.equals(payer.publicKey));

  const stranger = funded(svm);
  const r = send(svm, increment(programId, { counter: counter.publicKey, authority: stranger.publicKey }, { amount: 1n }), [stranger]);
  assert.equal(r.ok, false);
  assert.equal(!r.ok && r.name, "NotTheAuthority");
});

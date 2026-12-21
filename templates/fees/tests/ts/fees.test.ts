import { test } from "node:test";
import assert from "node:assert/strict";
import { eventsFromLogs, quote } from "./client.ts";
import { funded, send, setup } from "./harness.ts";

test("reads exact quotes and named errors through the generated client", () => {
  const { svm, programId } = setup();
  const payer = funded(svm);
  const accounts = { viewer: payer.publicKey };
  const request = (amount: bigint, rate: bigint) =>
    send(svm, quote(programId, accounts, { amount, rate }), [payer]);

  for (const amount of [0n, 1n, 10_000n, (1n << 64n) - 1n]) {
    for (const rate of [1n, 25n, 10_000n]) {
      const result = request(amount, rate);
      assert.ok(result.ok, result.ok ? "" : result.message);
      const events = eventsFromLogs(result.logs, programId);
      assert.equal(events.length, 1);
      assert.equal(events[0].name, "Quoted");
      const fee = (amount * rate + 9_999n) / 10_000n;
      assert.deepEqual(events[0].data, { amount, rate, fee, net: amount - fee });
    }
  }

  const invalid = request(1n, 10_001n);
  assert.equal(invalid.ok, false);
  assert.equal(!invalid.ok && invalid.name, "RateTooHigh");
});

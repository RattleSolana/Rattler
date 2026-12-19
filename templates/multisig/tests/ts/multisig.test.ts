// The multisig through its generated client, in litesvm: a 2-of-3 pays from
// its vault once a second owner approves. The builders take the declared
// accounts; the owners, and a call's program and accounts, follow them, so
// the test appends them to the instruction's keys.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair, PublicKey, SystemProgram, TransactionInstruction } from "@solana/web3.js";
import { approve, create, execute, findMultisigAddress, findProposalAddress, findVaultAddress, propose } from "./client.ts";
import { account, funded, send, setup } from "./harness.ts";

/** Appends accounts after an instruction's declared ones. */
function withAccounts(ix: TransactionInstruction, more: { pubkey: PublicKey; isWritable: boolean }[]): TransactionInstruction {
  ix.keys.push(...more.map((m) => ({ ...m, isSigner: false })));
  return ix;
}

test("2 of 3 owners pay from the vault", () => {
  const { svm, programId } = setup();
  const owners = [funded(svm), funded(svm), funded(svm)];
  const id = 1n;
  const made = send(
    svm,
    withAccounts(create(programId, { creator: owners[0].publicKey }, { id, threshold: 2 }), owners.map((o) => ({ pubkey: o.publicKey, isWritable: false }))),
    [owners[0]],
  );
  assert.ok(made.ok, made.ok ? "" : made.message);
  const [multisig] = findMultisigAddress(programId, { creator: owners[0].publicKey, id });
  const [vault] = findVaultAddress(programId, { multisig });
  const fund = send(svm, SystemProgram.transfer({ fromPubkey: owners[0].publicKey, toPubkey: vault, lamports: 5_000_000_000 }), [owners[0]]);
  assert.ok(fund.ok, fund.ok ? "" : fund.message);

  // The call: the system program's transfer of 1 SOL from the vault.
  const recipient = Keypair.generate().publicKey;
  const call = SystemProgram.transfer({ fromPubkey: vault, toPubkey: recipient, lamports: 1_000_000_000 });
  const callAccounts = [{ pubkey: call.programId, isWritable: false }, ...call.keys.map((k) => ({ pubkey: k.pubkey, isWritable: k.isWritable }))];
  const p = send(svm, withAccounts(propose(programId, { proposer: owners[0].publicKey, multisig }, { index: 0n, data: call.data }), callAccounts), [owners[0]]);
  assert.ok(p.ok, p.ok ? "" : p.message);
  const [proposal] = findProposalAddress(programId, { multisig, index: 0n });

  const early = send(svm, withAccounts(execute(programId, { executor: owners[2].publicKey, multisig, proposal }, {}), callAccounts), [owners[2]]);
  assert.equal(!early.ok && early.name, "NotEnoughApprovals");

  const ok = send(svm, approve(programId, { owner: owners[1].publicKey, multisig, proposal }, {}), [owners[1]]);
  assert.ok(ok.ok, ok.ok ? "" : ok.message);
  const done = send(svm, withAccounts(execute(programId, { executor: owners[2].publicKey, multisig, proposal }, {}), callAccounts), [owners[2]]);
  assert.ok(done.ok, done.ok ? "" : done.message);
  assert.equal(account(svm, recipient)!.lamports, 1_000_000_000n);
});

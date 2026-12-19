// Checks the TypeScript clients `rattle client` generates: makes projects
// from the templates, generates their clients, and runs them against
// @solana/web3.js, comparing the bytes with the programs' own encodings.
//
//   npm ci && npm test                 (RATTLE=path/to/rattle to pick the tool)

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { PublicKey } from "@solana/web3.js";

const rattle = resolve(process.env.RATTLE ?? new URL("../target/release/rattle", import.meta.url).pathname);
// Inside this folder, so the clients find node_modules.
const dir = mkdtempSync(new URL("./.work-", import.meta.url).pathname);
let failures = 0;

async function client(template) {
  const name = `my-${template}`;
  execFileSync(rattle, ["new", name, "--template", template], { cwd: dir, stdio: "pipe" });
  execFileSync(rattle, ["client"], { cwd: join(dir, name), stdio: "pipe" });
  return import(join(dir, name, "target", "client", `${name}.ts`));
}

function test(name, f) {
  return f().then(
    () => console.log(`ok    ${name}`),
    (e) => {
      failures++;
      console.log(`FAIL  ${name}\n${e.stack}`);
    },
  );
}

const pid = new PublicKey("11111111111111111111111111111112");
const k = (n) => new PublicKey(new Uint8Array(32).fill(n));
const le = (v, size) => {
  const out = Buffer.alloc(size);
  out.writeBigUInt64LE(BigInt(v) & 0xffffffffffffffffn, 0);
  return out;
};

try {
  const counter = await client("counter");
  const amm = await client("amm");
  const token = await client("token");
  const escrow = await client("escrow");
  const vault = await client("vault");

  await test("counter: increment's bytes and accounts", async () => {
    const ix = counter.increment(pid, { counter: k(1), authority: k(2) }, { amount: 5n });
    assert.deepEqual([...ix.data], [1, ...le(5, 8)]);
    assert.ok(ix.programId.equals(pid));
    assert.deepEqual(
      ix.keys.map((m) => [m.pubkey.toBase58(), m.isWritable, m.isSigner]),
      [[k(1).toBase58(), true, false], [k(2).toBase58(), false, true]],
    );
    // The counter's IDL is the compiler's, from its declarations: the
    // system program's address is fixed there, so the client fills it in.
    const init = counter.initialize(pid, { counter: k(1), payer: k(2) }, {});
    assert.deepEqual([...init.data], [0]);
    assert.deepEqual(
      init.keys.map((m) => [m.pubkey.toBase58(), m.isWritable, m.isSigner]),
      [[k(1).toBase58(), true, true], [k(2).toBase58(), true, true], ["11111111111111111111111111111111", false, false]],
    );
    assert.equal(counter.errorFor(2004).name, "WrongOwner");
  });

  await test("counter: decodes the account", async () => {
    // The type's 8-byte discriminator, then the Counter's 40 bytes.
    assert.equal(counter.COUNTER_SIZE, 48);
    const data = Buffer.concat([counter.COUNTER_DISCRIMINATOR, k(7).toBytes(), le(0x0102030405060708n, 8)]);
    const c = counter.decodeCounter(data);
    assert.ok(c.authority.equals(k(7)));
    assert.equal(c.count, 0x0102030405060708n);
    assert.throws(() => counter.decodeCounter(data.subarray(0, 47)), /needs 48 bytes/);
    // Another type's data, of the same size: refused.
    const other = Buffer.from(data);
    other[0] ^= 1;
    assert.throws(() => counter.decodeCounter(other), /wrong discriminator/);
  });

  await test("counter: names its own errors, from any shape web3.js gives", async () => {
    assert.equal(counter.errorFor(6000).name, "NotTheAuthority");
    const named = (e) => { const r = counter.explainError(e); return r && [r.code, r.name]; };
    assert.deepEqual(named({ InstructionError: [0, { Custom: 6000 }] }), [6000, "NotTheAuthority"]);
    assert.deepEqual(named(new Error("Transaction simulation failed: Error processing Instruction 0: custom program error: 0x1770")), [6000, "NotTheAuthority"]);
    assert.deepEqual(named({ transactionError: { message: "x", err: { InstructionError: [1, { Custom: 6000 }] } } }), [6000, "NotTheAuthority"]);
    assert.deepEqual(named("Custom(2002)"), [2002, "MissingSignature"]);
    assert.equal(counter.explainError(new Error("blockhash not found")), undefined);
  });

  await test("counter: fetches and decodes an account", async () => {
    const data = Buffer.concat([counter.COUNTER_DISCRIMINATOR, k(7).toBytes(), le(5, 8)]);
    const connection = { getAccountInfo: async (a) => (a.equals(k(9)) ? { data, owner: pid } : null) };
    assert.equal((await counter.fetchCounter(connection, k(9), pid)).count, 5n);
    assert.equal(await counter.fetchCounter(connection, k(8)), null);
    await assert.rejects(counter.fetchCounter(connection, k(9), k(3)), /isn't owned by the program/);
  });

  await test("counter: refuses an amount that doesn't fit", async () => {
    assert.throws(() => counter.increment(pid, { counter: k(1), authority: k(2) }, { amount: 1n << 64n }), RangeError);
    assert.throws(() => counter.increment(pid, { counter: k(1), authority: k(2) }, { amount: -1n }), RangeError);
  });

  await test("amm: swap's bytes, the pool's layout, the errors", async () => {
    const accounts = { user: k(1), pool: k(2), authority: k(3), userIn: k(4), userOut: k(5), vaultIn: k(6), vaultOut: k(7), tokenProgram: k(8) };
    const ix = amm.swap(pid, accounts, { amountIn: 1000n, minOut: 1990n, aToB: true });
    assert.deepEqual([...ix.data], [3, ...le(1000, 8), ...le(1990, 8), 1]);
    assert.equal(ix.keys.length, 8);
    assert.equal(amm.POOL_SIZE, 168);
    const pool = amm.decodePool(Buffer.concat([amm.POOL_DISCRIMINATOR, k(1).toBytes(), k(2).toBytes(), k(3).toBytes(), k(4).toBytes(), k(5).toBytes()]));
    assert.ok(pool.vaultB instanceof PublicKey && pool.vaultB.equals(k(5)));
    assert.equal(amm.errorFor(6003).name, "Slippage");
    assert.equal(amm.errorFor(999), undefined);
  });

  await test("token: u8 arguments", async () => {
    const accounts = { admin: k(1), config: k(2), mint: k(3), authority: k(4), systemProgram: k(5), tokenProgram: k(6) };
    assert.deepEqual([...token.create(pid, accounts, { decimals: 9 }).data], [0, 9]);
    assert.throws(() => token.create(pid, accounts, { decimals: 256 }), RangeError);
  });

  await test("escrow: make's arguments, the fixed program accounts filled in, and the errors", async () => {
    const ix = escrow.make(pid, { maker: k(1), escrow: k(2), mintA: k(3), mintB: k(4), makerA: k(5), vault: k(6) }, { id: 7n, offer: 1000n, want: 250n });
    assert.deepEqual([...ix.data], [0, ...le(7, 8), ...le(1000, 8), ...le(250, 8)]);
    assert.equal(ix.keys.length, 9);
    assert.ok(ix.keys[7].pubkey.equals(new PublicKey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")));
    assert.deepEqual([...escrow.take(pid, { taker: k(1), escrow: k(2), maker: k(3), takerA: k(4), takerB: k(5), makerB: k(6), vault: k(7) }, {}).data], [1]);
    assert.equal(escrow.ESCROW_SIZE, 160);
    assert.equal(escrow.errorFor(6003).name, "NotMintB");
    assert.equal(escrow.explainError({ InstructionError: [0, { Custom: 6001 }] }).name, "NotTheMaker");
    // The escrow's address from ("escrow", maker, id as 8 bytes), derived when left out.
    const [e] = PublicKey.findProgramAddressSync([Buffer.from("escrow"), k(1).toBuffer(), Buffer.from(le(7, 8))], pid);
    assert.ok(escrow.make(pid, { maker: k(1), mintA: k(3), mintB: k(4), makerA: k(5), vault: k(6) }, { id: 7n, offer: 1n, want: 1n }).keys[1].pubkey.equals(e));
    assert.ok(escrow.findEscrowAddress(pid, { maker: k(1), id: 7n })[0].equals(e));
  });

  await test("vault: withdraw names the clock, and the errors", async () => {
    const ix = vault.withdraw(pid, { owner: k(1), vault: k(2) }, { lamports: 5n });
    assert.ok(ix.keys[2].pubkey.equals(new PublicKey("SysvarC1ock11111111111111111111111111111111")));
    assert.deepEqual([...ix.data], [2, ...le(5, 8)]);
    assert.equal(vault.errorFor(6000).name, "StillLocked");
  });

  await test("seeded accounts: derived from the IDL's seeds when left out", async () => {
    // amm create: the pool from ("pool", admin, mint a, mint b), then the
    // authority from ("authority", pool).
    const ix = amm.create(pid, { admin: k(1), mintA: k(3), mintB: k(4), vaultA: k(5), vaultB: k(6) }, {});
    const [pool] = PublicKey.findProgramAddressSync([Buffer.from("pool"), k(1).toBuffer(), k(3).toBuffer(), k(4).toBuffer()], pid);
    const [authority] = PublicKey.findProgramAddressSync([Buffer.from("authority"), pool.toBuffer()], pid);
    assert.ok(ix.keys[1].pubkey.equals(pool));
    assert.ok(ix.keys[2].pubkey.equals(authority));
    assert.ok(amm.findAuthorityAddress(pid, { pool })[0].equals(authority));
    // Given explicitly, an address is used as it is.
    assert.ok(amm.create(pid, { admin: k(1), pool: k(9), authority: k(8), mintA: k(3), mintB: k(4), vaultA: k(5), vaultB: k(6) }, {}).keys[1].pubkey.equals(k(9)));
    // vault: ("vault", owner); token: ("mint") with no account seeds.
    const [v, bump] = vault.findVaultAddress(pid, { owner: k(1) });
    assert.ok(v.equals(PublicKey.findProgramAddressSync([Buffer.from("vault"), k(1).toBuffer()], pid)[0]));
    assert.ok(bump >= 0 && bump < 256);
    assert.ok(vault.withdraw(pid, { owner: k(1) }, { lamports: 1n }).keys[1].pubkey.equals(v));
    assert.ok(token.findMintAddress(pid)[0].equals(PublicKey.findProgramAddressSync([Buffer.from("mint")], pid)[0]));
  });

  await test("vault: decodes the owner as a PublicKey", async () => {
    const data = Buffer.concat([vault.VAULT_DISCRIMINATOR, k(7).toBytes(), Buffer.from(new Uint8Array(16))]);
    assert.ok(vault.decodeVault(data).owner.equals(k(7)));
  });

  await test("errors carry the messages the program's doc comments give", async () => {
    assert.deepEqual(counter.errorFor(6000), { name: "NotTheAuthority", msg: "Only the counter's authority may add to it." });
    assert.equal(counter.explainError({ InstructionError: [0, { Custom: 6000 }] }).msg, "Only the counter's authority may add to it.");
    assert.ok(counter.errorFor(2007).msg.length > 0, "the generated checks' codes have messages too");
  });

  // Every kind of argument (Pubkey, [u8; N], bytes, string, Option,
  // structs, Vec), encoded by a generated client and decoded by a program
  // in litesvm: args/args.rt, from rattlec's own tests. Its TypeScript test
  // runs as a project's would, with `rattle test --ts`.
  await test("arguments: the client's Borsh bytes are what the program decodes", async () => {
    execFileSync(rattle, ["new", "args", "--template", "counter"], { cwd: dir, stdio: "pipe" });
    const project = join(dir, "args");
    const here = new URL("./args/", import.meta.url).pathname;
    copyFileSync(join(here, "args.rt"), join(project, "src", "lib.rt"));
    const ts = join(project, "tests", "ts");
    for (const f of readdirSync(ts).filter((f) => f.endsWith(".test.ts"))) rmSync(join(ts, f));
    for (const f of ["args.test.ts", "everything.hex"]) copyFileSync(join(here, f), join(ts, f));
    try {
      execFileSync(rattle, ["test", "--ts"], { cwd: project, stdio: "pipe" });
    } catch (e) {
      throw new Error(`rattle test --ts failed:\n${e.stdout}\n${e.stderr}`);
    }
  });

  await test("account data: the client reads the lists and structs the program holds in place", async () => {
    execFileSync(rattle, ["new", "held", "--template", "counter"], { cwd: dir, stdio: "pipe" });
    const project = join(dir, "held");
    const here = new URL("./held/", import.meta.url).pathname;
    copyFileSync(join(here, "book.rt"), join(project, "src", "lib.rt"));
    const ts = join(project, "tests", "ts");
    for (const f of readdirSync(ts).filter((f) => f.endsWith(".test.ts"))) rmSync(join(ts, f));
    copyFileSync(join(here, "held.test.ts"), join(ts, "held.test.ts"));
    try {
      execFileSync(rattle, ["test", "--ts"], { cwd: project, stdio: "pipe" });
    } catch (e) {
      throw new Error(`rattle test --ts failed:\n${e.stdout}\n${e.stderr}`);
    }
  });
} finally {
  rmSync(dir, { recursive: true, force: true });
}

if (failures) {
  console.log(`${failures} failed`);
  process.exit(1);
}
console.log("all passed");

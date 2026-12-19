// The TypeScript tests' harness: the program `rattle build` wrote, loaded
// into litesvm (Solana's VM, in this process), with helpers that take and
// give @solana/web3.js types, as the generated client does.
import { FailedTransactionMetadata, LiteSVM } from "litesvm";
import { address, getTransactionDecoder, lamports } from "@solana/kit";
import { Keypair, PublicKey, Transaction, TransactionInstruction } from "@solana/web3.js";
import { errorFor } from "./client.ts";

export type Sent =
  | { ok: true; logs: string[]; units: bigint }
  | { ok: false; logs: string[]; code?: number; name?: string; message: string };

/** A VM with the program loaded at a new address. */
export function setup(): { svm: LiteSVM; programId: PublicKey } {
  const path = process.env.RATTLE_PROGRAM;
  if (!path) throw new Error("run these with `rattle test --ts`, which sets RATTLE_PROGRAM");
  const svm = new LiteSVM();
  const programId = Keypair.generate().publicKey;
  svm.addProgramFromFile(address(programId.toBase58()), path);
  return { svm, programId };
}

/** A new keypair with `sol` SOL. */
export function funded(svm: LiteSVM, sol = 10): Keypair {
  const k = Keypair.generate();
  svm.airdrop(address(k.publicKey.toBase58()), lamports(BigInt(sol * 1_000_000_000)));
  return k;
}

/**
 * Moves the clock to `slot`, and checks it's there. litesvm doesn't start
 * at slot 0 (this version starts at 479,520,000): a test of something due
 * at a slot sets the slot first.
 */
export function warp(svm: LiteSVM, slot: bigint): void {
  svm.warpToSlot(slot);
  const now = svm.getClock().slot;
  if (now !== slot) throw new Error(`the clock is at slot ${now}, not ${slot}`);
}

/** An account's lamports, owner and data, or null if there is none. */
export function account(svm: LiteSVM, key: PublicKey): { lamports: bigint; owner: PublicKey; data: Uint8Array } | null {
  const a = svm.getAccount(address(key.toBase58()));
  if (!a.exists) return null;
  return { lamports: a.lamports, owner: new PublicKey(a.programAddress), data: new Uint8Array(a.data) };
}

/** Puts an account in place, as a test fixture. */
export function setAccount(svm: LiteSVM, key: PublicKey, a: { lamports: bigint; owner: PublicKey; data: Uint8Array }): void {
  svm.setAccount({ address: address(key.toBase58()), lamports: lamports(a.lamports), programAddress: address(a.owner.toBase58()), data: a.data, executable: false, space: BigInt(a.data.length) });
}

export const UPGRADEABLE_LOADER = new PublicKey("BPFLoaderUpgradeab1e11111111111111111111111");

/** The program's program-data account: its code and upgrade authority. */
export function programData(programId: PublicKey): PublicKey {
  return PublicKey.findProgramAddressSync([programId.toBuffer()], UPGRADEABLE_LOADER)[0];
}

/**
 * Sets the program's upgrade authority, or with null makes it immutable,
 * as a deploy and `solana program set-upgrade-authority` would. (`setup`
 * loads the program with none.)
 */
export function setUpgradeAuthority(svm: LiteSVM, programId: PublicKey, authority: PublicKey | null): void {
  const at = programData(programId);
  const a = account(svm, at)!;
  a.data[12] = authority ? 1 : 0;
  a.data.set(authority ? authority.toBytes() : new Uint8Array(32), 13);
  setAccount(svm, at, a);
}

/** Sends `ixs`, paid by the first signer. */
export function send(svm: LiteSVM, ixs: TransactionInstruction | TransactionInstruction[], signers: Keypair[]): Sent {
  svm.expireBlockhash();
  const tx = new Transaction();
  tx.recentBlockhash = svm.latestBlockhash();
  tx.feePayer = signers[0].publicKey;
  tx.add(...(Array.isArray(ixs) ? ixs : [ixs]));
  tx.sign(...signers);
  const r = svm.sendTransaction(getTransactionDecoder().decode(tx.serialize()));
  if (!(r instanceof FailedTransactionMetadata)) {
    return { ok: true, logs: r.logs(), units: r.computeUnitsConsumed() };
  }
  const logs = r.meta().logs();
  const e = r.err() as { err?: () => { code?: number } };
  const code = typeof e.err === "function" ? e.err().code : undefined;
  const name = code === undefined ? undefined : errorFor(code)?.name;
  return { ok: false, logs, code, name, message: `${String(r.err())}\n${logs.join("\n")}` };
}

// ---------------------------------------------------------------- tokens

export const TOKEN_PROGRAM = new PublicKey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
export const ATA_PROGRAM = new PublicKey("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");

/** `owner`'s associated token account of `mint`. */
export function ata(owner: PublicKey, mint: PublicKey): PublicKey {
  return PublicKey.findProgramAddressSync([owner.toBuffer(), TOKEN_PROGRAM.toBuffer(), mint.toBuffer()], ATA_PROGRAM)[0];
}

/** Puts an initialized SPL Token mint at `key`. */
export function putMint(svm: LiteSVM, key: PublicKey, authority: PublicKey, decimals = 6): void {
  const d = new Uint8Array(82);
  d[0] = 1; // a mint authority follows
  d.set(authority.toBytes(), 4);
  d[44] = decimals;
  d[45] = 1; // initialized
  setAccount(svm, key, { lamports: 1_000_000_000n, owner: TOKEN_PROGRAM, data: d });
}

/** Puts an initialized SPL Token account at `key`: `amount` of `mint`, owned by `owner`. */
export function putTokenAccount(svm: LiteSVM, key: PublicKey, mint: PublicKey, owner: PublicKey, amount: bigint): void {
  const d = new Uint8Array(165);
  d.set(mint.toBytes(), 0);
  d.set(owner.toBytes(), 32);
  new DataView(d.buffer).setBigUint64(64, amount, true);
  d[108] = 1; // initialized
  setAccount(svm, key, { lamports: 1_000_000_000n, owner: TOKEN_PROGRAM, data: d });
}

/** A token account's amount. */
export function tokenAmount(svm: LiteSVM, key: PublicKey): bigint {
  const a = account(svm, key);
  if (!a) throw new Error(`no token account at ${key.toBase58()}`);
  return new DataView(a.data.buffer, a.data.byteOffset).getBigUint64(64, true);
}

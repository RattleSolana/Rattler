// auction through its generated client, in litesvm: what a frontend does.
// Lamports move three ways here: by the system program (a bid), by the
// program directly (the winning bid to the seller), and by closing
// accounts (rent back).
import { test } from "node:test";
import assert from "node:assert/strict";
import { Keypair } from "@solana/web3.js";
import { bid, create, decodeAuction, decodeBid, findAuctionAddress, findBidAddress, openBid, settle, withdraw } from "./client.ts";
import { TOKEN_PROGRAM, account, ata, funded, putMint, putTokenAccount, send, setup, tokenAmount, warp } from "./harness.ts";

const SOL = 1_000_000_000n;

test("an auction: two bids, the outbid withdraws, a late bid moves the end, the winner settles", () => {
  const { svm, programId } = setup();
  const [seller, a, b] = [funded(svm), funded(svm), funded(svm)];
  const mint = Keypair.generate().publicKey;
  putMint(svm, mint, seller.publicKey);
  const from = ata(seller.publicKey, mint);
  putTokenAccount(svm, from, mint, seller.publicKey, 1_000n);
  const ok = (r: ReturnType<typeof send>) => assert.ok(r.ok, r.ok ? "" : r.message);
  const lamports = (k: Keypair) => account(svm, k.publicKey)!.lamports;

  // litesvm doesn't start at slot 0: set the slot before anything is due.
  warp(svm, 10n);
  const id = 0n;
  const [auction] = findAuctionAddress(programId, { seller: seller.publicKey, mint, id });
  const vault = ata(auction, mint);
  ok(send(svm, create(programId, { seller: seller.publicKey, mint, vault, from, tokenProgram: TOKEN_PROGRAM }, { id, lot: 1_000n, reserve: SOL, increment: SOL / 10n, endSlot: 100n, window: 10n }), [seller]));
  assert.equal(tokenAmount(svm, vault), 1_000n);

  for (const k of [a, b]) ok(send(svm, openBid(programId, { bidder: k.publicKey, auction }, {}), [k]));
  const [bidA] = findBidAddress(programId, { auction, bidder: a.publicKey });
  const [bidB] = findBidAddress(programId, { auction, bidder: b.publicKey });
  ok(send(svm, bid(programId, { bidder: a.publicKey, auction }, { total: SOL }), [a]));
  let r = send(svm, bid(programId, { bidder: b.publicKey, auction }, { total: SOL + 1n }), [b]);
  assert.equal(!r.ok && r.name, "TooLow");
  // In the last 10 slots: the end moves to 95 + 10.
  warp(svm, 95n);
  ok(send(svm, bid(programId, { bidder: b.publicKey, auction }, { total: 2n * SOL }), [b]));
  const x = decodeAuction(account(svm, auction)!.data);
  assert.equal(x.endSlot, 105n);
  assert.equal(x.highestBid, 2n * SOL);
  assert.ok(x.highestBidder.equals(b.publicKey));
  assert.equal(decodeBid(account(svm, bidA)!.data).amount, SOL);

  const before = lamports(a);
  ok(send(svm, withdraw(programId, { bidder: a.publicKey, auction }, {}), [a]));
  assert.ok(lamports(a) > before + SOL - 10_000n, "the bid and its account's rent, less the fee");
  r = send(svm, withdraw(programId, { bidder: b.publicKey, auction }, {}), [b]);
  assert.equal(!r.ok && r.name, "StillWinning");

  warp(svm, 105n);
  const winnerTokens = ata(b.publicKey, mint);
  putTokenAccount(svm, winnerTokens, mint, b.publicKey, 0n);
  // Anyone can settle: here A pays the fee, and signs nothing else.
  const sellerBefore = lamports(seller);
  ok(send(svm, settle(programId, { seller: seller.publicKey, auction, mint, vault, winner: b.publicKey, winnerTokens, bid: bidB, tokenProgram: TOKEN_PROGRAM }, {}), [a]));
  assert.equal(tokenAmount(svm, winnerTokens), 1_000n);
  assert.ok(lamports(seller) > sellerBefore + 2n * SOL, "the bid, and the auction's and vault's rent");
  for (const gone of [auction, vault, bidB]) assert.equal(account(svm, gone)?.lamports ?? 0n, 0n);
});

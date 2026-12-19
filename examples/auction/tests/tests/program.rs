//! auction in Solana's VM: spec.md's examples, one test each. `rattle
//! test` builds the program and runs these (and differential.rs and
//! attacks.rs) with RATTLE_PROGRAM set to it.

mod common;

use common::{ata, T};
use solana_signer::Signer;

const SOL: u64 = 1_000_000_000;

/// spec.md, example 1: A bids 1 SOL, B 1.5; A withdraws; B wins.
#[test]
fn the_highest_bidder_wins_and_the_outbid_withdraw() {
    let mut t = T::new();
    let r = t.rents();
    let seller = t.actor(10 * SOL, 1_000);
    let (a, b) = (t.actor(10 * SOL, 0), t.actor(10 * SOL, 0));
    let x = (seller.pubkey(), 0);
    // The VM doesn't start at slot 0: set it before anything is due.
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, SOL / 10, 100, 10).unwrap();
    assert_eq!(t.lamports(&seller.pubkey()), 10 * SOL - r.auction - r.token_account);
    assert_eq!(t.tokens(&t.vault(&x)), 1_000);
    t.open_bid(&a, &x).unwrap();
    t.open_bid(&b, &x).unwrap();
    t.bid(&a, &x, SOL).unwrap();
    t.bid(&b, &x, SOL + SOL / 2).unwrap();
    t.withdraw(&a, &x).unwrap();
    assert_eq!(t.lamports(&a.pubkey()), 10 * SOL, "the bid and the bid account's rent back");
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
    assert_eq!(t.tokens(&ata(&b.pubkey(), &t.mint)), 1_000);
    assert_eq!(t.lamports(&seller.pubkey()), 10 * SOL + SOL + SOL / 2, "the bid, and the auction's and vault's rent");
    assert_eq!(t.lamports(&b.pubkey()), 10 * SOL - SOL - SOL / 2, "the bid account's rent back");
    for gone in [t.auction(&x), t.vault(&x), t.bid_address(&x, &b.pubkey())] {
        assert_eq!(t.lamports(&gone), 0, "closed");
    }
}

/// spec.md, example 2: each refusal, with its error.
#[test]
fn refuses_low_bids_early_settling_late_bids_and_a_winner_withdrawing() {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let (a, b) = (t.actor(10 * SOL, 0), t.actor(10 * SOL, 0));
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, SOL / 10, 100, 10).unwrap();
    t.open_bid(&a, &x).unwrap();
    t.open_bid(&b, &x).unwrap();
    assert_eq!(t.bid(&a, &x, SOL - 1), Err(Some(6007)), "BelowReserve");
    t.bid(&a, &x, SOL).unwrap();
    assert_eq!(t.bid(&b, &x, SOL + SOL / 10 - 1), Err(Some(6008)), "TooLow");
    t.bid(&b, &x, SOL + SOL / 10).unwrap();
    assert_eq!(t.withdraw(&b, &x), Err(Some(6009)), "StillWinning");
    assert_eq!(t.settle(&x, &b.pubkey()), Err(Some(6010)), "NotEnded");
    assert_eq!(t.open_bid(&seller, &x), Err(Some(6014)), "SellerCannotBid");
    t.warp(100);
    assert_eq!(t.bid(&a, &x, 2 * SOL), Err(Some(6006)), "AuctionEnded");
    assert_eq!(t.settle(&x, &a.pubkey()), Err(Some(6003)), "WrongWinner");
    assert_eq!(t.return_lot(&x), Err(Some(6012)), "HasBids");
}

/// spec.md, example 3: a bid in the last window moves the end.
#[test]
fn a_late_bid_moves_the_end() {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let (a, b) = (t.actor(10 * SOL, 0), t.actor(10 * SOL, 0));
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, SOL / 10, 100, 10).unwrap();
    t.open_bid(&a, &x).unwrap();
    t.open_bid(&b, &x).unwrap();
    t.warp(95);
    t.bid(&a, &x, SOL).unwrap();
    assert_eq!(t.read_auction(&x).unwrap().end_slot, 105);
    t.warp(103);
    t.bid(&b, &x, 2 * SOL).unwrap();
    assert_eq!(t.read_auction(&x).unwrap().end_slot, 113);
    t.warp(105);
    assert_eq!(t.settle(&x, &b.pubkey()), Err(Some(6010)), "NotEnded: it moved");
}

/// spec.md, example 4: no bids; the lot goes back.
#[test]
fn an_unsold_lot_goes_back() {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let a = t.actor(10 * SOL, 0);
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, 1, 50, 0).unwrap();
    t.open_bid(&a, &x).unwrap();
    assert_eq!(t.return_lot(&x), Err(Some(6010)), "NotEnded");
    t.warp(50);
    assert_eq!(t.settle(&x, &a.pubkey()), Err(Some(6011)), "NoBids");
    t.return_lot(&x).unwrap();
    assert_eq!(t.tokens(&ata(&seller.pubkey(), &t.mint)), 1_000);
    assert_eq!(t.lamports(&seller.pubkey()), 10 * SOL);
    assert_eq!(t.lamports(&t.auction(&x)), 0);
    // A's empty bid account is still theirs to close.
    t.withdraw(&a, &x).unwrap();
    assert_eq!(t.lamports(&a.pubkey()), 10 * SOL);
}

/// `withdraw` checks an auction by hand, with a discriminator copied into
/// `src/lib.rt`: it must be the one the compiler writes.
#[test]
fn the_hand_copied_discriminator_is_the_compilers() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib.rt")).unwrap();
    let line = src.lines().find(|l| l.starts_with("const AUCTION_DISCRIMINATOR: u64 = ")).expect("the constant");
    let hex = line.trim_start_matches("const AUCTION_DISCRIMINATOR: u64 = 0x").trim_end_matches(';').replace('_', "");
    let copied = u64::from_str_radix(&hex, 16).unwrap();
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, 1, 100, 0).unwrap();
    let data = t.svm.get_account(&t.auction(&x)).unwrap().data;
    assert_eq!(copied.to_le_bytes(), data[..8], "AUCTION_DISCRIMINATOR in src/lib.rt");
}

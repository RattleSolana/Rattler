//! spec.md's threats, ATK-1 to ATK-15, one test each: what an attacker
//! would try, and that it fails with the error the spec names (or, for
//! the ones the spec allows, that no one loses anything).

mod common;

use common::{ata, token_2022, T, A, AUCTION_SIZE, BID_SIZE};
use solana_account::Account;
use solana_address::Address;
use solana_instruction::AccountMeta;
use solana_keypair::Keypair;
use solana_signer::Signer;

const SOL: u64 = 1_000_000_000;

/// An auction (lot 1,000, reserve 1 SOL, increment 0.1 SOL, ending at
/// slot 100, window 10) with A at 1 SOL and B at 1.5 SOL: B is winning.
/// The seller has 9,000 tokens left for other auctions.
fn live() -> (T, Keypair, Keypair, Keypair, A) {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 10_000);
    let (a, b) = (t.actor(10 * SOL, 0), t.actor(10 * SOL, 0));
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, SOL / 10, 100, 10).unwrap();
    t.open_bid(&a, &x).unwrap();
    t.open_bid(&b, &x).unwrap();
    t.bid(&a, &x, SOL).unwrap();
    t.bid(&b, &x, SOL + SOL / 2).unwrap();
    (t, seller, a, b, x)
}

#[test]
fn atk_1_bidding_or_withdrawing_needs_the_bidders_signature() {
    let (mut t, _, a, b, x) = live();
    // Only the fee payer signs.
    let mut ix = t.bid_ix(&x, &a.pubkey(), 2 * SOL);
    ix.accounts[0] = AccountMeta::new(a.pubkey(), false);
    assert_eq!(t.send(ix, &[]), Err(Some(2002)), "MissingSignature");
    let mut ix = t.withdraw_ix(&x, &b.pubkey());
    ix.accounts[0] = AccountMeta::new(b.pubkey(), false);
    assert_eq!(t.send(ix, &[]), Err(Some(2002)));
    let mut ix = t.open_bid_ix(&x, &Address::new_unique());
    ix.accounts[0].is_signer = false;
    assert_eq!(t.send(ix, &[]), Err(Some(2002)));
}

#[test]
fn atk_2_no_one_withdraws_anothers_bid_or_settles_to_the_wrong_seller() {
    let (mut t, _, a, b, x) = live();
    // B signs, but names A's bid account: its seeds are A's.
    let mut ix = t.withdraw_ix(&x, &b.pubkey());
    ix.accounts[2] = AccountMeta::new(t.bid_address(&x, &a.pubkey()), false);
    assert_eq!(t.send(ix, &[&b]), Err(Some(2008)), "WrongSeeds");
    t.warp(100);
    let mut ix = t.settle_ix(&x, &b.pubkey());
    ix.accounts[0] = AccountMeta::new(a.pubkey(), false);
    assert_eq!(t.send(ix, &[]), Err(Some(6000)), "WrongSeller");
    // A as winner with B's (winning) bid account: the bid's seeds.
    let mut ix = t.settle_ix(&x, &a.pubkey());
    ix.accounts[6] = AccountMeta::new(t.bid_address(&x, &b.pubkey()), false);
    assert_eq!(t.send(ix, &[]), Err(Some(2008)));
    t.settle(&x, &b.pubkey()).unwrap();
}

#[test]
fn atk_3_no_one_creates_anothers_auction() {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let mallory = t.actor(10 * SOL, 1_000);
    let x = (seller.pubkey(), 0);
    t.warp(1);
    // At the seller's address, with Mallory as seller: the seeds.
    let mut ix = t.create_ix(&x, 1_000, SOL, 1, 100, 0);
    ix.accounts[0] = AccountMeta::new(mallory.pubkey(), true);
    ix.accounts[4] = AccountMeta::new(ata(&mallory.pubkey(), &t.mint), false);
    assert_eq!(t.send(ix, &[&mallory]), Err(Some(2008)));
    // With the seller named but not signing.
    let mut ix = t.create_ix(&x, 1_000, SOL, 1, 100, 0);
    ix.accounts[0].is_signer = false;
    assert_eq!(t.send(ix, &[]), Err(Some(2002)));
    t.create(&seller, &x, 1_000, SOL, 1, 100, 0).unwrap();
}

#[test]
fn atk_4_nothing_is_created_twice() {
    let (mut t, seller, a, _, x) = live();
    assert_eq!(t.create(&seller, &x, 1, 1, 1, 200, 0), Err(Some(2015)));
    assert_eq!(t.open_bid(&a, &x), Err(Some(2015)));
    assert_eq!(t.read_bid(&x, &a.pubkey()).unwrap().amount, SOL);
}

#[test]
fn atk_5_lamports_sent_ahead_dont_block_and_go_back() {
    let mut t = T::new();
    let r = t.rents();
    let seller = t.actor(10 * SOL, 1_000);
    let (a, gifts) = (t.actor(10 * SOL, 0), t.actor(10 * SOL, 0));
    let x = (seller.pubkey(), 0);
    t.warp(1);
    // The least a system account can hold: less than any of the rents.
    let g = r.empty;
    for at in [t.auction(&x), t.vault(&x), t.bid_address(&x, &a.pubkey())] {
        t.gift(&gifts, &at, g).unwrap();
    }
    t.create(&seller, &x, 1_000, SOL, 1, 100, 0).unwrap();
    t.open_bid(&a, &x).unwrap();
    assert_eq!(t.lamports(&seller.pubkey()), 10 * SOL - (r.auction - g) - (r.token_account - g), "only the rest of the rent");
    assert_eq!(t.lamports(&a.pubkey()), 10 * SOL - (r.bid - g));
    t.bid(&a, &x, 2 * SOL).unwrap();
    t.warp(100);
    t.settle(&x, &a.pubkey()).unwrap();
    // Each account's lamports, the gift too, go to whoever it closes to.
    assert_eq!(t.lamports(&seller.pubkey()), 10 * SOL + 2 * SOL + 2 * g);
    assert_eq!(t.lamports(&a.pubkey()), 10 * SOL - 2 * SOL + g);
}

/// Bytes of an Auction or Bid, as the program writes them.
fn put(t: &mut T, at: Address, data: Vec<u8>) {
    let lamports = t.svm.minimum_balance_for_rent_exemption(data.len());
    t.svm.set_account(at, Account { lamports, data, owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
}

#[test]
fn atk_6_a_copied_auction_cant_sign_for_the_vault() {
    let (mut t, _, a, b, x) = live();
    t.warp(100);
    // A copy of the auction at another address, naming A as winner, and
    // a bid account for A at the copy's address. Only the program could
    // make these; litesvm puts them there, to test the last check (R-10).
    let copy = Address::new_unique();
    let mut d = t.svm.get_account(&t.auction(&x)).unwrap().data;
    d[8 + 96..8 + 128].copy_from_slice(a.pubkey().as_ref());
    put(&mut t, copy, d);
    let bid = Address::find_program_address(&[b"bid", copy.as_ref(), a.pubkey().as_ref()], &t.id).0;
    let mut bd = t.svm.get_account(&t.bid_address(&x, &b.pubkey())).unwrap().data;
    bd[8..40].copy_from_slice(copy.as_ref());
    bd[40..72].copy_from_slice(a.pubkey().as_ref());
    put(&mut t, bid, bd);
    let mut ix = t.settle_ix(&x, &a.pubkey());
    ix.accounts[1] = AccountMeta::new(copy, false);
    ix.accounts[6] = AccountMeta::new(bid, false);
    assert_eq!(t.send(ix, &[]), Err(Some(6013)), "NotAtItsAddress");
    // A bid account the program doesn't own, or an auction that's a Bid.
    let mut ix = t.settle_ix(&x, &b.pubkey());
    let fake = Address::new_unique();
    let bd = t.svm.get_account(&t.bid_address(&x, &b.pubkey())).unwrap().data;
    t.svm.set_account(fake, Account { lamports: SOL, data: bd, owner: Address::new_unique(), executable: false, rent_epoch: 0 }).unwrap();
    ix.accounts[6] = AccountMeta::new(fake, false);
    assert!(t.send(ix, &[]).is_err());
    let mut ix = t.bid_ix(&x, &a.pubkey(), 3 * SOL);
    ix.accounts[1] = AccountMeta::new(t.bid_address(&x, &a.pubkey()), false);
    assert_eq!(t.send(ix, &[&a]), Err(Some(2005)), "DataTooSmall: a Bid is no Auction");
    t.settle(&x, &b.pubkey()).unwrap();
}

#[test]
fn atk_7_settling_takes_only_the_auctions_vault_and_mint() {
    let (mut t, seller, _, b, x) = live();
    t.warp(100);
    let mut ix = t.settle_ix(&x, &b.pubkey());
    ix.accounts[3] = AccountMeta::new(ata(&seller.pubkey(), &t.mint), false);
    assert_eq!(t.send(ix, &[]), Err(Some(6002)), "WrongVault");
    let other = Address::new_unique();
    t.put_mint(other, common::token());
    let mut ix = t.settle_ix(&x, &b.pubkey());
    ix.accounts[2] = AccountMeta::new_readonly(other, false);
    // The winner's token account isn't of that mint: the `#[token]` check
    // (2009) comes before the auction's `has_one`s.
    assert_eq!(t.send(ix, &[]), Err(Some(2009)), "a #[token] account of another mint");
    // Return, on an auction with bids.
    let mut ix = t.return_lot_ix(&x);
    ix.accounts[3] = AccountMeta::new(ata(&b.pubkey(), &t.mint), false);
    assert_eq!(t.send(ix, &[]), Err(Some(6002)));
    t.settle(&x, &b.pubkey()).unwrap();
}

#[test]
fn atk_8_amounts_at_the_edges() {
    let (mut t, seller, a, _, x) = live();
    assert_eq!(t.bid(&a, &x, u64::MAX), Err(Some(1)), "the system program: not there");
    let y = (seller.pubkey(), 1);
    t.create(&seller, &y, 1, 1, u64::MAX, 100, 0).unwrap();
    t.open_bid(&a, &y).unwrap();
    t.bid(&a, &y, 1).unwrap();
    // Any second bid is short of 1 + u64::MAX, which isn't computed.
    let b = t.actor(10 * SOL, 0);
    t.open_bid(&b, &y).unwrap();
    assert_eq!(t.bid(&b, &y, u64::MAX), Err(Some(6008)), "TooLow");
}

#[test]
fn atk_9_only_spl_token() {
    let (mut t, seller, _, b, x) = live();
    t.warp(100);
    let mut ix = t.settle_ix(&x, &b.pubkey());
    ix.accounts[7] = AccountMeta::new_readonly(token_2022(), false);
    assert_eq!(t.send(ix, &[]), Err(Some(3000)));
    // A Token-2022 mint at create.
    let m = Address::new_unique();
    t.put_mint(m, token_2022());
    t.mint = m;
    let y = (seller.pubkey(), 1);
    assert_eq!(t.create(&seller, &y, 1, 1, 1, 200, 0), Err(Some(3000)));
}

#[test]
fn atk_10_the_winner_cant_take_their_bid_back() {
    let (mut t, _, _, b, x) = live();
    assert_eq!(t.withdraw(&b, &x), Err(Some(6009)), "StillWinning");
    t.warp(100);
    assert_eq!(t.withdraw(&b, &x), Err(Some(6009)));
}

#[test]
fn atk_11_settled_once() {
    let (mut t, _, _, b, x) = live();
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
    assert_eq!(t.settle(&x, &b.pubkey()), Err(Some(2004)));
    assert_eq!(t.return_lot(&x), Err(Some(2004)));
}

#[test]
fn atk_12_a_last_slot_bid_extends_and_a_late_one_is_refused() {
    let (mut t, _, a, _, x) = live();
    t.warp(99);
    t.bid(&a, &x, 2 * SOL).unwrap();
    assert_eq!(t.read_auction(&x).unwrap().end_slot, 109);
    t.warp(109);
    assert_eq!(t.bid(&a, &x, 3 * SOL), Err(Some(6006)), "AuctionEnded");
}

#[test]
fn atk_13_the_seller_gets_the_bid_and_no_more() {
    let (mut t, seller, a, b, x) = live();
    let r = t.rents();
    // SOL sent straight to the auction and to the winning bid account.
    let bid = t.bid_address(&x, &b.pubkey());
    t.gift(&a, &bid, SOL).unwrap();
    let auction = t.auction(&x);
    t.gift(&a, &auction, SOL).unwrap();
    let before = (t.lamports(&seller.pubkey()), t.lamports(&b.pubkey()));
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
    assert_eq!(t.lamports(&seller.pubkey()), before.0 + SOL + SOL / 2 + r.auction + SOL + r.token_account);
    assert_eq!(t.lamports(&b.pubkey()), before.1 + r.bid + SOL);
}

#[test]
fn atk_14_an_old_bid_account_cant_bid_in_a_new_auction_at_its_address() {
    let (mut t, seller, a, b, x) = live();
    let r = t.rents();
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
    // The same seller, mint and id: the same address. A's 1 SOL bid
    // account from the first is still open.
    t.create(&seller, &x, 1_000, SOL, SOL / 10, 200, 0).unwrap();
    assert_eq!(t.bid(&a, &x, SOL), Err(Some(6015)), "StaleBid");
    assert_eq!(t.open_bid(&a, &x), Err(Some(2015)), "it's still there");
    let before = t.lamports(&a.pubkey());
    t.withdraw(&a, &x).unwrap();
    assert_eq!(t.lamports(&a.pubkey()), before + SOL + r.bid);
    t.open_bid(&a, &x).unwrap();
    t.bid(&a, &x, SOL).unwrap();
}

#[test]
fn atk_15_a_closed_token_account_only_delays_settling() {
    let (mut t, seller, _, b, x) = live();
    t.warp(100);
    let at = ata(&b.pubkey(), &t.mint);
    t.svm.set_account(at, Account::default()).unwrap();
    assert!(t.settle(&x, &b.pubkey()).is_err());
    let mint = t.mint;
    t.put_tokens(at, &mint, &b.pubkey(), 0);
    t.settle(&x, &b.pubkey()).unwrap();
    assert_eq!(t.tokens(&at), 1_000);
    // And the seller can't bid at all.
    let y = (seller.pubkey(), 1);
    t.create(&seller, &y, 1, 1, 1, 200, 0).unwrap();
    assert_eq!(t.open_bid(&seller, &y), Err(Some(6014)));
    let _ = (AUCTION_SIZE, BID_SIZE);
}

/// spec.md §7 and R-12: the mint's freeze authority (who may be the
/// seller) freezes the vault. Settling fails; the winner's SOL stays put
/// for GRACE slots after the end, then they can take it back, and once
/// the vault thaws the seller gets the lot back.
#[test]
fn atk_18_a_frozen_vault_holds_the_winners_sol_only_until_grace() {
    let (mut t, seller, a, b, x) = live();
    let r = t.rents();
    t.warp(100);
    let vault = t.vault(&x);
    let mut acc = t.svm.get_account(&vault).unwrap();
    acc.data[108] = 2; // frozen, as SPL Token's FreezeAccount leaves it
    t.svm.set_account(vault, acc.clone()).unwrap();
    assert_eq!(t.settle(&x, &b.pubkey()), Err(Some(17)), "SPL Token: AccountFrozen");
    t.withdraw(&a, &x).unwrap();
    t.warp(100 + model::GRACE - 1);
    assert_eq!(t.withdraw(&b, &x), Err(Some(6009)), "StillWinning, within the grace");
    t.warp(100 + model::GRACE);
    let before = t.lamports(&b.pubkey());
    t.withdraw(&b, &x).unwrap();
    assert_eq!(t.lamports(&b.pubkey()), before + SOL + SOL / 2 + r.bid, "the whole bid back");
    let auction = t.read_auction(&x).unwrap();
    assert_eq!(auction.highest, None, "no bids left");
    assert_eq!(t.settle(&x, &b.pubkey()), Err(Some(2004)), "the winning bid account is gone");
    acc.data[108] = 1;
    t.svm.set_account(vault, acc).unwrap();
    t.return_lot(&x).unwrap();
    assert_eq!(t.tokens(&ata(&seller.pubkey(), &t.mint)), 10_000);
}

/// R-12 doesn't let a winner back out while anyone can settle: within the
/// grace, anyone settles, and then there's no bid to take back.
#[test]
fn atk_18_anyone_can_settle_within_the_grace() {
    let (mut t, _, _, b, x) = live();
    t.warp(100 + model::GRACE - 1);
    t.settle(&x, &b.pubkey()).unwrap();
    t.warp(100 + model::GRACE);
    assert_eq!(t.withdraw(&b, &x), Err(Some(2004)), "settled: the bid account is gone");
}

/// A program deployed at a recipient's key. At the seller's, the runtime
/// refuses settle's lamport moves (UnbalancedInstruction, no code), so
/// settling fails: R-12 frees the winner's SOL after the grace. At the
/// winner's, settling works.
#[test]
fn atk_19_a_program_at_the_sellers_key_blocks_settling_until_grace() {
    let (mut t, seller, _, b, x) = live();
    harness::add_program(&mut t.svm, seller.pubkey());
    assert!(t.svm.get_account(&seller.pubkey()).unwrap().executable);
    t.warp(100);
    assert_eq!(t.settle(&x, &b.pubkey()), Err(None));
    t.warp(100 + model::GRACE);
    t.withdraw(&b, &x).unwrap();

    let (mut t, _, _, b, x) = live();
    harness::add_program(&mut t.svm, b.pubkey());
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
    assert_eq!(t.tokens(&ata(&b.pubkey(), &t.mint)), 1_000);
}

/// L-1 of the review: one party with two keys outbidding itself in each
/// last window. Each bid must raise the price by 1% (R-5), and the end
/// stops at the end create set plus MAX_EXTENSION (R-6).
#[test]
fn atk_17_self_outbidding_extends_the_end_only_so_far_and_costs_each_time() {
    let mut t = T::new();
    let seller = t.actor(10 * SOL, 1_000);
    let keys = [t.actor(100 * SOL, 0), t.actor(100 * SOL, 0)];
    let x = (seller.pubkey(), 0);
    t.warp(1);
    t.create(&seller, &x, 1_000, SOL, 1, 100, model::MAX_WINDOW).unwrap();
    for k in &keys {
        t.open_bid(k, &x).unwrap();
    }
    let latest = 100 + model::MAX_EXTENSION;
    let mut price = SOL;
    let mut n = 0;
    loop {
        let a = t.read_auction(&x).unwrap();
        assert!(a.end_slot <= latest);
        t.warp(a.end_slot - 1);
        let k = &keys[n % 2];
        if n > 0 {
            // The increment (1 lamport) isn't enough: 1% of the bid is.
            assert_eq!(t.bid(k, &x, price + 1), Err(Some(6008)), "TooLow");
            price += price / 100;
        }
        t.bid(k, &x, price).unwrap();
        n += 1;
        if t.read_auction(&x).unwrap().end_slot == a.end_slot {
            break;
        }
    }
    assert_eq!(t.read_auction(&x).unwrap().end_slot, latest);
    assert!(n < 30, "{n} bids");
    assert!(price > SOL + SOL / 4, "the price rose by a quarter: {price}");
    t.warp(latest);
    assert_eq!(t.bid(&keys[0], &x, 2 * price), Err(Some(6006)), "AuctionEnded");
}

/// Tokens sent straight to the vault, more than the lot.
#[test]
fn atk_16_tokens_sent_to_the_vault_dont_block_settling() {
    let (mut t, _, _, b, x) = live();
    let vault = t.vault(&x);
    let mut acc = t.svm.get_account(&vault).unwrap();
    acc.data[64..72].copy_from_slice(&1_001u64.to_le_bytes());
    t.svm.set_account(vault, acc).unwrap();
    t.warp(100);
    t.settle(&x, &b.pubkey()).unwrap();
}

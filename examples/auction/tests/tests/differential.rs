//! The program against its reference model (model/): random sequences of
//! every instruction, and lamports sent straight to the program's
//! accounts, by three actors on each other's auctions, with slots moving
//! on, go through both. After every step the results must match (success,
//! or the same error code), every auction and bid account, every actor's
//! lamports and tokens must be what the model holds, and the model's
//! invariants must hold. An overflow in the model fails the test: the
//! spec says none can happen.
//!
//! A failure prints the case's seed and step, and the steps that led
//! there; `DIFF_SEED=<seed> rattle test differential` runs just that case.
//! `DIFF_CASES=<n>` runs more cases.

mod common;

use common::{ata, T};
use model::{check_step, AuctionKey, Error, Ix, Model, To};
use solana_keypair::Keypair;
use solana_signer::Signer;
use std::collections::BTreeMap;

const SOL: u64 = 1_000_000_000;
const STEPS: usize = 120;
const IDS: u64 = 2;
const LAMPORTS: u64 = 100 * SOL;
const TOKENS: u64 = 1_000_000;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A bid's total: just enough, one short, far more, all the bidder's
/// lamports and the edges around them (the runtime's rent rule), the
/// edges of a u64.
fn total(rng: &mut Rng, m: &Model, a: &AuctionKey, bidder: [u8; 32]) -> u64 {
    let Some(x) = m.auctions.get(a) else { return rng.below(10 * SOL) };
    let floor = x.highest.map_or(x.reserve, |(_, h)| h.saturating_add(x.increment.max(h / model::RAISE_DIVISOR)));
    let own = m.bids.get(&(*a, bidder)).map_or(0, |b| b.amount);
    let all = own.saturating_add(m.lamports[&bidder]);
    match rng.below(12) {
        0 => floor,
        1 => floor.saturating_sub(1),
        2 => floor.saturating_add(rng.below(SOL)),
        3 => all,
        4 => all.saturating_sub(1),
        5 => all.saturating_add(1),
        6 => all.saturating_sub(m.rents.empty),
        7 => u64::MAX,
        8 => x.reserve.saturating_sub(1),
        _ => floor.saturating_add(rng.below(1_000)),
    }
}

/// One step: who signs, which auction, and what. Mostly accounts that
/// exist, signed by whoever the instruction needs; sometimes anything, to
/// reach the refusals.
fn pick(rng: &mut Rng, m: &Model, keys: &[[u8; 32]]) -> (usize, AuctionKey, Ix) {
    let n = keys.len() as u64;
    let bids: Vec<_> = m.bids.keys().copied().collect();
    // A bid or withdrawal: mostly an open bid account, by its bidder.
    let mut kind = rng.below(14);
    // No bid account yet: open one instead.
    if matches!(kind, 4..=9) && bids.is_empty() && rng.below(4) != 0 {
        kind = 2;
    }
    let live: Vec<_> = m.auctions.iter().filter(|(_, x)| m.slot < x.end_slot).map(|(k, _)| *k).collect();
    let ended: Vec<_> = m.auctions.iter().filter(|(_, x)| m.slot >= x.end_slot).map(|(k, _)| *k).collect();
    // Opening a bid: mostly in a live auction, by someone but its seller.
    if matches!(kind, 2 | 3) && !live.is_empty() && rng.below(5) != 0 {
        let a = live[rng.below(live.len() as u64) as usize];
        let others: Vec<_> = (0..keys.len()).filter(|i| keys[*i] != a.0).collect();
        let s = others[rng.below(others.len() as u64) as usize];
        return (s, a, Ix::OpenBid);
    }
    // Settling or returning: mostly an auction that has ended.
    if matches!(kind, 10..=12) && !ended.is_empty() && rng.below(4) != 0 {
        let a = ended[rng.below(ended.len() as u64) as usize];
        let s = rng.below(n) as usize;
        if kind == 12 {
            return (s, a, Ix::ReturnLot);
        }
        let winner = match m.auctions[&a].highest {
            Some((w, _)) if rng.below(4) != 0 => w,
            _ => keys[rng.below(n) as usize],
        };
        return (s, a, Ix::Settle { winner });
    }
    if matches!(kind, 4..=9) && !bids.is_empty() && rng.below(5) != 0 {
        let (a, bidder) = bids[rng.below(bids.len() as u64) as usize];
        let s = keys.iter().position(|k| *k == bidder).unwrap();
        let ix = if kind <= 7 { Ix::Bid(total(rng, m, &a, bidder)) } else { Ix::Withdraw };
        return (s, a, ix);
    }
    let s = rng.below(n) as usize;
    let me = keys[s];
    let existing: Vec<_> = m.auctions.keys().copied().collect();
    let some = |rng: &mut Rng| -> AuctionKey {
        if !existing.is_empty() && rng.below(5) != 0 {
            existing[rng.below(existing.len() as u64) as usize]
        } else {
            (keys[rng.below(n) as usize], rng.below(IDS))
        }
    };
    let ix = match kind {
        0 | 1 => {
            let end = m.slot + match rng.below(4) {
                0 => 0,
                1 => 1,
                2 => model::MAX_DURATION + 1,
                _ => 1 + rng.below(30),
            };
            let window = match rng.below(4) {
                0 => 0,
                1 => model::MAX_WINDOW + 1,
                _ => rng.below(8),
            };
            let reserve = if rng.below(8) == 0 { 0 } else { 1 + rng.below(3 * SOL) };
            let increment = match rng.below(8) {
                0 => 0,
                1 => u64::MAX,
                _ => 1 + rng.below(SOL),
            };
            let lot = if rng.below(10) == 0 { 0 } else { 1 + rng.below(TOKENS) };
            // Half the time, again at the address of a settled auction whose
            // losing bid accounts are still open (spec: R-11, ATK-14).
            let orphans: Vec<_> = m.bids.keys().map(|(a, _)| *a).filter(|a| !m.auctions.contains_key(a)).collect();
            if !orphans.is_empty() && rng.below(2) == 0 {
                let a = orphans[rng.below(orphans.len() as u64) as usize];
                let s = keys.iter().position(|k| *k == a.0).unwrap();
                return (s, a, Ix::Create { lot: 1 + rng.below(TOKENS / 4), reserve: 1 + rng.below(SOL), increment: 1 + rng.below(SOL), end_slot: m.slot + 1 + rng.below(30), window });
            }
            return (s, (me, rng.below(IDS)), Ix::Create { lot, reserve, increment, end_slot: end, window });
        }
        2 | 3 => Ix::OpenBid,
        4..=7 => {
            let a = some(rng);
            return (s, a, Ix::Bid(total(rng, m, &a, me)));
        }
        8 | 9 => Ix::Withdraw,
        10 | 11 => {
            let a = some(rng);
            let winner = match m.auctions.get(&a).and_then(|x| x.highest) {
                Some((w, _)) if rng.below(4) != 0 => w,
                _ => keys[rng.below(n) as usize],
            };
            return (s, a, Ix::Settle { winner });
        }
        12 => Ix::ReturnLot,
        _ => {
            if existing.is_empty() {
                return pick(rng, m, keys);
            }
            let a = existing[rng.below(existing.len() as u64) as usize];
            // Tokens straight to the vault (spec: ATK-16).
            if rng.below(3) == 0 {
                let n = if rng.below(4) == 0 { m.tokens[&me] } else { 1 + rng.below(10) };
                return (s, a, Ix::GiftTokens(n));
            }
            let bids: Vec<_> = m.bids.keys().filter(|(x, _)| *x == a).map(|(_, b)| *b).collect();
            let to = if bids.is_empty() || rng.below(2) == 0 { To::Auction } else { To::Bid(bids[rng.below(bids.len() as u64) as usize]) };
            let amount = match rng.below(4) {
                0 => m.lamports[&me],
                1 => m.lamports[&me].saturating_sub(1),
                _ => 1 + rng.below(SOL),
            };
            return (s, a, Ix::Gift(to, amount));
        }
    };
    (s, some(rng), ix)
}

fn run(t: &mut T, actors: &[Keypair], s: usize, a: &common::A, ix: Ix, key: impl Fn(&[u8; 32]) -> solana_address::Address) -> common::Outcome {
    let me = &actors[s];
    match ix {
        Ix::Create { lot, reserve, increment, end_slot, window } => t.create(me, a, lot, reserve, increment, end_slot, window),
        Ix::OpenBid => t.open_bid(me, a),
        Ix::Bid(n) => t.bid(me, a, n),
        Ix::Withdraw => t.withdraw(me, a),
        Ix::Settle { winner } => t.settle(a, &key(&winner)),
        Ix::ReturnLot => t.return_lot(a),
        Ix::Gift(To::Auction, n) => {
            let to = t.auction(a);
            t.gift(me, &to, n)
        }
        Ix::Gift(To::Bid(b), n) => {
            let to = t.bid_address(a, &key(&b));
            t.gift(me, &to, n)
        }
        Ix::GiftTokens(n) => t.gift_tokens(me, a, n),
    }
}

type Seen = BTreeMap<String, u32>;

fn case(seed: u64, seen: &mut Seen) {
    let mut rng = Rng(seed);
    // The case's keys depend only on its seed: it replays alone.
    harness::restart_keys(seed);
    let mut t = T::new();
    let actors: Vec<Keypair> = (0..3).map(|_| t.actor(LAMPORTS, TOKENS)).collect();
    let keys: Vec<[u8; 32]> = actors.iter().map(|k| k.pubkey().to_bytes()).collect();
    let key = |k: &[u8; 32]| actors[keys.iter().position(|x| x == k).unwrap()].pubkey();
    let mut m = Model::new(t.rents(), &keys.iter().map(|k| (*k, LAMPORTS, TOKENS)).collect::<Vec<_>>());
    let supply = {
        let (l, tk) = m.supply();
        (l, tk)
    };
    t.warp(1);
    m.slot = 1;
    let mut history = vec![];
    for step in 0..STEPS {
        if rng.below(3) == 0 {
            // Now and then, past every end and its grace (R-12).
            m.slot += if rng.below(40) == 0 { model::GRACE + rng.below(3) } else { rng.below(6) };
            t.warp(m.slot);
        }
        let (s, a, ix) = pick(&mut rng, &m, &keys);
        let addr_a = (key(&a.0), a.1);
        let before = m.clone();
        let model = m.apply(keys[s], a, ix);
        let want = model.map_err(|e| e.code());
        let got = run(&mut t, &actors, s, &addr_a, ix, key);
        let name = format!("{ix:?}");
        let mut kind = name.split([' ', '(']).next().unwrap().to_string();
        if ix == Ix::Withdraw && before.auctions.get(&a).and_then(|x| x.highest).map(|(k, _)| k) == Some(keys[s]) {
            kind += " (highest bidder)";
        }
        *seen.entry(format!("{kind} -> {want:?}")).or_default() += 1;
        let who = |x: &[u8; 32]| keys.iter().position(|y| y == x).unwrap();
        history.push(format!("  {step} @ slot {}: {s} on auction {}#{}: {ix:?} -> model {model:?}, program {got:?}", m.slot, who(&a.0), a.1));
        // The steps so far, and the last failed transaction's logs.
        let fail = |why: String| panic!("seed {seed}, step {step}: {why}\n{}\nlast failed transaction: {}", history.join("\n"), harness::last_failure());
        if model == Err(Error::Aborted) {
            fail("the model overflowed, which the spec says can't happen".into());
        }
        if got != want {
            fail("the program and the model disagree".into());
        }
        if let Err(e) = m.check_invariants(supply).and_then(|_| check_step(&before, &m)) {
            fail(e);
        }
        for (i, k) in actors.iter().enumerate() {
            let (l, tk) = (t.lamports(&k.pubkey()), t.tokens(&ata(&k.pubkey(), &t.mint)));
            if (l, tk) != (m.lamports[&keys[i]], m.tokens[&keys[i]]) {
                fail(format!("{i}: program {l} lamports, {tk} tokens; model {}, {}", m.lamports[&keys[i]], m.tokens[&keys[i]]));
            }
        }
        for ak in before.auctions.keys().chain(m.auctions.keys()) {
            let x = (key(&ak.0), ak.1);
            let (got, want) = (t.read_auction(&x), m.auctions.get(ak));
            if got.as_ref() != want {
                fail(format!("auction {ak:?}: program {got:?}, model {want:?}"));
            }
        }
        for (ak, b) in before.bids.keys().chain(m.bids.keys()) {
            let x = (key(&ak.0), ak.1);
            let (got, want) = (t.read_bid(&x, &key(b)), m.bids.get(&(*ak, *b)));
            if got.as_ref() != want {
                fail(format!("bid {ak:?} {b:?}: program {got:?}, model {want:?}"));
            }
        }
    }
}

#[test]
fn differential_the_program_matches_the_model() {
    let mut seen = Seen::new();
    if let Some(seed) = std::env::var("DIFF_SEED").ok().and_then(|s| s.parse().ok()) {
        return case(seed, &mut seen);
    }
    let cases: u64 = std::env::var("DIFF_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(64);
    for seed in 0..cases {
        case(seed, &mut seen);
    }
    eprintln!("{seen:#?}");
    // Every success, and every refusal the spec names, must be reached.
    let want = [
        "Create -> Ok(())",
        "OpenBid -> Ok(())",
        "Bid -> Ok(())",
        "Withdraw -> Ok(())",
        "Settle -> Ok(())",
        "ReturnLot -> Ok(())",
        "Gift -> Ok(())",
        "Create -> Err(Some(2015))",
        "Create -> Err(Some(6004))",
        "Create -> Err(Some(6005))",
        "OpenBid -> Err(Some(6006))",
        "OpenBid -> Err(Some(6014))",
        "OpenBid -> Err(Some(2015))",
        "Bid -> Err(Some(6006))",
        "Bid -> Err(Some(6007))",
        "Bid -> Err(Some(6008))",
        "Bid -> Err(Some(1))",
        "Bid -> Err(Some(6015))",
        "Bid -> Err(None)",
        "Withdraw (highest bidder) -> Ok(())",
        "Withdraw (highest bidder) -> Err(Some(6009))",
        "Settle -> Err(Some(6010))",
        "Settle -> Err(Some(6011))",
        "Settle -> Err(Some(6003))",
        "ReturnLot -> Err(Some(6012))",
        "Gift -> Err(None)",
        "GiftTokens -> Ok(())",
    ];
    let missing: Vec<_> = want.iter().filter(|w| !seen.contains_key(**w)).collect();
    assert!(missing.is_empty(), "the cases never reached {missing:?}");
}

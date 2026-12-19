//! The program against its reference model (model/): random sequences of
//! creates, tranches, claims, revokes, closes and transfers straight to a
//! vault, by three actors on each other's grants, with slots moving on
//! between them, go through both. After every step the results must match
//! (success, or the same error code), every grant and every token balance
//! must be what the model holds, and the model's invariants must hold.
//!
//! The amounts reach the edges of a u64: one actor holds nearly all of a
//! mint whose supply is u64::MAX, and amounts are drawn near it, so a
//! total that could overflow does. The model aborts where the program
//! would; the spec says nothing can, so a model abort fails the test.
//!
//! A failure prints the case's seed and step, and the steps that led
//! there; `DIFF_SEED=<seed> rattle test differential` runs just that case.
//! `DIFF_CASES=<n>` runs more cases.

mod common;

use common::{ata, T};
use model::{check_step, Error, GrantKey, Ix, Model};
use solana_keypair::Keypair;
use solana_signer::Signer;
use std::collections::BTreeMap;

/// Steps in a case.
const STEPS: usize = 120;

/// The grant ids the cases use.
const IDS: u64 = 2;

/// What the actors start with: the first nearly all of the supply.
const HOLDINGS: [u64; 3] = [u64::MAX - 2_000_000, 1_000_000, 1_000_000];

/// A small, seedable random number generator (splitmix64): the same seed
/// gives the same case on every machine.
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

/// An amount: the edges (0, 1, all the signer holds and one more, the
/// biggest a u64 holds, past half of it), anything, or small.
fn amount(rng: &mut Rng, held: u64) -> u64 {
    match rng.below(12) {
        0 => 0,
        1 => 1,
        2 => held,
        3 => held.saturating_add(1),
        4 => u64::MAX,
        5 => u64::MAX / 2 + 1,
        6 => held / 2 + 1,
        7 => rng.next(),
        _ => 1 + rng.below(1_000),
    }
}

/// An unlock slot: past, now, or soon, so steps cross it.
fn unlock(rng: &mut Rng, now: u64) -> u64 {
    match rng.below(5) {
        0 => 0,
        1 => now,
        2 => now + 1,
        _ => now + rng.below(20),
    }
}

/// One step: who signs, which grant, and what. Mostly a grant that
/// exists, signed by the role the instruction needs; sometimes any grant
/// and any signer, to reach the refusals.
fn pick(rng: &mut Rng, m: &Model, keys: &[[u8; 32]]) -> (usize, GrantKey, Ix) {
    let n = keys.len() as u64;
    let any = |rng: &mut Rng| keys[rng.below(n) as usize];
    let ix = match rng.below(10) {
        0 => Ix::Create,
        1..=3 => Ix::AddTranche { unlock_slot: 0, amount: 0 },
        4 | 5 => Ix::Claim,
        6 | 7 => Ix::Revoke,
        8 => Ix::Close,
        _ => Ix::Donate(0),
    };
    let existing: Vec<_> = m.grants.keys().copied().collect();
    // A transfer to a vault needs the vault: only to grants that exist.
    let k = if !existing.is_empty() && (matches!(ix, Ix::Donate(_)) || (ix != Ix::Create && rng.below(5) != 0)) {
        // Half the time the first grant, so some grants fill up.
        if rng.below(2) == 0 { existing[0] } else { existing[rng.below(existing.len() as u64) as usize] }
    } else {
        (any(rng), any(rng), rng.below(IDS))
    };
    if matches!(ix, Ix::Donate(_)) && existing.is_empty() {
        return pick(rng, m, keys);
    }
    let role = if ix == Ix::Claim { k.1 } else { k.0 };
    let signer = if rng.below(6) == 0 || matches!(ix, Ix::Donate(_)) { any(rng) } else { role };
    let s = keys.iter().position(|x| *x == signer).unwrap();
    let held = m.balances[&signer];
    let ix = match ix {
        Ix::AddTranche { .. } => Ix::AddTranche { unlock_slot: unlock(rng, m.slot), amount: amount(rng, held) },
        Ix::Donate(_) => Ix::Donate(amount(rng, held)),
        ix => ix,
    };
    // Create's grant comes from its signer: it opens only its own.
    let k = if ix == Ix::Create { (signer, k.1, k.2) } else { k };
    (s, k, ix)
}

/// The same step on the program.
fn run(t: &mut T, s: &Keypair, g: &common::G, ix: Ix) -> common::Outcome {
    match ix {
        Ix::Create => t.create(s, g),
        Ix::AddTranche { unlock_slot, amount } => t.add(s, g, unlock_slot, amount),
        Ix::Claim => t.claim(s, g),
        Ix::Revoke => t.revoke(s, g),
        Ix::Close => t.close(s, g),
        Ix::Donate(n) => t.donate(s, g, n),
    }
}

/// How often each instruction ended each way, over every case.
type Seen = BTreeMap<String, u32>;

fn case(seed: u64, steps: usize, seen: &mut Seen) {
    let mut rng = Rng(seed);
    // The case's keys depend only on its seed: it replays alone.
    harness::restart_keys(seed);
    let mut t = T::new();
    let actors: Vec<Keypair> = HOLDINGS.iter().map(|n| t.funded(*n)).collect();
    let keys: Vec<_> = actors.iter().map(|a| a.pubkey().to_bytes()).collect();
    let addr = |k: &[u8; 32]| actors.iter().find(|a| a.pubkey().to_bytes() == *k).unwrap().pubkey();
    let mut m = Model::new(&keys.iter().copied().zip(HOLDINGS).collect::<Vec<_>>());
    t.warp(1);
    m.slot = 1;
    let mut history = vec![];
    for step in 0..steps {
        // Time moves on, sometimes by more than a tranche's spread.
        if rng.below(3) == 0 {
            m.slot += rng.below(8);
            t.warp(m.slot);
        }
        let (s, k, ix) = pick(&mut rng, &m, &keys);
        let g = (addr(&k.0), addr(&k.1), k.2);
        let before = m.clone();
        let model = m.apply(keys[s], k, ix);
        let want = model.map_err(|e| e.code());
        let got = run(&mut t, &actors[s], &g, ix);
        let name = format!("{ix:?}");
        *seen.entry(format!("{} -> {want:?}", name.split([' ', '(']).next().unwrap())).or_default() += 1;
        let who = |x: &[u8; 32]| keys.iter().position(|y| y == x).unwrap();
        history.push(format!("  {step} @ slot {}: {s} on grant {}->{} #{}: {ix:?} -> model {model:?}, program {got:?}", m.slot, who(&k.0), who(&k.1), k.2));
        // The steps so far, and the last failed transaction's logs.
        let fail = |why: String| panic!("seed {seed}, step {step}: {why}\n{}\nlast failed transaction: {}", history.join("\n"), harness::last_failure());
        if model == Err(Error::Aborted) {
            fail("the model overflowed, which the spec says can't happen".into());
        }
        if got != want {
            fail("the program and the model disagree".into());
        }
        if let Err(e) = m.check_invariants().and_then(|_| check_step(&before, &m)) {
            fail(e);
        }
        for (i, a) in actors.iter().enumerate() {
            let have = t.balance(&ata(&a.pubkey(), &t.mint));
            if have != m.balances[&keys[i]] {
                fail(format!("{i}'s tokens: program {have}, model {}", m.balances[&keys[i]]));
            }
        }
        for gk in before.grants.keys().chain(m.grants.keys()) {
            let g = (addr(&gk.0), addr(&gk.1), gk.2);
            let (got, want) = (t.read(&g), m.grants.get(gk));
            if got.as_ref() != want {
                fail(format!("grant {gk:?}: program {got:?}, model {want:?}"));
            }
        }
    }
}

#[test]
fn differential_the_program_matches_the_model() {
    let mut seen = Seen::new();
    if let Some(seed) = std::env::var("DIFF_SEED").ok().and_then(|s| s.parse().ok()) {
        return case(seed, STEPS, &mut seen);
    }
    let cases: u64 = std::env::var("DIFF_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    for seed in 0..cases {
        case(seed, STEPS, &mut seen);
    }
    // A comparison that never reaches an outcome says nothing about it:
    // every instruction must have succeeded, and every rule in the spec
    // must have refused something.
    eprintln!("{seen:#?}");
    let want = [
        "Create -> Ok(())",
        "AddTranche -> Ok(())",
        "Claim -> Ok(())",
        "Revoke -> Ok(())",
        "Close -> Ok(())",
        "Donate -> Ok(())",
        "Create -> Err(Some(2015))",
        "Create -> Err(Some(2001))",
        "AddTranche -> Err(Some(6000))",
        "AddTranche -> Err(Some(6004))",
        "AddTranche -> Err(Some(6005))",
        "AddTranche -> Err(Some(1))",
        "Claim -> Err(Some(6001))",
        "Claim -> Err(Some(6006))",
        "Claim -> Err(Some(2004))",
        "Revoke -> Err(Some(6000))",
        "Revoke -> Err(Some(6007))",
        "Close -> Err(Some(6000))",
        "Close -> Err(Some(6009))",
    ];
    for w in want {
        assert!(seen.contains_key(w), "the cases never reached {w}");
    }
}

//! The program against its reference model (model/): random sequences of
//! creates, tranches, claims and revokes, by three actors on each other's
//! grants, with slots moving on between them, go through both. After
//! every step the results must match (success, or the same error code),
//! every grant and every token balance must be what the model holds, and
//! the model's invariants must hold.
//!
//! A failure prints the case's seed and step, and the steps that led
//! there; `DIFF_SEED=<seed> rattle test differential` runs just that case.
//! `DIFF_CASES=<n>` runs more cases.

mod common;

use common::{ata, T};
use model::{check_step, Ix, Model};
use std::collections::BTreeMap;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// Steps in a case.
const STEPS: usize = 100;

/// What each actor starts with.
const TOKENS: u64 = 1_000_000;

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

/// An amount: the edges (0, 1, all the signer holds, one more, anything),
/// else small, so grants fill up.
fn amount(rng: &mut Rng, held: u64) -> u64 {
    match rng.below(10) {
        0 => 0,
        1 => 1,
        2 => held,
        3 => held + 1,
        4 => rng.next(),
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

/// One step: who signs, which grant (grantor, beneficiary), and what.
/// Mostly a grant that exists, signed by the role the instruction needs;
/// sometimes any grant and any signer, to reach the refusals.
fn pick(rng: &mut Rng, m: &Model, keys: &[[u8; 32]]) -> (usize, usize, usize, Ix) {
    let n = keys.len() as u64;
    let any = |rng: &mut Rng| rng.below(n) as usize;
    let index = |k: &[u8; 32]| keys.iter().position(|x| x == k).unwrap();
    let ix = match rng.below(8) {
        0 => Ix::Create,
        1..=3 => Ix::AddTranche { unlock_slot: 0, amount: 0 },
        4 | 5 => Ix::Claim,
        _ => Ix::Revoke,
    };
    let existing: Vec<_> = m.grants.keys().collect();
    let (g, b) = if ix != Ix::Create && !existing.is_empty() && rng.below(5) != 0 {
        // Half the time the first grant, so some grants fill up.
        let (g, b) = if rng.below(2) == 0 { existing[0] } else { existing[rng.below(existing.len() as u64) as usize] };
        (index(g), index(b))
    } else {
        (any(rng), any(rng))
    };
    let role = if ix == Ix::Claim { b } else { g };
    let s = if rng.below(6) == 0 { any(rng) } else { role };
    let ix = match ix {
        Ix::AddTranche { .. } => Ix::AddTranche { unlock_slot: unlock(rng, m.slot), amount: amount(rng, m.balances[&keys[s]]) },
        ix => ix,
    };
    // Create's grant comes from its signer: it opens only its own.
    let g = if ix == Ix::Create { s } else { g };
    (s, g, b, ix)
}

/// The same step on the program.
fn run(t: &mut T, s: &Keypair, g: &Keypair, b: &Keypair, ix: Ix) -> common::Outcome {
    let (g, b) = (g.pubkey(), b.pubkey());
    match ix {
        Ix::Create => t.create(s, &b),
        Ix::AddTranche { unlock_slot, amount } => t.add(s, &g, &b, unlock_slot, amount),
        Ix::Claim => t.claim(s, &g, &b),
        Ix::Revoke => t.revoke(s, &g, &b),
    }
}

/// How often each instruction ended each way, over every case.
type Seen = BTreeMap<String, u32>;

fn case(seed: u64, steps: usize, seen: &mut Seen) {
    let mut rng = Rng(seed);
    let mut t = T::new();
    let actors: Vec<Keypair> = (0..3).map(|_| t.funded(TOKENS)).collect();
    let keys: Vec<_> = actors.iter().map(|a| a.pubkey().to_bytes()).collect();
    let mut m = Model::new(&keys, TOKENS);
    t.warp(1);
    m.slot = 1;
    let mut history = vec![];
    for step in 0..steps {
        // Time moves on, sometimes by more than a tranche's spread.
        if rng.below(3) == 0 {
            m.slot += rng.below(8);
            t.warp(m.slot);
        }
        let (s, g, b, ix) = pick(&mut rng, &m, &keys);
        let before = m.clone();
        let want = m.apply(keys[s], keys[g], keys[b], ix).map_err(|e| Some(e.code()));
        let got = run(&mut t, &actors[s], &actors[g], &actors[b], ix);
        let name = format!("{ix:?}");
        *seen.entry(format!("{} -> {want:?}", name.split(' ').next().unwrap())).or_default() += 1;
        history.push(format!("  {step} @ slot {}: {s} on {g}->{b}: {ix:?} -> model {want:?}, program {got:?}", m.slot));
        let fail = |why: String| panic!("seed {seed}, step {step}: {why}\n{}", history.join("\n"));
        if got != want {
            fail("the program and the model disagree".into());
        }
        if let Err(e) = m.check_invariants().and_then(|_| check_step(&before, &m)) {
            fail(e);
        }
        for (i, a) in actors.iter().enumerate() {
            let k = a.pubkey();
            if t.balance(&ata(&k, &t.mint)) != m.balances[&keys[i]] {
                fail(format!("{i}'s tokens: program {}, model {}", t.balance(&ata(&k, &t.mint)), m.balances[&keys[i]]));
            }
            for (j, c) in actors.iter().enumerate() {
                let (got, want) = (t.read(&k, &c.pubkey()), m.grants.get(&(keys[i], keys[j])));
                if got.as_ref() != want {
                    fail(format!("grant {i}->{j}: program {got:?}, model {want:?}"));
                }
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
        "Create -> Err(Some(2015))",
        "Create -> Err(Some(2001))",
        "AddTranche -> Err(Some(6000))",
        "AddTranche -> Err(Some(6004))",
        "AddTranche -> Err(Some(6005))",
        "AddTranche -> Err(Some(1))",
        "Claim -> Err(Some(6001))",
        "Claim -> Err(Some(6006))",
        "Revoke -> Err(Some(6000))",
        "Revoke -> Err(Some(6007))",
        "Claim -> Err(Some(2004))",
    ];
    for w in want {
        assert!(seen.contains_key(w), "the cases never reached {w}");
    }
}

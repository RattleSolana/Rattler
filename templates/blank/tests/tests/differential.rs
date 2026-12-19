//! The program against its reference model (model/): random sequences of
//! instructions, from several signers, with amounts chosen near the
//! edges, go through both. After every step the results must match
//! (success, or the same error code), the accounts must hold what the
//! model holds, and the model's invariants must hold.
//!
//! A failure prints the case's seed and step, and the steps that led
//! there; `DIFF_SEED=<seed> rattle test differential` runs just that case.
//! `DIFF_CASES=<n>` runs more cases (the default is quick enough to run on
//! every change).
//!
//! When you replace the example: keep the loop, change `pick` (what an
//! instruction can be) and `run` (how to send it), and compare whatever
//! state your spec has.

mod common;

use common::T;
use model::{Error, Ix, Model, CAP};
use solana_keypair::Keypair;
use solana_signer::Signer;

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

/// An amount: mostly at the edges, where bugs are (0, 1, the cap, just
/// past what's held, and the edges of a u64 itself, where an unchecked
/// sum would wrap), sometimes anything. Draw amounts as large as the
/// program accepts: a model and a program that agree on small numbers can
/// still disagree near u64::MAX.
fn amount(rng: &mut Rng, held: u64) -> u64 {
    match rng.below(10) {
        0 => 0,
        1 => 1,
        2 => CAP,
        3 => CAP - held,
        4 => CAP - held + 1,
        5 => held,
        6 => held.saturating_add(1),
        7 => u64::MAX,
        8 => u64::MAX / 2 + 1,
        _ => rng.next(),
    }
}

/// One step: who signs, whose tally, and what.
fn pick(rng: &mut Rng, m: &Model, actors: &[Keypair]) -> (usize, usize, Ix) {
    let signer = rng.below(actors.len() as u64) as usize;
    // Mostly their own tally; sometimes someone else's.
    let owner = if rng.below(4) == 0 { rng.below(actors.len() as u64) as usize } else { signer };
    let held = m.tallies.get(&actors[owner].pubkey().to_bytes()).map_or(0, |t| t.value);
    let ix = match rng.below(5) {
        0 => Ix::Open,
        1 | 2 => Ix::Add(amount(rng, held)),
        _ => Ix::Sub(amount(rng, held)),
    };
    // Open's address comes from its signer: it opens only its own.
    let owner = if ix == Ix::Open { signer } else { owner };
    (signer, owner, ix)
}

/// The same step on the program.
fn run(t: &mut T, signer: &Keypair, owner: &Keypair, ix: Ix) -> common::Outcome {
    match ix {
        Ix::Open => t.open(signer),
        Ix::Add(n) => t.change(1, signer, &owner.pubkey(), n),
        Ix::Sub(n) => t.change(2, signer, &owner.pubkey(), n),
    }
}

fn case(seed: u64, steps: usize) {
    let mut rng = Rng(seed);
    // The case's keys depend only on its seed: it replays alone.
    harness::restart_keys(seed);
    let mut t = T::new();
    let actors: Vec<Keypair> = (0..3).map(|_| t.funded()).collect();
    let mut m = Model::default();
    let mut history = vec![];
    for step in 0..steps {
        let (s, o, ix) = pick(&mut rng, &m, &actors);
        let model = m.apply(actors[s].pubkey().to_bytes(), actors[o].pubkey().to_bytes(), ix);
        let want = model.map_err(|e| e.code());
        let got = run(&mut t, &actors[s], &actors[o], ix);
        history.push(format!("  {step}: signer {s} on {o}'s tally: {ix:?} -> model {want:?}, program {got:?}"));
        // The steps so far, and the last failed transaction's logs.
        let fail = |why: String| panic!("seed {seed}, step {step}: {why}\n{}\nlast failed transaction: {}", history.join("\n"), harness::last_failure());
        // The spec says nothing overflows: an abort in the model is a bug in
        // the spec or the program, even when the program aborts too.
        if model == Err(Error::Aborted) {
            fail("the model overflowed, which the spec says can't happen".into());
        }
        if got != want {
            fail("the program and the model disagree".into());
        }
        if let Err(e) = m.check_invariants() {
            fail(e);
        }
        for a in &actors {
            let k = a.pubkey();
            if t.read(&k).as_ref() != m.tallies.get(&k.to_bytes()) {
                fail(format!("{k}'s tally: program {:?}, model {:?}", t.read(&k), m.tallies.get(&k.to_bytes())));
            }
        }
    }
}

#[test]
fn differential_the_program_matches_the_model() {
    if let Some(seed) = std::env::var("DIFF_SEED").ok().and_then(|s| s.parse().ok()) {
        return case(seed, 60);
    }
    let cases: u64 = std::env::var("DIFF_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    for seed in 0..cases {
        case(seed, 60);
    }
}

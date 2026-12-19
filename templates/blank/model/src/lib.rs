//! The reference model of {{name}}: what spec.md says the program does,
//! written as plainly as possible, with no Solana in it. It is the second
//! implementation the differential test (tests/tests/differential.rs)
//! holds the program to: random instructions go through both, and their
//! results (success, or which error) and the state after must match.
//!
//! Keep it obviously right rather than fast: no clever encodings, the
//! spec's rules in the spec's order. Every sum is checked, as the
//! program's are: where the program would abort on an overflow, the model
//! returns `Error::Aborted` (which has no code, as the abort has none),
//! never a wrapped value (`+` in a release build wraps). The differential
//! test fails if the model ever aborts on a step the spec allows, so an
//! overflow the spec says can't happen shows up as a failing test.
//!
//! A number that only ever grows (a lifetime total of deposits, a count
//! of operations) is the one that overflows: cycles that bring a balance
//! back down still push it up. Prefer storing what's outstanding.
//!
//! When the spec changes, change this first, then the program, then let
//! the test tell you whether they agree.
//!
//! What's here models the example in src/lib.rt (a tally); replace it with
//! your spec's.

use std::collections::BTreeMap;

/// An account's address or a signer's key.
pub type Key = [u8; 32];

/// The most a tally holds (spec: INV-1).
pub const CAP: u64 = 1_000_000_000_000;

/// The state of one tally, as its account holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tally {
    pub admin: Key,
    pub value: u64,
}

/// An instruction, with its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ix {
    Open,
    Add(u64),
    Sub(u64),
}

/// Why an instruction fails. The program reports each as a code: the
/// spec's own errors from 6000 (its `#[error]` enum, in order), and the
/// compiler's generated checks below 3000 for the account rules the
/// program declares rather than writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotTheAdmin,
    OverCap,
    NotEnough,
    ZeroAmount,
    /// Opening a tally that exists (`#[init]`: AccountInUse).
    AlreadyOpen,
    /// Changing a tally that doesn't exist: the account isn't the
    /// program's (`Account<Tally>`'s owner check).
    NotOpen,
    /// An overflow, where the program would abort.
    Aborted,
}

impl Error {
    /// The program's error code for it; None for an abort, which has none.
    pub fn code(self) -> Option<u32> {
        Some(match self {
            Error::NotTheAdmin => 6000,
            Error::OverCap => 6001,
            Error::NotEnough => 6002,
            Error::ZeroAmount => 6003,
            Error::AlreadyOpen => 2015,
            Error::NotOpen => 2004,
            Error::Aborted => return None,
        })
    }
}

/// Every tally, by its admin (a tally's address comes from its admin).
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub tallies: BTreeMap<Key, Tally>,
}

impl Model {
    /// `signer` sends `ix` for the tally of `owner`: the spec's rules, in
    /// the order the program checks them (its accounts first, as they
    /// load, then the handler's).
    pub fn apply(&mut self, signer: Key, owner: Key, ix: Ix) -> Result<(), Error> {
        match ix {
            // R-1: anyone opens their own tally, once.
            Ix::Open => {
                if self.tallies.contains_key(&owner) {
                    return Err(Error::AlreadyOpen);
                }
                self.tallies.insert(owner, Tally { admin: owner, value: 0 });
                Ok(())
            }
            Ix::Add(amount) | Ix::Sub(amount) => {
                let t = self.tallies.get_mut(&owner).ok_or(Error::NotOpen)?;
                // R-2: only its admin changes it.
                if t.admin != signer {
                    return Err(Error::NotTheAdmin);
                }
                // R-3: amounts are positive.
                if amount == 0 {
                    return Err(Error::ZeroAmount);
                }
                match ix {
                    // INV-1: never past CAP.
                    Ix::Add(_) => match t.value.checked_add(amount) {
                        Some(v) if v <= CAP => t.value = v,
                        _ => return Err(Error::OverCap),
                    },
                    // INV-2: never below 0.
                    _ => t.value = t.value.checked_sub(amount).ok_or(Error::NotEnough)?,
                }
                Ok(())
            }
        }
    }

    /// The spec's invariants, over the whole state: the differential test
    /// checks them after every step.
    pub fn check_invariants(&self) -> Result<(), String> {
        for (owner, t) in &self.tallies {
            if t.value > CAP {
                return Err(format!("INV-1: a tally holds {} > CAP", t.value));
            }
            if &t.admin != owner {
                return Err("R-1: a tally's admin isn't the key its address comes from".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_spec_examples() {
        let (a, b) = ([1; 32], [2; 32]);
        let mut m = Model::default();
        assert_eq!(m.apply(a, a, Ix::Add(1)), Err(Error::NotOpen));
        m.apply(a, a, Ix::Open).unwrap();
        assert_eq!(m.apply(a, a, Ix::Open), Err(Error::AlreadyOpen));
        m.apply(a, a, Ix::Add(5)).unwrap();
        assert_eq!(m.apply(b, a, Ix::Add(1)), Err(Error::NotTheAdmin));
        assert_eq!(m.apply(a, a, Ix::Sub(6)), Err(Error::NotEnough));
        assert_eq!(m.apply(a, a, Ix::Add(CAP)), Err(Error::OverCap));
        m.apply(a, a, Ix::Sub(5)).unwrap();
        assert_eq!(m.tallies[&a].value, 0);
        m.check_invariants().unwrap();
    }
}

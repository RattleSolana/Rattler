//! The reference model of vesting: what spec.md says the program does,
//! written as plainly as possible, with no Solana in it. The differential
//! test (tests/tests/differential.rs) sends random instructions through
//! both and requires the same results (success, or which error) and the
//! same state after: every grant, every vault and every token balance.
//!
//! Plain on purpose: a `Vec` for the tranches, checked arithmetic, the
//! spec's rules in the order the program checks them (its accounts as they
//! load, then the handler's).

use std::collections::BTreeMap;

/// An account's address or a signer's key.
pub type Key = [u8; 32];

/// Room for this many tranches in a grant (spec: R-5).
pub const MAX_TRANCHES: usize = 8;

/// A tranche's state (spec: §3). It only ever leaves `Locked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Locked,
    Claimed,
    Revoked,
}

impl State {
    /// The byte the account holds for it.
    pub fn byte(self) -> u8 {
        match self {
            State::Locked => 0,
            State::Claimed => 1,
            State::Revoked => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tranche {
    pub unlock_slot: u64,
    pub amount: u64,
    pub state: State,
}

/// A grant, as its account holds it (its keys are where it's kept).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grant {
    pub tranches: Vec<Tranche>,
    pub deposited: u64,
    pub claimed: u64,
    pub revoked: u64,
    /// What its vault holds.
    pub vault: u64,
}

/// An instruction, with its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ix {
    Create,
    AddTranche { unlock_slot: u64, amount: u64 },
    Claim,
    Revoke,
}

/// Why an instruction fails; `code` is the program's code for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotTheGrantor,
    NotTheBeneficiary,
    WrongVault,
    WrongMint,
    ZeroAmount,
    TooManyTranches,
    NothingToClaim,
    NothingToRevoke,
    NotAtItsAddress,
    /// Creating a grant that exists (`#[init]`: AccountInUse).
    AlreadyExists,
    /// Using a grant that doesn't exist (`Account<Grant>`: not the
    /// program's account).
    NoSuchGrant,
    /// SPL Token refuses a transfer of more than the account holds.
    InsufficientFunds,
    /// A grant to oneself: the grantor's account passed twice (R-1).
    DuplicateAccount,
}

impl Error {
    pub fn code(self) -> u32 {
        match self {
            Error::NotTheGrantor => 6000,
            Error::NotTheBeneficiary => 6001,
            Error::WrongVault => 6002,
            Error::WrongMint => 6003,
            Error::ZeroAmount => 6004,
            Error::TooManyTranches => 6005,
            Error::NothingToClaim => 6006,
            Error::NothingToRevoke => 6007,
            Error::NotAtItsAddress => 6008,
            Error::AlreadyExists => 2015,
            Error::NoSuchGrant => 2004,
            Error::InsufficientFunds => 1,
            Error::DuplicateAccount => 2001,
        }
    }
}

/// Every grant (by grantor and beneficiary; one mint), every key's token
/// balance, and the slot.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub grants: BTreeMap<(Key, Key), Grant>,
    pub balances: BTreeMap<Key, u64>,
    pub slot: u64,
    /// Every token there is: balances and vaults add up to it (INV-5).
    pub supply: u64,
}

impl Model {
    /// Starts with each key holding `each` tokens.
    pub fn new(keys: &[Key], each: u64) -> Model {
        Model { balances: keys.iter().map(|k| (*k, each)).collect(), supply: each * keys.len() as u64, ..Model::default() }
    }

    /// `signer` sends `ix` for the grant from `grantor` to `beneficiary`;
    /// tokens come from and go to the signer's own account.
    pub fn apply(&mut self, signer: Key, grantor: Key, beneficiary: Key, ix: Ix) -> Result<(), Error> {
        let now = self.slot;
        if let Ix::Create = ix {
            // R-1: the signer's own grant, to someone else, once.
            if signer == beneficiary {
                return Err(Error::DuplicateAccount);
            }
            if self.grants.contains_key(&(signer, beneficiary)) {
                return Err(Error::AlreadyExists);
            }
            self.grants.insert((signer, beneficiary), Grant::default());
            return Ok(());
        }
        let g = self.grants.get_mut(&(grantor, beneficiary)).ok_or(Error::NoSuchGrant)?;
        match ix {
            Ix::Create => unreachable!(),
            Ix::AddTranche { unlock_slot, amount } => {
                // R-3: only the grantor adds.
                if signer != grantor {
                    return Err(Error::NotTheGrantor);
                }
                // R-4, R-5.
                if amount == 0 {
                    return Err(Error::ZeroAmount);
                }
                if g.tranches.len() >= MAX_TRANCHES {
                    return Err(Error::TooManyTranches);
                }
                let from = self.balances.get_mut(&signer).unwrap();
                *from = from.checked_sub(amount).ok_or(Error::InsufficientFunds)?;
                g.vault += amount;
                g.deposited += amount;
                g.tranches.push(Tranche { unlock_slot, amount, state: State::Locked });
                Ok(())
            }
            Ix::Claim => {
                // R-6: the beneficiary takes what has unlocked.
                if signer != beneficiary {
                    return Err(Error::NotTheBeneficiary);
                }
                let mut total = 0u64;
                for t in g.tranches.iter_mut().filter(|t| t.state == State::Locked && t.unlock_slot <= now) {
                    t.state = State::Claimed;
                    total = total.checked_add(t.amount).unwrap();
                }
                if total == 0 {
                    return Err(Error::NothingToClaim);
                }
                g.claimed += total;
                g.vault -= total;
                *self.balances.get_mut(&signer).unwrap() += total;
                Ok(())
            }
            Ix::Revoke => {
                // R-7: the grantor takes back what is still locked.
                if signer != grantor {
                    return Err(Error::NotTheGrantor);
                }
                let mut total = 0u64;
                for t in g.tranches.iter_mut().filter(|t| t.state == State::Locked && t.unlock_slot > now) {
                    t.state = State::Revoked;
                    total = total.checked_add(t.amount).unwrap();
                }
                if total == 0 {
                    return Err(Error::NothingToRevoke);
                }
                g.revoked += total;
                g.vault -= total;
                *self.balances.get_mut(&signer).unwrap() += total;
                Ok(())
            }
        }
    }

    /// The spec's invariants, over the whole state.
    pub fn check_invariants(&self) -> Result<(), String> {
        let mut total: u64 = self.balances.values().sum();
        for g in self.grants.values() {
            let sum = |s: State| g.tranches.iter().filter(|t| t.state == s).map(|t| t.amount).sum::<u64>();
            // INV-1: the vault holds the locked tranches; exactly, since no
            // one here transfers to a vault directly.
            if g.vault != sum(State::Locked) || g.vault != g.deposited - g.claimed - g.revoked {
                return Err(format!("INV-1: the vault holds {}, locked tranches {}", g.vault, sum(State::Locked)));
            }
            // INV-2: what was claimed and revoked is the tranches marked so.
            let all = g.tranches.iter().map(|t| t.amount).sum::<u64>();
            if g.claimed != sum(State::Claimed) || g.revoked != sum(State::Revoked) || g.deposited != all {
                return Err("INV-2: deposited, claimed or revoked doesn't match the tranches".into());
            }
            // INV-3: at most MAX_TRANCHES.
            if g.tranches.len() > MAX_TRANCHES {
                return Err("INV-3: too many tranches".into());
            }
            total += g.vault;
        }
        // INV-5: no token made or lost.
        if total != self.supply {
            return Err(format!("INV-5: {total} tokens, supply {}", self.supply));
        }
        Ok(())
    }
}

/// INV-3 and INV-4, which are about a step rather than a state: no grant
/// goes away, a tranche keeps its unlock slot and amount, and a tranche
/// that has left Locked stays as it is.
pub fn check_step(before: &Model, after: &Model) -> Result<(), String> {
    for (k, g) in &before.grants {
        let Some(h) = after.grants.get(k) else { return Err("a grant went away".into()) };
        if h.tranches.len() < g.tranches.len() {
            return Err("INV-3: a tranche went away".into());
        }
        for (a, b) in g.tranches.iter().zip(&h.tranches) {
            if (a.unlock_slot, a.amount) != (b.unlock_slot, b.amount) {
                return Err("INV-3: a tranche changed".into());
            }
            if a.state != State::Locked && a.state != b.state {
                return Err(format!("INV-4: a tranche went from {:?} to {:?}", a.state, b.state));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec.md's examples, against the model alone.
    #[test]
    fn follows_the_spec_examples() {
        let (g, b) = ([1; 32], [2; 32]);
        let mut m = Model::new(&[g, b], 1_000);
        m.apply(g, g, b, Ix::Create).unwrap();
        assert_eq!(m.apply(g, g, b, Ix::Create), Err(Error::AlreadyExists));
        m.apply(g, g, b, Ix::AddTranche { unlock_slot: 10, amount: 100 }).unwrap();
        m.apply(g, g, b, Ix::AddTranche { unlock_slot: 20, amount: 200 }).unwrap();
        let before = m.clone();
        // Example 1: nothing before slot 10; then the first; then the second.
        assert_eq!(m.apply(b, g, b, Ix::Claim), Err(Error::NothingToClaim));
        m.slot = 10;
        m.apply(b, g, b, Ix::Claim).unwrap();
        assert_eq!(m.balances[&b], 1_100);
        // Example 2: revoking takes back only the locked one.
        m.apply(g, g, b, Ix::Revoke).unwrap();
        assert_eq!(m.balances[&g], 900);
        assert_eq!(m.apply(g, g, b, Ix::Revoke), Err(Error::NothingToRevoke));
        // Example 3: the edges.
        assert_eq!(m.apply(b, g, b, Ix::AddTranche { unlock_slot: 0, amount: 1 }), Err(Error::NotTheGrantor));
        assert_eq!(m.apply(g, g, b, Ix::Claim), Err(Error::NotTheBeneficiary));
        assert_eq!(m.apply(g, g, b, Ix::AddTranche { unlock_slot: 0, amount: 0 }), Err(Error::ZeroAmount));
        assert_eq!(m.apply(g, g, b, Ix::AddTranche { unlock_slot: 0, amount: 901 }), Err(Error::InsufficientFunds));
        for _ in 2..MAX_TRANCHES {
            m.apply(g, g, b, Ix::AddTranche { unlock_slot: 0, amount: 1 }).unwrap();
        }
        assert_eq!(m.apply(g, g, b, Ix::AddTranche { unlock_slot: 0, amount: 1 }), Err(Error::TooManyTranches));
        m.check_invariants().unwrap();
        check_step(&before, &m).unwrap();
    }
}

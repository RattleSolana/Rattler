//! The reference model of vesting: what spec.md says the program does,
//! written as plainly as possible, with no Solana in it. The differential
//! test (tests/tests/differential.rs) sends random instructions through
//! both and requires the same results (success, or which error) and the
//! same state after: every grant, every vault and every token balance.
//!
//! Plain on purpose: a `Vec` for the tranches, the spec's rules in the
//! order the program checks them (its accounts as they load, then the
//! handler's). Every sum is checked, and an overflow is `Error::Aborted`,
//! which is what the program does with one; the differential test fails
//! if the model ever aborts, since the spec says nothing can overflow.

use std::collections::BTreeMap;

/// An account's address or a signer's key.
pub type Key = [u8; 32];

/// A grant's place: (grantor, beneficiary, id). The mint is the same for
/// every grant here.
pub type GrantKey = (Key, Key, u64);

/// Room for this many tranches in a grant (spec: R-5).
pub const MAX_TRANCHES: usize = 8;

/// A tranche's state (spec: §3). It only ever leaves `Locked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Locked,
    Claimed,
    Revoked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tranche {
    pub unlock_slot: u64,
    pub amount: u64,
    pub state: State,
}

/// A grant, as its account holds it, and what its vault holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grant {
    pub tranches: Vec<Tranche>,
    /// The Locked tranches' total (INV-1).
    pub locked: u64,
    /// What its vault holds: `locked`, and anything sent to it directly.
    pub vault: u64,
}

/// An instruction, with its arguments. `Donate` isn't the program's: it's
/// an SPL Token transfer straight to a grant's vault, which anyone can
/// make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ix {
    Create,
    AddTranche { unlock_slot: u64, amount: u64 },
    Claim,
    Revoke,
    Close,
    Donate(u64),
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
    StillLocked,
    /// Creating a grant that exists (`#[init]`: AccountInUse).
    AlreadyExists,
    /// Using a grant that doesn't exist (`Account<Grant>`: not the
    /// program's account).
    NoSuchGrant,
    /// A grant to oneself: the grantor's account passed twice (R-1).
    DuplicateAccount,
    /// SPL Token refuses a transfer of more than the account holds.
    InsufficientFunds,
    /// SPL Token refuses a transfer that would overflow the destination.
    TokenOverflow,
    /// The program stops on an overflow: no error code.
    Aborted,
}

impl Error {
    /// The error code the transaction fails with; None for an abort.
    pub fn code(self) -> Option<u32> {
        Some(match self {
            Error::NotTheGrantor => 6000,
            Error::NotTheBeneficiary => 6001,
            Error::WrongVault => 6002,
            Error::WrongMint => 6003,
            Error::ZeroAmount => 6004,
            Error::TooManyTranches => 6005,
            Error::NothingToClaim => 6006,
            Error::NothingToRevoke => 6007,
            Error::NotAtItsAddress => 6008,
            Error::StillLocked => 6009,
            Error::AlreadyExists => 2015,
            Error::NoSuchGrant => 2004,
            Error::DuplicateAccount => 2001,
            Error::InsufficientFunds => 1,
            Error::TokenOverflow => 14,
            Error::Aborted => return None,
        })
    }
}

/// Checked arithmetic as the program does it: an overflow aborts.
fn add(a: u64, b: u64) -> Result<u64, Error> {
    a.checked_add(b).ok_or(Error::Aborted)
}
fn sub(a: u64, b: u64) -> Result<u64, Error> {
    a.checked_sub(b).ok_or(Error::Aborted)
}

/// Every grant, every key's token balance, and the slot.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub grants: BTreeMap<GrantKey, Grant>,
    pub balances: BTreeMap<Key, u64>,
    pub slot: u64,
    /// Every token there is: balances and vaults add up to it (INV-5).
    pub supply: u128,
}

impl Model {
    /// Starts with each key holding its amount.
    pub fn new(holders: &[(Key, u64)]) -> Model {
        Model {
            balances: holders.iter().copied().collect(),
            supply: holders.iter().map(|(_, n)| *n as u128).sum(),
            ..Model::default()
        }
    }

    /// SPL Token's transfer from `from`'s account: what it refuses first.
    fn take(&mut self, from: Key, amount: u64) -> Result<(), Error> {
        let b = self.balances.get_mut(&from).unwrap();
        *b = b.checked_sub(amount).ok_or(Error::InsufficientFunds)?;
        Ok(())
    }

    fn give(&mut self, to: Key, amount: u64) -> Result<(), Error> {
        let b = self.balances.get_mut(&to).unwrap();
        *b = b.checked_add(amount).ok_or(Error::TokenOverflow)?;
        Ok(())
    }

    /// `signer` sends `ix` for grant `k`; tokens come from and go to the
    /// signer's own account. On an error nothing changes, as in a failed
    /// transaction.
    pub fn apply(&mut self, signer: Key, k: GrantKey, ix: Ix) -> Result<(), Error> {
        let saved = (self.grants.clone(), self.balances.clone());
        let r = self.step(signer, k, ix);
        if r.is_err() {
            (self.grants, self.balances) = saved;
        }
        r
    }

    fn step(&mut self, signer: Key, k: GrantKey, ix: Ix) -> Result<(), Error> {
        let (grantor, beneficiary, _) = k;
        let now = self.slot;
        match ix {
            Ix::Create => {
                // R-1: the signer's own grant, to someone else, once per id.
                if signer == beneficiary {
                    return Err(Error::DuplicateAccount);
                }
                if self.grants.contains_key(&k) {
                    return Err(Error::AlreadyExists);
                }
                self.grants.insert(k, Grant::default());
                Ok(())
            }
            Ix::Donate(amount) => {
                self.grants.get(&k).ok_or(Error::NoSuchGrant)?;
                self.take(signer, amount)?;
                let g = self.grants.get_mut(&k).unwrap();
                g.vault = g.vault.checked_add(amount).ok_or(Error::TokenOverflow)?;
                Ok(())
            }
            Ix::AddTranche { unlock_slot, amount } => {
                let g = self.grants.get(&k).ok_or(Error::NoSuchGrant)?;
                // R-3, R-4, R-5.
                if signer != grantor {
                    return Err(Error::NotTheGrantor);
                }
                if amount == 0 {
                    return Err(Error::ZeroAmount);
                }
                if g.tranches.len() >= MAX_TRANCHES {
                    return Err(Error::TooManyTranches);
                }
                self.take(signer, amount)?;
                let g = self.grants.get_mut(&k).unwrap();
                g.vault = g.vault.checked_add(amount).ok_or(Error::TokenOverflow)?;
                g.locked = add(g.locked, amount)?;
                g.tranches.push(Tranche { unlock_slot, amount, state: State::Locked });
                Ok(())
            }
            Ix::Claim | Ix::Revoke => {
                let g = self.grants.get_mut(&k).ok_or(Error::NoSuchGrant)?;
                // R-6: the beneficiary takes what has unlocked; R-7: the
                // grantor takes back what is still locked.
                let claim = ix == Ix::Claim;
                if claim && signer != beneficiary {
                    return Err(Error::NotTheBeneficiary);
                }
                if !claim && signer != grantor {
                    return Err(Error::NotTheGrantor);
                }
                let mut total = 0u64;
                for t in &mut g.tranches {
                    let due = t.unlock_slot <= now;
                    if t.state == State::Locked && due == claim {
                        t.state = if claim { State::Claimed } else { State::Revoked };
                        total = add(total, t.amount)?;
                    }
                }
                if total == 0 {
                    return Err(if claim { Error::NothingToClaim } else { Error::NothingToRevoke });
                }
                g.locked = sub(g.locked, total)?;
                g.vault = g.vault.checked_sub(total).ok_or(Error::InsufficientFunds)?;
                self.give(signer, total)
            }
            Ix::Close => {
                let g = self.grants.get(&k).ok_or(Error::NoSuchGrant)?;
                // R-9: the grantor closes a grant with nothing Locked; what's
                // left in the vault goes to the grantor.
                if signer != grantor {
                    return Err(Error::NotTheGrantor);
                }
                if g.tranches.iter().any(|t| t.state == State::Locked) {
                    return Err(Error::StillLocked);
                }
                let left = g.vault;
                self.grants.remove(&k);
                self.give(signer, left)
            }
        }
    }

    /// The spec's invariants, over the whole state.
    pub fn check_invariants(&self) -> Result<(), String> {
        let mut total: u128 = self.balances.values().map(|b| *b as u128).sum();
        for (k, g) in &self.grants {
            let locked: u128 = g.tranches.iter().filter(|t| t.state == State::Locked).map(|t| t.amount as u128).sum();
            // INV-1: `locked` is the Locked tranches' total, and the vault
            // holds at least that.
            if g.locked as u128 != locked || (g.vault as u128) < locked {
                return Err(format!("INV-1 in {k:?}: locked {}, tranches {locked}, vault {}", g.locked, g.vault));
            }
            // INV-3: at most MAX_TRANCHES.
            if g.tranches.len() > MAX_TRANCHES {
                return Err("INV-3: too many tranches".into());
            }
            total += g.vault as u128;
        }
        // INV-5: no token made or lost.
        if total != self.supply {
            return Err(format!("INV-5: {total} tokens, supply {}", self.supply));
        }
        Ok(())
    }
}

/// INV-3 and INV-4, which are about a step rather than a state: a grant
/// goes away only by closing, with nothing Locked; a tranche keeps its
/// unlock slot and amount; and a tranche that has left Locked stays as it
/// is.
pub fn check_step(before: &Model, after: &Model) -> Result<(), String> {
    for (k, g) in &before.grants {
        let Some(h) = after.grants.get(k) else {
            if g.tranches.iter().any(|t| t.state == State::Locked) {
                return Err(format!("{k:?} went away with a tranche Locked"));
            }
            continue;
        };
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
        let k = (g, b, 0);
        let mut m = Model::new(&[(g, 1_000), (b, 0)]);
        m.apply(g, k, Ix::Create).unwrap();
        assert_eq!(m.apply(g, k, Ix::Create), Err(Error::AlreadyExists));
        m.apply(g, k, Ix::AddTranche { unlock_slot: 10, amount: 100 }).unwrap();
        m.apply(g, k, Ix::AddTranche { unlock_slot: 20, amount: 200 }).unwrap();
        let before = m.clone();
        // Example 1: nothing before slot 10; then the first; then the second.
        assert_eq!(m.apply(b, k, Ix::Claim), Err(Error::NothingToClaim));
        m.slot = 10;
        m.apply(b, k, Ix::Claim).unwrap();
        assert_eq!(m.balances[&b], 100);
        assert_eq!(m.apply(g, k, Ix::Close), Err(Error::StillLocked));
        m.apply(g, k, Ix::Revoke).unwrap();
        assert_eq!(m.balances[&g], 900);
        assert_eq!(m.apply(g, k, Ix::Revoke), Err(Error::NothingToRevoke));
        m.check_invariants().unwrap();
        check_step(&before, &m).unwrap();
        // Example 4: closing, with what was sent to the vault directly.
        m.apply(b, k, Ix::Donate(7)).unwrap();
        assert_eq!(m.apply(b, k, Ix::Close), Err(Error::NotTheGrantor));
        m.apply(g, k, Ix::Close).unwrap();
        assert_eq!(m.balances[&g], 907);
        assert_eq!(m.apply(g, k, Ix::Claim), Err(Error::NoSuchGrant));
        m.check_invariants().unwrap();
    }

    /// L-1 of the audit: deposits and revokes at the size of the supply,
    /// again and again, never overflow (a lifetime total would).
    #[test]
    fn cycles_of_huge_amounts_never_overflow() {
        let (g, b) = ([1; 32], [2; 32]);
        let mut m = Model::new(&[(g, u64::MAX), (b, 0)]);
        for id in 0..4 {
            let k = (g, b, id);
            m.apply(g, k, Ix::Create).unwrap();
            for _ in 0..MAX_TRANCHES {
                m.apply(g, k, Ix::AddTranche { unlock_slot: 1, amount: u64::MAX }).unwrap();
                m.apply(g, k, Ix::Revoke).unwrap();
            }
            m.apply(g, k, Ix::Close).unwrap();
        }
        assert_eq!(m.balances[&g], u64::MAX);
        m.check_invariants().unwrap();
    }
}

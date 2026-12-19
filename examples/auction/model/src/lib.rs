//! The reference model of auction: what spec.md says the program does,
//! written as plainly as possible, with no Solana in it. The differential
//! test (tests/tests/differential.rs) sends random instructions through
//! both and requires the same results (success, or which error) and the
//! same state after: every auction and bid account, every vault, and
//! every actor's lamports and tokens.
//!
//! Lamports are modelled exactly, rent included (`Rents` holds the VM's
//! numbers), because they're what this program moves. Transaction fees
//! are paid by a separate fee payer in the tests, so they don't appear.
//! Every sum is checked, as the program's are: an overflow is
//! `Error::Aborted`, which the differential test treats as a failure.

use std::collections::BTreeMap;

/// An account's address or a signer's key.
pub type Key = [u8; 32];

/// An auction's place: (seller, id). The mint is the same for every
/// auction here.
pub type AuctionKey = (Key, u64);

/// The longest an auction may run, and the longest anti-sniping window,
/// in slots (spec: R-3).
pub const MAX_DURATION: u64 = 6_480_000;
pub const MAX_WINDOW: u64 = 9_000;
/// R-6: how far bids can move the end past where create set it.
pub const MAX_EXTENSION: u64 = 216_000;
/// R-5: a raise is at least 1/RAISE_DIVISOR of the highest bid.
pub const RAISE_DIVISOR: u64 = 100;
/// R-12: how long after the end before the highest bidder may leave.
pub const GRACE: u64 = 216_000;

/// The rent-exempt minimums the VM charges, in lamports.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rents {
    pub auction: u64,
    pub bid: u64,
    pub token_account: u64,
    /// For an account with no data: a system account may hold 0 lamports
    /// or at least this many, never in between (the runtime's rule).
    pub empty: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Auction {
    pub lot: u64,
    pub reserve: u64,
    pub increment: u64,
    pub end_slot: u64,
    pub window: u64,
    /// The highest bidder and bid; None before the first bid.
    pub highest: Option<(Key, u64)>,
    pub created_slot: u64,
    pub latest_end: u64,
    /// The auction account's lamports: its rent, and any sent to it.
    pub lamports: u64,
    /// The vault's tokens and lamports.
    pub vault_tokens: u64,
    pub vault_lamports: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bid {
    pub amount: u64,
    pub opened_slot: u64,
    /// The bid account's lamports: its rent, `amount`, and any sent to it.
    pub lamports: u64,
}

/// Where a direct lamport transfer goes (anyone can make one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Auction,
    Bid(Key),
}

/// An instruction, with its arguments. `Gift` and `GiftTokens` aren't the
/// program's: they're a system transfer straight to one of its accounts,
/// and an SPL Token transfer straight to an auction's vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ix {
    Create { lot: u64, reserve: u64, increment: u64, end_slot: u64, window: u64 },
    OpenBid,
    Bid(u64),
    Withdraw,
    Settle { winner: Key },
    ReturnLot,
    Gift(To, u64),
    GiftTokens(u64),
}

/// Why an instruction fails; `code` is the transaction's error code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    WrongSeller,
    WrongMint,
    WrongVault,
    WrongWinner,
    ZeroAmount,
    BadTerms,
    AuctionEnded,
    BelowReserve,
    TooLow,
    StillWinning,
    NotEnded,
    NoBids,
    HasBids,
    NotAtItsAddress,
    SellerCannotBid,
    StaleBid,
    /// `#[init]` on an account that exists: AccountInUse.
    AlreadyExists,
    /// An `Account<T>` that doesn't exist: not the program's.
    NoSuchAccount,
    /// The same account passed twice.
    DuplicateAccount,
    /// SPL Token, or the system program, refusing more than is there.
    InsufficientFunds,
    /// The runtime refusing to leave a system account between 0 and an
    /// empty account's rent: no code.
    Rent,
    /// An overflow, where the program would abort: no code.
    Aborted,
}

impl Error {
    pub fn code(self) -> Option<u32> {
        Some(match self {
            Error::WrongSeller => 6000,
            Error::WrongMint => 6001,
            Error::WrongVault => 6002,
            Error::WrongWinner => 6003,
            Error::ZeroAmount => 6004,
            Error::BadTerms => 6005,
            Error::AuctionEnded => 6006,
            Error::BelowReserve => 6007,
            Error::TooLow => 6008,
            Error::StillWinning => 6009,
            Error::NotEnded => 6010,
            Error::NoBids => 6011,
            Error::HasBids => 6012,
            Error::NotAtItsAddress => 6013,
            Error::SellerCannotBid => 6014,
            Error::StaleBid => 6015,
            Error::AlreadyExists => 2015,
            Error::NoSuchAccount => 2004,
            Error::DuplicateAccount => 2001,
            Error::InsufficientFunds => 1,
            Error::Rent | Error::Aborted => return None,
        })
    }
}

fn add(a: u64, b: u64) -> Result<u64, Error> {
    a.checked_add(b).ok_or(Error::Aborted)
}
fn sub(a: u64, b: u64) -> Result<u64, Error> {
    a.checked_sub(b).ok_or(Error::Aborted)
}

/// Every auction and bid account, every actor's lamports and tokens, and
/// the slot.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub rents: Rents,
    pub auctions: BTreeMap<AuctionKey, Auction>,
    pub bids: BTreeMap<(AuctionKey, Key), Bid>,
    pub lamports: BTreeMap<Key, u64>,
    pub tokens: BTreeMap<Key, u64>,
    pub slot: u64,
}

impl Model {
    /// Actors with (lamports, tokens) each.
    pub fn new(rents: Rents, actors: &[(Key, u64, u64)]) -> Model {
        Model {
            rents,
            lamports: actors.iter().map(|(k, l, _)| (*k, *l)).collect(),
            tokens: actors.iter().map(|(k, _, t)| (*k, *t)).collect(),
            ..Model::default()
        }
    }

    /// `signer` sends `ix` for auction `a` (for Settle and ReturnLot the
    /// signer is only the fee payer's company: they need no signature).
    /// On an error nothing changes, as in a failed transaction.
    pub fn apply(&mut self, signer: Key, a: AuctionKey, ix: Ix) -> Result<(), Error> {
        let saved = self.clone();
        let r = self.step(signer, a, ix).and_then(|_| self.rent_rule(&saved));
        if r.is_err() {
            *self = saved;
        }
        r
    }

    /// No system account (an actor) is left between 0 and an empty
    /// account's rent.
    fn rent_rule(&self, before: &Model) -> Result<(), Error> {
        for (k, l) in &self.lamports {
            if *l != before.lamports[k] && *l > 0 && *l < self.rents.empty {
                return Err(Error::Rent);
            }
        }
        Ok(())
    }

    fn debit(&mut self, k: Key, n: u64) -> Result<(), Error> {
        let l = self.lamports.get_mut(&k).unwrap();
        *l = l.checked_sub(n).ok_or(Error::InsufficientFunds)?;
        Ok(())
    }

    fn credit(&mut self, k: Key, n: u64) -> Result<(), Error> {
        let l = self.lamports.get_mut(&k).unwrap();
        *l = add(*l, n)?;
        Ok(())
    }

    fn step(&mut self, signer: Key, a: AuctionKey, ix: Ix) -> Result<(), Error> {
        let now = self.slot;
        let seller = a.0;
        match ix {
            Ix::Create { lot, reserve, increment, end_slot, window } => {
                // R-1: the seller's own, once per id; #[init] pays its rent.
                if self.auctions.contains_key(&a) {
                    return Err(Error::AlreadyExists);
                }
                self.debit(seller, self.rents.auction)?;
                // R-3: the terms.
                if lot == 0 || reserve == 0 || increment == 0 {
                    return Err(Error::ZeroAmount);
                }
                if end_slot <= now || end_slot - now > MAX_DURATION || window > MAX_WINDOW {
                    return Err(Error::BadTerms);
                }
                // The vault, then the lot into it.
                self.debit(seller, self.rents.token_account)?;
                let t = self.tokens.get_mut(&seller).unwrap();
                *t = t.checked_sub(lot).ok_or(Error::InsufficientFunds)?;
                let auction = Auction {
                    lot,
                    reserve,
                    increment,
                    end_slot,
                    window,
                    highest: None,
                    created_slot: now,
                    latest_end: add(end_slot, MAX_EXTENSION)?,
                    lamports: self.rents.auction,
                    vault_tokens: lot,
                    vault_lamports: self.rents.token_account,
                };
                self.auctions.insert(a, auction);
                Ok(())
            }
            Ix::OpenBid => {
                let auction = self.auctions.get(&a).ok_or(Error::NoSuchAccount)?;
                if self.bids.contains_key(&(a, signer)) {
                    return Err(Error::AlreadyExists);
                }
                let ended = now >= auction.end_slot;
                self.debit(signer, self.rents.bid)?;
                // R-4.
                if ended {
                    return Err(Error::AuctionEnded);
                }
                if signer == seller {
                    return Err(Error::SellerCannotBid);
                }
                self.bids.insert((a, signer), Bid { amount: 0, opened_slot: now, lamports: self.rents.bid });
                Ok(())
            }
            Ix::Bid(total) => {
                let auction = self.auctions.get(&a).ok_or(Error::NoSuchAccount)?.clone();
                let bid = self.bids.get(&(a, signer)).ok_or(Error::NoSuchAccount)?.clone();
                // R-5.
                if now >= auction.end_slot {
                    return Err(Error::AuctionEnded);
                }
                // R-11: a bid account from an earlier auction here.
                if bid.opened_slot < auction.created_slot {
                    return Err(Error::StaleBid);
                }
                if total < auction.reserve {
                    return Err(Error::BelowReserve);
                }
                if let Some((_, highest)) = auction.highest {
                    let step = auction.increment.max(highest / RAISE_DIVISOR);
                    if total <= highest || total - highest < step {
                        return Err(Error::TooLow);
                    }
                }
                let more = sub(total, bid.amount)?;
                self.debit(signer, more)?;
                let b = self.bids.get_mut(&(a, signer)).unwrap();
                b.lamports = add(b.lamports, more)?;
                b.amount = total;
                let auction = self.auctions.get_mut(&a).unwrap();
                auction.highest = Some((signer, total));
                // R-6: anti-sniping.
                if auction.end_slot - now < auction.window {
                    auction.end_slot = add(now, auction.window)?.min(auction.latest_end);
                }
                Ok(())
            }
            Ix::Withdraw => {
                let bid = self.bids.get(&(a, signer)).ok_or(Error::NoSuchAccount)?.clone();
                // R-7: not the highest bidder of a live auction.
                if let Some(auction) = self.auctions.get_mut(&a) {
                    if auction.highest.map(|(k, _)| k) == Some(signer) {
                        // R-12: unsettled GRACE slots after the end, they
                        // may leave, and the auction has no bids.
                        if now < add(auction.end_slot, GRACE)? {
                            return Err(Error::StillWinning);
                        }
                        auction.highest = None;
                    }
                }
                self.bids.remove(&(a, signer));
                self.credit(signer, bid.lamports)
            }
            Ix::Settle { winner } => {
                // The accounts load in order: the auction, then the winner (a
                // repeat of the seller's account is refused as it loads),
                // then the winning bid.
                let auction = self.auctions.get(&a).ok_or(Error::NoSuchAccount)?.clone();
                if seller == winner {
                    return Err(Error::DuplicateAccount);
                }
                let bid = self.bids.get(&(a, winner)).ok_or(Error::NoSuchAccount)?.clone();
                // R-8.
                if now < auction.end_slot {
                    return Err(Error::NotEnded);
                }
                let Some((highest_bidder, amount)) = auction.highest else { return Err(Error::NoBids) };
                if winner != highest_bidder {
                    return Err(Error::WrongWinner);
                }
                let rest = sub(bid.lamports, amount)?;
                self.credit(seller, amount)?;
                let t = self.tokens.get_mut(&winner).unwrap();
                *t = add(*t, auction.vault_tokens)?;
                self.credit(seller, auction.vault_lamports)?;
                self.credit(seller, auction.lamports)?;
                self.credit(winner, rest)?;
                self.auctions.remove(&a);
                self.bids.remove(&(a, winner));
                Ok(())
            }
            Ix::ReturnLot => {
                let auction = self.auctions.get(&a).ok_or(Error::NoSuchAccount)?.clone();
                // R-9.
                if now < auction.end_slot {
                    return Err(Error::NotEnded);
                }
                if auction.highest.is_some() {
                    return Err(Error::HasBids);
                }
                let t = self.tokens.get_mut(&seller).unwrap();
                *t = add(*t, auction.vault_tokens)?;
                self.credit(seller, auction.vault_lamports)?;
                self.credit(seller, auction.lamports)?;
                self.auctions.remove(&a);
                Ok(())
            }
            Ix::Gift(to, n) => {
                self.debit(signer, n)?;
                match to {
                    To::Auction => {
                        let x = self.auctions.get_mut(&a).expect("gifts go to accounts that exist");
                        x.lamports = add(x.lamports, n)?;
                    }
                    To::Bid(b) => {
                        let x = self.bids.get_mut(&(a, b)).expect("gifts go to accounts that exist");
                        x.lamports = add(x.lamports, n)?;
                    }
                }
                Ok(())
            }
            Ix::GiftTokens(n) => {
                let t = self.tokens.get_mut(&signer).expect("an actor");
                *t = t.checked_sub(n).ok_or(Error::InsufficientFunds)?;
                let x = self.auctions.get_mut(&a).expect("gifts go to accounts that exist");
                x.vault_tokens = add(x.vault_tokens, n)?;
                Ok(())
            }
        }
    }

    /// The spec's invariants, over the whole state.
    pub fn check_invariants(&self, supply: (u128, u128)) -> Result<(), String> {
        for (k, auction) in &self.auctions {
            // INV-7: the end never passes its cap (R-6).
            if auction.end_slot > auction.latest_end {
                return Err(format!("INV-7 in {k:?}: the end {} is past {}", auction.end_slot, auction.latest_end));
            }
            // INV-3: the lot stays in the vault (with any tokens sent to it).
            if auction.vault_tokens < auction.lot {
                return Err(format!("INV-3 in {k:?}"));
            }
            // INV-2: the highest bid is the largest of this auction's bids
            // (not those left from an earlier auction here: R-11), and its
            // bidder's.
            let amounts: Vec<_> = self
                .bids
                .iter()
                .filter(|((a, _), bid)| a == k && bid.opened_slot >= auction.created_slot)
                .map(|((_, b), bid)| (*b, bid.amount))
                .collect();
            match auction.highest {
                // After R-12 the highest bidder has left an auction past its
                // end and grace, and the losing bids wait to be withdrawn.
                None if self.slot >= auction.end_slot.saturating_add(GRACE) => {}
                None => {
                    if amounts.iter().any(|(_, n)| *n > 0) {
                        return Err(format!("INV-2 in {k:?}: a bid with no highest"));
                    }
                }
                Some((who, n)) => {
                    if !amounts.contains(&(who, n)) || amounts.iter().any(|(b, m)| *b != who && *m >= n) {
                        return Err(format!("INV-2 in {k:?}: {amounts:?}, highest {who:?} {n}"));
                    }
                }
            }
        }
        // INV-1: a bid account holds its rent and its amount.
        for (k, bid) in &self.bids {
            if (bid.lamports as u128) < self.rents.bid as u128 + bid.amount as u128 {
                return Err(format!("INV-1 in {k:?}: {bid:?}"));
            }
        }
        // INV-5: no lamport or token made or lost.
        let lamports: u128 = self.lamports.values().map(|n| *n as u128).sum::<u128>()
            + self.auctions.values().map(|a| a.lamports as u128 + a.vault_lamports as u128).sum::<u128>()
            + self.bids.values().map(|b| b.lamports as u128).sum::<u128>();
        let tokens: u128 = self.tokens.values().map(|n| *n as u128).sum::<u128>() + self.auctions.values().map(|a| a.vault_tokens as u128).sum::<u128>();
        if (lamports, tokens) != supply {
            return Err(format!("INV-5: lamports {lamports}, tokens {tokens}, supply {supply:?}"));
        }
        Ok(())
    }

    /// Every lamport and token there is.
    pub fn supply(&self) -> (u128, u128) {
        let l = self.lamports.values().map(|n| *n as u128).sum();
        let t = self.tokens.values().map(|n| *n as u128).sum();
        (l, t)
    }
}

/// INV-4, about a step: a live auction's end only moves later.
pub fn check_step(before: &Model, after: &Model) -> Result<(), String> {
    for (k, a) in &before.auctions {
        if let Some(b) = after.auctions.get(k) {
            if b.end_slot < a.end_slot {
                return Err(format!("INV-4 in {k:?}: the end moved from {} to {}", a.end_slot, b.end_slot));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOL: u64 = 1_000_000_000;
    const RENTS: Rents = Rents { auction: 3_000_000, bid: 1_500_000, token_account: 2_039_280, empty: 890_880 };

    /// spec.md's examples, against the model alone.
    #[test]
    fn follows_the_spec_examples() {
        let (s, a, b) = ([1; 32], [2; 32], [3; 32]);
        let k = (s, 0);
        let mut m = Model::new(RENTS, &[(s, 10 * SOL, 2_000), (a, 10 * SOL, 0), (b, 10 * SOL, 0)]);
        let supply = m.supply();
        m.apply(s, k, Ix::Create { lot: 1_000, reserve: SOL, increment: SOL / 10, end_slot: 100, window: 10 }).unwrap();
        for x in [a, b] {
            m.apply(x, k, Ix::OpenBid).unwrap();
        }
        // Example 2's refusals.
        assert_eq!(m.apply(a, k, Ix::Bid(SOL - 1)), Err(Error::BelowReserve));
        m.apply(a, k, Ix::Bid(SOL)).unwrap();
        assert_eq!(m.apply(b, k, Ix::Bid(SOL + SOL / 10 - 1)), Err(Error::TooLow));
        m.apply(b, k, Ix::Bid(SOL + SOL / 2)).unwrap();
        assert_eq!(m.apply(b, k, Ix::Withdraw), Err(Error::StillWinning));
        assert_eq!(m.apply(s, k, Ix::Settle { winner: b }), Err(Error::NotEnded));
        assert_eq!(m.apply(s, k, Ix::OpenBid), Err(Error::SellerCannotBid));
        // Example 1.
        m.apply(a, k, Ix::Withdraw).unwrap();
        assert_eq!(m.lamports[&a], 10 * SOL);
        // Example 3: a bid at 95 moves the end to 105.
        m.slot = 95;
        m.apply(a, k, Ix::OpenBid).unwrap();
        m.apply(a, k, Ix::Bid(2 * SOL)).unwrap();
        assert_eq!(m.auctions[&k].end_slot, 105);
        m.slot = 103;
        m.apply(b, k, Ix::Bid(3 * SOL)).unwrap();
        assert_eq!(m.auctions[&k].end_slot, 113);
        m.slot = 113;
        assert_eq!(m.apply(a, k, Ix::Bid(4 * SOL)), Err(Error::AuctionEnded));
        m.check_invariants(supply).unwrap();
        m.apply(a, k, Ix::Settle { winner: b }).unwrap();
        assert_eq!(m.tokens[&b], 1_000);
        assert_eq!(m.lamports[&s], 10 * SOL + 3 * SOL);
        assert_eq!(m.lamports[&b], 10 * SOL - 3 * SOL);
        assert_eq!(m.apply(s, k, Ix::Settle { winner: b }), Err(Error::NoSuchAccount), "settled once");
        m.apply(a, k, Ix::Withdraw).unwrap();
        assert_eq!(m.lamports[&a], 10 * SOL);
        m.check_invariants(supply).unwrap();
        // Example 4: no bids.
        let k = (s, 1);
        m.apply(s, k, Ix::Create { lot: 1_000, reserve: SOL, increment: 1, end_slot: 200, window: 0 }).unwrap();
        assert_eq!(m.apply(s, k, Ix::ReturnLot), Err(Error::NotEnded));
        m.slot = 200;
        m.apply(s, k, Ix::ReturnLot).unwrap();
        assert_eq!(m.tokens[&s], 1_000);
        assert_eq!(m.lamports[&s], 13 * SOL);
        m.check_invariants(supply).unwrap();
    }

    /// The runtime's rent rule: a bid that would leave the bidder with a
    /// few lamports fails; all of them is fine.
    #[test]
    fn leaves_no_system_account_below_rent() {
        let (s, a) = ([1; 32], [2; 32]);
        let k = (s, 0);
        let mut m = Model::new(RENTS, &[(s, 10 * SOL, 1), (a, 2 * SOL, 0)]);
        m.apply(s, k, Ix::Create { lot: 1, reserve: 1, increment: 1, end_slot: 10, window: 0 }).unwrap();
        m.apply(a, k, Ix::OpenBid).unwrap();
        let held = m.lamports[&a];
        assert_eq!(m.apply(a, k, Ix::Bid(held - 1)), Err(Error::Rent));
        assert_eq!(m.apply(a, k, Ix::Bid(held + 1)), Err(Error::InsufficientFunds));
        m.apply(a, k, Ix::Bid(held)).unwrap();
        assert_eq!(m.lamports[&a], 0);
    }
}

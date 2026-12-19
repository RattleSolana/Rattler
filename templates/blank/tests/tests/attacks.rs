//! Attacks: one test for each way REVIEW.md lists that a program like this
//! gets broken, aimed at this program. Each says what it tries and what
//! must happen instead. The differential test finds where the program and
//! the spec disagree; these check what the spec must forbid even when an
//! attacker crafts the accounts and the bytes.
//!
//! When you replace the example: keep the list, and aim each test at every
//! instruction it applies to. A class that can't apply gets a sentence
//! saying why, in REVIEW.md.

mod common;

use common::{system, T};
use solana_account::Account;
use solana_address::Address;
use solana_instruction::AccountMeta;
use solana_signer::Signer;

/// ATK-1, missing signer: the admin's key passed without its signature.
#[test]
fn attack_change_without_the_admins_signature() {
    let mut t = T::new();
    let admin = t.funded();
    t.open(&admin).unwrap();
    let thief = t.funded();
    // The admin's key, not signing; the thief pays and signs the transaction.
    let mut ix = t.change_ix(2, &admin.pubkey(), t.tally(&admin.pubkey()), 1);
    ix.accounts[0] = AccountMeta::new_readonly(admin.pubkey(), false);
    assert_eq!(t.send(ix, &[&thief]), Err(Some(2002)), "MissingSignature");
}

/// ATK-2, someone else's account: a stranger signs for the admin's tally.
#[test]
fn attack_change_someone_elses_tally() {
    let mut t = T::new();
    let (admin, stranger) = (t.funded(), t.funded());
    t.open(&admin).unwrap();
    t.change(1, &admin, &admin.pubkey(), 5).unwrap();
    assert_eq!(t.change(2, &stranger, &admin.pubkey(), 5), Err(Some(6000)), "NotTheAdmin");
    assert_eq!(t.read(&admin.pubkey()).unwrap().value, 5);
}

/// ATK-3, squatting: the address of a tally can't be taken first. It has
/// the admin in its seeds, so a stranger's open lands on their own.
#[test]
fn attack_open_someone_elses_tally_first() {
    let mut t = T::new();
    let (admin, stranger) = (t.funded(), t.funded());
    let ix = t.open_ix(&stranger.pubkey(), t.tally(&admin.pubkey()));
    assert!(t.send(ix, &[&stranger]).is_err(), "not the stranger's address");
    t.open(&admin).unwrap();
    assert_eq!(t.read(&admin.pubkey()).unwrap().admin, admin.pubkey().to_bytes());
}

/// ATK-4, re-initializing: opening again, to reset the value.
#[test]
fn attack_open_again_to_reset() {
    let mut t = T::new();
    let admin = t.funded();
    t.open(&admin).unwrap();
    t.change(1, &admin, &admin.pubkey(), 9).unwrap();
    assert_eq!(t.open(&admin), Err(Some(2015)), "AccountInUse");
    assert_eq!(t.read(&admin.pubkey()).unwrap().value, 9);
}

/// ATK-5, prefunding: lamports sent to the address before it's created
/// would make a plain create fail forever. `#[init]` takes them.
#[test]
fn attack_prefund_the_tally_address() {
    let mut t = T::new();
    let admin = t.funded();
    let at = t.tally(&admin.pubkey());
    t.svm.airdrop(&at, 1_000_000).unwrap();
    t.open(&admin).unwrap();
    assert_eq!(t.read(&admin.pubkey()).unwrap().value, 0);
}

/// ATK-6, a forged account: the same bytes as a tally naming the
/// attacker, but owned by another program, or by this one without a
/// Tally's discriminator.
#[test]
fn attack_a_forged_tally() {
    let mut t = T::new();
    let thief = t.funded();
    let mut data = vec![0u8; 48];
    data[8..40].copy_from_slice(thief.pubkey().as_ref());
    for (owner, want) in [(system(), 2004), (t.id, 2007)] {
        let fake = harness::address();
        t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: data.clone(), owner, executable: false, rent_epoch: 0 }).unwrap();
        let ix = t.change_ix(1, &thief.pubkey(), fake, 1);
        assert_eq!(t.send(ix, &[&thief]), Err(Some(want)));
    }
}

/// ATK-7, a wrong address for a derived account: open with an address
/// that isn't ("tally", admin).
#[test]
fn attack_open_at_an_address_not_from_the_seeds() {
    let mut t = T::new();
    let admin = t.funded();
    let ix = t.open_ix(&admin.pubkey(), Address::new_from_array([7; 32]));
    assert!(t.send(ix, &[&admin]).is_err());
}

/// ATK-8, arithmetic at the edges: past CAP by one, below zero by one.
/// (The differential test covers the rest of the range.)
#[test]
fn attack_the_edges_of_the_value() {
    let mut t = T::new();
    let admin = t.funded();
    let me = admin.pubkey();
    t.open(&admin).unwrap();
    t.change(1, &admin, &me, model::CAP - 1).unwrap();
    assert_eq!(t.change(1, &admin, &me, 2), Err(Some(6001)));
    assert_eq!(t.change(1, &admin, &me, u64::MAX), Err(Some(6001)), "no wrap past u64");
    assert_eq!(t.change(2, &admin, &me, model::CAP), Err(Some(6002)));
}

//! vesting in Solana's VM: spec.md's examples, one test each. `rattle
//! test` builds the program and runs these (and differential.rs and
//! attacks.rs) with RATTLE_PROGRAM set to it.

mod common;

use common::{ata, T};
use model::{State, MAX_TRANCHES};
use solana_signer::Signer;

/// spec.md, example 1: two tranches; the first claimed once unlocked, the
/// second revoked while still locked.
#[test]
fn claims_what_unlocked_and_revokes_what_did_not() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(0);
    let g = (grantor.pubkey(), beneficiary.pubkey(), 0);
    // The VM doesn't start at slot 0; an unlock at slot 10 would be long
    // past. Set the slot first.
    assert!(harness::slot(&t.svm) > 20);
    t.warp(5);
    t.create(&grantor, &g).unwrap();
    t.add(&grantor, &g, 10, 100).unwrap();
    t.add(&grantor, &g, 20, 200).unwrap();
    assert_eq!(t.balance(&t.vault(&g)), 300);
    assert_eq!(t.claim(&beneficiary, &g), Err(Some(6006)), "NothingToClaim before slot 10");
    t.warp(10);
    t.claim(&beneficiary, &g).unwrap();
    assert_eq!(t.balance(&ata(&g.1, &t.mint)), 100);
    t.warp(15);
    t.revoke(&grantor, &g).unwrap();
    assert_eq!(t.balance(&ata(&g.0, &t.mint)), 1_000 - 300 + 200);
    assert_eq!(t.balance(&t.vault(&g)), 0);
    let grant = t.read(&g).unwrap();
    assert_eq!(grant.tranches.iter().map(|x| x.state).collect::<Vec<_>>(), [State::Claimed, State::Revoked]);
    assert_eq!(grant.locked, 0);
    assert_eq!(t.revoke(&grantor, &g), Err(Some(6007)), "NothingToRevoke");
    assert_eq!(t.claim(&beneficiary, &g), Err(Some(6006)), "a revoked tranche never unlocks");
}

/// spec.md, example 2: who may do what, and the edges.
#[test]
fn refuses_the_wrong_signer_zero_too_much_and_a_ninth_tranche() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(5);
    let g = (grantor.pubkey(), beneficiary.pubkey(), 0);
    t.warp(1);
    t.create(&grantor, &g).unwrap();
    assert_eq!(t.create(&grantor, &g), Err(Some(2015)), "AccountInUse: one grant per id");
    assert_eq!(t.add(&beneficiary, &g, 0, 1), Err(Some(6000)), "NotTheGrantor");
    assert_eq!(t.add(&grantor, &g, 0, 0), Err(Some(6004)), "ZeroAmount");
    assert_eq!(t.add(&grantor, &g, 0, 1_001), Err(Some(1)), "SPL Token: insufficient funds");
    t.add(&grantor, &g, 0, 1).unwrap();
    assert_eq!(t.claim(&grantor, &g), Err(Some(6001)), "NotTheBeneficiary");
    assert_eq!(t.revoke(&beneficiary, &g), Err(Some(6000)), "NotTheGrantor");
    for _ in 1..MAX_TRANCHES {
        t.add(&grantor, &g, 100, 1).unwrap();
    }
    assert_eq!(t.add(&grantor, &g, 100, 1), Err(Some(6005)), "TooManyTranches");
    assert_eq!(t.read(&g).unwrap().tranches.len(), MAX_TRANCHES);
}

/// spec.md, example 3: one claim takes every unlocked tranche at once.
#[test]
fn one_claim_takes_every_unlocked_tranche() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(0);
    let g = (grantor.pubkey(), beneficiary.pubkey(), 0);
    t.warp(0);
    t.create(&grantor, &g).unwrap();
    for (slot, amount) in [(3, 10), (1, 20), (2, 30), (50, 40)] {
        t.add(&grantor, &g, slot, amount).unwrap();
    }
    t.warp(3);
    t.claim(&beneficiary, &g).unwrap();
    assert_eq!(t.balance(&ata(&g.1, &t.mint)), 60);
    assert_eq!(t.read(&g).unwrap().locked, 40);
}

/// spec.md, example 4: a grant used up (8 tranches, none Locked) closes,
/// its rent and the vault's back to the grantor and what was sent to the
/// vault directly to the grantor's tokens; the next grant takes another
/// id, and the closed id can be used again.
#[test]
fn closes_a_used_up_grant_and_starts_another() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(3);
    let (k, b) = (grantor.pubkey(), beneficiary.pubkey());
    let g = (k, b, 0);
    t.warp(10);
    t.create(&grantor, &g).unwrap();
    for i in 0..MAX_TRANCHES as u64 {
        t.add(&grantor, &g, 5 + i * 3, 10).unwrap();
    }
    assert_eq!(t.close(&grantor, &g), Err(Some(6009)), "StillLocked");
    t.claim(&beneficiary, &g).unwrap();
    assert_eq!(t.close(&grantor, &g), Err(Some(6009)), "StillLocked: the later ones");
    t.revoke(&grantor, &g).unwrap();
    t.donate(&beneficiary, &g, 3).unwrap();
    assert_eq!(t.close(&beneficiary, &g), Err(Some(6000)), "NotTheGrantor");
    let rent = t.lamports(&t.grant(&g)) + t.lamports(&t.vault(&g));
    let before = t.lamports(&k);
    t.close(&grantor, &g).unwrap();
    assert!(t.svm.get_account(&t.grant(&g)).map_or(true, |a| a.lamports == 0), "the grant is closed");
    assert!(t.svm.get_account(&t.vault(&g)).map_or(true, |a| a.lamports == 0), "the vault is closed");
    // Its rent, less the transaction's fee.
    assert!(t.lamports(&k) + 10_000 >= before + rent, "the rent came back");
    assert_eq!(t.balance(&ata(&k, &t.mint)), 1_000 - 20 + 3, "two tranches claimed; the donation swept");
    assert_eq!(t.claim(&beneficiary, &g), Err(Some(2004)), "gone");

    let next = (k, b, 1);
    t.create(&grantor, &next).unwrap();
    t.add(&grantor, &next, 100, 5).unwrap();
    t.create(&grantor, &g).unwrap();
    assert_eq!(t.read(&g).unwrap().tranches.len(), 0, "the closed id is new again");
}

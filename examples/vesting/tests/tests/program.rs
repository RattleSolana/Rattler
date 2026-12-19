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
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    t.warp(5);
    t.create(&grantor, &b).unwrap();
    t.add(&grantor, &g, &b, 10, 100).unwrap();
    t.add(&grantor, &g, &b, 20, 200).unwrap();
    assert_eq!(t.balance(&t.vault(&g, &b)), 300);
    assert_eq!(t.claim(&beneficiary, &g, &b), Err(Some(6006)), "NothingToClaim before slot 10");
    t.warp(10);
    t.claim(&beneficiary, &g, &b).unwrap();
    assert_eq!(t.balance(&ata(&b, &t.mint)), 100);
    t.warp(15);
    t.revoke(&grantor, &g, &b).unwrap();
    assert_eq!(t.balance(&ata(&g, &t.mint)), 1_000 - 300 + 200);
    assert_eq!(t.balance(&t.vault(&g, &b)), 0);
    let grant = t.read(&g, &b).unwrap();
    assert_eq!(grant.tranches.iter().map(|x| x.state).collect::<Vec<_>>(), [State::Claimed, State::Revoked]);
    assert_eq!((grant.deposited, grant.claimed, grant.revoked), (300, 100, 200));
    assert_eq!(t.revoke(&grantor, &g, &b), Err(Some(6007)), "NothingToRevoke");
    assert_eq!(t.claim(&beneficiary, &g, &b), Err(Some(6006)), "a revoked tranche never unlocks");
}

/// spec.md, example 2: who may do what, and the edges.
#[test]
fn refuses_the_wrong_signer_zero_too_much_and_a_ninth_tranche() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(5);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    t.create(&grantor, &b).unwrap();
    assert_eq!(t.create(&grantor, &b), Err(Some(2015)), "AccountInUse: one grant per grantor, beneficiary and mint");
    assert_eq!(t.add(&beneficiary, &g, &b, 0, 1), Err(Some(6000)), "NotTheGrantor");
    assert_eq!(t.add(&grantor, &g, &b, 0, 0), Err(Some(6004)), "ZeroAmount");
    assert_eq!(t.add(&grantor, &g, &b, 0, 1_001), Err(Some(1)), "SPL Token: insufficient funds");
    t.add(&grantor, &g, &b, 0, 1).unwrap();
    assert_eq!(t.claim(&grantor, &g, &b), Err(Some(6001)), "NotTheBeneficiary");
    assert_eq!(t.revoke(&beneficiary, &g, &b), Err(Some(6000)), "NotTheGrantor");
    for _ in 1..MAX_TRANCHES {
        t.add(&grantor, &g, &b, 100, 1).unwrap();
    }
    assert_eq!(t.add(&grantor, &g, &b, 100, 1), Err(Some(6005)), "TooManyTranches");
    assert_eq!(t.read(&g, &b).unwrap().tranches.len(), MAX_TRANCHES);
}

/// spec.md, example 3: one claim takes every unlocked tranche at once.
#[test]
fn one_claim_takes_every_unlocked_tranche() {
    let mut t = T::new();
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(0);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    t.create(&grantor, &b).unwrap();
    for (slot, amount) in [(3, 10), (1, 20), (2, 30), (50, 40)] {
        t.add(&grantor, &g, &b, slot, amount).unwrap();
    }
    t.warp(3);
    t.claim(&beneficiary, &g, &b).unwrap();
    assert_eq!(t.balance(&ata(&b, &t.mint)), 60);
    assert_eq!(t.read(&g, &b).unwrap().claimed, 60);
}

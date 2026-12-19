//! {{name}} in Solana's VM: spec.md's examples, one test each. `rattle
//! test` builds the program and runs these (and differential.rs and
//! attacks.rs) with RATTLE_PROGRAM set to it.

mod common;

use common::T;
use model::CAP;
use solana_signer::Signer;

/// spec.md, example 1: open, add, take off.
#[test]
fn opens_adds_and_takes_off() {
    let mut t = T::new();
    let admin = t.funded();
    t.open(&admin).unwrap();
    t.change(1, &admin, &admin.pubkey(), 7).unwrap();
    t.change(2, &admin, &admin.pubkey(), 3).unwrap();
    let tally = t.read(&admin.pubkey()).unwrap();
    assert_eq!(tally.value, 4);
    assert_eq!(tally.admin, admin.pubkey().to_bytes());
}

/// spec.md, example 2: up to CAP and not past it; down to 0 and not below.
#[test]
fn stops_at_the_cap_and_at_zero() {
    let mut t = T::new();
    let admin = t.funded();
    let me = admin.pubkey();
    t.open(&admin).unwrap();
    t.change(1, &admin, &me, CAP).unwrap();
    assert_eq!(t.change(1, &admin, &me, 1), Err(Some(6001)), "OverCap");
    t.change(2, &admin, &me, CAP).unwrap();
    assert_eq!(t.change(2, &admin, &me, 1), Err(Some(6002)), "NotEnough");
    assert_eq!(t.change(1, &admin, &me, 0), Err(Some(6003)), "ZeroAmount");
}

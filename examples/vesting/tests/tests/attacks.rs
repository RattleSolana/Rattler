//! Attacks: one test for each threat spec.md lists (ATK-n), aimed at every
//! instruction it applies to. Each says what it tries and what must
//! happen instead. The differential test finds where the program and the
//! spec disagree; these check what the spec must forbid even when an
//! attacker crafts the accounts and the bytes.

mod common;

use common::{ata, system, token, token_2022, T, GRANT_SIZE};
use solana_account::Account;
use solana_address::Address;
use solana_instruction::AccountMeta;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// A grant from a new grantor to a new beneficiary, with one tranche of
/// 100 unlocked at slot 10 and one of 200 at slot 1000; the slot is 10.
fn granted(t: &mut T) -> (Keypair, Keypair) {
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(0);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    t.create(&grantor, &b).unwrap();
    t.add(&grantor, &g, &b, 10, 100).unwrap();
    t.add(&grantor, &g, &b, 1_000, 200).unwrap();
    t.warp(10);
    (grantor, beneficiary)
}

/// ATK-1, missing signer: the beneficiary's key passed to claim, and the
/// grantor's to revoke, without their signatures.
#[test]
fn attack_claim_or_revoke_without_the_signature() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    let thief = t.funded(0);
    for (tag, key) in [(2, b), (3, g)] {
        let mut ix = t.pay_ix(tag, &key, &g, &b);
        ix.accounts[0] = AccountMeta::new_readonly(key, false);
        // Paid to the thief's own account, the thief signing.
        ix.accounts[4] = AccountMeta::new(ata(&thief.pubkey(), &t.mint), false);
        assert_eq!(t.send(ix, &[&thief]), Err(Some(2002)), "MissingSignature");
    }
    assert_eq!(t.balance(&t.vault(&g, &b)), 300);
}

/// ATK-2, someone else's grant: a stranger claims, revokes, or adds to a
/// grant with their own signature.
#[test]
fn attack_someone_elses_grant() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    let thief = t.funded(10);
    assert_eq!(t.claim(&thief, &g, &b), Err(Some(6001)), "NotTheBeneficiary");
    assert_eq!(t.revoke(&thief, &g, &b), Err(Some(6000)), "NotTheGrantor");
    // A tranche added by someone else would let them revoke it later as the
    // grant's tokens; only the grantor adds.
    assert_eq!(t.add(&thief, &g, &b, 0, 10), Err(Some(6000)), "NotTheGrantor");
    // And each party only in its own role.
    assert_eq!(t.revoke(&beneficiary, &g, &b), Err(Some(6000)));
    assert_eq!(t.claim(&grantor, &g, &b), Err(Some(6001)));
    assert_eq!(t.balance(&t.vault(&g, &b)), 300);
}

/// ATK-3, squatting: a stranger creates the grant from a grantor to a
/// beneficiary first, to own it. The address has the grantor in its
/// seeds and the grantor must sign, so the stranger's create can't land
/// there.
#[test]
fn attack_create_someone_elses_grant_first() {
    let mut t = T::new();
    let (grantor, beneficiary, thief) = (t.funded(1_000), t.funded(0), t.funded(0));
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    let mut ix = t.create_ix(&thief.pubkey(), &b);
    ix.accounts[3] = AccountMeta::new(t.grant(&g, &b), false);
    ix.accounts[4] = AccountMeta::new(t.vault(&g, &b), false);
    assert_eq!(t.send(ix, &[&thief]), Err(Some(2008)), "WrongSeeds");
    t.create(&grantor, &b).unwrap();
}

/// ATK-4, re-initializing: creating again, to reset the tranches and
/// strand the vault's tokens.
#[test]
fn attack_create_again_to_reset() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    assert_eq!(t.create(&grantor, &b), Err(Some(2015)), "AccountInUse");
    assert_eq!(t.read(&g, &b).unwrap().tranches.len(), 2);
}

/// ATK-5, prefunding: lamports at the grant's address, or at its vault's,
/// before the create would make a plain create fail forever.
#[test]
fn attack_prefund_the_grant_and_the_vault() {
    let mut t = T::new();
    let (grantor, beneficiary) = (t.funded(1_000), t.funded(0));
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    t.svm.airdrop(&t.grant(&g, &b), 1_000_000).unwrap();
    t.svm.airdrop(&t.vault(&g, &b), 1_000_000).unwrap();
    t.create(&grantor, &b).unwrap();
    t.add(&grantor, &g, &b, 0, 5).unwrap();
    t.claim(&beneficiary, &g, &b).unwrap();
}

/// ATK-6, a forged grant: a grant's bytes naming the thief as the
/// beneficiary, owned by another program, by this one without a Grant's
/// discriminator, or (bytes only this program could have written) at an
/// address that isn't the grant's own, so the program can't sign for it.
#[test]
fn attack_a_forged_grant() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let thief = t.funded(0);
    let real = t.svm.get_account(&t.grant(&grantor.pubkey(), &beneficiary.pubkey())).unwrap().data;
    assert_eq!(real.len(), GRANT_SIZE);
    let fake = harness::address();
    let vault = harness::address();
    let mint = t.mint;
    t.put_tokens(vault, &mint, &fake, 300);
    let mut data = real.clone();
    data[8 + 32..8 + 64].copy_from_slice(thief.pubkey().as_ref());
    data[8 + 96..8 + 128].copy_from_slice(vault.as_ref());
    let mut no_discriminator = data.clone();
    no_discriminator[..8].fill(0);
    for (owner, data, want) in [(system(), &data, 2004), (t.id, &no_discriminator, 2007), (t.id, &data, 6008)] {
        t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: data.clone(), owner, executable: false, rent_epoch: 0 }).unwrap();
        let mut ix = t.pay_ix(2, &thief.pubkey(), &grantor.pubkey(), &beneficiary.pubkey());
        ix.accounts[1] = AccountMeta::new(fake, false);
        ix.accounts[3] = AccountMeta::new(vault, false);
        assert_eq!(t.send(ix, &[&thief]), Err(Some(want)));
    }
    assert_eq!(t.balance(&vault), 300);
}

/// ATK-7, the wrong vault or mint: claiming from another grant's vault, or
/// adding "tokens" of a worthless mint the attacker made.
#[test]
fn attack_the_wrong_vault_or_mint() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    // The thief's own grant, to an accomplice, beside the real one.
    let thief = t.funded(1);
    let accomplice = t.funded(0);
    t.create(&thief, &accomplice.pubkey()).unwrap();
    t.add(&thief, &thief.pubkey(), &accomplice.pubkey(), 0, 1).unwrap();
    let mut ix = t.pay_ix(2, &accomplice.pubkey(), &thief.pubkey(), &accomplice.pubkey());
    ix.accounts[3] = AccountMeta::new(t.vault(&g, &b), false);
    assert_eq!(t.send(ix, &[&accomplice]), Err(Some(6002)), "WrongVault");
    // A mint of the thief's own, and an account of it.
    let fake_mint = harness::address();
    t.put_mint(fake_mint, token());
    let from = harness::address();
    t.put_tokens(from, &fake_mint, &grantor.pubkey(), 1_000);
    let mut ix = t.add_ix(&g, &g, &b, 0, 1_000);
    ix.accounts[2] = AccountMeta::new_readonly(fake_mint, false);
    ix.accounts[3] = AccountMeta::new(from, false);
    assert_eq!(t.send(ix, &[&grantor]), Err(Some(6003)), "WrongMint");
    assert_eq!(t.balance(&t.vault(&g, &b)), 300);
}

/// ATK-8, arithmetic and bounds: more than the grantor holds, u64::MAX, a
/// ninth tranche. No sum can overflow: each tranche was deposited, so
/// what's claimed or revoked is at most the supply.
#[test]
fn attack_the_edges() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    assert_eq!(t.add(&grantor, &g, &b, 0, 701), Err(Some(1)), "SPL Token: insufficient funds");
    assert_eq!(t.add(&grantor, &g, &b, 0, u64::MAX), Err(Some(1)));
    for _ in 2..8 {
        t.add(&grantor, &g, &b, 0, 1).unwrap();
    }
    assert_eq!(t.add(&grantor, &g, &b, 0, 1), Err(Some(6005)), "TooManyTranches");
    // Every tranche at or before slot 10 at once: 100 + 6.
    t.claim(&beneficiary, &g, &b).unwrap();
    assert_eq!(t.balance(&ata(&b, &t.mint)), 106);
}

/// ATK-9, another token program: Token-2022 (whose transfer fees and hooks
/// would make the vault hold less than the tranches say) or a program of
/// the attacker's own, on each instruction.
#[test]
fn attack_another_token_program() {
    let mut t = T::new();
    let (grantor, beneficiary) = granted(&mut t);
    let (g, b) = (grantor.pubkey(), beneficiary.pubkey());
    let fake = Address::new_from_array([9; 32]);
    for program in [token_2022(), fake] {
        let mut ix = t.create_ix(&g, &Address::new_from_array([5; 32]));
        ix.accounts[5] = AccountMeta::new_readonly(program, false);
        assert_eq!(t.send(ix, &[&grantor]), Err(Some(3000)), "create");
        let mut ix = t.add_ix(&g, &g, &b, 0, 1);
        ix.accounts[5] = AccountMeta::new_readonly(program, false);
        assert_eq!(t.send(ix, &[&grantor]), Err(Some(3000)), "add_tranche");
        for (tag, k) in [(2, &beneficiary), (3, &grantor)] {
            let mut ix = t.pay_ix(tag, &k.pubkey(), &g, &b);
            ix.accounts[5] = AccountMeta::new_readonly(program, false);
            assert_eq!(t.send(ix, &[k]), Err(Some(3000)), "claim or revoke");
        }
    }
    assert_eq!(t.balance(&t.vault(&g, &b)), 300);
}

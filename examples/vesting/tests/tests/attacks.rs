//! Attacks: one test for each threat spec.md lists (ATK-n), aimed at every
//! instruction it applies to. Each says what it tries and what must
//! happen instead. The differential test finds where the program and the
//! spec disagree; these check what the spec must forbid even when an
//! attacker crafts the accounts and the bytes.

mod common;

use common::{ata, system, token, token_2022, G, T, GRANT_SIZE};
use model::MAX_TRANCHES;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::AccountMeta;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// Grant 0 from a new grantor to a new beneficiary, with one tranche of
/// 100 unlocked at slot 10 and one of 200 at slot 1000; the slot is 10.
fn granted(t: &mut T) -> (Keypair, Keypair, G) {
    let grantor = t.funded(1_000);
    let beneficiary = t.funded(0);
    let g = (grantor.pubkey(), beneficiary.pubkey(), 0);
    t.warp(1);
    t.create(&grantor, &g).unwrap();
    t.add(&grantor, &g, 10, 100).unwrap();
    t.add(&grantor, &g, 1_000, 200).unwrap();
    t.warp(10);
    (grantor, beneficiary, g)
}

/// ATK-1, missing signer: the beneficiary's key passed to claim, and the
/// grantor's to revoke and close, without their signatures.
#[test]
fn attack_claim_revoke_or_close_without_the_signature() {
    let mut t = T::new();
    let (_, _, g) = granted(&mut t);
    let thief = t.funded(0);
    for (tag, key) in [(2, g.1), (3, g.0), (4, g.0)] {
        let mut ix = t.pay_ix(tag, &key, &g);
        ix.accounts[0].is_signer = false;
        // Paid to the thief's own account, the thief signing.
        ix.accounts[4] = AccountMeta::new(ata(&thief.pubkey(), &t.mint), false);
        assert_eq!(t.send(ix, &[&thief]), Err(Some(2002)), "MissingSignature");
    }
    assert_eq!(t.balance(&t.vault(&g)), 300);
}

/// ATK-2, someone else's grant: a stranger claims, revokes, closes, or
/// adds to a grant with their own signature.
#[test]
fn attack_someone_elses_grant() {
    let mut t = T::new();
    let (grantor, beneficiary, g) = granted(&mut t);
    let thief = t.funded(10);
    assert_eq!(t.claim(&thief, &g), Err(Some(6001)), "NotTheBeneficiary");
    assert_eq!(t.revoke(&thief, &g), Err(Some(6000)), "NotTheGrantor");
    assert_eq!(t.close(&thief, &g), Err(Some(6000)), "NotTheGrantor");
    // A tranche added by someone else would let them revoke it later as the
    // grant's tokens; only the grantor adds.
    assert_eq!(t.add(&thief, &g, 0, 10), Err(Some(6000)), "NotTheGrantor");
    // And each party only in its own role.
    assert_eq!(t.revoke(&beneficiary, &g), Err(Some(6000)));
    assert_eq!(t.claim(&grantor, &g), Err(Some(6001)));
    assert_eq!(t.balance(&t.vault(&g)), 300);
}

/// ATK-3, squatting: a stranger creates a grant from a grantor to a
/// beneficiary first, to own it, at any id. The address has the grantor
/// in its seeds and the grantor must sign, so the stranger's create can't
/// land there.
#[test]
fn attack_create_someone_elses_grant_first() {
    let mut t = T::new();
    let (grantor, beneficiary, thief) = (t.funded(1_000), t.funded(0), t.funded(0));
    for id in [0, 1, u64::MAX] {
        let g = (grantor.pubkey(), beneficiary.pubkey(), id);
        let mut ix = t.create_ix(&(thief.pubkey(), g.1, id));
        ix.accounts[3] = AccountMeta::new(t.grant(&g), false);
        ix.accounts[4] = AccountMeta::new(t.vault(&g), false);
        assert_eq!(t.send(ix, &[&thief]), Err(Some(2008)), "WrongSeeds");
        t.create(&grantor, &g).unwrap();
    }
}

/// ATK-4, re-initializing: creating again, to reset the tranches and
/// strand the vault's tokens.
#[test]
fn attack_create_again_to_reset() {
    let mut t = T::new();
    let (grantor, _, g) = granted(&mut t);
    assert_eq!(t.create(&grantor, &g), Err(Some(2015)), "AccountInUse");
    assert_eq!(t.read(&g).unwrap().tranches.len(), 2);
}

/// ATK-5, prefunding: lamports at the grant's address, or at its vault's,
/// before the create would make a plain create fail forever.
#[test]
fn attack_prefund_the_grant_and_the_vault() {
    let mut t = T::new();
    let (grantor, beneficiary) = (t.funded(1_000), t.funded(0));
    let g = (grantor.pubkey(), beneficiary.pubkey(), 7);
    t.svm.airdrop(&t.grant(&g), 1_000_000).unwrap();
    t.svm.airdrop(&t.vault(&g), 1_000_000).unwrap();
    t.create(&grantor, &g).unwrap();
    t.warp(1);
    t.add(&grantor, &g, 0, 5).unwrap();
    t.claim(&beneficiary, &g).unwrap();
}

/// ATK-6, a forged grant: a grant's bytes naming the thief as the
/// beneficiary, owned by another program, by this one without a Grant's
/// discriminator, or (bytes only this program could have written) at an
/// address that isn't the grant's own, so the program can't sign for it.
#[test]
fn attack_a_forged_grant() {
    let mut t = T::new();
    let (_, _, g) = granted(&mut t);
    let thief = t.funded(0);
    let real = t.svm.get_account(&t.grant(&g)).unwrap().data;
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
        let mut ix = t.pay_ix(2, &thief.pubkey(), &g);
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
    let (grantor, _, g) = granted(&mut t);
    // The thief's own grant, to an accomplice, beside the real one.
    let thief = t.funded(1);
    let accomplice = t.funded(0);
    let own = (thief.pubkey(), accomplice.pubkey(), 0);
    t.create(&thief, &own).unwrap();
    t.add(&thief, &own, 0, 1).unwrap();
    let mut ix = t.pay_ix(2, &accomplice.pubkey(), &own);
    ix.accounts[3] = AccountMeta::new(t.vault(&g), false);
    assert_eq!(t.send(ix, &[&accomplice]), Err(Some(6002)), "WrongVault");
    // A mint of the thief's own, and an account of it.
    let fake_mint = harness::address();
    t.put_mint(fake_mint, token());
    let from = harness::address();
    t.put_tokens(from, &fake_mint, &grantor.pubkey(), 1_000);
    let mut ix = t.add_ix(&g.0, &g, 0, 1_000);
    ix.accounts[2] = AccountMeta::new_readonly(fake_mint, false);
    ix.accounts[3] = AccountMeta::new(from, false);
    assert_eq!(t.send(ix, &[&grantor]), Err(Some(6003)), "WrongMint");
    assert_eq!(t.balance(&t.vault(&g)), 300);
}

/// ATK-8, arithmetic and bounds: more than the grantor holds, u64::MAX, a
/// ninth tranche; and tranches of the whole supply of a u64::MAX mint,
/// added and revoked again and again across grants. The grant keeps only
/// what's Locked, which the vault holds, so nothing can overflow; a
/// lifetime total of deposits would (the first version kept one).
#[test]
fn attack_the_edges() {
    let mut t = T::new();
    let (grantor, beneficiary, g) = granted(&mut t);
    assert_eq!(t.add(&grantor, &g, 0, 701), Err(Some(1)), "SPL Token: insufficient funds");
    assert_eq!(t.add(&grantor, &g, 0, u64::MAX), Err(Some(1)));
    for _ in 2..MAX_TRANCHES {
        t.add(&grantor, &g, 0, 1).unwrap();
    }
    assert_eq!(t.add(&grantor, &g, 0, 1), Err(Some(6005)), "TooManyTranches");
    // Every tranche at or before slot 10 at once: 100 + 6.
    t.claim(&beneficiary, &g).unwrap();
    assert_eq!(t.balance(&ata(&g.1, &t.mint)), 106);

    let whale = t.funded(u64::MAX);
    for id in 0..3 {
        let w = (whale.pubkey(), g.1, id);
        t.create(&whale, &w).unwrap();
        for _ in 0..MAX_TRANCHES {
            t.add(&whale, &w, 1_000_000, u64::MAX).unwrap();
            assert_eq!(t.read(&w).unwrap().locked, u64::MAX);
            t.revoke(&whale, &w).unwrap();
        }
        t.close(&whale, &w).unwrap();
    }
    assert_eq!(t.balance(&ata(&whale.pubkey(), &t.mint)), u64::MAX);
}

/// ATK-9, another token program: Token-2022 (whose transfer fees and hooks
/// would make the vault hold less than the tranches say) or a program of
/// the attacker's own, on each instruction; and a Token-2022 mint with SPL
/// Token's program, which `#[mint]` alone would let through.
#[test]
fn attack_another_token_program() {
    let mut t = T::new();
    let (grantor, beneficiary, g) = granted(&mut t);
    let fake = Address::new_from_array([9; 32]);
    for program in [token_2022(), fake] {
        let mut ix = t.create_ix(&(g.0, g.1, 1));
        ix.accounts[5] = AccountMeta::new_readonly(program, false);
        assert_eq!(t.send(ix, &[&grantor]), Err(Some(3000)), "create");
        let mut ix = t.add_ix(&g.0, &g, 0, 1);
        ix.accounts[5] = AccountMeta::new_readonly(program, false);
        assert_eq!(t.send(ix, &[&grantor]), Err(Some(3000)), "add_tranche");
        for (tag, k) in [(2, &beneficiary), (3, &grantor), (4, &grantor)] {
            let mut ix = t.pay_ix(tag, &k.pubkey(), &g);
            ix.accounts[5] = AccountMeta::new_readonly(program, false);
            assert_eq!(t.send(ix, &[k]), Err(Some(3000)), "claim, revoke or close");
        }
    }
    // A mint owned by Token-2022, passed with SPL Token's program.
    let mint_2022 = harness::address();
    t.put_mint(mint_2022, token_2022());
    let other = (g.0, g.1, 2);
    let mut ix = t.create_ix(&other);
    let grant = Address::find_program_address(&[b"grant", g.0.as_ref(), g.1.as_ref(), mint_2022.as_ref(), &2u64.to_le_bytes()], &t.id).0;
    ix.accounts[2] = AccountMeta::new_readonly(mint_2022, false);
    ix.accounts[3] = AccountMeta::new(grant, false);
    ix.accounts[4] = AccountMeta::new(ata(&grant, &mint_2022), false);
    assert_eq!(t.send(ix, &[&grantor]), Err(Some(3000)), "a Token-2022 mint");
    assert_eq!(t.balance(&t.vault(&g)), 300);
}

/// ATK-10, closing early: closing a grant with a tranche still Locked,
/// unlocked or not, would take the beneficiary's tokens or end the
/// grantor's promise.
#[test]
fn attack_close_with_a_tranche_locked() {
    let mut t = T::new();
    let (grantor, beneficiary, g) = granted(&mut t);
    // Tranche 0 has unlocked but isn't claimed; tranche 1 is to come.
    assert_eq!(t.close(&grantor, &g), Err(Some(6009)), "StillLocked");
    t.revoke(&grantor, &g).unwrap();
    assert_eq!(t.close(&grantor, &g), Err(Some(6009)), "the unlocked one is still the beneficiary's");
    t.claim(&beneficiary, &g).unwrap();
    t.close(&grantor, &g).unwrap();
    assert_eq!(t.balance(&ata(&g.1, &t.mint)), 100);
}

/// Not an attack the program stops: the mint's freeze authority can
/// freeze the vault, and then no claim, revoke or close goes through. The
/// spec names it as a trust assumption (§7); this shows what it means.
#[test]
fn a_frozen_vault_blocks_payouts() {
    let mut t = T::new();
    let (grantor, beneficiary, g) = granted(&mut t);
    let vault = t.vault(&g);
    let mut a = t.svm.get_account(&vault).unwrap();
    a.data[108] = 2; // frozen, as the freeze authority would leave it
    t.svm.set_account(vault, a).unwrap();
    assert_eq!(t.claim(&beneficiary, &g), Err(Some(17)), "SPL Token: account frozen");
    assert_eq!(t.revoke(&grantor, &g), Err(Some(17)));
}

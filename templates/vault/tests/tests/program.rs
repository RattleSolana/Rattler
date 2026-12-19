//! {{name}} in Solana's VM (litesvm, with mainnet's features). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.
//!
//! Most tests are attacks: each one tries something the vault must refuse
//! and checks it was refused for the right reason, by the error's name in
//! the program's log.

use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::str::FromStr;

fn system() -> Address {
    Address::from_str("11111111111111111111111111111111").unwrap()
}
fn clock() -> Address {
    Address::from_str("SysvarC1ock11111111111111111111111111111111").unwrap()
}

/// 1 Jan 2030, as Unix time.
const UNLOCK: u64 = 1_893_456_000;

struct T {
    svm: LiteSVM,
    id: Address,
    owner: Keypair,
    vault: Address,
}

fn setup() -> T {
    let mut svm = LiteSVM::new().with_mainnet_features();
    let id = harness::address();
    harness::add_program(&mut svm, id);
    let owner = harness::keypair();
    svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();
    let vault = Address::find_program_address(&[b"vault", owner.pubkey().as_ref()], &id).0;
    let mut t = T { svm, id, owner, vault };
    t.set_time(UNLOCK - 1000);
    let o = t.owner.insecure_clone();
    t.send(ix_data(0, UNLOCK), t.open_accounts(t.vault), &[&o]).unwrap();
    t.send(ix_data(1, 5_000_000_000), vec![AccountMeta::new(o.pubkey(), true), AccountMeta::new(t.vault, false), AccountMeta::new_readonly(system(), false)], &[&o]).unwrap();
    t
}

fn ix_data(tag: u8, word: u64) -> Vec<u8> {
    let mut d = vec![tag];
    d.extend_from_slice(&word.to_le_bytes());
    d
}

impl T {
    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signers: &[&Keypair]) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), self.svm.latest_blockhash());
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn open_accounts(&self, vault: Address) -> Vec<AccountMeta> {
        vec![AccountMeta::new(self.owner.pubkey(), true), AccountMeta::new(vault, false), AccountMeta::new_readonly(system(), false)]
    }

    fn withdraw(&mut self, who: &Keypair, vault: Address, lamports: u64, clock_account: Address) -> Result<(), String> {
        let accounts = vec![AccountMeta::new(who.pubkey(), true), AccountMeta::new(vault, false), AccountMeta::new_readonly(clock_account, false)];
        self.send(ix_data(2, lamports), accounts, &[who])
    }

    /// Sets the clock's Unix time: its bytes 32..40.
    fn set_time(&mut self, unix: u64) {
        let mut c = self.svm.get_account(&clock()).unwrap();
        c.data[32..40].copy_from_slice(&unix.to_le_bytes());
        self.svm.set_account(clock(), c).unwrap();
    }

    fn lamports(&self, a: &Address) -> u64 {
        self.svm.get_account(a).map(|a| a.lamports).unwrap_or(0)
    }
}

#[test]
fn the_owner_withdraws_once_unlocked() {
    let mut t = setup();
    let o = t.owner.insecure_clone();
    let before = t.lamports(&o.pubkey());
    t.set_time(UNLOCK);
    t.withdraw(&o, t.vault, 3_000_000_000, clock()).unwrap();
    // Less the transaction's fee, 5,000 lamports.
    assert_eq!(t.lamports(&o.pubkey()), before + 3_000_000_000 - 5000);
    // Anyone may pay in.
    let friend = harness::keypair();
    t.svm.airdrop(&friend.pubkey(), 1_000_000_000).unwrap();
    let accounts = vec![AccountMeta::new(friend.pubkey(), true), AccountMeta::new(t.vault, false), AccountMeta::new_readonly(system(), false)];
    t.send(ix_data(1, 500_000_000), accounts, &[&friend]).unwrap();
    t.withdraw(&o, t.vault, 2_500_000_000, clock()).unwrap();
    assert_eq!(t.lamports(&o.pubkey()), before + 5_500_000_000 - 10_000);
}

#[test]
fn attack_withdraw_before_the_unlock_time() {
    let mut t = setup();
    let o = t.owner.insecure_clone();
    t.set_time(UNLOCK - 1);
    let err = t.withdraw(&o, t.vault, 1, clock()).unwrap_err();
    assert!(err.contains("error: StillLocked"), "{err}");
}

#[test]
fn attack_someone_else_withdraws() {
    let mut t = setup();
    t.set_time(UNLOCK);
    let thief = harness::keypair();
    t.svm.airdrop(&thief.pubkey(), 1_000_000_000).unwrap();
    let err = t.withdraw(&thief, t.vault, 1_000_000_000, clock()).unwrap_err();
    // Someone else's vault isn't at the thief's seeds: the compiler's check.
    assert!(err.contains("Custom(2008)"), "{err}");
}

#[test]
fn attack_a_fake_clock() {
    let mut t = setup();
    // An account with a clock's layout and a time far in the future.
    let fake = harness::address();
    let mut data = vec![0u8; 40];
    data[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
    t.svm.set_account(fake, Account { lamports: 1_000_000_000, data, owner: Address::from_str("Sysvar1111111111111111111111111111111111111").unwrap(), executable: false, rent_epoch: 0 }).unwrap();
    let o = t.owner.insecure_clone();
    let err = t.withdraw(&o, t.vault, 1, fake).unwrap_err();
    assert!(err.contains("Custom(2006)") && err.contains("clock"), "{err}");
}

#[test]
fn attack_a_fake_vault() {
    let mut t = setup();
    t.set_time(UNLOCK);
    // A vault's bytes, naming the thief as owner, in an account this
    // program doesn't own.
    let thief = harness::keypair();
    t.svm.airdrop(&thief.pubkey(), 1_000_000_000).unwrap();
    let fake = harness::address();
    let mut data = vec![0u8; 56];
    data[8..40].copy_from_slice(thief.pubkey().as_ref());
    t.svm.set_account(fake, Account { lamports: 5_000_000_000, data, owner: system(), executable: false, rent_epoch: 0 }).unwrap();
    let err = t.withdraw(&thief, fake, 1, clock()).unwrap_err();
    assert!(err.contains("Custom(2004)"), "{err}");
}

#[test]
fn attack_empty_the_vault_below_rent() {
    let mut t = setup();
    t.set_time(UNLOCK);
    let o = t.owner.insecure_clone();
    let all = t.lamports(&t.vault);
    let err = t.withdraw(&o, t.vault, all, clock()).unwrap_err();
    assert!(err.contains("error: WouldEmptyVault"), "{err}");
    // Everything above what the vault was opened with is fine: the
    // rent-exempt minimum.
    let keep = t.svm.minimum_balance_for_rent_exemption(56);
    t.withdraw(&o, t.vault, all - keep, clock()).unwrap();
    assert_eq!(t.lamports(&t.vault), keep);
}

#[test]
fn attack_open_a_vault_off_its_address() {
    let mut t = setup();
    let o = t.owner.insecure_clone();
    let elsewhere = harness::keypair();
    let mut accounts = t.open_accounts(elsewhere.pubkey());
    accounts[1].is_signer = true;
    let err = t.send(ix_data(0, 0), accounts, &[&o, &elsewhere]).unwrap_err();
    assert!(err.contains("Custom(2008)"), "{err}");
    // And the real vault can't be opened again, with an earlier unlock time.
    let accounts = t.open_accounts(t.vault);
    assert!(t.send(ix_data(0, 0), accounts, &[&o]).is_err());
}

#[test]
fn attack_withdraw_without_signing() {
    let mut t = setup();
    t.set_time(UNLOCK);
    let thief = harness::keypair();
    t.svm.airdrop(&thief.pubkey(), 1_000_000_000).unwrap();
    // The owner's key, without the owner's signature.
    let accounts = vec![AccountMeta::new(t.owner.pubkey(), false), AccountMeta::new(t.vault, false), AccountMeta::new_readonly(clock(), false)];
    let err = t.send(ix_data(2, 1), accounts, &[&thief]).unwrap_err();
    assert!(err.contains("Custom(2002)"), "{err}");
}

#[test]
fn attack_an_account_of_another_type() {
    let mut t = setup();
    t.set_time(UNLOCK);
    // The real vault, its discriminator changed: no longer a Vault.
    let mut v = t.svm.get_account(&t.vault).unwrap();
    v.data[..8].copy_from_slice(&[9; 8]);
    t.svm.set_account(t.vault, v).unwrap();
    let o = t.owner.insecure_clone();
    let err = t.withdraw(&o, t.vault, 1, clock()).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
}

/// Anyone can send lamports to an owner's vault address first, which would
/// make the system program refuse to create it, forever: the vault is
/// still opened, and the lamports sent stay in it, the owner's.
#[test]
fn attack_prefund_the_vault_address() {
    let mut svm = LiteSVM::new().with_mainnet_features();
    let id = harness::address();
    harness::add_program(&mut svm, id);
    let owner = harness::keypair();
    svm.airdrop(&owner.pubkey(), 10_000_000_000).unwrap();
    let vault = Address::find_program_address(&[b"vault", owner.pubkey().as_ref()], &id).0;
    svm.airdrop(&vault, 1_000_000).unwrap();
    let mut t = T { svm, id, owner, vault };
    t.set_time(UNLOCK - 1000);
    let o = t.owner.insecure_clone();
    t.send(ix_data(0, UNLOCK), t.open_accounts(t.vault), &[&o]).unwrap();
    assert_eq!(t.svm.get_account(&t.vault).unwrap().owner, t.id);
    t.send(ix_data(1, 2_000_000_000), vec![AccountMeta::new(o.pubkey(), true), AccountMeta::new(t.vault, false), AccountMeta::new_readonly(system(), false)], &[&o]).unwrap();
    t.set_time(UNLOCK);
    t.withdraw(&o, t.vault, 2_000_000_000, clock()).unwrap();
}

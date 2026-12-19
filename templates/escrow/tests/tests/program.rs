//! {{name}} in Solana's VM (litesvm, with mainnet's features, which include
//! SPL Token and the associated token account program). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.
//!
//! Most tests are attacks: each one tries something the escrow must refuse
//! and checks it was refused for the right reason, by the error's name in
//! the program's log, and that no tokens moved.

use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::str::FromStr;

fn id(s: &str) -> Address {
    Address::from_str(s).unwrap()
}
fn system() -> Address {
    id("11111111111111111111111111111111")
}
fn token() -> Address {
    id("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
}
fn ata_program() -> Address {
    id("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
}
fn ata(owner: &Address, mint: &Address) -> Address {
    Address::find_program_address(&[owner.as_ref(), token().as_ref(), mint.as_ref()], &ata_program()).0
}

/// An initialized SPL Token mint, as bytes.
fn mint_data() -> Vec<u8> {
    let mut d = vec![0u8; 82];
    d[0] = 1;
    d[4..36].copy_from_slice(harness::address().as_ref());
    d[44] = 6; // decimals
    d[45] = 1; // initialized
    d
}

/// An initialized SPL Token account, as bytes.
fn token_data(mint: &Address, owner: &Address, amount: u64) -> Vec<u8> {
    let mut d = vec![0u8; 165];
    d[..32].copy_from_slice(mint.as_ref());
    d[32..64].copy_from_slice(owner.as_ref());
    d[64..72].copy_from_slice(&amount.to_le_bytes());
    d[108] = 1; // initialized
    d
}

const OFFER: u64 = 1_000;
const WANT: u64 = 250;
const ESCROW_ID: u64 = 7;

struct T {
    svm: LiteSVM,
    id: Address,
    maker: Keypair,
    taker: Keypair,
    mint_a: Address,
    mint_b: Address,
    escrow: Address,
    vault: Address,
    maker_a: Address,
    maker_b: Address,
    taker_a: Address,
    taker_b: Address,
}

impl T {
    fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let (maker, taker) = (harness::keypair(), harness::keypair());
        for k in [&maker, &taker] {
            svm.airdrop(&k.pubkey(), 10_000_000_000).unwrap();
        }
        let (mint_a, mint_b) = (harness::address(), harness::address());
        let put = |svm: &mut LiteSVM, a: Address, data: Vec<u8>| {
            svm.set_account(a, Account { lamports: 1_000_000_000, data, owner: token(), executable: false, rent_epoch: 0 }).unwrap();
        };
        put(&mut svm, mint_a, mint_data());
        put(&mut svm, mint_b, mint_data());
        let (maker_a, maker_b, taker_a, taker_b) = (harness::address(), harness::address(), harness::address(), harness::address());
        put(&mut svm, maker_a, token_data(&mint_a, &maker.pubkey(), OFFER));
        put(&mut svm, maker_b, token_data(&mint_b, &maker.pubkey(), 0));
        put(&mut svm, taker_a, token_data(&mint_a, &taker.pubkey(), 0));
        put(&mut svm, taker_b, token_data(&mint_b, &taker.pubkey(), 1_000));
        let escrow = Address::find_program_address(&[b"escrow", maker.pubkey().as_ref(), &ESCROW_ID.to_le_bytes()], &id).0;
        let vault = ata(&escrow, &mint_a);
        T { svm, id, maker, taker, mint_a, mint_b, escrow, vault, maker_a, maker_b, taker_a, taker_b }
    }

    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signer: &Keypair) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(&[signer], Message::new(&[ix], Some(&signer.pubkey())), self.svm.latest_blockhash());
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn make(&mut self, escrow: Address, vault: Address) -> Result<(), String> {
        let mut data = vec![0u8];
        for w in [ESCROW_ID, OFFER, WANT] {
            data.extend_from_slice(&w.to_le_bytes());
        }
        let accounts = vec![
            AccountMeta::new(self.maker.pubkey(), true),
            AccountMeta::new(escrow, false),
            AccountMeta::new_readonly(self.mint_a, false),
            AccountMeta::new_readonly(self.mint_b, false),
            AccountMeta::new(self.maker_a, false),
            AccountMeta::new(vault, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(ata_program(), false),
        ];
        let m = self.maker.insecure_clone();
        self.send(data, accounts, &m)
    }

    /// The take instruction's accounts, in order: taker, escrow, maker,
    /// taker's A, taker's B, maker's B, vault, token program.
    fn take_accounts(&self) -> Vec<AccountMeta> {
        vec![
            AccountMeta::new_readonly(self.taker.pubkey(), true),
            AccountMeta::new(self.escrow, false),
            AccountMeta::new(self.maker.pubkey(), false),
            AccountMeta::new(self.taker_a, false),
            AccountMeta::new(self.taker_b, false),
            AccountMeta::new(self.maker_b, false),
            AccountMeta::new(self.vault, false),
            AccountMeta::new_readonly(token(), false),
        ]
    }

    fn take(&mut self, accounts: Vec<AccountMeta>) -> Result<(), String> {
        let t = self.taker.insecure_clone();
        self.send(vec![1], accounts, &t)
    }

    fn cancel(&mut self, who: &Keypair) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new(who.pubkey(), true),
            AccountMeta::new(self.escrow, false),
            AccountMeta::new(self.maker_a, false),
            AccountMeta::new(self.vault, false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(vec![2], accounts, who)
    }

    fn amount(&self, a: &Address) -> u64 {
        u64::from_le_bytes(self.svm.get_account(a).unwrap().data[64..72].try_into().unwrap())
    }

    fn exists(&self, a: &Address) -> bool {
        self.svm.get_account(a).is_some_and(|a| a.lamports > 0)
    }

    /// No tokens moved since the escrow was made.
    fn untouched(&self) -> bool {
        self.amount(&self.vault) == OFFER && self.amount(&self.taker_b) == 1_000 && self.amount(&self.maker_b) == 0 && self.amount(&self.taker_a) == 0
    }
}

fn made() -> T {
    let mut t = T::new();
    t.make(t.escrow, t.vault).unwrap();
    t
}

#[test]
fn make_then_take() {
    let mut t = made();
    assert_eq!((t.amount(&t.maker_a), t.amount(&t.vault)), (0, OFFER));
    let maker_lamports = t.svm.get_account(&t.maker.pubkey()).unwrap().lamports;
    let a = t.take_accounts();
    t.take(a).unwrap();
    assert_eq!((t.amount(&t.taker_a), t.amount(&t.maker_b), t.amount(&t.taker_b)), (OFFER, WANT, 1_000 - WANT));
    // The vault and the escrow are closed, their rent back with the maker.
    assert!(!t.exists(&t.vault) && !t.exists(&t.escrow));
    assert!(t.svm.get_account(&t.maker.pubkey()).unwrap().lamports > maker_lamports);
}

#[test]
fn make_then_cancel() {
    let mut t = made();
    let m = t.maker.insecure_clone();
    t.cancel(&m).unwrap();
    assert_eq!(t.amount(&t.maker_a), OFFER);
    assert!(!t.exists(&t.vault) && !t.exists(&t.escrow));
    // Nothing left to take.
    let a = t.take_accounts();
    assert!(t.take(a).is_err());
}

#[test]
fn attack_pay_the_price_into_my_own_account() {
    let mut t = made();
    // The taker names their own B account as the maker's.
    let mut a = t.take_accounts();
    a[5] = AccountMeta::new(t.taker_b, false);
    let err = t.take(a).unwrap_err();
    assert!(err.contains("passed twice"), "{err}");
    // A second account of the taker's, of mint B.
    let mine = harness::address();
    t.svm.set_account(mine, Account { lamports: 1_000_000_000, data: token_data(&t.mint_b, &t.taker.pubkey(), 0), owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    let mut a = t.take_accounts();
    a[5] = AccountMeta::new(mine, false);
    let err = t.take(a).unwrap_err();
    // The compiler's #[token(authority = maker)] check.
    assert!(err.contains("Custom(2010)") && err.contains("maker_b"), "{err}");
    assert!(t.untouched());
}

#[test]
fn attack_pay_in_the_wrong_mint() {
    let mut t = made();
    // An account of the maker's, but of mint A: worthless to the maker.
    let mut a = t.take_accounts();
    a[5] = AccountMeta::new(t.maker_a, false);
    let err = t.take(a).unwrap_err();
    assert!(err.contains("error: NotMintB"), "{err}");
    assert!(t.untouched());
}

#[test]
fn attack_send_the_rent_elsewhere() {
    let mut t = made();
    let mut a = t.take_accounts();
    a[2] = AccountMeta::new(t.taker.pubkey(), false);
    let err = t.take(a).unwrap_err();
    // The taker passed twice, as taker and "maker": refused either way.
    assert!(err.contains("passed twice") || err.contains("error: NotTheMaker"), "{err}");
    let mut a = t.take_accounts();
    a[2] = AccountMeta::new(harness::address(), false);
    let err = t.take(a).unwrap_err();
    // The maker's B account isn't this "maker"'s: the compiler's check
    // refuses it before the program's own NotTheMaker would.
    assert!(err.contains("Custom(2010)") || err.contains("error: NotTheMaker"), "{err}");
    assert!(t.untouched());
}

#[test]
fn attack_a_different_vault() {
    let mut t = made();
    // Another account of mint A with tokens in it: the maker's own.
    let mut a = t.take_accounts();
    a[6] = AccountMeta::new(t.maker_a, false);
    let err = t.take(a).unwrap_err();
    assert!(err.contains("error: NotTheVault"), "{err}");
    assert!(t.untouched());
}

#[test]
fn attack_take_without_paying_enough() {
    let mut t = made();
    // The taker has less B than the price: the token program refuses, and
    // the whole transaction with it.
    let short = token_data(&t.mint_b, &t.taker.pubkey(), WANT - 1);
    t.svm.set_account(t.taker_b, Account { lamports: 1_000_000_000, data: short, owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    let a = t.take_accounts();
    assert!(t.take(a).is_err());
    assert_eq!((t.amount(&t.vault), t.amount(&t.taker_a)), (OFFER, 0));
}

#[test]
fn attack_someone_else_cancels() {
    let mut t = made();
    let thief = t.taker.insecure_clone();
    let err = t.cancel(&thief).unwrap_err();
    assert!(err.contains("error: NotTheMaker"), "{err}");
    assert!(t.untouched());
}

#[test]
fn attack_make_off_the_escrows_address() {
    let mut t = T::new();
    let elsewhere = harness::address();
    let err = t.make(elsewhere, ata(&elsewhere, &t.mint_a)).unwrap_err();
    // The compiler's #[seeds("escrow", maker, args.id)] check.
    assert!(err.contains("Custom(2008)"), "{err}");
    // The right escrow with a vault that isn't its associated account: the
    // associated token program refuses.
    let wrong_vault = ata(&t.maker.pubkey(), &t.mint_a);
    assert!(t.make(t.escrow, wrong_vault).is_err());
    assert_eq!(t.amount(&t.maker_a), OFFER);
}

#[test]
fn attack_a_fake_escrow() {
    let mut t = made();
    // An escrow's bytes asking 1 token, in an account this program doesn't
    // own.
    let real = t.svm.get_account(&t.escrow).unwrap();
    let mut data = real.data.clone();
    data[144..152].copy_from_slice(&1u64.to_le_bytes());
    let fake = harness::address();
    t.svm.set_account(fake, Account { lamports: real.lamports, data, owner: system(), executable: false, rent_epoch: 0 }).unwrap();
    let mut a = t.take_accounts();
    a[1] = AccountMeta::new(fake, false);
    let err = t.take(a).unwrap_err();
    assert!(err.contains("Custom(2004)"), "{err}");
    assert!(t.untouched());
}

/// A Token-2022 mint with an extension: the 82-byte mint, padding to 165
/// bytes, the account type byte (1, a mint), then extension data. Long
/// enough to pass for a token account, if a check only looked at sizes.
fn token_2022_mint_with_extensions(authority: &Address) -> Vec<u8> {
    let mut d = vec![0u8; 82];
    d[0] = 1;
    d[4..36].copy_from_slice(authority.as_ref());
    d[44] = 6;
    d[45] = 1;
    d.resize(165, 0);
    d.push(1); // the account type: a mint
    d.extend_from_slice(&[0u8; 12]); // an extension's type, length and data
    d
}

fn token_2022() -> Address {
    Address::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb").unwrap()
}

#[test]
fn attack_a_token_account_as_a_mint() {
    let mut t = T::new();
    // The maker's B account (165 bytes, SPL Token's) passed as mint B.
    t.mint_b = t.maker_b;
    let err = t.make(t.escrow, t.vault).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("mint_b"), "{err}");
    assert_eq!(t.amount(&t.maker_a), OFFER);
}

#[test]
fn attack_a_token_2022_mint_as_a_token_account() {
    let mut t = T::new();
    // A Token-2022 mint with extensions, naming the maker, passed as the
    // maker's A account.
    let fake = harness::address();
    t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: token_2022_mint_with_extensions(&t.maker.pubkey()), owner: token_2022(), executable: false, rent_epoch: 0 }).unwrap();
    t.maker_a = fake;
    let err = t.make(t.escrow, t.vault).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("maker_a"), "{err}");
}

#[test]
fn attack_an_escrow_of_another_type() {
    let mut t = made();
    // The real escrow, its discriminator changed: no longer an Escrow.
    let mut e = t.svm.get_account(&t.escrow).unwrap();
    e.data[..8].copy_from_slice(&[9; 8]);
    t.svm.set_account(t.escrow, e).unwrap();
    let a = t.take_accounts();
    let err = t.take(a).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
    assert!(t.untouched());
}

/// A Token-2022 multisig, 355 bytes: m, n, is_initialized, then 11 signer
/// keys whoever makes it chooses. Keys chosen so its bytes also read as a
/// mint (initialized at byte 45, account type 1 at byte 165) or a token
/// account (account type 2): a check that looked only at sizes and type
/// bytes would take it.
fn token_2022_multisig(account_type: u8) -> Vec<u8> {
    let mut d = vec![0u8; 355];
    d[0..3].copy_from_slice(&[1, 1, 1]);
    d[44] = 6;
    d[45] = 1;
    d[108] = 1;
    d[165] = account_type;
    d
}

#[test]
fn attack_a_multisig_as_a_mint() {
    let mut t = T::new();
    let fake = harness::address();
    t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: token_2022_multisig(1), owner: token_2022(), executable: false, rent_epoch: 0 }).unwrap();
    t.mint_b = fake;
    let err = t.make(t.escrow, t.vault).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("mint_b"), "{err}");
    assert_eq!(t.amount(&t.maker_a), OFFER);
}

#[test]
fn attack_a_multisig_as_a_token_account() {
    let mut t = T::new();
    let fake = harness::address();
    t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: token_2022_multisig(2), owner: token_2022(), executable: false, rent_epoch: 0 }).unwrap();
    t.maker_a = fake;
    let err = t.make(t.escrow, t.vault).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("maker_a"), "{err}");
}

#[test]
fn attack_make_the_same_escrow_again() {
    let mut t = made();
    // The same maker and id: the escrow exists, so it can't be made again
    // with new terms.
    let before = t.svm.get_account(&t.escrow).unwrap().data;
    assert!(t.make(t.escrow, t.vault).is_err());
    assert_eq!(t.svm.get_account(&t.escrow).unwrap().data, before);
}

/// Anyone can send lamports to the escrow's address (or its vault's)
/// first, which would make the system program refuse to create it: the
/// maker's escrow is still made, and works.
#[test]
fn attack_prefund_the_escrow_and_vault_addresses() {
    let mut t = T::new();
    for a in [t.escrow, t.vault] {
        t.svm.airdrop(&a, 1_000_000).unwrap();
    }
    t.make(t.escrow, t.vault).unwrap();
    assert_eq!(t.amount(&t.vault), OFFER);
    let a = t.take_accounts();
    t.take(a).unwrap();
    assert_eq!(t.amount(&t.maker_b), WANT);
}

//! {{name}} in Solana's VM (litesvm, with mainnet's features, which include
//! SPL Token and the associated token account program). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.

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

/// An initialized SPL Token mint, as bytes.
fn mint_data(authority: &Address) -> Vec<u8> {
    let mut d = vec![0u8; 82];
    d[0] = 1;
    d[4..36].copy_from_slice(authority.as_ref());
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

fn amount(svm: &LiteSVM, a: &Address) -> u64 {
    u64::from_le_bytes(svm.get_account(a).unwrap().data[64..72].try_into().unwrap())
}

struct T {
    svm: LiteSVM,
    id: Address,
    admin: Keypair,
    mint_a: Address,
    mint_b: Address,
    pool: Address,
    authority: Address,
    vault_a: Address,
    vault_b: Address,
    admin_a: Address,
    admin_b: Address,
}

impl T {
    fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let admin = harness::keypair();
        svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();
        let (mint_a, mint_b) = (harness::address(), harness::address());
        for m in [mint_a, mint_b] {
            svm.set_account(m, Account { lamports: 1_000_000_000, data: mint_data(&harness::address()), owner: token(), executable: false, rent_epoch: 0 }).unwrap();
        }
        let (admin_a, admin_b) = (harness::address(), harness::address());
        let z = Address::default();
        let mut t = T { svm, id, admin, mint_a, mint_b, pool: z, authority: z, vault_a: z, vault_b: z, admin_a, admin_b };
        t.locate();
        let owner = t.admin.pubkey();
        t.token_account(admin_a, mint_a, owner, 1_000_000);
        t.token_account(admin_b, mint_b, owner, 1_000_000);
        t
    }

    /// The pool's address for this admin and these mints, and its
    /// authority's and vaults'.
    fn locate(&mut self) {
        let (id, admin, a, b) = (self.id, self.admin.pubkey(), self.mint_a, self.mint_b);
        self.pool = Address::find_program_address(&[b"pool", admin.as_ref(), a.as_ref(), b.as_ref()], &id).0;
        self.authority = Address::find_program_address(&[b"authority", self.pool.as_ref()], &id).0;
        let ata = |owner: &Address, mint: &Address| Address::find_program_address(&[owner.as_ref(), token().as_ref(), mint.as_ref()], &ata_program()).0;
        (self.vault_a, self.vault_b) = (ata(&self.authority, &a), ata(&self.authority, &b));
    }

    fn token_account(&mut self, at: Address, mint: Address, owner: Address, amount: u64) {
        self.svm.set_account(at, Account { lamports: 1_000_000_000, data: token_data(&mint, &owner, amount), owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    }

    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signer: &Keypair) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(&[signer], Message::new(&[ix], Some(&signer.pubkey())), self.svm.latest_blockhash());
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn create(&mut self) -> Result<(), String> {
        let admin = self.admin.insecure_clone();
        let accounts = vec![
            AccountMeta::new(admin.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(self.mint_a, false),
            AccountMeta::new_readonly(self.mint_b, false),
            AccountMeta::new(self.vault_a, false),
            AccountMeta::new(self.vault_b, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(ata_program(), false),
        ];
        self.send(vec![0], accounts, &admin)
    }

    fn deposit(&mut self, a: u64, b: u64) -> Result<(), String> {
        let admin = self.admin.insecure_clone();
        let mut data = vec![1];
        data.extend_from_slice(&a.to_le_bytes());
        data.extend_from_slice(&b.to_le_bytes());
        let accounts = vec![
            AccountMeta::new_readonly(admin.pubkey(), true),
            AccountMeta::new_readonly(self.pool, false),
            AccountMeta::new(self.admin_a, false),
            AccountMeta::new(self.admin_b, false),
            AccountMeta::new(self.vault_a, false),
            AccountMeta::new(self.vault_b, false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(data, accounts, &admin)
    }

    fn withdraw(&mut self, signer: &Keypair, a: u64, b: u64) -> Result<(), String> {
        let mut data = vec![2];
        data.extend_from_slice(&a.to_le_bytes());
        data.extend_from_slice(&b.to_le_bytes());
        let accounts = vec![
            AccountMeta::new_readonly(signer.pubkey(), true),
            AccountMeta::new_readonly(self.pool, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new(self.vault_a, false),
            AccountMeta::new(self.vault_b, false),
            AccountMeta::new(self.admin_a, false),
            AccountMeta::new(self.admin_b, false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(data, accounts, signer)
    }

    #[allow(clippy::too_many_arguments)]
    fn swap(&mut self, user: &Keypair, user_in: Address, user_out: Address, amount_in: u64, min_out: u64, a_to_b: bool, vaults: (Address, Address)) -> Result<(), String> {
        let mut data = vec![3];
        data.extend_from_slice(&amount_in.to_le_bytes());
        data.extend_from_slice(&min_out.to_le_bytes());
        data.push(a_to_b as u8);
        let accounts = vec![
            AccountMeta::new_readonly(user.pubkey(), true),
            AccountMeta::new_readonly(self.pool, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new(user_in, false),
            AccountMeta::new(user_out, false),
            AccountMeta::new(vaults.0, false),
            AccountMeta::new(vaults.1, false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(data, accounts, user)
    }

    /// A user with 10,000 of A and an empty B account.
    fn user(&mut self) -> (Keypair, Address, Address) {
        let u = harness::keypair();
        self.svm.airdrop(&u.pubkey(), 1_000_000_000).unwrap();
        let (a, b) = (harness::address(), harness::address());
        self.token_account(a, self.mint_a, u.pubkey(), 10_000);
        self.token_account(b, self.mint_b, u.pubkey(), 0);
        (u, a, b)
    }
}

/// The swap's price, worked out independently: 0.3% fee rounded up, then
/// the constant product rounded down.
fn expected_out(amount_in: u64, reserve_in: u64, reserve_out: u64) -> u64 {
    let fee = (amount_in as u128 * 30).div_ceil(10_000) as u64;
    let after = (amount_in - fee) as u128;
    (reserve_out as u128 * after / (reserve_in as u128 + after)) as u64
}

#[test]
fn creates_a_pool_with_vaults_its_authority_owns() {
    let mut t = T::new();
    t.create().unwrap();
    let p = t.svm.get_account(&t.pool).unwrap();
    assert_eq!((p.owner, p.data.len()), (t.id, 168));
    assert_eq!(&p.data[8..40], t.admin.pubkey().as_ref());
    assert_eq!(&p.data[104..136], t.vault_a.as_ref());
    for v in [t.vault_a, t.vault_b] {
        let d = t.svm.get_account(&v).unwrap().data;
        assert_eq!(&d[32..64], t.authority.as_ref(), "the vault belongs to the pool's authority");
    }
    assert!(t.create().is_err(), "one pool per pair");
}

#[test]
fn swaps_both_ways_at_the_constant_product_price() {
    let mut t = T::new();
    t.create().unwrap();
    t.deposit(100_000, 200_000).unwrap();
    let (user, ua, ub) = t.user();
    let want = expected_out(1_000, 100_000, 200_000);
    t.swap(&user, ua, ub, 1_000, want, true, (t.vault_a, t.vault_b)).unwrap();
    assert_eq!((amount(&t.svm, &ua), amount(&t.svm, &ub)), (9_000, want));
    assert_eq!((amount(&t.svm, &t.vault_a), amount(&t.svm, &t.vault_b)), (101_000, 200_000 - want));

    let back = expected_out(want, 200_000 - want, 101_000);
    t.swap(&user, ub, ua, want, 0, false, (t.vault_b, t.vault_a)).unwrap();
    assert_eq!(amount(&t.svm, &ua), 9_000 + back);
    assert!(back < 1_000, "a round trip loses the fees");
    // The product never shrinks.
    assert!(amount(&t.svm, &t.vault_a) as u128 * amount(&t.svm, &t.vault_b) as u128 >= 100_000u128 * 200_000);
}

#[test]
fn refuses_too_little_out() {
    let mut t = T::new();
    t.create().unwrap();
    t.deposit(100_000, 200_000).unwrap();
    let (user, ua, ub) = t.user();
    let want = expected_out(1_000, 100_000, 200_000);
    let err = t.swap(&user, ua, ub, 1_000, want + 1, true, (t.vault_a, t.vault_b)).unwrap_err();
    assert!(err.contains("error: Slippage"), "{err}");
    assert_eq!(amount(&t.svm, &ua), 10_000);
}

#[test]
fn refuses_vaults_that_arent_the_pools() {
    let mut t = T::new();
    t.create().unwrap();
    t.deposit(100_000, 200_000).unwrap();
    let (user, ua, ub) = t.user();
    // A "vault" of the attacker's that claims a huge reserve.
    let fake = harness::address();
    let owner = user.pubkey();
    t.token_account(fake, t.mint_a, owner, 1);
    let err = t.swap(&user, ua, ub, 1_000, 0, true, (fake, t.vault_b)).unwrap_err();
    assert!(err.contains("error: WrongVault"), "{err}");
    // The vaults the wrong way round.
    let err = t.swap(&user, ua, ub, 1_000, 0, true, (t.vault_b, t.vault_a)).unwrap_err();
    assert!(err.contains("error: WrongVault"), "{err}");
}

#[test]
fn only_the_admin_withdraws() {
    let mut t = T::new();
    t.create().unwrap();
    t.deposit(100_000, 200_000).unwrap();
    let mallory = harness::keypair();
    t.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();
    let err = t.withdraw(&mallory, 100_000, 200_000).unwrap_err();
    assert!(err.contains("error: NotTheAdmin"), "{err}");
    let admin = t.admin.insecure_clone();
    t.withdraw(&admin, 40_000, 50_000).unwrap();
    assert_eq!((amount(&t.svm, &t.admin_a), amount(&t.svm, &t.admin_b)), (940_000, 850_000));
}

#[test]
fn refuses_a_swap_on_an_empty_pool() {
    let mut t = T::new();
    t.create().unwrap();
    let (user, ua, ub) = t.user();
    let err = t.swap(&user, ua, ub, 1_000, 0, true, (t.vault_a, t.vault_b)).unwrap_err();
    assert!(err.contains("error: NoLiquidity"), "{err}");
}

#[test]
fn attack_a_token_account_as_a_mint() {
    let mut t = T::new();
    // The admin's token account of A, 165 bytes, owned by SPL Token: passed
    // as mint B. Its fields would read as a forged mint.
    let fake_mint = t.admin_a;
    t.mint_b = fake_mint;
    t.locate();
    let err = t.create().unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("mint_b"), "{err}");
}

#[test]
fn attack_a_pool_of_another_type() {
    let mut t = T::new();
    t.create().unwrap();
    t.deposit(100_000, 200_000).unwrap();
    // The real pool, its discriminator changed: no longer a Pool.
    let mut p = t.svm.get_account(&t.pool).unwrap();
    p.data[..8].copy_from_slice(&[9; 8]);
    t.svm.set_account(t.pool, p).unwrap();
    let (user, ua, ub) = t.user();
    let err = t.swap(&user, ua, ub, 1_000, 0, true, (t.vault_a, t.vault_b)).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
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

fn token_2022() -> Address {
    id("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")
}

#[test]
fn attack_a_multisig_as_a_mint() {
    let mut t = T::new();
    let fake = harness::address();
    t.svm.set_account(fake, Account { lamports: 1_000_000_000, data: token_2022_multisig(1), owner: token_2022(), executable: false, rent_epoch: 0 }).unwrap();
    t.mint_b = fake;
    t.locate();
    let err = t.create().unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("mint_b"), "{err}");
}

#[test]
fn attack_create_the_pool_again() {
    let mut t = T::new();
    t.create().unwrap();
    let before = t.svm.get_account(&t.pool).unwrap().data;
    // Someone else creates the same pool again, to become its admin.
    let other = harness::keypair();
    t.svm.airdrop(&other.pubkey(), 10_000_000_000).unwrap();
    t.admin = other;
    assert!(t.create().is_err());
    assert_eq!(t.svm.get_account(&t.pool).unwrap().data, before);
}

/// Anyone can send lamports to the pool's address (or its vaults') first,
/// which would make the system program refuse to create it, forever: the
/// pool is still created.
#[test]
fn attack_prefund_the_pool_and_vault_addresses() {
    let mut t = T::new();
    for a in [t.pool, t.vault_a, t.vault_b] {
        t.svm.airdrop(&a, 1_000_000).unwrap();
    }
    t.create().unwrap();
    assert_eq!(t.svm.get_account(&t.pool).unwrap().owner, t.id);
    t.deposit(1_000, 2_000).unwrap();
    assert_eq!((amount(&t.svm, &t.vault_a), amount(&t.svm, &t.vault_b)), (1_000, 2_000));
}

/// The pool's address was ("pool", mint_a, mint_b): whoever created a
/// pair's pool first owned it, and only its admin can add or take out
/// liquidity, so an attacker could take every pair's canonical pool. The
/// admin is in the seeds now: each admin has their own pool per pair.
#[test]
fn attack_take_a_mint_pairs_pool_first() {
    let mut t = T::new();
    let admin = t.admin.insecure_clone();
    t.admin = harness::keypair();
    t.svm.airdrop(&t.admin.pubkey(), 10_000_000_000).unwrap();
    t.locate();
    t.create().unwrap();
    t.admin = admin;
    t.locate();
    t.create().unwrap();
    let p = t.svm.get_account(&t.pool).unwrap().data;
    assert_eq!(&p[8..40], t.admin.pubkey().as_ref());
    t.deposit(1_000, 1_000).unwrap();
}

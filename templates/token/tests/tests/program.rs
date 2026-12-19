//! {{name}} in Solana's VM (litesvm, with mainnet's features, which include
//! SPL Token and the associated token account program). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.

use litesvm::LiteSVM;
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

struct T {
    svm: LiteSVM,
    id: Address,
    admin: Keypair,
    config: Address,
    mint: Address,
    authority: Address,
}

impl T {
    fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let admin = harness::keypair();
        svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();
        // The admin deployed the program: its upgrade authority.
        harness::set_upgrade_authority(&mut svm, &id, Some(&admin.pubkey()));
        let pda = |seed: &[u8]| Address::find_program_address(&[seed], &id).0;
        T { config: pda(b"config"), mint: pda(b"mint"), authority: pda(b"authority"), svm, id, admin }
    }

    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signers: &[&Keypair]) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), self.svm.latest_blockhash());
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn create(&mut self) -> Result<(), String> {
        let admin = self.admin.insecure_clone();
        let accounts = vec![
            AccountMeta::new(admin.pubkey(), true),
            AccountMeta::new(self.config, false),
            AccountMeta::new(self.mint, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(self.id, false),
            AccountMeta::new_readonly(harness::program_data(&self.id), false),
        ];
        self.send(vec![0, 6], accounts, &[&admin])
    }

    fn ata(&self, owner: &Address) -> Address {
        Address::find_program_address(&[owner.as_ref(), token().as_ref(), self.mint.as_ref()], &ata_program()).0
    }

    /// Opens `owner`'s token account, paid by a fresh payer (an account may
    /// appear only once in an instruction).
    fn open(&mut self, owner: &Address) -> Address {
        let payer = harness::keypair();
        self.svm.airdrop(&payer.pubkey(), 1_000_000_000).unwrap();
        let ata = self.ata(owner);
        let accounts = vec![
            AccountMeta::new(payer.pubkey(), true),
            AccountMeta::new(ata, false),
            AccountMeta::new_readonly(*owner, false),
            AccountMeta::new_readonly(self.mint, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(ata_program(), false),
        ];
        self.send(vec![1], accounts, &[&payer]).unwrap();
        ata
    }

    fn mint_to(&mut self, signer: &Keypair, destination: &Address, amount: u64) -> Result<(), String> {
        let mut data = vec![2];
        data.extend_from_slice(&amount.to_le_bytes());
        let accounts = vec![
            AccountMeta::new_readonly(signer.pubkey(), true),
            AccountMeta::new_readonly(self.config, false),
            AccountMeta::new(self.mint, false),
            AccountMeta::new(*destination, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(data, accounts, &[signer])
    }

    fn balance(&self, a: &Address) -> u64 {
        let d = self.svm.get_account(a).unwrap().data;
        u64::from_le_bytes(d[64..72].try_into().unwrap())
    }
}

#[test]
fn creates_a_mint_the_program_controls() {
    let mut t = T::new();
    t.create().unwrap();
    let m = t.svm.get_account(&t.mint).unwrap();
    assert_eq!((m.owner, m.data[44], m.data[45]), (token(), 6, 1), "SPL Token's, 6 decimals, initialized");
    assert_eq!(&m.data[4..36], t.authority.as_ref(), "the program's address is the mint authority");
    assert_eq!(&m.data[46..50], &[0, 0, 0, 0], "no freeze authority");
    let c = t.svm.get_account(&t.config).unwrap();
    assert_eq!((c.owner, &c.data[8..40]), (t.id, t.admin.pubkey().as_ref()));
    // Only once.
    assert!(t.create().is_err());
}

#[test]
fn the_admin_mints_and_holders_transfer() {
    let mut t = T::new();
    t.create().unwrap();
    let alice = harness::keypair();
    t.svm.airdrop(&alice.pubkey(), 1_000_000_000).unwrap();
    let bob = harness::address();
    let (a, b) = (t.open(&alice.pubkey()), t.open(&bob));
    let admin = t.admin.insecure_clone();
    t.mint_to(&admin, &a, 1_000).unwrap();
    assert_eq!(t.balance(&a), 1_000);

    let mut data = vec![3];
    data.extend_from_slice(&400u64.to_le_bytes());
    let accounts = vec![AccountMeta::new(a, false), AccountMeta::new(b, false), AccountMeta::new_readonly(alice.pubkey(), true), AccountMeta::new_readonly(token(), false)];
    t.send(data, accounts, &[&alice]).unwrap();
    assert_eq!((t.balance(&a), t.balance(&b)), (600, 400));
}

#[test]
fn only_the_admin_mints() {
    let mut t = T::new();
    t.create().unwrap();
    let mallory = harness::keypair();
    t.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();
    let m = t.open(&mallory.pubkey());
    let err = t.mint_to(&mallory, &m, 1_000_000).unwrap_err();
    assert!(err.contains("error: NotTheAdmin"), "{err}");
    assert_eq!(t.balance(&m), 0);
}

#[test]
fn refuses_a_fake_config() {
    let mut t = T::new();
    t.create().unwrap();
    // Mallory's own "config", naming her admin, owned by another program.
    let mallory = harness::keypair();
    t.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();
    let fake = harness::address();
    let mut data = mallory.pubkey().as_ref().to_vec();
    data.extend_from_slice(&[0, 0]);
    t.svm.set_account(fake, solana_account::Account { lamports: 1_000_000_000, data, owner: system(), executable: false, rent_epoch: 0 }).unwrap();
    let m = t.open(&mallory.pubkey());
    t.config = fake;
    let err = t.mint_to(&mallory, &m, 1).unwrap_err();
    // The compiler's owner check refuses it.
    assert!(err.contains("Custom(2004)") && err.contains("config"), "{err}");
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
fn attack_a_config_of_another_type() {
    let mut t = T::new();
    t.create().unwrap();
    // The config's address and owner, naming Mallory as admin, but not a
    // Config: its discriminator is another type's.
    let mallory = harness::keypair();
    t.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();
    let mut c = t.svm.get_account(&t.config).unwrap();
    c.data[..8].copy_from_slice(&[9; 8]);
    c.data[8..40].copy_from_slice(mallory.pubkey().as_ref());
    t.svm.set_account(t.config, c).unwrap();
    let m = t.open(&mallory.pubkey());
    let err = t.mint_to(&mallory, &m, 1).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
}

#[test]
fn attack_a_token_2022_mint_as_a_token_account() {
    let mut t = T::new();
    t.create().unwrap();
    let alice = harness::keypair();
    t.svm.airdrop(&alice.pubkey(), 1_000_000_000).unwrap();
    let a = t.open(&alice.pubkey());
    let admin = t.admin.insecure_clone();
    t.mint_to(&admin, &a, 100).unwrap();
    // A Token-2022 mint with extensions, 183 bytes: passed as the
    // destination token account.
    let fake = harness::address();
    t.svm.set_account(fake, solana_account::Account { lamports: 1_000_000_000, data: token_2022_mint_with_extensions(&alice.pubkey()), owner: token_2022(), executable: false, rent_epoch: 0 }).unwrap();
    let mut data = vec![3];
    data.extend_from_slice(&1u64.to_le_bytes());
    let accounts = vec![AccountMeta::new(a, false), AccountMeta::new(fake, false), AccountMeta::new_readonly(alice.pubkey(), true), AccountMeta::new_readonly(token(), false)];
    let err = t.send(data, accounts, &[&alice]).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("destination"), "{err}");
    assert_eq!(t.balance(&a), 100);
}

#[test]
fn attack_create_again_to_become_the_admin() {
    let mut t = T::new();
    t.create().unwrap();
    let before = t.svm.get_account(&t.config).unwrap().data;
    let other = harness::keypair();
    t.svm.airdrop(&other.pubkey(), 10_000_000_000).unwrap();
    t.admin = other;
    assert!(t.create().is_err());
    assert_eq!(t.svm.get_account(&t.config).unwrap().data, before);
}

/// Anyone can send lamports to the config's and the mint's addresses
/// first, which would make the system program refuse to create them,
/// forever: they're still created.
#[test]
fn attack_prefund_the_config_and_mint_addresses() {
    let mut t = T::new();
    for a in [t.config, t.mint] {
        t.svm.airdrop(&a, 1_000_000).unwrap();
    }
    t.create().unwrap();
    let m = t.svm.get_account(&t.mint).unwrap();
    assert_eq!((m.owner, m.data.len(), m.data[45]), (token(), 82, 1));
    assert_eq!(t.svm.get_account(&t.config).unwrap().owner, t.id);
    let admin = t.admin.insecure_clone();
    let holder = t.open(&admin.pubkey());
    t.mint_to(&admin, &holder, 5).unwrap();
    assert_eq!(t.balance(&holder), 5);
}

/// `create` makes its caller the admin, once. Anyone watching could call
/// it between the deploy and the deployer's own `create`, and own the
/// token. Only the program's upgrade authority may now.
#[test]
fn attack_create_before_the_deployer() {
    let mut t = T::new();
    let deployer = t.admin.insecure_clone();
    t.admin = harness::keypair();
    t.svm.airdrop(&t.admin.pubkey(), 10_000_000_000).unwrap();
    let err = t.create().unwrap_err();
    assert!(err.contains("Custom(6001)"), "{err}");
    t.admin = deployer;
    t.create().unwrap();
}

/// The stranger deploys a program of their own, whose upgrade authority
/// they are, and passes its program-data account with this program.
#[test]
fn attack_create_with_another_programs_program_data() {
    let mut t = T::new();
    let stranger = harness::keypair();
    t.svm.airdrop(&stranger.pubkey(), 10_000_000_000).unwrap();
    let theirs = harness::address();
    harness::add_program(&mut t.svm, theirs);
    harness::set_upgrade_authority(&mut t.svm, &theirs, Some(&stranger.pubkey()));
    let accounts = vec![
        AccountMeta::new(stranger.pubkey(), true),
        AccountMeta::new(t.config, false),
        AccountMeta::new(t.mint, false),
        AccountMeta::new_readonly(t.authority, false),
        AccountMeta::new_readonly(system(), false),
        AccountMeta::new_readonly(token(), false),
        AccountMeta::new_readonly(t.id, false),
        AccountMeta::new_readonly(harness::program_data(&theirs), false),
    ];
    let err = t.send(vec![0, 6], accounts, &[&stranger]).unwrap_err();
    assert!(err.contains("Custom(6001)"), "{err}");
}

/// An immutable program has no upgrade authority: create it before
/// giving the authority up.
#[test]
fn refuses_create_once_the_program_is_immutable() {
    let mut t = T::new();
    let id = t.id;
    harness::set_upgrade_authority(&mut t.svm, &id, None);
    let err = t.create().unwrap_err();
    assert!(err.contains("Custom(6001)"), "{err}");
}

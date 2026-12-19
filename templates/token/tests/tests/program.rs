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

fn program() -> Vec<u8> {
    let path = std::env::var("RATTLE_PROGRAM").unwrap_or_else(|_| format!("{}/../target/deploy/{{name}}.so", env!("CARGO_MANIFEST_DIR")));
    std::fs::read(&path).unwrap_or_else(|e| panic!("can't read {path}: {e}; run `rattle build` (or `rattle test`) first"))
}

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
        let id = Address::new_unique();
        svm.add_program(id, &program()).unwrap();
        let admin = Keypair::new();
        svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();
        let pda = |seed: &[u8]| Address::find_program_address(&[seed], &id).0;
        T { config: pda(b"config"), mint: pda(b"mint"), authority: pda(b"authority"), svm, id, admin }
    }

    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signers: &[&Keypair]) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), self.svm.latest_blockhash());
        self.svm.send_transaction(tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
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
        ];
        self.send(vec![0, 6], accounts, &[&admin])
    }

    fn ata(&self, owner: &Address) -> Address {
        Address::find_program_address(&[owner.as_ref(), token().as_ref(), self.mint.as_ref()], &ata_program()).0
    }

    /// Opens `owner`'s token account, paid by a fresh payer (an account may
    /// appear only once in an instruction).
    fn open(&mut self, owner: &Address) -> Address {
        let payer = Keypair::new();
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
    let alice = Keypair::new();
    t.svm.airdrop(&alice.pubkey(), 1_000_000_000).unwrap();
    let bob = Address::new_unique();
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
    let mallory = Keypair::new();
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
    let mallory = Keypair::new();
    t.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();
    let fake = Address::new_unique();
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
    let mallory = Keypair::new();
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
    let alice = Keypair::new();
    t.svm.airdrop(&alice.pubkey(), 1_000_000_000).unwrap();
    let a = t.open(&alice.pubkey());
    let admin = t.admin.insecure_clone();
    t.mint_to(&admin, &a, 100).unwrap();
    // A Token-2022 mint with extensions, 183 bytes: passed as the
    // destination token account.
    let fake = Address::new_unique();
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
    let other = Keypair::new();
    t.svm.airdrop(&other.pubkey(), 10_000_000_000).unwrap();
    t.admin = other;
    assert!(t.create().is_err());
    assert_eq!(t.svm.get_account(&t.config).unwrap().data, before);
}

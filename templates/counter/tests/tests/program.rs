//! {{name}} in Solana's VM (litesvm, with mainnet's features). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.

use litesvm::LiteSVM;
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

struct T {
    svm: LiteSVM,
    id: Address,
    payer: Keypair,
}

fn setup() -> T {
    let mut svm = LiteSVM::new().with_mainnet_features();
    let id = harness::address();
    harness::add_program(&mut svm, id);
    let payer = harness::keypair();
    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    T { svm, id, payer }
}

impl T {
    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signers: &[&Keypair]) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), self.svm.latest_blockhash());
        // On failure: the error, then the program's log, so tests can check both.
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn initialize(&mut self, counter: &Keypair) -> Result<(), String> {
        let payer = self.payer.insecure_clone();
        let accounts = vec![AccountMeta::new(counter.pubkey(), true), AccountMeta::new(payer.pubkey(), true), AccountMeta::new_readonly(system(), false)];
        self.send(vec![0], accounts, &[&payer, counter])
    }

    fn increment(&mut self, counter: &Address, authority: &Keypair, amount: u64) -> Result<(), String> {
        let payer = self.payer.insecure_clone();
        let mut data = vec![1];
        data.extend_from_slice(&amount.to_le_bytes());
        let accounts = vec![AccountMeta::new(*counter, false), AccountMeta::new_readonly(authority.pubkey(), true)];
        let signers: Vec<&Keypair> = if authority.pubkey() == payer.pubkey() { vec![&payer] } else { vec![&payer, authority] };
        self.send(data, accounts, &signers)
    }

    fn count(&self, counter: &Address) -> u64 {
        let d = self.svm.get_account(counter).unwrap().data;
        u64::from_le_bytes(d[40..48].try_into().unwrap())
    }
}

#[test]
fn counts() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let a = t.svm.get_account(&counter.pubkey()).unwrap();
    // The type's 8-byte discriminator, then the Counter.
    assert_eq!((a.owner, a.data.len()), (t.id, 48));
    assert_eq!(&a.data[8..40], t.payer.pubkey().as_ref(), "the payer is the authority");
    let payer = t.payer.insecure_clone();
    t.increment(&counter.pubkey(), &payer, 5).unwrap();
    t.increment(&counter.pubkey(), &payer, 7).unwrap();
    assert_eq!(t.count(&counter.pubkey()), 12);
}

#[test]
fn only_the_authority_adds() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let stranger = harness::keypair();
    t.svm.airdrop(&stranger.pubkey(), 1_000_000_000).unwrap();
    let err = t.increment(&counter.pubkey(), &stranger, 1).unwrap_err();
    assert!(err.contains("Custom(6000)"), "{err}");
    assert!(err.contains("error: NotTheAuthority"), "{err}");
    assert_eq!(t.count(&counter.pubkey()), 0);
}

#[test]
fn overflow_aborts() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    t.increment(&counter.pubkey(), &payer, u64::MAX).unwrap();
    assert!(t.increment(&counter.pubkey(), &payer, 1).is_err());
    assert_eq!(t.count(&counter.pubkey()), u64::MAX);
}

#[test]
fn refuses_a_counter_it_doesnt_own() {
    let mut t = setup();
    let fake = harness::address();
    t.svm
        .set_account(fake, solana_account::Account { lamports: 1_000_000_000, data: vec![0; 40], owner: system(), executable: false, rent_epoch: 0 })
        .unwrap();
    let payer = t.payer.insecure_clone();
    let err = t.increment(&fake, &payer, 1).unwrap_err();
    assert!(err.contains("Custom(2004)"), "the compiler's owner check: {err}");
}

#[test]
fn refuses_an_unsigned_authority_and_a_fake_system_program() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    let mut data = vec![1];
    data.extend_from_slice(&1u64.to_le_bytes());
    let accounts = vec![AccountMeta::new(counter.pubkey(), false), AccountMeta::new_readonly(harness::address(), false)];
    assert!(t.send(data, accounts, &[&payer]).unwrap_err().contains("Custom(2002)"));
    let other = harness::keypair();
    let accounts = vec![AccountMeta::new(other.pubkey(), true), AccountMeta::new(payer.pubkey(), true), AccountMeta::new_readonly(harness::address(), false)];
    assert!(t.send(vec![0], accounts, &[&payer, &other]).unwrap_err().contains("Custom(2006)"));
}

#[test]
fn refuses_bad_instruction_data() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    let accounts = vec![AccountMeta::new(counter.pubkey(), false), AccountMeta::new_readonly(payer.pubkey(), true)];
    assert!(t.send(vec![1, 2, 3], accounts.clone(), &[&payer]).unwrap_err().contains("Custom(101)"));
    assert!(t.send(vec![9], accounts, &[&payer]).unwrap_err().contains("Custom(100)"));
}

#[test]
fn attack_an_account_of_another_type() {
    let mut t = setup();
    // An account this program owns, of a Counter's size, naming a stranger
    // as authority: but not a Counter (another type's discriminator, here
    // none). Every Account<T> checks its type's discriminator.
    let stranger = harness::keypair();
    t.svm.airdrop(&stranger.pubkey(), 1_000_000_000).unwrap();
    let fake = harness::address();
    let mut data = vec![0u8; 48];
    data[8..40].copy_from_slice(stranger.pubkey().as_ref());
    t.svm.set_account(fake, solana_account::Account { lamports: 1_000_000_000, data, owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    let err = t.increment(&fake, &stranger, 1).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
}

#[test]
fn attack_initialize_again_to_become_the_authority() {
    let mut t = setup();
    let counter = harness::keypair();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    t.increment(&counter.pubkey(), &payer, 5).unwrap();
    let before = t.svm.get_account(&counter.pubkey()).unwrap().data;
    // Initialized again, paid by someone else, who would be its authority.
    let other = harness::keypair();
    t.svm.airdrop(&other.pubkey(), 10_000_000_000).unwrap();
    t.payer = other;
    assert!(t.initialize(&counter).is_err());
    assert_eq!(t.svm.get_account(&counter.pubkey()).unwrap().data, before);
}

/// Anyone can send lamports to an address before it's an account, which
/// would make the system program refuse to create it: still created.
#[test]
fn attack_prefund_the_counters_address() {
    let mut t = setup();
    let counter = harness::keypair();
    t.svm.airdrop(&counter.pubkey(), 1_000_000).unwrap();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    t.increment(&counter.pubkey(), &payer, 3).unwrap();
    assert_eq!(t.count(&counter.pubkey()), 3);
}

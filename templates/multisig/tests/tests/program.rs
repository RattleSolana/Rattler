//! {{name}} in Solana's VM (litesvm, with mainnet's features). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.
//!
//! The vault pays 1 SOL to a recipient through a proposal; the attacks try
//! to get a call made that the owners didn't approve, and check each was
//! refused for the right reason, by the error's name in the log.

use litesvm::LiteSVM;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

const SOL: u64 = 1_000_000_000;

fn system() -> Address {
    Address::default()
}

/// The system program's transfer: tag 2 (u32), then the lamports (u64).
fn transfer_data(lamports: u64) -> Vec<u8> {
    let mut d = 2u32.to_le_bytes().to_vec();
    d.extend_from_slice(&lamports.to_le_bytes());
    d
}

struct T {
    svm: LiteSVM,
    id: Address,
    owners: Vec<Keypair>,
    multisig: Address,
    vault: Address,
    recipient: Address,
}

impl T {
    /// A `threshold`-of-`n` multisig, its vault holding 5 SOL.
    fn new(n: usize, threshold: u8) -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let owners: Vec<Keypair> = (0..n).map(|_| harness::keypair()).collect();
        for o in &owners {
            svm.airdrop(&o.pubkey(), 10 * SOL).unwrap();
        }
        let multisig = Address::find_program_address(&[b"multisig", owners[0].pubkey().as_ref(), &1u64.to_le_bytes()], &id).0;
        let vault = Address::find_program_address(&[b"vault", multisig.as_ref()], &id).0;
        let mut t = T { svm, id, owners, multisig, vault, recipient: harness::address() };
        let keys: Vec<Address> = t.owners.iter().map(|o| o.pubkey()).collect();
        let creator = t.owners[0].insecure_clone();
        t.create(&creator, 1, threshold, &keys).unwrap();
        t.svm.airdrop(&t.vault, 5 * SOL).unwrap();
        t
    }

    fn send(&mut self, data: Vec<u8>, accounts: Vec<AccountMeta>, signer: &Keypair) -> Result<(), String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data };
        let tx = Transaction::new(&[signer], Message::new(&[ix], Some(&signer.pubkey())), self.svm.latest_blockhash());
        harness::send(&mut self.svm, tx).map(|_| ()).map_err(|e| format!("{:?}\n{}", e.err, e.meta.logs.join("\n")))
    }

    fn create(&mut self, creator: &Keypair, id: u64, threshold: u8, owners: &[Address]) -> Result<(), String> {
        let mut data = vec![0];
        data.extend_from_slice(&id.to_le_bytes());
        data.push(threshold);
        let multisig = Address::find_program_address(&[b"multisig", creator.pubkey().as_ref(), &id.to_le_bytes()], &self.id).0;
        let mut accounts = vec![AccountMeta::new(creator.pubkey(), true), AccountMeta::new(multisig, false), AccountMeta::new_readonly(system(), false)];
        accounts.extend(owners.iter().map(|o| AccountMeta::new_readonly(*o, false)));
        self.send(data, accounts, creator)
    }

    fn proposal(&self, multisig: &Address, index: u64) -> Address {
        Address::find_program_address(&[b"proposal", multisig.as_ref(), &index.to_le_bytes()], &self.id).0
    }

    /// Proposes `program` with `call` data and `accounts` after the declared ones.
    fn propose_call(&mut self, who: &Keypair, index: u64, program: Address, call: &[u8], accounts: Vec<AccountMeta>) -> Result<(), String> {
        let mut data = vec![1];
        data.extend_from_slice(&index.to_le_bytes());
        data.push(call.len() as u8);
        let mut words = call.to_vec();
        words.resize(64, 0);
        data.extend_from_slice(&words);
        let mut metas = vec![
            AccountMeta::new(who.pubkey(), true),
            AccountMeta::new(self.multisig, false),
            AccountMeta::new(self.proposal(&self.multisig, index), false),
            AccountMeta::new_readonly(self.vault, false),
            AccountMeta::new_readonly(system(), false),
            // Then the program to call, then the call's accounts.
            AccountMeta::new_readonly(program, false),
        ];
        metas.extend(accounts);
        self.send(data, metas, who)
    }

    /// Owner `who` proposes paying the recipient 1 SOL from the vault.
    fn propose(&mut self, who: usize, index: u64) -> Result<(), String> {
        let w = self.owners[who].insecure_clone();
        let accounts = vec![AccountMeta::new(self.vault, false), AccountMeta::new(self.recipient, false)];
        self.propose_call(&w, index, system(), &transfer_data(SOL), accounts)
    }

    fn approve_as(&mut self, signer: &Keypair, proposal: Address) -> Result<(), String> {
        let accounts = vec![AccountMeta::new_readonly(signer.pubkey(), true), AccountMeta::new_readonly(self.multisig, false), AccountMeta::new(proposal, false)];
        self.send(vec![2], accounts, signer)
    }

    fn approve(&mut self, who: usize, index: u64) -> Result<(), String> {
        let w = self.owners[who].insecure_clone();
        let p = self.proposal(&self.multisig, index);
        self.approve_as(&w, p)
    }

    /// The execute accounts for proposal `index`, then `call` after them.
    fn execute_with(&mut self, proposal: Address, program: Address, call: Vec<AccountMeta>) -> Result<(), String> {
        let executor = harness::keypair();
        self.svm.airdrop(&executor.pubkey(), SOL).unwrap();
        let mut accounts = vec![
            AccountMeta::new_readonly(executor.pubkey(), true),
            AccountMeta::new_readonly(self.multisig, false),
            AccountMeta::new(proposal, false),
            AccountMeta::new_readonly(self.vault, false),
            AccountMeta::new_readonly(program, false),
        ];
        accounts.extend(call);
        self.send(vec![3], accounts, &executor)
    }

    fn execute(&mut self, index: u64) -> Result<(), String> {
        let p = self.proposal(&self.multisig, index);
        let call = vec![AccountMeta::new(self.vault, false), AccountMeta::new(self.recipient, false)];
        self.execute_with(p, system(), call)
    }

    fn lamports(&self, a: &Address) -> u64 {
        self.svm.get_account(a).map(|a| a.lamports).unwrap_or(0)
    }
}

#[test]
fn two_of_three_pays_once_approved() {
    let mut t = T::new(3, 2);
    t.propose(0, 0).unwrap();
    t.approve(1, 0).unwrap();
    t.execute(0).unwrap();
    assert_eq!(t.lamports(&t.recipient), SOL);
    assert_eq!(t.lamports(&t.vault), 4 * SOL);
    // A second proposal takes the next index.
    t.propose(2, 1).unwrap();
}

#[test]
fn attack_execute_before_enough_approve() {
    let mut t = T::new(3, 2);
    t.propose(0, 0).unwrap();
    let err = t.execute(0).unwrap_err();
    assert!(err.contains("error: NotEnoughApprovals"), "{err}");
    assert_eq!(t.lamports(&t.recipient), 0);
}

#[test]
fn attack_approve_twice_to_count_twice() {
    let mut t = T::new(3, 2);
    t.propose(0, 0).unwrap();
    t.approve(0, 0).unwrap();
    let err = t.execute(0).unwrap_err();
    assert!(err.contains("error: NotEnoughApprovals"), "{err}");
}

#[test]
fn attack_execute_twice() {
    let mut t = T::new(2, 1);
    t.propose(0, 0).unwrap();
    t.execute(0).unwrap();
    let err = t.execute(0).unwrap_err();
    assert!(err.contains("error: AlreadyExecuted"), "{err}");
    assert_eq!(t.lamports(&t.recipient), SOL);
}

#[test]
fn attack_a_stranger_proposes_or_approves() {
    let mut t = T::new(3, 2);
    let stranger = harness::keypair();
    t.svm.airdrop(&stranger.pubkey(), 10 * SOL).unwrap();
    let accounts = vec![AccountMeta::new(t.vault, false), AccountMeta::new(t.recipient, false)];
    let err = t.propose_call(&stranger, 0, system(), &transfer_data(SOL), accounts).unwrap_err();
    assert!(err.contains("error: NotAnOwner"), "{err}");
    t.propose(0, 0).unwrap();
    let p = t.proposal(&t.multisig, 0);
    let err = t.approve_as(&stranger, p).unwrap_err();
    assert!(err.contains("error: NotAnOwner"), "{err}");
}

#[test]
fn attack_execute_with_another_recipient() {
    let mut t = T::new(2, 1);
    t.propose(0, 0).unwrap();
    let p = t.proposal(&t.multisig, 0);
    let thief = harness::address();
    let err = t.execute_with(p, system(), vec![AccountMeta::new(t.vault, false), AccountMeta::new(thief, false)]).unwrap_err();
    assert!(err.contains("error: WrongAccounts"), "{err}");
    // Or with an extra account after the proposal's.
    let err = t.execute_with(p, system(), vec![AccountMeta::new(t.vault, false), AccountMeta::new(t.recipient, false), AccountMeta::new(thief, false)]).unwrap_err();
    assert!(err.contains("error: WrongAccounts"), "{err}");
    assert_eq!(t.lamports(&thief), 0);
}

#[test]
fn attack_execute_against_another_program() {
    let mut t = T::new(2, 1);
    t.propose(0, 0).unwrap();
    let p = t.proposal(&t.multisig, 0);
    let other = Address::from_str_const("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
    let err = t.execute_with(p, other, vec![AccountMeta::new(t.vault, false), AccountMeta::new(t.recipient, false)]).unwrap_err();
    assert!(err.contains("error: WrongProgram"), "{err}");
}

#[test]
fn attack_a_proposal_of_another_multisig() {
    let mut t = T::new(2, 1);
    // The attacker's own multisig, whose proposal they approve alone: a
    // transfer from the victim's vault to them.
    let attacker = harness::keypair();
    t.svm.airdrop(&attacker.pubkey(), 10 * SOL).unwrap();
    t.create(&attacker, 9, 1, &[attacker.pubkey()]).unwrap();
    let theirs = Address::find_program_address(&[b"multisig", attacker.pubkey().as_ref(), &9u64.to_le_bytes()], &t.id).0;
    let victim = (t.multisig, t.vault);
    t.multisig = theirs;
    t.vault = Address::find_program_address(&[b"vault", theirs.as_ref()], &t.id).0;
    let accounts = vec![AccountMeta::new(victim.1, false), AccountMeta::new(attacker.pubkey(), false)];
    t.propose_call(&attacker, 0, system(), &transfer_data(SOL), accounts).unwrap();
    let proposal = t.proposal(&theirs, 0);
    // Executed against the victim's multisig and vault: refused.
    (t.multisig, t.vault) = victim;
    let err = t.execute_with(proposal, system(), vec![AccountMeta::new(victim.1, false), AccountMeta::new(attacker.pubkey(), false)]).unwrap_err();
    assert!(err.contains("error: NotThisMultisig"), "{err}");
    assert_eq!(t.lamports(&victim.1), 5 * SOL);
}

#[test]
fn attack_a_multisig_as_a_proposal() {
    let mut t = T::new(2, 1);
    t.propose(0, 0).unwrap();
    // Another multisig, this program's, passed where the proposal goes: too
    // small to be a Proposal.
    let other = harness::keypair();
    t.svm.airdrop(&other.pubkey(), 10 * SOL).unwrap();
    t.create(&other, 3, 1, &[other.pubkey()]).unwrap();
    let theirs = Address::find_program_address(&[b"multisig", other.pubkey().as_ref(), &3u64.to_le_bytes()], &t.id).0;
    let err = t.execute_with(theirs, system(), vec![AccountMeta::new(t.vault, false), AccountMeta::new(t.recipient, false)]).unwrap_err();
    assert!(err.contains("Custom(2005)"), "{err}");
}

#[test]
fn attack_a_proposal_of_another_type() {
    let mut t = T::new(2, 1);
    t.propose(0, 0).unwrap();
    // The real proposal, its discriminator changed: no longer a Proposal.
    let p = t.proposal(&t.multisig, 0);
    let mut acc = t.svm.get_account(&p).unwrap();
    acc.data[..8].copy_from_slice(&[9; 8]);
    t.svm.set_account(p, acc).unwrap();
    let err = t.execute(0).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
    assert_eq!(t.lamports(&t.recipient), 0);
}

#[test]
fn refuses_bad_thresholds_repeated_owners_and_wrong_indexes() {
    let mut t = T::new(2, 1);
    let c = harness::keypair();
    t.svm.airdrop(&c.pubkey(), 10 * SOL).unwrap();
    let (a, b) = (harness::address(), harness::address());
    for (threshold, owners) in [(0u8, vec![a, b]), (3, vec![a, b]), (1, vec![])] {
        let err = t.create(&c, 5, threshold, &owners).unwrap_err();
        assert!(err.contains("error: BadThreshold"), "{err}");
    }
    let err = t.create(&c, 5, 1, &[a, b, a]).unwrap_err();
    assert!(err.contains("error: RepeatedOwner"), "{err}");
    // Index 1 before index 0.
    let err = t.propose(0, 1).unwrap_err();
    assert!(err.contains("error: WrongIndex"), "{err}");
}

#[test]
fn refuses_a_call_to_itself() {
    let mut t = T::new(2, 1);
    let o = t.owners[0].insecure_clone();
    let id = t.id;
    let err = t.propose_call(&o, 0, id, &[2], vec![]).unwrap_err();
    assert!(err.contains("error: CallsItself"), "{err}");
}

/// Anyone can send lamports to the next proposal's address (or a
/// multisig's) first, which would make the system program refuse to
/// create it, forever, and the next index after it never comes: still
/// created, and the vault pays as approved.
#[test]
fn attack_prefund_the_next_proposals_address() {
    let mut t = T::new(2, 1);
    let next = t.proposal(&t.multisig, 0);
    t.svm.airdrop(&next, 1_000_000).unwrap();
    t.propose(0, 0).unwrap();
    t.execute(0).unwrap();
    assert_eq!(t.lamports(&t.recipient), SOL);
    // A multisig's address, before it's created.
    let creator = harness::keypair();
    t.svm.airdrop(&creator.pubkey(), 10 * SOL).unwrap();
    let theirs = Address::find_program_address(&[b"multisig", creator.pubkey().as_ref(), &4u64.to_le_bytes()], &t.id).0;
    t.svm.airdrop(&theirs, 1_000_000).unwrap();
    t.create(&creator, 4, 1, &[creator.pubkey()]).unwrap();
    assert_eq!(t.svm.get_account(&theirs).unwrap().owner, t.id);
}

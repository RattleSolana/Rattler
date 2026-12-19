//! What the tests share: the program in litesvm, its instructions as
//! bytes, and its tally accounts decoded into the model's types.

#![allow(dead_code)]

use litesvm::LiteSVM;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::str::FromStr;

pub fn system() -> Address {
    Address::from_str("11111111111111111111111111111111").unwrap()
}

pub struct T {
    pub svm: LiteSVM,
    pub id: Address,
    /// Pays every transaction's fee, so the actors' lamports change only by
    /// what the program (and rent) does: a test, or a model, can then hold
    /// them exactly. A program that holds SOL needs this.
    pub fees: Keypair,
}

/// How a transaction ended: Ok, or the program's error code (None for a
/// failure that isn't one, such as a missing signature).
pub type Outcome = Result<(), Option<u32>>;

impl T {
    pub fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let fees = harness::keypair();
        svm.airdrop(&fees.pubkey(), 1_000_000_000_000).unwrap();
        T { svm, id, fees }
    }

    /// A key with SOL to pay for transactions and accounts.
    pub fn funded(&mut self) -> Keypair {
        let k = harness::keypair();
        self.svm.airdrop(&k.pubkey(), 100_000_000_000).unwrap();
        k
    }

    /// The address of `admin`'s tally: ("tally", admin).
    pub fn tally(&self, admin: &Address) -> Address {
        Address::find_program_address(&[b"tally", admin.as_ref()], &self.id).0
    }

    /// Sends `ix`, the fee payer paying, `signers` signing too. A failure's
    /// logs: `harness::last_failure()`.
    pub fn send(&mut self, ix: Instruction, signers: &[&Keypair]) -> Outcome {
        self.svm.expire_blockhash();
        let fees = self.fees.insecure_clone();
        let mut all = vec![&fees];
        all.extend_from_slice(signers);
        let tx = Transaction::new(&all, Message::new(&[ix], Some(&fees.pubkey())), self.svm.latest_blockhash());
        match harness::send(&mut self.svm, tx) {
            Ok(_) => Ok(()),
            Err(e) => {
                let text = format!("{:?}", e.err);
                let code = text.split("Custom(").nth(1).and_then(|s| s.split(')').next()).and_then(|s| s.parse().ok());
                Err(code)
            }
        }
    }

    pub fn open_ix(&self, admin: &Address, tally: Address) -> Instruction {
        Instruction {
            program_id: self.id,
            accounts: vec![AccountMeta::new(*admin, true), AccountMeta::new(tally, false), AccountMeta::new_readonly(system(), false)],
            data: vec![0],
        }
    }

    /// add (tag 1) or sub (tag 2) of `amount` on `tally`, signed by `admin`.
    pub fn change_ix(&self, tag: u8, admin: &Address, tally: Address, amount: u64) -> Instruction {
        let mut data = vec![tag];
        data.extend_from_slice(&amount.to_le_bytes());
        Instruction { program_id: self.id, accounts: vec![AccountMeta::new_readonly(*admin, true), AccountMeta::new(tally, false)], data }
    }

    pub fn open(&mut self, admin: &Keypair) -> Outcome {
        let ix = self.open_ix(&admin.pubkey(), self.tally(&admin.pubkey()));
        self.send(ix, &[admin])
    }

    /// `signer` adds to (tag 1) or takes from (tag 2) `owner`'s tally.
    pub fn change(&mut self, tag: u8, signer: &Keypair, owner: &Address, amount: u64) -> Outcome {
        let ix = self.change_ix(tag, &signer.pubkey(), self.tally(owner), amount);
        self.send(ix, &[signer])
    }

    /// `admin`'s tally as the model holds it, or None if it doesn't exist.
    /// The account: the 8-byte discriminator, then admin (32), value (8).
    pub fn read(&self, admin: &Address) -> Option<model::Tally> {
        let a = self.svm.get_account(&self.tally(admin)).filter(|a| a.owner == self.id && !a.data.is_empty())?;
        Some(model::Tally { admin: a.data[8..40].try_into().unwrap(), value: u64::from_le_bytes(a.data[40..48].try_into().unwrap()) })
    }
}

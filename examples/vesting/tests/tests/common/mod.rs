//! What the tests share: the program in litesvm with SPL Token, a mint,
//! each actor's token account, the instructions as bytes, and a grant's
//! account decoded into the model's types.

#![allow(dead_code)]

use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

pub fn system() -> Address {
    Address::default()
}
pub fn token() -> Address {
    Address::from_str_const("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
}
pub fn token_2022() -> Address {
    Address::from_str_const("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")
}
pub fn ata_program() -> Address {
    Address::from_str_const("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
}
/// `owner`'s associated token account of `mint` (SPL Token).
pub fn ata(owner: &Address, mint: &Address) -> Address {
    Address::find_program_address(&[owner.as_ref(), token().as_ref(), mint.as_ref()], &ata_program()).0
}

/// A Grant's size: the 8-byte discriminator, then 352 bytes.
pub const GRANT_SIZE: usize = 8 + 352;
/// Where the tranche list starts in the account: its u32 length, then
/// slots of 24 bytes from 8 bytes on (spec: §3).
const TRANCHES: usize = 8 + 152;

/// A grant: (grantor, beneficiary, id).
pub type G = (Address, Address, u64);

pub struct T {
    pub svm: LiteSVM,
    pub id: Address,
    pub mint: Address,
}

/// How a transaction ended: Ok, or the error code (the program's, or SPL
/// Token's for a token error; None for a failure that isn't one, such as
/// a missing signature or an abort).
pub type Outcome = Result<(), Option<u32>>;

impl T {
    pub fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let mint = harness::address();
        let mut t = T { svm, id, mint };
        t.put_mint(mint, token());
        t
    }

    /// An SPL Token mint (6 decimals) at `at`, owned by `program`.
    pub fn put_mint(&mut self, at: Address, program: Address) {
        let mut d = vec![0u8; 82];
        d[44] = 6;
        d[45] = 1;
        self.svm.set_account(at, Account { lamports: 1_000_000_000, data: d, owner: program, executable: false, rent_epoch: 0 }).unwrap();
    }

    /// A token account of `mint` at `at` for `owner`, holding `amount`.
    pub fn put_tokens(&mut self, at: Address, mint: &Address, owner: &Address, amount: u64) {
        let mut d = vec![0u8; 165];
        d[..32].copy_from_slice(mint.as_ref());
        d[32..64].copy_from_slice(owner.as_ref());
        d[64..72].copy_from_slice(&amount.to_le_bytes());
        d[108] = 1;
        self.svm.set_account(at, Account { lamports: 1_000_000_000, data: d, owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    }

    /// A key with SOL, and `tokens` in its associated account of the mint.
    pub fn funded(&mut self, tokens: u64) -> Keypair {
        let k = harness::keypair();
        self.svm.airdrop(&k.pubkey(), 100_000_000_000).unwrap();
        let mint = self.mint;
        self.put_tokens(ata(&k.pubkey(), &mint), &mint, &k.pubkey(), tokens);
        k
    }

    /// What a token account holds (0 if it doesn't exist).
    pub fn balance(&self, at: &Address) -> u64 {
        self.svm.get_account(at).filter(|a| a.data.len() >= 72).map_or(0, |a| u64::from_le_bytes(a.data[64..72].try_into().unwrap()))
    }

    pub fn lamports(&self, at: &Address) -> u64 {
        self.svm.get_account(at).map_or(0, |a| a.lamports)
    }

    /// Grant `g`'s address: ("grant", grantor, beneficiary, mint, id).
    pub fn grant(&self, g: &G) -> Address {
        Address::find_program_address(&[b"grant", g.0.as_ref(), g.1.as_ref(), self.mint.as_ref(), &g.2.to_le_bytes()], &self.id).0
    }

    pub fn vault(&self, g: &G) -> Address {
        ata(&self.grant(g), &self.mint)
    }

    /// Moves the clock to `slot` (and checks it did): see harness::warp.
    pub fn warp(&mut self, slot: u64) {
        harness::warp(&mut self.svm, slot);
    }

    pub fn send(&mut self, ix: Instruction, signers: &[&Keypair]) -> Outcome {
        self.svm.expire_blockhash();
        let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), self.svm.latest_blockhash());
        match harness::send(&mut self.svm, tx) {
            Ok(_) => Ok(()),
            Err(e) => {
                let text = format!("{:?}", e.err);
                let code = text.split("Custom(").nth(1).and_then(|s| s.split(')').next()).and_then(|s| s.parse().ok());
                Err(code)
            }
        }
    }

    /// create (0): the grantor opens grant `g`.
    pub fn create_ix(&self, g: &G) -> Instruction {
        let grant = self.grant(g);
        let mut data = vec![0];
        data.extend_from_slice(&g.2.to_le_bytes());
        Instruction {
            program_id: self.id,
            accounts: vec![
                AccountMeta::new(g.0, true),
                AccountMeta::new_readonly(g.1, false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(grant, false),
                AccountMeta::new(ata(&grant, &self.mint), false),
                AccountMeta::new_readonly(token(), false),
                AccountMeta::new_readonly(ata_program(), false),
                AccountMeta::new_readonly(system(), false),
            ],
            data,
        }
    }

    /// add_tranche (1), signed by `signer` from its own account.
    pub fn add_ix(&self, signer: &Address, g: &G, unlock_slot: u64, amount: u64) -> Instruction {
        let mut data = vec![1];
        data.extend_from_slice(&unlock_slot.to_le_bytes());
        data.extend_from_slice(&amount.to_le_bytes());
        Instruction {
            program_id: self.id,
            accounts: vec![
                AccountMeta::new_readonly(*signer, true),
                AccountMeta::new(self.grant(g), false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(ata(signer, &self.mint), false),
                AccountMeta::new(self.vault(g), false),
                AccountMeta::new_readonly(token(), false),
            ],
            data,
        }
    }

    /// claim (2), revoke (3) or close (4), signed by `signer`, paid to its
    /// own account.
    pub fn pay_ix(&self, tag: u8, signer: &Address, g: &G) -> Instruction {
        // close takes the grantor writable, for the rent.
        let signer_meta = if tag == 4 { AccountMeta::new(*signer, true) } else { AccountMeta::new_readonly(*signer, true) };
        Instruction {
            program_id: self.id,
            accounts: vec![
                signer_meta,
                AccountMeta::new(self.grant(g), false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.vault(g), false),
                AccountMeta::new(ata(signer, &self.mint), false),
                AccountMeta::new_readonly(token(), false),
            ],
            data: vec![tag],
        }
    }

    pub fn create(&mut self, grantor: &Keypair, g: &G) -> Outcome {
        let ix = self.create_ix(g);
        self.send(ix, &[grantor])
    }

    pub fn add(&mut self, signer: &Keypair, g: &G, unlock_slot: u64, amount: u64) -> Outcome {
        let ix = self.add_ix(&signer.pubkey(), g, unlock_slot, amount);
        self.send(ix, &[signer])
    }

    pub fn claim(&mut self, signer: &Keypair, g: &G) -> Outcome {
        let ix = self.pay_ix(2, &signer.pubkey(), g);
        self.send(ix, &[signer])
    }

    pub fn revoke(&mut self, signer: &Keypair, g: &G) -> Outcome {
        let ix = self.pay_ix(3, &signer.pubkey(), g);
        self.send(ix, &[signer])
    }

    pub fn close(&mut self, signer: &Keypair, g: &G) -> Outcome {
        let ix = self.pay_ix(4, &signer.pubkey(), g);
        self.send(ix, &[signer])
    }

    /// An SPL Token transfer of `amount` from `signer`'s account straight
    /// to grant `g`'s vault, past the program.
    pub fn donate(&mut self, signer: &Keypair, g: &G, amount: u64) -> Outcome {
        let mut data = vec![3];
        data.extend_from_slice(&amount.to_le_bytes());
        let ix = Instruction {
            program_id: token(),
            accounts: vec![
                AccountMeta::new(ata(&signer.pubkey(), &self.mint), false),
                AccountMeta::new(self.vault(g), false),
                AccountMeta::new_readonly(signer.pubkey(), true),
            ],
            data,
        };
        self.send(ix, &[signer])
    }

    /// Grant `g` as the model holds it, or None if it doesn't exist. The
    /// account: discriminator, grantor, beneficiary, mint, vault (32 each),
    /// id (8), locked (u64), decimals, then the tranches.
    pub fn read(&self, g: &G) -> Option<model::Grant> {
        let a = self.svm.get_account(&self.grant(g)).filter(|a| a.owner == self.id && a.data.len() == GRANT_SIZE)?;
        let d = &a.data;
        let u64_at = |o: usize| u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
        assert_eq!(u64_at(8 + 128), g.2, "the grant's id");
        let len = u32::from_le_bytes(d[TRANCHES..TRANCHES + 4].try_into().unwrap()) as usize;
        let tranches = (0..len)
            .map(|i| {
                let o = TRANCHES + 8 + i * 24;
                let state = match d[o + 16] {
                    0 => model::State::Locked,
                    1 => model::State::Claimed,
                    2 => model::State::Revoked,
                    s => panic!("tranche {i} has state {s}"),
                };
                model::Tranche { unlock_slot: u64_at(o), amount: u64_at(o + 8), state }
            })
            .collect();
        Some(model::Grant { tranches, locked: u64_at(8 + 136), vault: self.balance(&self.vault(g)) })
    }
}

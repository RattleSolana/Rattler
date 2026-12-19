//! What the tests share: the program in litesvm with SPL Token, a mint,
//! actors with SOL and tokens, the instructions as bytes, and auction and
//! bid accounts decoded into the model's types.
//!
//! A separate key pays every transaction's fee, so an actor's lamports
//! change only by what the program (and rent) does to them, and the model
//! can hold them exactly.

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

/// The accounts' sizes, with the 8-byte discriminator.
pub const AUCTION_SIZE: usize = 8 + 200;
pub const BID_SIZE: usize = 8 + 80;

/// An auction: (seller, id).
pub type A = (Address, u64);

pub struct T {
    pub svm: LiteSVM,
    pub id: Address,
    pub mint: Address,
    /// Pays every transaction's fee.
    pub fees: Keypair,
}

/// How a transaction ended: Ok, or the error code (the program's, the
/// system program's or SPL Token's; None for a failure with no code,
/// such as a missing signature, an abort, or the runtime's rent rule).
pub type Outcome = Result<(), Option<u32>>;

impl T {
    pub fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let mint = harness::address();
        let fees = harness::keypair();
        svm.airdrop(&fees.pubkey(), 1_000_000_000_000).unwrap();
        let mut t = T { svm, id, mint, fees };
        t.put_mint(mint, token());
        t
    }

    /// The rent-exempt minimums, as the model takes them.
    pub fn rents(&self) -> model::Rents {
        let r = |n| self.svm.minimum_balance_for_rent_exemption(n);
        model::Rents { auction: r(AUCTION_SIZE), bid: r(BID_SIZE), token_account: r(165), empty: r(0) }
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
        let lamports = self.svm.minimum_balance_for_rent_exemption(165);
        self.svm.set_account(at, Account { lamports, data: d, owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    }

    /// A key with `lamports`, and `tokens` in its associated account.
    pub fn actor(&mut self, lamports: u64, tokens: u64) -> Keypair {
        let k = harness::keypair();
        if lamports > 0 {
            self.svm.airdrop(&k.pubkey(), lamports).unwrap();
        }
        let mint = self.mint;
        self.put_tokens(ata(&k.pubkey(), &mint), &mint, &k.pubkey(), tokens);
        k
    }

    pub fn lamports(&self, at: &Address) -> u64 {
        self.svm.get_account(at).map_or(0, |a| a.lamports)
    }

    /// What a token account holds (0 if it doesn't exist).
    pub fn tokens(&self, at: &Address) -> u64 {
        self.svm.get_account(at).filter(|a| a.data.len() >= 72).map_or(0, |a| u64::from_le_bytes(a.data[64..72].try_into().unwrap()))
    }

    pub fn auction(&self, a: &A) -> Address {
        Address::find_program_address(&[b"auction", a.0.as_ref(), self.mint.as_ref(), &a.1.to_le_bytes()], &self.id).0
    }

    pub fn vault(&self, a: &A) -> Address {
        ata(&self.auction(a), &self.mint)
    }

    pub fn bid_address(&self, a: &A, bidder: &Address) -> Address {
        Address::find_program_address(&[b"bid", self.auction(a).as_ref(), bidder.as_ref()], &self.id).0
    }

    /// Moves the clock to `slot` (and checks it did): see harness::warp.
    pub fn warp(&mut self, slot: u64) {
        harness::warp(&mut self.svm, slot);
    }

    /// Sends `ix`, the fee payer paying, `signers` signing too.
    pub fn send(&mut self, ix: Instruction, signers: &[&Keypair]) -> Outcome {
        self.svm.expire_blockhash();
        let fees = self.fees.insecure_clone();
        let mut all = vec![&fees];
        all.extend_from_slice(signers);
        let tx = Transaction::new(&all, Message::new(&[ix], Some(&fees.pubkey())), self.svm.latest_blockhash());
        match harness::send(&mut self.svm, tx) {
            Ok(_) => Ok(()),
            Err(e) => {
                if std::env::var("SHOW_LOGS").is_ok() {
                    eprintln!("{:?}\n{}", e.err, e.meta.logs.join("\n"));
                }
                let text = format!("{:?}", e.err);
                let code = text.split("Custom(").nth(1).and_then(|s| s.split(')').next()).and_then(|s| s.parse().ok());
                Err(code)
            }
        }
    }

    fn ix(&self, data: Vec<u8>, accounts: Vec<AccountMeta>) -> Instruction {
        Instruction { program_id: self.id, accounts, data }
    }

    pub fn create_ix(&self, a: &A, lot: u64, reserve: u64, increment: u64, end_slot: u64, window: u64) -> Instruction {
        let mut data = vec![0];
        for w in [a.1, lot, reserve, increment, end_slot, window] {
            data.extend_from_slice(&w.to_le_bytes());
        }
        self.ix(
            data,
            vec![
                AccountMeta::new(a.0, true),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.auction(a), false),
                AccountMeta::new(self.vault(a), false),
                AccountMeta::new(ata(&a.0, &self.mint), false),
                AccountMeta::new_readonly(token(), false),
                AccountMeta::new_readonly(ata_program(), false),
                AccountMeta::new_readonly(system(), false),
            ],
        )
    }

    pub fn open_bid_ix(&self, a: &A, bidder: &Address) -> Instruction {
        self.ix(
            vec![1],
            vec![
                AccountMeta::new(*bidder, true),
                AccountMeta::new_readonly(self.auction(a), false),
                AccountMeta::new(self.bid_address(a, bidder), false),
                AccountMeta::new_readonly(system(), false),
            ],
        )
    }

    pub fn bid_ix(&self, a: &A, bidder: &Address, total: u64) -> Instruction {
        let mut data = vec![2];
        data.extend_from_slice(&total.to_le_bytes());
        self.ix(
            data,
            vec![
                AccountMeta::new(*bidder, true),
                AccountMeta::new(self.auction(a), false),
                AccountMeta::new(self.bid_address(a, bidder), false),
                AccountMeta::new_readonly(system(), false),
            ],
        )
    }

    pub fn withdraw_ix(&self, a: &A, bidder: &Address) -> Instruction {
        self.ix(
            vec![3],
            vec![
                AccountMeta::new(*bidder, true),
                AccountMeta::new_readonly(self.auction(a), false),
                AccountMeta::new(self.bid_address(a, bidder), false),
            ],
        )
    }

    pub fn settle_ix(&self, a: &A, winner: &Address) -> Instruction {
        self.ix(
            vec![4],
            vec![
                AccountMeta::new(a.0, false),
                AccountMeta::new(self.auction(a), false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.vault(a), false),
                AccountMeta::new(*winner, false),
                AccountMeta::new(ata(winner, &self.mint), false),
                AccountMeta::new(self.bid_address(a, winner), false),
                AccountMeta::new_readonly(token(), false),
            ],
        )
    }

    pub fn return_lot_ix(&self, a: &A) -> Instruction {
        self.ix(
            vec![5],
            vec![
                AccountMeta::new(a.0, false),
                AccountMeta::new(self.auction(a), false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.vault(a), false),
                AccountMeta::new(ata(&a.0, &self.mint), false),
                AccountMeta::new_readonly(token(), false),
            ],
        )
    }

    pub fn create(&mut self, seller: &Keypair, a: &A, lot: u64, reserve: u64, increment: u64, end_slot: u64, window: u64) -> Outcome {
        let ix = self.create_ix(a, lot, reserve, increment, end_slot, window);
        self.send(ix, &[seller])
    }

    pub fn open_bid(&mut self, bidder: &Keypair, a: &A) -> Outcome {
        let ix = self.open_bid_ix(a, &bidder.pubkey());
        self.send(ix, &[bidder])
    }

    pub fn bid(&mut self, bidder: &Keypair, a: &A, total: u64) -> Outcome {
        let ix = self.bid_ix(a, &bidder.pubkey(), total);
        self.send(ix, &[bidder])
    }

    pub fn withdraw(&mut self, bidder: &Keypair, a: &A) -> Outcome {
        let ix = self.withdraw_ix(a, &bidder.pubkey());
        self.send(ix, &[bidder])
    }

    /// Settling needs no one's signature: only the fee payer's.
    pub fn settle(&mut self, a: &A, winner: &Address) -> Outcome {
        let ix = self.settle_ix(a, winner);
        self.send(ix, &[])
    }

    pub fn return_lot(&mut self, a: &A) -> Outcome {
        let ix = self.return_lot_ix(a);
        self.send(ix, &[])
    }

    /// A system transfer of `n` lamports from `from` straight to `to`.
    pub fn gift(&mut self, from: &Keypair, to: &Address, n: u64) -> Outcome {
        let mut data = vec![2, 0, 0, 0];
        data.extend_from_slice(&n.to_le_bytes());
        let ix = Instruction { program_id: system(), accounts: vec![AccountMeta::new(from.pubkey(), true), AccountMeta::new(*to, false)], data };
        self.send(ix, &[from])
    }

    /// An SPL Token transfer of `n` from `from`'s tokens straight to `a`'s
    /// vault.
    pub fn gift_tokens(&mut self, from: &Keypair, a: &A, n: u64) -> Outcome {
        let mut data = vec![3];
        data.extend_from_slice(&n.to_le_bytes());
        let ix = Instruction {
            program_id: token(),
            accounts: vec![AccountMeta::new(ata(&from.pubkey(), &self.mint), false), AccountMeta::new(self.vault(a), false), AccountMeta::new_readonly(from.pubkey(), true)],
            data,
        };
        self.send(ix, &[from])
    }

    /// Auction `a` as the model holds it, or None if it doesn't exist.
    pub fn read_auction(&self, a: &A) -> Option<model::Auction> {
        let acc = self.svm.get_account(&self.auction(a)).filter(|x| x.owner == self.id && x.data.len() == AUCTION_SIZE)?;
        let d = &acc.data[8..];
        let u = |o: usize| u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
        assert_eq!(u(128), a.1, "the auction's id");
        let bidder: [u8; 32] = d[96..128].try_into().unwrap();
        let highest = if u(176) == 0 {
            assert_eq!(bidder, [0; 32], "no bidder before the first bid");
            None
        } else {
            Some((bidder, u(176)))
        };
        Some(model::Auction {
            lot: u(136),
            reserve: u(144),
            increment: u(152),
            end_slot: u(160),
            window: u(168),
            highest,
            created_slot: u(184),
            lamports: acc.lamports,
            vault_tokens: self.tokens(&self.vault(a)),
            vault_lamports: self.lamports(&self.vault(a)),
        })
    }

    /// `bidder`'s bid account in `a` as the model holds it, or None.
    pub fn read_bid(&self, a: &A, bidder: &Address) -> Option<model::Bid> {
        let acc = self.svm.get_account(&self.bid_address(a, bidder)).filter(|x| x.owner == self.id && x.data.len() == BID_SIZE)?;
        let d = &acc.data[8..];
        assert_eq!(&d[..32], self.auction(a).as_ref(), "the bid's auction");
        assert_eq!(&d[32..64], bidder.as_ref(), "the bid's bidder");
        let u = |o: usize| u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
        Some(model::Bid { amount: u(64), opened_slot: u(72), lamports: acc.lamports })
    }
}

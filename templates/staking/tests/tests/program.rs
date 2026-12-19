//! {{name}} in Solana's VM (litesvm, with mainnet's features). `rattle test`
//! builds the program and runs these with RATTLE_PROGRAM set to it.
//!
//! A pool paying 10 reward tokens a second with a 100-second cooldown; the
//! attacks try to take rewards or tokens that aren't theirs, or early, and
//! check each was refused for the right reason.

use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

const RATE: u64 = 10;
const COOLDOWN: u64 = 100;
const START: u64 = 1_000_000;
const MAX_COOLDOWN: u64 = 30 * 24 * 60 * 60;

fn system() -> Address {
    Address::default()
}
fn token() -> Address {
    Address::from_str_const("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
}
fn ata_program() -> Address {
    Address::from_str_const("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL")
}
fn clock() -> Address {
    Address::from_str_const("SysvarC1ock11111111111111111111111111111111")
}
fn ata(owner: &Address, mint: &Address) -> Address {
    Address::find_program_address(&[owner.as_ref(), token().as_ref(), mint.as_ref()], &ata_program()).0
}

fn mint_data() -> Vec<u8> {
    let mut d = vec![0u8; 82];
    d[44] = 6; // decimals
    d[45] = 1; // initialized
    d
}

fn token_data(mint: &Address, owner: &Address, amount: u64) -> Vec<u8> {
    let mut d = vec![0u8; 165];
    d[..32].copy_from_slice(mint.as_ref());
    d[32..64].copy_from_slice(owner.as_ref());
    d[64..72].copy_from_slice(&amount.to_le_bytes());
    d[108] = 1; // initialized
    d
}

fn ix(tag: u8, words: &[u64]) -> Vec<u8> {
    let mut d = vec![tag];
    for w in words {
        d.extend_from_slice(&w.to_le_bytes());
    }
    d
}

/// A staker: their keypair and token accounts of each mint.
struct Staker {
    key: Keypair,
    s: Address,
    r: Address,
}

struct T {
    svm: LiteSVM,
    id: Address,
    admin: Keypair,
    stake_mint: Address,
    reward_mint: Address,
    pool: Address,
    authority: Address,
    stake_vault: Address,
    reward_vault: Address,
}

impl T {
    /// A pool, funded with `funding` reward tokens, at time START.
    fn new(funding: u64) -> T {
        let mut t = T::bare();
        t.create_pool(RATE, COOLDOWN).unwrap();
        if funding > 0 {
            t.fund(funding);
        }
        t
    }

    /// Mints and addresses at time START; no pool yet.
    fn bare() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = harness::address();
        harness::add_program(&mut svm, id);
        let admin = harness::keypair();
        svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();
        let (stake_mint, reward_mint) = (harness::address(), harness::address());
        for m in [stake_mint, reward_mint] {
            svm.set_account(m, Account { lamports: 1_000_000_000, data: mint_data(), owner: token(), executable: false, rent_epoch: 0 }).unwrap();
        }
        let unset = Address::default();
        let mut t = T { svm, id, admin, stake_mint, reward_mint, pool: unset, authority: unset, stake_vault: unset, reward_vault: unset };
        t.locate();
        t.set_time(START);
        t
    }

    /// The pool's addresses, from its admin and mints: ("pool", admin,
    /// stake_mint, reward_mint), its authority and the authority's vaults.
    fn locate(&mut self) {
        let admin = self.admin.pubkey();
        self.pool = Address::find_program_address(&[b"pool", admin.as_ref(), self.stake_mint.as_ref(), self.reward_mint.as_ref()], &self.id).0;
        self.authority = Address::find_program_address(&[b"authority", self.pool.as_ref()], &self.id).0;
        self.stake_vault = ata(&self.authority, &self.stake_mint);
        self.reward_vault = ata(&self.authority, &self.reward_mint);
    }

    /// The admin adds `amount` reward tokens.
    fn fund(&mut self, amount: u64) {
        let from = harness::address();
        let (admin_key, reward_mint) = (self.admin.pubkey(), self.reward_mint);
        self.token_account(from, reward_mint, admin_key, amount);
        let admin = self.admin.insecure_clone();
        let accounts = vec![
            AccountMeta::new_readonly(admin.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new(from, false),
            AccountMeta::new(self.reward_vault, false),
            AccountMeta::new_readonly(clock(), false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(ix(1, &[amount]), accounts, &admin).unwrap();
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

    fn set_time(&mut self, unix: u64) {
        let mut c = self.svm.get_account(&clock()).unwrap();
        c.data[32..40].copy_from_slice(&unix.to_le_bytes());
        self.svm.set_account(clock(), c).unwrap();
    }

    fn create_pool(&mut self, rate: u64, cooldown: u64) -> Result<(), String> {
        let admin = self.admin.insecure_clone();
        let accounts = vec![
            AccountMeta::new(admin.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(self.stake_mint, false),
            AccountMeta::new_readonly(self.reward_mint, false),
            AccountMeta::new(self.stake_vault, false),
            AccountMeta::new(self.reward_vault, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(ata_program(), false),
        ];
        self.send(ix(0, &[rate, cooldown]), accounts, &admin)
    }

    fn stake_address(&self, owner: &Address) -> Address {
        Address::find_program_address(&[b"stake", self.pool.as_ref(), owner.as_ref()], &self.id).0
    }

    /// A staker with `tokens` of the stake mint and an open stake account.
    fn staker(&mut self, tokens: u64) -> Staker {
        let key = harness::keypair();
        self.staker_as(key, tokens)
    }

    fn staker_as(&mut self, key: Keypair, tokens: u64) -> Staker {
        self.svm.airdrop(&key.pubkey(), 1_000_000_000).unwrap();
        let (s, r) = (harness::address(), harness::address());
        let (sm, rm, owner) = (self.stake_mint, self.reward_mint, key.pubkey());
        self.token_account(s, sm, owner, tokens);
        self.token_account(r, rm, owner, 0);
        let accounts = vec![
            AccountMeta::new(owner, true),
            AccountMeta::new_readonly(self.pool, false),
            AccountMeta::new(self.stake_address(&owner), false),
            AccountMeta::new_readonly(system(), false),
        ];
        self.send(ix(2, &[]), accounts, &key).unwrap();
        Staker { key, s, r }
    }

    fn stake(&mut self, who: &Staker, amount: u64) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new_readonly(who.key.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new(self.stake_address(&who.key.pubkey()), false),
            AccountMeta::new(who.s, false),
            AccountMeta::new(self.stake_vault, false),
            AccountMeta::new_readonly(clock(), false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(ix(3, &[amount]), accounts, &who.key)
    }

    fn claim_with(&mut self, who: &Staker, stake: Address, reward_vault: Address) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new_readonly(who.key.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new(stake, false),
            AccountMeta::new(who.r, false),
            AccountMeta::new(reward_vault, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(clock(), false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(ix(4, &[]), accounts, &who.key)
    }

    fn claim(&mut self, who: &Staker) -> Result<(), String> {
        let (stake, vault) = (self.stake_address(&who.key.pubkey()), self.reward_vault);
        self.claim_with(who, stake, vault)
    }

    fn request_unstake(&mut self, who: &Staker, amount: u64) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new_readonly(who.key.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new(self.stake_address(&who.key.pubkey()), false),
            AccountMeta::new_readonly(clock(), false),
        ];
        self.send(ix(5, &[amount]), accounts, &who.key)
    }

    fn unstake(&mut self, who: &Staker) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new_readonly(who.key.pubkey(), true),
            AccountMeta::new_readonly(self.pool, false),
            AccountMeta::new(self.stake_address(&who.key.pubkey()), false),
            AccountMeta::new(who.s, false),
            AccountMeta::new(self.stake_vault, false),
            AccountMeta::new_readonly(self.authority, false),
            AccountMeta::new_readonly(clock(), false),
            AccountMeta::new_readonly(token(), false),
        ];
        self.send(ix(6, &[]), accounts, &who.key)
    }

    fn amount(&self, a: &Address) -> u64 {
        u64::from_le_bytes(self.svm.get_account(a).unwrap().data[64..72].try_into().unwrap())
    }
}

#[test]
fn rewards_are_shared_by_stake_and_time() {
    let mut t = T::new(1_000_000);
    let (alice, bob) = (t.staker(1_000), t.staker(1_000));
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 100); // alice alone: 100 s x 10
    t.stake(&bob, 300).unwrap();
    t.set_time(START + 200); // 100 s x 10, a quarter to alice
    t.claim(&alice).unwrap();
    t.claim(&bob).unwrap();
    assert_eq!(t.amount(&alice.r), 1_000 + 250);
    assert_eq!(t.amount(&bob.r), 750);
    assert_eq!((t.amount(&alice.s), t.amount(&t.stake_vault)), (900, 400));
}

#[test]
fn unstakes_after_the_cooldown_and_stops_earning() {
    let mut t = T::new(1_000_000);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 50);
    t.request_unstake(&alice, 100).unwrap();
    t.set_time(START + 50 + COOLDOWN - 1);
    let err = t.unstake(&alice).unwrap_err();
    assert!(err.contains("error: StillCoolingDown"), "{err}");
    t.set_time(START + 50 + COOLDOWN);
    t.unstake(&alice).unwrap();
    assert_eq!(t.amount(&alice.s), 1_000);
    // Earned for the 50 seconds before the request only.
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 500);
    let err = t.unstake(&alice).unwrap_err();
    assert!(err.contains("error: NothingToUnstake"), "{err}");
}

#[test]
fn rewards_stop_where_funding_ends_and_resume_when_funded() {
    let mut t = T::new(300);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 100); // 1,000 at the rate; 300 funded
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 300);
    // Nothing more is owed: every reward earned is in the vault.
    let s = t.svm.get_account(&t.stake_address(&alice.key.pubkey())).unwrap().data;
    assert_eq!(u64::from_le_bytes(s[8 + 88..8 + 96].try_into().unwrap()), 0, "earned");
    // Funded again at START + 200: the 100 unfunded seconds aren't paid.
    t.set_time(START + 200);
    t.fund(1_000);
    t.set_time(START + 250);
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 300 + 500);
}

#[test]
fn attack_claim_twice() {
    let mut t = T::new(1_000_000);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 10);
    t.claim(&alice).unwrap();
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 100);
}

#[test]
fn attack_stake_just_before_claiming() {
    let mut t = T::new(1_000_000);
    let (alice, bob) = (t.staker(1_000), t.staker(1_000));
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 1_000);
    // Bob stakes a lot right before claiming: he earned nothing yet.
    t.stake(&bob, 900).unwrap();
    t.claim(&bob).unwrap();
    assert_eq!(t.amount(&bob.r), 0);
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 10_000);
}

#[test]
fn attack_unstake_more_than_staked() {
    let mut t = T::new(0);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    let err = t.request_unstake(&alice, 101).unwrap_err();
    assert!(err.contains("error: NotEnoughStaked"), "{err}");
}

#[test]
fn attack_claim_someone_elses_stake() {
    let mut t = T::new(1_000_000);
    let (alice, bob) = (t.staker(1_000), t.staker(0));
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 100);
    let alices = t.stake_address(&alice.key.pubkey());
    let vault = t.reward_vault;
    let err = t.claim_with(&bob, alices, vault).unwrap_err();
    assert!(err.contains("Custom(2008)"), "{err}");
    assert_eq!(t.amount(&bob.r), 0);
}

#[test]
fn attack_claim_from_another_vault() {
    let mut t = T::new(1_000_000);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 100);
    // The stake vault, also the authority's, passed as the reward vault.
    let (stake, vault) = (t.stake_address(&alice.key.pubkey()), t.stake_vault);
    let err = t.claim_with(&alice, stake, vault).unwrap_err();
    assert!(err.contains("error: WrongVault"), "{err}");
}

#[test]
fn attack_a_stake_of_another_type() {
    let mut t = T::new(0);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    // The stake account, its discriminator changed: no longer a Stake.
    let a = t.stake_address(&alice.key.pubkey());
    let mut acc = t.svm.get_account(&a).unwrap();
    acc.data[..8].copy_from_slice(&[9; 8]);
    t.svm.set_account(a, acc).unwrap();
    let err = t.request_unstake(&alice, 100).unwrap_err();
    assert!(err.contains("Custom(2007)"), "{err}");
}

#[test]
fn attack_open_twice_to_reset_a_stake() {
    let mut t = T::new(0);
    let alice = t.staker(1_000);
    t.stake(&alice, 100).unwrap();
    let owner = alice.key.pubkey();
    let accounts = vec![
        AccountMeta::new(owner, true),
        AccountMeta::new_readonly(t.pool, false),
        AccountMeta::new(t.stake_address(&owner), false),
        AccountMeta::new_readonly(system(), false),
    ];
    assert!(t.send(ix(2, &[]), accounts, &alice.key).is_err());
    assert_eq!(t.amount(&t.stake_vault), 100);
}

#[test]
fn refuses_a_token_account_as_a_mint_one_mint_twice_and_too_high_a_rate() {
    let mut t = T::new(0);
    // A token account of the stake mint passed as the reward mint.
    let fake = harness::address();
    let (sm, admin) = (t.stake_mint, t.admin.pubkey());
    t.token_account(fake, sm, admin, 5);
    t.reward_mint = fake;
    t.locate();
    let err = t.create_pool(RATE, COOLDOWN).unwrap_err();
    assert!(err.contains("Custom(2011)") && err.contains("reward_mint"), "{err}");

    let mut t = T::new(0);
    t.reward_mint = t.stake_mint;
    t.locate();
    let err = t.create_pool(RATE, COOLDOWN).unwrap_err();
    // One mint as both: the compiler refuses an account passed twice.
    assert!(err.contains("Custom(2001)"), "{err}");

    let mut t = T::new(0);
    let other = harness::address();
    t.svm.set_account(other, Account { lamports: 1_000_000_000, data: mint_data(), owner: token(), executable: false, rent_epoch: 0 }).unwrap();
    t.reward_mint = other;
    t.locate();
    let err = t.create_pool(1_000_000_000_001, COOLDOWN).unwrap_err();
    assert!(err.contains("error: RateTooHigh"), "{err}");
}

/// Anyone can send lamports to the pool's or a stake's address first,
/// which would make the system program refuse to create it, forever: both
/// are still created, and work.
#[test]
fn attack_prefund_the_pool_and_stake_addresses() {
    let mut t = T::bare();
    for a in [t.pool, t.stake_vault, t.reward_vault] {
        t.svm.airdrop(&a, 1_000_000).unwrap();
    }
    t.create_pool(RATE, COOLDOWN).unwrap();
    t.fund(1_000_000);
    let key = harness::keypair();
    let stake = t.stake_address(&key.pubkey());
    t.svm.airdrop(&stake, 1_000_000).unwrap();
    let alice = t.staker_as(key, 1_000);
    t.stake(&alice, 100).unwrap();
    t.set_time(START + 10);
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 100);
}

impl T {
    fn emergency_unstake(&mut self, who: &Staker) -> Result<(), String> {
        let accounts = vec![
            AccountMeta::new_readonly(who.key.pubkey(), true),
            AccountMeta::new(self.pool, false),
            AccountMeta::new(self.stake_address(&who.key.pubkey()), false),
            AccountMeta::new_readonly(clock(), false),
        ];
        self.send(ix(7, &[]), accounts, &who.key)
    }
}

/// Before, the pool's address was ("pool", stake_mint, reward_mint): the
/// first to create a pool for a pair of mints had it, and nobody else ever
/// could. Now each admin's pool for a pair has its own address.
#[test]
fn attack_take_a_mint_pairs_pool_first() {
    let mut t = T::bare();
    let admin = t.admin.insecure_clone();
    t.admin = harness::keypair();
    t.svm.airdrop(&t.admin.pubkey(), 10_000_000_000).unwrap();
    t.locate();
    t.create_pool(1, MAX_COOLDOWN).unwrap();
    t.admin = admin;
    t.locate();
    t.create_pool(RATE, COOLDOWN).unwrap();
    let p = t.svm.get_account(&t.pool).unwrap().data;
    assert_eq!(&p[8..40], t.admin.pubkey().as_ref());
}

/// A sole staker at the highest rate earned past u64 within months, and
/// adding it up aborted: claim and request_unstake failed for good, and
/// the stake was locked in. Accrual now stops where funding does.
#[test]
fn attack_rewards_past_u64_lock_the_stake() {
    let mut t = T::bare();
    t.create_pool(1_000_000_000_000, COOLDOWN).unwrap();
    t.fund(1 << 63);
    let alice = t.staker(1);
    t.stake(&alice, 1).unwrap();
    t.set_time(START + 100_000_000); // 10^20 at the rate
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 1 << 63);
    t.request_unstake(&alice, 1).unwrap();
    t.set_time(START + 100_000_000 + COOLDOWN);
    t.unstake(&alice).unwrap();
    assert_eq!(t.amount(&alice.s), 1);
}

/// Each update rounded reward_per_token's increase down and moved the
/// clock on, so updating every second (anyone can, by claiming) against a
/// large stake paid nobody anything. Now the remainder is carried, and
/// the scale is finer.
#[test]
fn attack_update_every_second_to_round_rewards_away() {
    let mut t = T::new(1_000_000);
    let (alice, griefer) = (t.staker(1 << 50), t.staker(1));
    t.stake(&alice, 1 << 50).unwrap();
    t.stake(&griefer, 1).unwrap();
    for s in 1..=100 {
        t.set_time(START + s);
        t.claim(&griefer).unwrap();
    }
    t.claim(&alice).unwrap();
    // 1,000 paid over the 100 seconds, all but a token's rounding to alice.
    assert!(t.amount(&alice.r) >= 999, "{}", t.amount(&alice.r));
}

/// Whatever the reward maths does, a stake can come out: emergency_unstake
/// forfeits the rewards and doesn't add them up.
#[test]
fn emergency_unstake_forfeits_rewards_and_frees_the_tokens() {
    let mut t = T::new(1_000_000);
    let (alice, bob) = (t.staker(1_000), t.staker(1_000));
    t.stake(&alice, 100).unwrap();
    t.stake(&bob, 100).unwrap();
    t.set_time(START + 100);
    t.emergency_unstake(&alice).unwrap();
    let err = t.unstake(&alice).unwrap_err();
    assert!(err.contains("error: StillCoolingDown"), "{err}");
    t.set_time(START + 100 + COOLDOWN);
    t.unstake(&alice).unwrap();
    assert_eq!(t.amount(&alice.s), 1_000);
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 0, "forfeited");
    // Bob, the one staker left, earns everything since.
    t.claim(&bob).unwrap();
    assert!(t.amount(&bob.r) >= 500 + COOLDOWN * RATE - 1, "{}", t.amount(&bob.r));
}

/// What emergency_unstake forfeits was counted as accrued, so once
/// funding ran out it stayed in the reward vault for good, owed to no one.
/// It goes back to the pool now: the stakers who stay earn it.
#[test]
fn forfeited_rewards_go_back_to_the_pool() {
    let mut t = T::new(2_000);
    let (alice, bob) = (t.staker(1_000), t.staker(1_000));
    t.stake(&alice, 100).unwrap();
    t.stake(&bob, 100).unwrap();
    // Funding runs out at 200 seconds: 1,000 each, added up by Bob's claim.
    t.set_time(START + 300);
    t.claim(&bob).unwrap();
    assert_eq!(t.amount(&bob.r), 1_000);
    t.emergency_unstake(&alice).unwrap();
    // Alice's 1,000 accrue to Bob over the next 100 seconds.
    t.set_time(START + 500);
    t.claim(&bob).unwrap();
    assert!(t.amount(&bob.r) >= 1_999, "{}", t.amount(&bob.r));
    t.set_time(START + 500 + COOLDOWN);
    t.unstake(&alice).unwrap();
    t.claim(&alice).unwrap();
    assert_eq!(t.amount(&alice.r), 0, "forfeited");
}

#[test]
fn refuses_a_cooldown_past_30_days() {
    let mut t = T::bare();
    let err = t.create_pool(RATE, MAX_COOLDOWN + 1).unwrap_err();
    assert!(err.contains("error: CooldownTooLong"), "{err}");
}

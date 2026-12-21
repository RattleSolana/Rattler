//! The standard library (std/rattle) in Solana's VM, through one test
//! program, std/tests/programs/std_test.rt, that calls each module.

use litesvm::LiteSVM;
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::str::FromStr;

fn program() -> Vec<u8> {
    let path = format!("{}/programs/std_test.rt", env!("CARGO_MANIFEST_DIR"));
    rattle_build::compile(std::path::Path::new(&path)).unwrap_or_else(|e| panic!("{e}"))
}

fn system() -> Address {
    Address::from_str("11111111111111111111111111111111").unwrap()
}
fn token() -> Address {
    Address::from_str("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA").unwrap()
}
fn ata_program() -> Address {
    Address::from_str("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL").unwrap()
}

fn words(ws: &[u64]) -> Vec<u8> {
    ws.iter().flat_map(|w| w.to_le_bytes()).collect()
}

struct T {
    svm: LiteSVM,
    id: Address,
    payer: Keypair,
}

impl T {
    fn new() -> T {
        let mut svm = LiteSVM::new().with_mainnet_features();
        let id = Address::new_unique();
        svm.add_program(id, &program()).unwrap();
        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), 100_000_000_000).unwrap();
        T { svm, id, payer }
    }

    fn run(&mut self, data: &[u64], accounts: Vec<AccountMeta>, extra: &[&Keypair]) -> Result<Vec<String>, String> {
        self.svm.expire_blockhash();
        let ix = Instruction { program_id: self.id, accounts, data: words(data) };
        let mut signers: Vec<&Keypair> = vec![&self.payer];
        signers.extend_from_slice(extra);
        let tx = Transaction::new(&signers, Message::new(&[ix], Some(&self.payer.pubkey())), self.svm.latest_blockhash());
        self.svm.send_transaction(tx).map(|m| m.logs).map_err(|e| format!("{:?} {:#?}", e.err, e.meta.logs))
    }

    fn pda(&self, seeds: &[&[u8]]) -> (Address, u8) {
        Address::find_program_address(seeds, &self.id)
    }

    fn data(&self, a: &Address) -> Vec<u8> {
        self.svm.get_account(a).map(|a| a.data).unwrap_or_default()
    }

    fn lamports(&self, a: &Address) -> u64 {
        self.svm.get_account(a).map(|a| a.lamports).unwrap_or(0)
    }
}

fn u64_at(d: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(d[at..at + 8].try_into().unwrap())
}

/// The value `log_u64` writes for these five words.
fn logged(ws: [u64; 5]) -> String {
    format!("Program log: {:#x}, {:#x}, {:#x}, {:#x}, {:#x}", ws[0], ws[1], ws[2], ws[3], ws[4])
}

fn has(logs: &[String], line: &str) -> bool {
    logs.iter().any(|l| l == line)
}

#[test]
fn math_rounds_as_documented() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let cases = [(10u64, 3u64, 4u64), (1_000_000, 30, 7), (u64::MAX, 2, 3), (12, 12, 4), (5, 9999, 10_000), (0, 5, 3)];
    for (a, b, c) in cases {
        let logs = t.run(&[0, a, b, c], vec![AccountMeta::new(p, true)], &[]).unwrap();
        let p128 = a as u128 * b as u128;
        let down = (p128 / c as u128) as u64;
        let up = p128.div_ceil(c as u128) as u64;
        let bps_down = (a as u128 * b as u128 / 10_000) as u64;
        let bps_up = (a as u128 * b as u128).div_ceil(10_000) as u64;
        let sqrt = p128.isqrt() as u64;
        assert!(has(&logs, &logged([down, up, bps_down, bps_up, sqrt])), "{a} {b} {c}: {logs:#?}");
        assert!(has(&logs, &logged([a.min(b), a.max(b), up, 0, 0])), "{logs:#?}");
    }
}

#[test]
fn integer_square_root_handles_the_full_input_range() {
    let mut t = T::new();
    let payer = t.payer.pubkey();
    let square = u128::from(u64::MAX).pow(2);
    for v in [0u128, 1, 2, 3, 4, 5, 1 << 64, 1 << 127, square - 1, square, square + 1, u128::MAX - 1, u128::MAX] {
        let logs = t.run(&[21, v as u64, (v >> 64) as u64], vec![AccountMeta::new(payer, true)], &[]).unwrap();
        assert!(has(&logs, &logged([v.isqrt() as u64, 0, 0, 0, 0])), "{v}: {logs:#?}");
    }
}

#[test]
fn math_refuses_results_that_dont_fit() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let err = t.run(&[0, u64::MAX, u64::MAX, 1], vec![AccountMeta::new(p, true)], &[]).unwrap_err();
    assert!(err.contains("doesn't fit in a u64"), "{err}");
    assert!(t.run(&[0, 1, 1, 0], vec![AccountMeta::new(p, true)], &[]).is_err(), "dividing by zero aborts");
}

#[test]
fn accounts_reads_flags_lengths_and_keys() {
    let mut t = T::new();
    let owned = Address::new_unique();
    t.svm.set_account(owned, Account { lamports: 1_000_000_000, data: vec![0; 40], owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    let p = t.payer.pubkey();
    let logs = t.run(&[1, 0], vec![AccountMeta::new(p, true), AccountMeta::new(owned, false)], &[]).unwrap();
    assert!(has(&logs, &logged([2, 0, 1, 40, 16])), "{logs:#?}");
    assert!(has(&logs, &format!("Program log: {owned}")), "{logs:#?}");
    assert!(has(&logs, &format!("Program log: {}", t.id)), "{logs:#?}");
    assert!(has(&logs, "Program log: owned by this program"));
    assert!(has(&logs, "Program log: has 8 bytes"));
}

#[test]
fn begin_refuses_duplicate_accounts() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let other = Address::new_unique();
    let err = t.run(&[1], vec![AccountMeta::new(p, true), AccountMeta::new(other, false), AccountMeta::new(other, false)], &[]).unwrap_err();
    assert!(err.contains("Custom(100)"), "{err}");
}

#[test]
fn nth_account_resolves_repeated_accounts() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let (a, b) = (Address::new_unique(), Address::new_unique());
    t.svm.set_account(a, Account { lamports: 1_000_000_000, data: vec![1; 100], owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    // p, a, b, a again, p again: entries 3 and 4 are repeats in the input.
    let metas = vec![AccountMeta::new(p, true), AccountMeta::new(a, false), AccountMeta::new_readonly(b, false), AccountMeta::new(a, false), AccountMeta::new(p, true)];
    let logs = t.run(&[99, 7], metas, &[]).unwrap();
    let keys: Vec<&String> = logs.iter().filter(|l| l.starts_with("Program log: ") && !l.contains(", ")).collect();
    let want: Vec<String> = [p, a, b, a, p].iter().map(|k| format!("Program log: {k}")).collect();
    assert_eq!(keys.iter().map(|s| s.as_str()).collect::<Vec<_>>(), want.iter().map(|s| s.as_str()).collect::<Vec<_>>(), "{logs:#?}");
    assert!(has(&logs, &logged([5, 7, 0, 0, 0])), "{logs:#?}");
}

/// An account created during the instruction grows from 0 bytes by a
/// call; walking the accounts afterwards must still use its length as
/// the program started (the input's layout), not its new one.
#[test]
fn nth_account_finds_accounts_after_one_a_call_resized() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let (vault, _) = t.pda(&[b"vault", p.as_ref()]);
    let marker = Address::new_unique();
    t.svm.set_account(marker, Account { lamports: 1_000_000_000, data: vec![1; 100], owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    let metas = vec![AccountMeta::new(p, true), AccountMeta::new(vault, false), AccountMeta::new_readonly(system(), false), AccountMeta::new_readonly(marker, false)];
    let logs = t.run(&[98], metas, &[]).unwrap();
    let keys: Vec<&String> = logs.iter().filter(|l| l.starts_with("Program log: ") && !l.contains(", ")).collect();
    let want = format!("Program log: {marker}");
    assert_eq!(keys, vec![&want, &want], "{logs:#?}");
    assert!(has(&logs, &logged([100, 100, 0, 0, 0])), "the returned account's length is recorded: {logs:#?}");
    assert_eq!(t.svm.get_account(&vault).unwrap().data.len(), 64);
}

#[test]
fn system_transfer_needs_the_senders_signature() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let to = Address::new_unique();
    t.run(&[2, 1_000_000], vec![AccountMeta::new(p, true), AccountMeta::new(to, false), AccountMeta::new_readonly(system(), false)], &[]).unwrap();
    assert_eq!(t.lamports(&to), 1_000_000);
    // From someone who didn't sign: the runtime refuses.
    let victim = Keypair::new();
    t.svm.airdrop(&victim.pubkey(), 1_000_000).unwrap();
    assert!(t.run(&[2, 5_000], vec![AccountMeta::new(victim.pubkey(), false), AccountMeta::new(to, false), AccountMeta::new_readonly(system(), false)], &[]).is_err());
    assert_eq!(t.lamports(&victim.pubkey()), 1_000_000);
}

#[test]
fn calls_refuse_a_fake_program_account() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let to = Address::new_unique();
    let fake = Address::new_unique();
    let err = t.run(&[2, 5_000], vec![AccountMeta::new(p, true), AccountMeta::new(to, false), AccountMeta::new_readonly(fake, false)], &[]).unwrap_err();
    assert!(err.contains("Custom(4294901761)"), "{err}");
}

#[test]
fn creates_an_account_at_a_program_address() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let (vault, _) = t.pda(&[b"vault", p.as_ref()]);
    t.run(&[3, 64], vec![AccountMeta::new(p, true), AccountMeta::new(vault, false), AccountMeta::new_readonly(system(), false)], &[]).unwrap();
    let a = t.svm.get_account(&vault).unwrap();
    assert_eq!((a.owner, a.data.len(), a.lamports), (t.id, 64, 1_000_000_000));
    // Someone else's vault address: refused before any call.
    let other = Address::new_unique();
    let err = t.run(&[3, 64], vec![AccountMeta::new(p, true), AccountMeta::new(other, false), AccountMeta::new_readonly(system(), false)], &[]).unwrap_err();
    assert!(err.contains("Custom(101)"), "{err}");
}

/// Anyone can send lamports to an address before it's created, which
/// makes the system program's create_account refuse it for good: a create
/// at a program address anyone can work out must accept that.
#[test]
fn creates_at_a_program_address_someone_prefunded() {
    for prefund in [1u64, 890_880, 2_000_000_000] {
        let mut t = T::new();
        let p = t.payer.pubkey();
        let (vault, _) = t.pda(&[b"vault", p.as_ref()]);
        t.svm.set_account(vault, solana_account::Account { lamports: prefund, data: vec![], owner: system(), executable: false, rent_epoch: 0 }).unwrap();
        t.run(&[20, 64], vec![AccountMeta::new(p, true), AccountMeta::new(vault, false), AccountMeta::new_readonly(system(), false)], &[]).unwrap();
        let a = t.svm.get_account(&vault).unwrap();
        let rent = t.svm.minimum_balance_for_rent_exemption(64);
        assert_eq!((a.owner, a.data.len(), a.lamports), (t.id, 64, rent.max(prefund)), "prefunded with {prefund}");
        // Once it's created, a second create is refused.
        let err = t.run(&[20, 64], vec![AccountMeta::new(p, true), AccountMeta::new(vault, false), AccountMeta::new_readonly(system(), false)], &[]).unwrap_err();
        assert!(err.contains("Custom(4294901762)"), "{err}");
    }
}

#[test]
fn program_addresses_check_with_a_stored_bump() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let n: u64 = 42;
    let (vault, _) = t.pda(&[b"vault", &n.to_le_bytes()]);
    t.run(&[13, n], vec![AccountMeta::new_readonly(vault, false), AccountMeta::new(p, true)], &[]).unwrap();
    let err = t.run(&[13, n + 1], vec![AccountMeta::new_readonly(vault, false), AccountMeta::new(p, true)], &[]).unwrap_err();
    assert!(err.contains("Custom(106)"), "{err}");
}

/// A mint at ("mint") with authority ("authority"), a user's associated
/// token account, minting, transfer, burn and approve.
#[test]
fn spl_token_end_to_end() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let (mint, _) = t.pda(&[b"mint"]);
    let (authority, _) = t.pda(&[b"authority"]);
    t.run(
        &[4],
        vec![
            AccountMeta::new(p, true),
            AccountMeta::new(mint, false),
            AccountMeta::new_readonly(authority, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
        ],
        &[],
    )
    .unwrap();
    let m = t.data(&mint);
    assert_eq!((m.len(), m[44], m[45]), (82, 6, 1), "decimals 6, initialized");
    assert_eq!(&m[4..36], authority.as_ref());

    // Associated token accounts for the payer and for a second user, paid by
    // a third account: an account may appear only once in an instruction
    // (rattle::accounts::begin refuses duplicates).
    let user = Keypair::new();
    let funder = Keypair::new();
    t.svm.airdrop(&funder.pubkey(), 1_000_000_000).unwrap();
    let ata = |owner: &Address| Address::find_program_address(&[owner.as_ref(), token().as_ref(), mint.as_ref()], &ata_program()).0;
    for owner in [p, user.pubkey()] {
        let accounts = vec![
            AccountMeta::new(funder.pubkey(), true),
            AccountMeta::new(ata(&owner), false),
            AccountMeta::new_readonly(owner, false),
            AccountMeta::new_readonly(mint, false),
            AccountMeta::new_readonly(system(), false),
            AccountMeta::new_readonly(token(), false),
            AccountMeta::new_readonly(ata_program(), false),
        ];
        t.run(&[5], accounts.clone(), &[&funder]).unwrap();
        // Idempotent: creating it again is fine.
        t.run(&[5], accounts, &[&funder]).unwrap();
    }
    let (mine, theirs) = (ata(&p), ata(&user.pubkey()));

    // Mint 1,000 to the payer, signed by the program's authority address.
    let mint_to = |amount| (vec![6, amount], vec![AccountMeta::new(mint, false), AccountMeta::new(mine, false), AccountMeta::new_readonly(authority, false), AccountMeta::new_readonly(token(), false)]);
    let (d, a) = mint_to(1_000);
    t.run(&d, a, &[]).unwrap();
    assert_eq!(u64_at(&t.data(&mine), 64), 1_000);
    assert_eq!(u64_at(&t.data(&mint), 36), 1_000, "supply");

    // A wrong authority account is refused before the call.
    let (d, mut a) = mint_to(1);
    a[2] = AccountMeta::new_readonly(Address::new_unique(), false);
    assert!(t.run(&d, a, &[]).unwrap_err().contains("Custom(101)"));

    // Transfer 300 to the user, signed by the payer.
    t.run(&[7, 300], vec![AccountMeta::new(mine, false), AccountMeta::new(theirs, false), AccountMeta::new_readonly(p, true), AccountMeta::new_readonly(token(), false)], &[]).unwrap();
    assert_eq!((u64_at(&t.data(&mine), 64), u64_at(&t.data(&theirs), 64)), (700, 300));

    // The user can't move the payer's tokens.
    let err = t.run(&[7, 1], vec![AccountMeta::new(mine, false), AccountMeta::new(theirs, false), AccountMeta::new_readonly(user.pubkey(), true), AccountMeta::new_readonly(token(), false)], &[&user]);
    assert!(err.is_err());

    // Burn 200 of the payer's.
    t.run(&[8, 200], vec![AccountMeta::new(mine, false), AccountMeta::new(mint, false), AccountMeta::new_readonly(p, true), AccountMeta::new_readonly(token(), false)], &[]).unwrap();
    assert_eq!(u64_at(&t.data(&mine), 64), 500);
    assert_eq!(u64_at(&t.data(&mint), 36), 800, "supply after burning");

    // Approve the user for 50, then read both layouts through rattle::token.
    t.run(&[9, 50], vec![AccountMeta::new(mine, false), AccountMeta::new_readonly(user.pubkey(), false), AccountMeta::new_readonly(p, true), AccountMeta::new_readonly(token(), false)], &[]).unwrap();
    let logs = t.run(&[10], vec![AccountMeta::new_readonly(mine, false), AccountMeta::new_readonly(mint, false), AccountMeta::new_readonly(p, false)], &[]).unwrap();
    assert!(has(&logs, &logged([500, 50, 1, 800, 6])), "{logs:#?}");
    // The wrong owner: refused.
    let err = t.run(&[10], vec![AccountMeta::new_readonly(mine, false), AccountMeta::new_readonly(mint, false), AccountMeta::new_readonly(user.pubkey(), false)], &[]).unwrap_err();
    assert!(err.contains("Custom(105)"), "{err}");
    // A mint passed as a token account: refused.
    let err = t.run(&[10], vec![AccountMeta::new_readonly(mint, false), AccountMeta::new_readonly(mine, false), AccountMeta::new_readonly(p, false)], &[]).unwrap_err();
    assert!(err.contains("Custom(103)"), "{err}");
}

/// After a call grows an account, the accounts after it are still found:
/// the walk uses each account's starting length.
#[test]
fn accounts_after_a_resized_one_are_still_found() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let new = Keypair::new();
    let last = Address::new_unique();
    // Funded, so the program's small payment to it needs no rent.
    t.svm.airdrop(&last, 1_000_000).unwrap();
    for space in [0u64, 1, 100, 1000] {
        let new = if space == 0 { Keypair::new() } else { new.insecure_clone() };
        let fresh = Keypair::new();
        let target = if space == 0 { &new } else { &fresh };
        let logs = t
            .run(
                &[11, space],
                vec![AccountMeta::new(p, true), AccountMeta::new(target.pubkey(), true), AccountMeta::new_readonly(system(), false), AccountMeta::new(last, false)],
                &[target],
            )
            .unwrap();
        assert!(has(&logs, &format!("Program log: {last}")), "{space}: {logs:#?}");
        assert_eq!(t.svm.get_account(&target.pubkey()).unwrap().data.len() as u64, space);
    }
    assert_eq!(t.lamports(&last), 1_000_000 + 777 * 4);
}

#[test]
fn logging_labels_values() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let logs = t.run(&[12], vec![AccountMeta::new(p, true)], &[]).unwrap();
    for line in [
        "Program log: value".to_string(),
        logged([1000, 0, 0, 0, 0]),
        "Program log: big".to_string(),
        logged([7, 9, 0, 0, 0]),
        "Program log: program".to_string(),
        format!("Program log: {}", t.id),
        "Program log: first".to_string(),
        format!("Program log: {p}"),
    ] {
        assert!(has(&logs, &line), "{line}: {logs:#?}");
    }
}

#[test]
fn move_lamports_between_accounts() {
    let mut t = T::new();
    let p = t.payer.pubkey();
    let a = Address::new_unique();
    let b = Address::new_unique();
    t.svm.set_account(a, Account { lamports: 10_000_000, data: vec![], owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    t.svm.set_account(b, Account { lamports: 10_000_000, data: vec![], owner: system(), executable: false, rent_epoch: 0 }).unwrap();
    t.run(&[14, 1_000], vec![AccountMeta::new(a, false), AccountMeta::new(b, false), AccountMeta::new(p, true)], &[]).unwrap();
    assert_eq!((t.lamports(&a), t.lamports(&b)), (10_000_000 - 1_000, 10_000_000 + 1_000));
    // From an account this program doesn't own: the runtime refuses.
    assert!(t.run(&[14, 1_000], vec![AccountMeta::new(b, false), AccountMeta::new(a, false), AccountMeta::new(p, true)], &[]).is_err());
}

fn token_2022() -> Address {
    Address::from_str("TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb").unwrap()
}

/// A mint's 82 bytes: authority, supply, decimals, initialized, no freeze
/// authority. The same base layout in SPL Token and Token-2022.
fn mint_bytes(authority: &Address, supply: u64, decimals: u8) -> Vec<u8> {
    let mut d = vec![0u8; 82];
    d[0] = 1;
    d[4..36].copy_from_slice(authority.as_ref());
    d[36..44].copy_from_slice(&supply.to_le_bytes());
    d[44] = decimals;
    d[45] = 1;
    d
}

/// A token account's 165 bytes: mint, owner, amount, initialized.
fn token_account_bytes(mint: &Address, owner: &Address, amount: u64) -> Vec<u8> {
    let mut d = vec![0u8; 165];
    d[0..32].copy_from_slice(mint.as_ref());
    d[32..64].copy_from_slice(owner.as_ref());
    d[64..72].copy_from_slice(&amount.to_le_bytes());
    d[108] = 1;
    d
}

fn put(t: &mut T, owner: &Address, data: Vec<u8>) -> Address {
    let a = Address::new_unique();
    let lamports = t.svm.minimum_balance_for_rent_exemption(data.len());
    t.svm.set_account(a, Account { lamports, data, owner: *owner, executable: false, rent_epoch: 0 }).unwrap();
    a
}

/// transfer_checked and mint_to_checked through both token programs, with
/// the decimals checked and a fake program refused.
#[test]
fn checked_token_calls_with_spl_token_and_token_2022() {
    for program in [token(), token_2022()] {
        let mut t = T::new();
        let p = t.payer.pubkey();
        let mint = put(&mut t, &program, mint_bytes(&p, 1000, 6));
        let mine = put(&mut t, &program, token_account_bytes(&mint, &p, 1000));
        let theirs = put(&mut t, &program, token_account_bytes(&mint, &Address::new_unique(), 0));
        let transfer = |amount, decimals, prog: Address| {
            (vec![15, amount, decimals], vec![
                AccountMeta::new(mine, false),
                AccountMeta::new_readonly(mint, false),
                AccountMeta::new(theirs, false),
                AccountMeta::new_readonly(p, true),
                AccountMeta::new_readonly(prog, false),
            ])
        };
        let (d, a) = transfer(300, 6, program);
        t.run(&d, a, &[]).unwrap();
        assert_eq!((u64_at(&t.data(&mine), 64), u64_at(&t.data(&theirs), 64)), (700, 300), "{program}");
        // The wrong decimals: the token program refuses.
        let (d, a) = transfer(1, 9, program);
        assert!(t.run(&d, a, &[]).is_err());
        // Not a token program: refused before any call.
        let (d, a) = transfer(1, 6, system());
        let err = t.run(&d, a, &[]).unwrap_err();
        assert!(err.contains("Custom(4294901761)"), "{err}");
        // mint_to_checked: supply and balance grow.
        let mint_to = vec![AccountMeta::new(mint, false), AccountMeta::new(theirs, false), AccountMeta::new_readonly(p, true), AccountMeta::new_readonly(program, false)];
        t.run(&[16, 50, 6], mint_to, &[]).unwrap();
        assert_eq!((u64_at(&t.data(&mint), 36), u64_at(&t.data(&theirs), 64)), (1050, 350), "{program}");
    }
}

/// The clock and rent sysvars, read from their accounts, agree with the
/// runtime's own values.
#[test]
fn sysvars_read_from_their_accounts() {
    let mut t = T::new();
    t.svm.warp_to_slot(1234);
    let clock = Address::from_str("SysvarC1ock11111111111111111111111111111111").unwrap();
    let rent = Address::from_str("SysvarRent111111111111111111111111111111111").unwrap();
    let c: solana_clock::Clock = t.svm.get_sysvar();
    let logs = t.run(&[17, 200], vec![AccountMeta::new_readonly(clock, false), AccountMeta::new_readonly(rent, false)], &[]).unwrap();
    let want = logged([c.slot, c.epoch, c.unix_timestamp as u64, t.svm.minimum_balance_for_rent_exemption(200), c.slot]);
    assert!(has(&logs, &want), "{want}\n{logs:#?}");
    // The accounts swapped: refused.
    let err = t.run(&[17, 200], vec![AccountMeta::new_readonly(rent, false), AccountMeta::new_readonly(clock, false)], &[]).unwrap_err();
    assert!(err.contains("Custom(108)"), "{err}");
}

/// `rent_exempt` is the runtime's minimum, at several sizes.
#[test]
fn rent_exempt_is_the_runtimes_minimum() {
    for space in [0u64, 1, 48, 165, 10_000] {
        let mut t = T::new();
        let logs = t.run(&[18, space], vec![], &[]).unwrap();
        let want = logged([t.svm.minimum_balance_for_rent_exemption(space as usize), 0, 0, 0, 0]);
        assert!(has(&logs, &want), "{space}: {want}\n{logs:#?}");
    }
}

/// `set_discriminator` writes what the compiler checks: the first 8 bytes
/// of SHA-256("account:Vault").
#[test]
fn set_discriminator_writes_the_types_hash() {
    let mut t = T::new();
    let a = Address::new_unique();
    t.svm.set_account(a, Account { lamports: 1_000_000_000, data: vec![0; 16], owner: t.id, executable: false, rent_epoch: 0 }).unwrap();
    t.run(&[19], vec![AccountMeta::new(a, false)], &[]).unwrap();
    let want = &sha256(b"account:Vault")[..8];
    assert_eq!(&t.data(&a)[..8], want);
    assert_eq!(&t.data(&a)[8..], &[0; 8]);
}

/// SHA-256, for the test: the standard's algorithm, in a few lines.
fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = msg.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((msg.len() as u64) * 8).to_be_bytes());
    for block in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[4 * i..4 * i + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

#[test]
fn the_tests_sha256_is_right() {
    // SHA-256("abc"), from the standard.
    assert_eq!(sha256(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
}

/// std/tests/programs/std_init.rt: the standard library beside the
/// compiler's generated loading.
fn init_program() -> Vec<u8> {
    let path = format!("{}/programs/std_init.rt", env!("CARGO_MANIFEST_DIR"));
    rattle_build::compile(std::path::Path::new(&path)).unwrap_or_else(|e| panic!("{e}"))
}

/// `#[init(payer)]` grows an account that was empty when the program
/// started before the handler runs. The input keeps its starting layout,
/// which the compiler recorded (0 for that account); the library read
/// the recorded 0 as "not recorded" and took the grown length, so every
/// account after it was misread: nth_account(3) aborted, or found
/// garbage.
#[test]
fn nth_account_after_an_account_init_created() {
    let mut svm = LiteSVM::new().with_mainnet_features();
    let id = Address::new_unique();
    svm.add_program(id, &init_program()).unwrap();
    let payer = Keypair::new();
    svm.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let p = payer.pubkey();
    let thing = Address::find_program_address(&[b"thing", p.as_ref()], &id).0;
    let marker = Address::new_unique();
    svm.set_account(marker, Account { lamports: 1_000_000_000, data: vec![1; 100], owner: id, executable: false, rent_epoch: 0 }).unwrap();
    let metas = vec![AccountMeta::new(p, true), AccountMeta::new(thing, false), AccountMeta::new_readonly(system(), false), AccountMeta::new_readonly(marker, false)];
    let ix = Instruction { program_id: id, accounts: metas, data: vec![0] };
    let tx = Transaction::new(&[&payer], Message::new(&[ix], Some(&p)), svm.latest_blockhash());
    let logs = svm.send_transaction(tx).map(|m| m.logs).unwrap_or_else(|e| panic!("{:?} {:#?}", e.err, e.meta.logs));
    let want = format!("Program log: {marker}");
    let keys: Vec<&String> = logs.iter().filter(|l| l.starts_with("Program log: ") && !l.contains(", ")).collect();
    assert_eq!(keys, vec![&want, &want], "{logs:#?}");
    assert!(has(&logs, &logged([100, 100, 0, 0, 0])), "the marker's lengths: {logs:#?}");
    assert!(has(&logs, &logged([16, 0, 0, 0, 0])), "the created account: grown to 16, recorded as 0: {logs:#?}");
    assert!(has(&logs, &logged([0, 4, 0, 0, 0])), "instruction data and count: {logs:#?}");
    assert_eq!(u64::from_le_bytes(svm.get_account(&thing).unwrap().data[8..16].try_into().unwrap()), 7);
}

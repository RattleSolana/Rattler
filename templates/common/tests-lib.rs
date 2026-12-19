//! The tests are in tests/; they load the program `rattle build` writes.
//!
//! This is their harness, `harness::*`:
//!
//! * `add_program` loads the program (RATTLE_PROGRAM, which `rattle test`
//!   sets, or target/deploy/);
//! * `send` sends a transaction and, under `rattle bench`, records the
//!   compute units each of the program's instructions used;
//! * `warp` moves the clock to a slot and checks it got there, and `slot`
//!   reads it. The VM doesn't start at slot 0: set the slot before a test
//!   that depends on one, never assume where it starts;
//! * `last_failure` gives the last failed transaction's error and logs
//!   (`RATTLE_LOGS=1` prints every failed one's).
//! * `keypair` and `address` make keys that are the same on every run;
//!   `restart_keys(seed)` starts them again for a case of its own.
//!   A program address's bump, so the compute units its check takes,
//!   depends on the keys in its seeds: with keys from here, `rattle bench`
//!   measures the same thing every time.

use litesvm::types::TransactionResult;
use litesvm::LiteSVM;
use solana_address::Address;
use solana_keypair::Keypair;
use solana_transaction::Transaction;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::io::Write;
use std::sync::Mutex;

/// The ids the program was loaded at, so `send` records only its calls.
static PROGRAMS: Mutex<Option<HashSet<Address>>> = Mutex::new(None);

/// The program `rattle build` wrote.
pub fn program() -> Vec<u8> {
    let path = std::env::var("RATTLE_PROGRAM").unwrap_or_else(|_| format!("{}/../target/deploy/{{name}}.so", env!("CARGO_MANIFEST_DIR")));
    std::fs::read(&path).unwrap_or_else(|e| panic!("can't read {path}: {e}; run `rattle build` (or `rattle test`) first"))
}

/// Loads the program at `id`.
pub fn add_program(svm: &mut LiteSVM, id: Address) {
    svm.add_program(id, &program()).expect("load the program");
    PROGRAMS.lock().unwrap().get_or_insert_with(HashSet::new).insert(id);
}

/// The clock sysvar's address.
pub fn clock() -> Address {
    Address::from_str_const("SysvarC1ock11111111111111111111111111111111")
}

/// The slot the VM's clock reads: the first 8 bytes of the clock sysvar.
pub fn slot(svm: &LiteSVM) -> u64 {
    let c = svm.get_account(&clock()).expect("the clock sysvar");
    u64::from_le_bytes(c.data[..8].try_into().unwrap())
}

/// Moves the clock to `slot`, and checks the program will read it there.
/// litesvm doesn't start at slot 0, so a test of something due at a slot
/// sets the slot first: an unlock at slot 10 is long past at the start.
pub fn warp(svm: &mut LiteSVM, slot: u64) {
    svm.warp_to_slot(slot);
    assert_eq!(self::slot(svm), slot, "the clock didn't move to slot {slot}");
}

/// The upgradeable loader, which owns deployed programs.
pub fn upgradeable_loader() -> Address {
    "BPFLoaderUpgradeab1e11111111111111111111111".parse().unwrap()
}

/// The program's program-data account: its code and upgrade authority.
pub fn program_data(id: &Address) -> Address {
    Address::find_program_address(&[id.as_ref()], &upgradeable_loader()).0
}

/// Sets the program's upgrade authority, or with `None` makes it
/// immutable, as a deploy and `solana program set-upgrade-authority`
/// would. (`add_program` loads a program with none.)
pub fn set_upgrade_authority(svm: &mut LiteSVM, id: &Address, authority: Option<&Address>) {
    let at = program_data(id);
    let mut acc = svm.get_account(&at).expect("the program's program-data account");
    acc.data[12] = authority.is_some() as u8;
    acc.data[13..45].copy_from_slice(authority.map(|a| a.as_ref()).unwrap_or(&[0; 32]));
    svm.set_account(at, acc).expect("set the program-data account");
}

/// Sends `tx`. Under `rattle bench` (RATTLE_BENCH_OUT set), a successful
/// transaction's compute units are recorded against its first instruction
/// for the program, by that instruction's first byte.
pub fn send(svm: &mut LiteSVM, tx: Transaction) -> TransactionResult {
    let first = tx.message.instructions.iter().find_map(|ix| {
        let id = tx.message.account_keys.get(ix.program_id_index as usize)?;
        let ours = PROGRAMS.lock().unwrap().as_ref().is_some_and(|p| p.contains(id));
        if ours { ix.data.first().copied() } else { None }
    });
    let result = svm.send_transaction(tx);
    if let Err(e) = &result {
        // Kept for `last_failure`; with RATTLE_LOGS set, printed too (the
        // test runner shows them only for a test that fails).
        let text = format!("{:?}\n{}", e.err, e.meta.logs.join("\n"));
        if std::env::var("RATTLE_LOGS").is_ok() {
            eprintln!("failed transaction: {text}");
        }
        LAST_FAILURE.with(|f| *f.borrow_mut() = text);
    }
    if let (Ok(meta), Some(tag), Ok(out)) = (&result, first, std::env::var("RATTLE_BENCH_OUT")) {
        let line = format!("{tag} {}\n", meta.compute_units_consumed);
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&out).expect("open RATTLE_BENCH_OUT");
        f.write_all(line.as_bytes()).expect("write RATTLE_BENCH_OUT");
    }
    result
}

thread_local! {
    static MADE: Cell<u64> = const { Cell::new(0) };
    static LAST_FAILURE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The error and the logs of this test's last failed transaction. A
/// failure with no error code of the program's (the runtime refusing an
/// unbalanced instruction, a system account left below rent, a call to
/// another program that failed) says why only in its logs: print this
/// when a test fails on one.
pub fn last_failure() -> String {
    LAST_FAILURE.with(|f| f.borrow().clone())
}

/// Starts this test's keys again from a point that depends only on
/// `seed`. A test that runs many cases (the differential test) calls it
/// at the start of each, so that a case's keys, and so everything the
/// case does, are the same whether it runs alone (`DIFF_SEED=<seed>`) or
/// after other cases; without it, a failure found among many cases may
/// not happen when its seed is replayed.
pub fn restart_keys(seed: u64) {
    MADE.with(|m| m.set(seed.wrapping_mul(1 << 20)));
}

/// 32 bytes that depend only on the test (its thread's name) and how many
/// keys it has made so far.
fn next_bytes() -> [u8; 32] {
    let n = MADE.with(|m| {
        let n = m.get();
        m.set(n + 1);
        n
    });
    let name = std::thread::current().name().unwrap_or("main").to_string();
    // FNV-1a over the name and the count, then splitmix64 for 32 bytes.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes().chain(n.to_le_bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let mut out = [0u8; 32];
    for chunk in out.chunks_mut(8) {
        h = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = h;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        chunk.copy_from_slice(&(z ^ (z >> 31)).to_le_bytes());
    }
    out
}

/// A keypair, the same on every run of this test.
pub fn keypair() -> Keypair {
    Keypair::new_from_array(next_bytes())
}

/// An address no one holds the key of, the same on every run of this test.
pub fn address() -> Address {
    Address::new_from_array(next_bytes())
}

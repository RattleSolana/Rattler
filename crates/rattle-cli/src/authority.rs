//! `rattle authority`: who can upgrade a deployed program, and handing that
//! power on or giving it up.
//!
//! ```text
//!   rattle authority show [<program-id>] --cluster <c>
//!   rattle authority transfer [<program-id>] --to <address> --cluster <c> --keypair <authority.json>
//!   rattle authority make-immutable [<program-id>] --cluster <c> --keypair <authority.json>
//! ```
//!
//! A program deployed with the upgradeable loader (as `rattle deploy`
//! does) has an upgrade authority: one key that can replace its code at
//! any time. Before real users trust a program with funds, that key should
//! be behind a multisig and a timelock, or gone (docs/going-to-mainnet.md).
//! `transfer` and `make-immutable` can't be undone by whoever runs them, so
//! they check everything they can first and ask for the program's address
//! typed back (or `--confirm <program-id>` when not at a terminal).

use crate::deploy::{cluster_url, loader_id, read_keypair};
use crate::{style, Opts};
use solana_address::Address;
use solana_commitment_config::CommitmentConfig;
use solana_keypair::Keypair;
use solana_loader_v3_interface::instruction as loader;
use solana_message::Message;
use solana_rpc_client::rpc_client::RpcClient;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::str::FromStr;

/// What the loader's accounts say about a program.
#[derive(Debug, PartialEq)]
pub struct Program {
    pub data_address: Address,
    /// None: immutable.
    pub authority: Option<Address>,
    pub slot: u64,
    pub code_len: usize,
}

/// The loader's program account: tag 2 (u32), then its data account's address.
pub fn parse_program(data: &[u8]) -> Result<Address, String> {
    match data {
        [2, 0, 0, 0, rest @ ..] if rest.len() >= 32 => Ok(Address::new_from_array(rest[..32].try_into().unwrap())),
        _ => Err("isn't a program of the upgradeable loader".into()),
    }
}

/// The program's data account: tag 3 (u32), the slot it was last deployed
/// at (u64), the authority as an option (a byte, then 32 bytes if 1), then
/// the code from byte 45.
pub fn parse_program_data(data: &[u8]) -> Result<(u64, Option<Address>, usize), String> {
    const HEADER: usize = 45;
    if data.len() < HEADER || data[..4] != [3, 0, 0, 0] {
        return Err("its data account isn't the loader's program data".into());
    }
    let slot = u64::from_le_bytes(data[4..12].try_into().unwrap());
    let authority = match data[12] {
        0 => None,
        1 => Some(Address::new_from_array(data[13..45].try_into().unwrap())),
        _ => return Err("its data account's authority is neither set nor unset".into()),
    };
    Ok((slot, authority, data.len() - HEADER))
}

fn read(rpc: &RpcClient, id: &Address) -> Result<Program, String> {
    let account = rpc.get_account(id).map_err(|e| format!("no program at {id} on this cluster ({e})"))?;
    if account.owner != loader_id() {
        return Err(format!("{id} isn't a program of the upgradeable loader (its owner is {}): it has no upgrade authority to change", account.owner));
    }
    let data_address = parse_program(&account.data).map_err(|e| format!("{id} {e}"))?;
    let data = rpc.get_account(&data_address).map_err(|e| format!("can't read {id}'s program data {data_address}: {e}"))?;
    let (slot, authority, code_len) = parse_program_data(&data.data).map_err(|e| format!("{id}: {e}"))?;
    Ok(Program { data_address, authority, slot, code_len })
}

/// Words for an authority's address: a wallet's key, or a program address
/// (a multisig's vault, say), and whether any account is there.
fn describe(rpc: &RpcClient, a: &Address) -> String {
    let kind = if a.is_on_curve() { "a wallet's key: whoever holds its private key can upgrade" } else { "a program address: only the program that owns it can sign" };
    match rpc.get_account(a) {
        Ok(acc) => format!("{kind}; an account owned by {}", acc.owner),
        Err(_) => format!("{kind}; no account at it on this cluster"),
    }
}

/// The program id: given, or the project's.
fn program_id(o: &Opts) -> Result<Address, String> {
    match o.positional.first() {
        Some(s) => Address::from_str(s).map_err(|_| format!("`{s}` isn't an address")),
        None => {
            let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
            let project = crate::project::Project::find(&cwd).map_err(|_| "give the program's id, or run this inside its project".to_string())?;
            Ok(read_keypair(&project.keypair_path())?.pubkey())
        }
    }
}

/// Asks for the program's address typed back, or checks `--confirm`.
pub fn confirmed(id: &Address, given: Option<&str>, interactive: bool, input: &mut dyn BufRead) -> Result<(), String> {
    let want = id.to_string();
    if let Some(g) = given {
        return if g == want { Ok(()) } else { Err(format!("--confirm {g} isn't the program's address, {want}: nothing was sent")) };
    }
    if !interactive {
        return Err(format!("not at a terminal: pass --confirm {want} to say you mean it"));
    }
    eprint!("Type the program's address to go ahead: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    if line.trim() == want { Ok(()) } else { Err("that isn't the program's address: nothing was sent".into()) }
}

fn send(rpc: &RpcClient, ix: solana_instruction::Instruction, signers: &[&Keypair]) -> Result<String, String> {
    let blockhash = rpc.get_latest_blockhash().map_err(|e| format!("can't reach the cluster: {e}"))?;
    let tx = Transaction::new(signers, Message::new(&[ix], Some(&signers[0].pubkey())), blockhash);
    rpc.send_and_confirm_transaction(&tx).map(|s| s.to_string()).map_err(|e| format!("transaction failed: {e}"))
}

/// Shows `p`, as `show` prints it.
fn print(rpc: &RpcClient, id: &Address, p: &Program) {
    println!("program            {id}");
    println!("program data       {}", p.data_address);
    match &p.authority {
        Some(a) => {
            println!("upgrade authority  {a}");
            println!("                   ({})", describe(rpc, a));
        }
        None => println!("upgrade authority  {}", style::ok("none: the program is immutable")),
    }
    println!("last deployed      slot {}", p.slot);
    println!("room for code      {} bytes", p.code_len);
}

pub fn run(args: &[String]) -> Result<(), String> {
    let usage = "`rattle authority` needs show, transfer or make-immutable: `rattle authority show [<program-id>] --cluster devnet`";
    let (sub, rest) = args.split_first().ok_or(usage)?;
    if !["show", "transfer", "make-immutable"].contains(&sub.as_str()) {
        return Err(format!("unknown `rattle authority {sub}`: use show, transfer or make-immutable"));
    }
    let o = Opts::parse(rest, &["cluster", "keypair", "to", "new-authority-keypair", "confirm"], &["i-know-this-is-mainnet"])?;
    let cluster = o.get("cluster").ok_or("`rattle authority` needs --cluster (devnet, testnet, localnet or a URL)")?;
    let mainnet_ok = o.has("i-know-this-is-mainnet");
    // Reading is harmless anywhere; changing needs the mainnet flag there.
    let url = cluster_url(cluster, mainnet_ok || sub == "show")?;
    let on_mainnet = url.contains("mainnet");
    let id = program_id(&o)?;
    let rpc = RpcClient::new_with_commitment(url, CommitmentConfig::confirmed());
    let p = read(&rpc, &id)?;
    if sub == "show" {
        print(&rpc, &id, &p);
        return Ok(());
    }
    let current = p.authority.ok_or(format!("{id} is immutable already: nobody can change it, or its authority"))?;
    let key_path = o.get("keypair").ok_or("needs --keypair <file>: the program's current upgrade authority, which signs and pays")?;
    let key = read_keypair(Path::new(key_path))?;
    if key.pubkey() != current {
        return Err(format!("{key_path} is {}, but {id}'s upgrade authority is {current}: only it can do this", key.pubkey()));
    }
    let interactive = std::io::stdin().is_terminal();
    let mut stdin = std::io::stdin().lock();
    let where_ = if on_mainnet { style::bad("MAINNET") } else { cluster.to_string() };

    if sub == "make-immutable" {
        eprintln!("{}", style::error("This can't be undone."));
        eprintln!("On {where_}, {id} becomes immutable: nobody, you included, can ever upgrade");
        eprintln!("it again. A bug found later can't be fixed in place; users would have to");
        eprintln!("move to a new program. Its program data's rent stays locked in it for good.");
        eprintln!("Its current upgrade authority, {current}, loses that power.");
        confirmed(&id, o.get("confirm"), interactive, &mut stdin)?;
        let sig = send(&rpc, loader::set_upgrade_authority(&id, &current, None), &[&key])?;
        let after = read(&rpc, &id)?;
        if after.authority.is_some() {
            return Err(format!("the transaction {sig} went through, but {id} still has an authority: check it with `rattle authority show`"));
        }
        println!("{id} is immutable now");
        println!("transaction {sig}");
        return Ok(());
    }

    let to = o.get("to").ok_or("`rattle authority transfer` needs --to <address>: the new upgrade authority")?;
    let to = Address::from_str(to).map_err(|_| format!("--to `{to}` isn't an address"))?;
    if to == current {
        return Err(format!("{to} is the upgrade authority already"));
    }
    if to == Address::default() || to == id || to == p.data_address || to == loader_id() {
        return Err(format!("{to} can never sign for the program: that would make it immutable by accident (use make-immutable if you mean that)"));
    }
    let new_key = match o.get("new-authority-keypair") {
        Some(path) => {
            let k = read_keypair(Path::new(path))?;
            if k.pubkey() != to {
                return Err(format!("{path} is {}, not --to {to}", k.pubkey()));
            }
            Some(k)
        }
        None => None,
    };
    eprintln!("{}", style::error("This hands over the power to upgrade the program."));
    eprintln!("On {where_}, {id}'s upgrade authority goes");
    eprintln!("  from {current}");
    eprintln!("  to   {to}");
    eprintln!("       ({})", describe(&rpc, &to));
    eprintln!("You can't take it back: only the new authority can change it again.");
    if new_key.is_none() {
        eprintln!("{}", style::warn("The new authority doesn't sign this, so nothing proves it can sign later:"));
        eprintln!("{}", style::warn("a mistyped address, or one nobody controls, makes the program immutable."));
        eprintln!("Pass --new-authority-keypair <file> to have it sign, when it's a key you hold;");
        eprintln!("for a multisig's vault, check the address in the multisig's own app.");
    }
    confirmed(&id, o.get("confirm"), interactive, &mut stdin)?;
    let sig = match &new_key {
        Some(k) => send(&rpc, loader::set_upgrade_authority_checked(&id, &current, &to), &[&key, k])?,
        None => send(&rpc, loader::set_upgrade_authority(&id, &current, Some(&to)), &[&key])?,
    };
    let after = read(&rpc, &id)?;
    if after.authority != Some(to) {
        return Err(format!("the transaction {sig} went through, but the authority reads {:?}: check it with `rattle authority show`", after.authority));
    }
    println!("{id}'s upgrade authority is {to} now");
    println!("transaction {sig}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_loaders_accounts() {
        let data_address = Address::new_from_array([7; 32]);
        let mut program = vec![2, 0, 0, 0];
        program.extend_from_slice(data_address.as_ref());
        assert_eq!(parse_program(&program).unwrap(), data_address);
        assert!(parse_program(&[3, 0, 0, 0]).is_err());

        let authority = Address::new_from_array([9; 32]);
        let mut data = vec![3, 0, 0, 0];
        data.extend_from_slice(&42u64.to_le_bytes());
        data.push(1);
        data.extend_from_slice(authority.as_ref());
        data.extend_from_slice(&[0; 100]);
        assert_eq!(parse_program_data(&data).unwrap(), (42, Some(authority), 100));
        data[12] = 0;
        assert_eq!(parse_program_data(&data).unwrap(), (42, None, 100));
        data[12] = 2;
        assert!(parse_program_data(&data).is_err());
        assert!(parse_program_data(&data[..44]).is_err());
    }

    #[test]
    fn confirms_only_the_programs_address() {
        let id = Address::new_from_array([5; 32]);
        let typed = |s: &str, interactive| confirmed(&id, None, interactive, &mut std::io::Cursor::new(s.to_string()));
        assert!(typed(&format!("{id}\n"), true).is_ok());
        assert!(typed("yes\n", true).is_err());
        assert!(typed("", true).is_err());
        assert!(typed(&format!("{id}\n"), false).unwrap_err().contains("--confirm"));
        let flag = |g: &str| confirmed(&id, Some(g), false, &mut std::io::Cursor::new(String::new()));
        assert!(flag(&id.to_string()).is_ok());
        assert!(flag("11111111111111111111111111111111").is_err());
    }
}

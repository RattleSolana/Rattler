//! `rattle verify <program-id>`: is the program on the cluster exactly the
//! one this source builds?
//!
//! An upgradeable program's bytes live in its data account: a 45-byte
//! header (the state tag, the slot it was last deployed in, and the
//! upgrade authority), then the program, then zeros up to the account's
//! size. Verification rebuilds the project and compares byte for byte.

use crate::Opts;
use solana_address::Address;
use solana_commitment_config::CommitmentConfig;
use solana_rpc_client::rpc_client::RpcClient;
use std::str::FromStr;

/// The header before the program in its data account.
const HEADER: usize = 45;

pub struct Verdict {
    pub same: bool,
    pub why: String,
}

/// Compares a program data account's contents with a built program.
pub fn compare(data: &[u8], built: &[u8]) -> Verdict {
    if data.len() < HEADER || u32::from_le_bytes(data[0..4].try_into().unwrap()) != 3 {
        return Verdict { same: false, why: "that account isn't an upgradeable program's data".into() };
    }
    let deployed = &data[HEADER..];
    if deployed.len() < built.len() {
        return Verdict { same: false, why: format!("the deployed program has room for {} bytes; the build is {}", deployed.len(), built.len()) };
    }
    if let Some(i) = (0..built.len()).find(|&i| deployed[i] != built[i]) {
        return Verdict { same: false, why: format!("they differ first at byte {i} of {}", built.len()) };
    }
    if let Some(i) = deployed[built.len()..].iter().position(|&b| b != 0) {
        return Verdict { same: false, why: format!("the deployed program is longer: non-zero byte {} after the build's end", built.len() + i) };
    }
    let authority = if data[12] == 1 { Address::try_from(&data[13..45]).map(|a| a.to_string()).unwrap_or_default() } else { "none: it can't be changed".into() };
    Verdict { same: true, why: format!("all {} bytes match; upgrade authority: {authority}", built.len()) }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["cluster", "so"], &["strict", "require-proofs"])?;
    if (o.has("strict") || o.has("require-proofs")) && o.get("so").is_some() {
        return Err("this policy needs a source build. Omit --so to compile the project".into());
    }
    let id = o.positional.first().ok_or("`rattle verify` needs the program id")?;
    let id = Address::from_str(id).map_err(|_| format!("`{id}` isn't a Solana address"))?;
    let url = crate::deploy::cluster_url(o.get("cluster").ok_or("`rattle verify` needs --cluster")?, true)?;
    let built = match o.get("so") {
        Some(path) => std::fs::read(path).map_err(|e| format!("can't read {path}: {e}"))?,
        None => {
            let project = crate::compile::build(&o, true)?;
            std::fs::read(project.so_path()).map_err(|e| e.to_string())?
        }
    };
    let rpc = RpcClient::new_with_commitment(url, CommitmentConfig::confirmed());
    let program = rpc.get_account(&id).map_err(|e| format!("can't read {id}: {e}"))?;
    if program.owner != crate::deploy::loader_id() || program.data.len() < 36 {
        return Err(format!("{id} isn't a program of the upgradeable loader"));
    }
    let data_address = Address::try_from(&program.data[4..36]).map_err(|_| "a malformed program account")?;
    let data = rpc.get_account(&data_address).map_err(|e| format!("can't read the program's data account: {e}"))?.data;
    let v = compare(&data, &built);
    if v.same {
        println!("✓ match: {}", v.why);
        Ok(())
    } else {
        Err(format!("✕ mismatch: {}", v.why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(program: &[u8], room: usize, authority: Option<[u8; 32]>) -> Vec<u8> {
        let mut d = vec![3, 0, 0, 0];
        d.extend_from_slice(&42u64.to_le_bytes());
        match authority {
            Some(a) => {
                d.push(1);
                d.extend_from_slice(&a);
            }
            None => d.extend_from_slice(&[0; 33]),
        }
        d.extend_from_slice(program);
        d.resize(HEADER + room, 0);
        d
    }

    #[test]
    fn compares_byte_for_byte() {
        let p = [7u8, 1, 2, 3, 4];
        assert!(compare(&account(&p, 5, Some([9; 32])), &p).same);
        assert!(compare(&account(&p, 64, None), &p).why.contains("can't be changed"));
        assert!(compare(&account(&p, 64, None), &[7, 1, 2, 3, 5]).why.contains("differ first at byte 4"));
        assert!(compare(&account(&p, 64, None), &[7, 1, 2]).why.contains("longer"));
        assert!(compare(&account(&p, 5, None), &[7, 1, 2, 3, 4, 5]).why.contains("room for 5"));
        assert!(!compare(&[0; 10], &p).same);
    }
}

//! `rattle deploy`: puts the program on a cluster with the upgradeable
//! loader (loader-v3). It writes the program into a buffer account in
//! chunks, then deploys it, or upgrades it when the program exists (growing
//! its data account first if the new program is bigger). The cluster checks
//! the program; nothing here parses it, so sBPF v3 programs that older
//! tools can't read deploy fine.

use crate::Opts;
use solana_address::Address;
use solana_commitment_config::CommitmentConfig;
use solana_instruction::Instruction;
use solana_keypair::Keypair;
use solana_loader_v3_interface::{instruction as loader, state::UpgradeableLoaderState};
use solana_message::Message;
use solana_rpc_client::rpc_client::RpcClient;
use solana_signer::Signer;
use solana_transaction::Transaction;
use std::path::Path;

/// The upgradeable loader's program id.
pub fn loader_id() -> Address {
    use std::str::FromStr;
    Address::from_str("BPFLoaderUpgradeab1e11111111111111111111111").unwrap()
}

pub fn read_keypair(path: &Path) -> Result<Keypair, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("can't read keypair {}: {e}", path.display()))?;
    let bytes: Result<Vec<u8>, _> = text.trim().trim_start_matches('[').trim_end_matches(']').split(',').map(|n| n.trim().parse::<u8>()).collect();
    let bytes = bytes.map_err(|_| format!("{} isn't a keypair file (a JSON array of 64 bytes)", path.display()))?;
    Keypair::try_from(&bytes[..]).map_err(|_| format!("{} isn't a keypair file (a JSON array of 64 bytes)", path.display()))
}

/// A cluster's RPC URL, from a name or a URL. Mainnet only with `allow`.
pub fn cluster_url(cluster: &str, mainnet_ok: bool) -> Result<String, String> {
    let url = match cluster {
        "devnet" => "https://api.devnet.solana.com",
        "testnet" => "https://api.testnet.solana.com",
        "localnet" | "localhost" => "http://127.0.0.1:8899",
        "mainnet" | "mainnet-beta" => "https://api.mainnet-beta.solana.com",
        u if u.starts_with("http://") || u.starts_with("https://") => u,
        other => return Err(format!("unknown cluster `{other}`: use devnet, testnet, localnet or a URL")),
    };
    if url.contains("mainnet") && !mainnet_ok {
        return Err("refusing mainnet: there, it spends real SOL and changes a program real users and funds depend on; pass --i-know-this-is-mainnet if you mean it".into());
    }
    Ok(url.to_string())
}

fn send(rpc: &RpcClient, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) -> Result<String, String> {
    let blockhash = rpc.get_latest_blockhash().map_err(|e| format!("can't reach the cluster: {e}"))?;
    let tx = Transaction::new(signers, Message::new(ixs, Some(&payer.pubkey())), blockhash);
    rpc.send_and_confirm_transaction(&tx).map(|s| s.to_string()).map_err(|e| format!("transaction failed: {e}"))
}

/// `rattle deploy`: deploys, or upgrades the program if it exists.
pub fn run(args: &[String]) -> Result<(), String> {
    deploy(args, false)
}

/// `rattle upgrade`: like deploy, but only for a program already deployed,
/// so a mistyped cluster or keypair can't create a new program by accident.
pub fn upgrade(args: &[String]) -> Result<(), String> {
    deploy(args, true)
}

fn deploy(args: &[String], upgrade_only: bool) -> Result<(), String> {
    let command = if upgrade_only { "upgrade" } else { "deploy" };
    let o = Opts::parse(args, &["cluster", "keypair", "program-keypair"], &["i-know-this-is-mainnet", "strict", "require-proofs"])?;
    let cluster = o.get("cluster").ok_or(format!("`rattle {command}` needs --cluster (devnet, testnet, localnet or a URL)"))?;
    let url = cluster_url(cluster, o.has("i-know-this-is-mainnet"))?;
    let payer_path = o.get("keypair").ok_or(format!("`rattle {command}` needs --keypair <payer.json>, the account that pays"))?;
    let payer = read_keypair(Path::new(payer_path))?;
    let project = crate::compile::build(&o, true)?;
    let program_kp = match o.get("program-keypair") {
        Some(p) => read_keypair(Path::new(p))?,
        None => read_keypair(&project.keypair_path())?,
    };
    let program = std::fs::read(project.so_path()).map_err(|e| e.to_string())?;
    let rpc = RpcClient::new_with_commitment(url, CommitmentConfig::confirmed());
    let id = program_kp.pubkey();
    let exists = rpc.get_account(&id).is_ok();
    if upgrade_only && !exists {
        return Err(format!("{id} isn't deployed on {cluster}; `rattle deploy` deploys it the first time"));
    }

    // Write the program into a fresh buffer.
    let buffer = Keypair::new();
    let buffer_len = UpgradeableLoaderState::size_of_buffer(program.len());
    let rent = rpc.get_minimum_balance_for_rent_exemption(buffer_len).map_err(|e| format!("can't reach the cluster: {e}"))?;
    let ixs = loader::create_buffer(&payer.pubkey(), &buffer.pubkey(), &payer.pubkey(), rent, program.len()).map_err(|e| e.to_string())?;
    send(&rpc, &ixs, &payer, &[&payer, &buffer])?;
    eprintln!("buffer {} created", buffer.pubkey());
    const CHUNK: usize = 900;
    for (i, chunk) in program.chunks(CHUNK).enumerate() {
        let ix = loader::write(&buffer.pubkey(), &payer.pubkey(), (i * CHUNK) as u32, chunk.to_vec());
        send(&rpc, &[ix], &payer, &[&payer])?;
    }
    eprintln!("{} bytes written", program.len());

    let sig = if exists {
        // An upgrade; grow the program's data account first if needed.
        let data_address = Address::find_program_address(&[id.as_ref()], &loader_id()).0;
        let have = rpc.get_account(&data_address).map_err(|e| format!("can't read the program's data account: {e}"))?.data.len();
        let need = UpgradeableLoaderState::size_of_programdata(program.len());
        if need > have {
            let ix = loader::extend_program(&id, Some(&payer.pubkey()), (need - have) as u32);
            send(&rpc, &[ix], &payer, &[&payer])?;
            eprintln!("program data grown by {} bytes", need - have);
        }
        let ix = loader::upgrade(&id, &buffer.pubkey(), &payer.pubkey(), &payer.pubkey());
        send(&rpc, &[ix], &payer, &[&payer])?
    } else {
        let lamports = rpc
            .get_minimum_balance_for_rent_exemption(UpgradeableLoaderState::size_of_program())
            .map_err(|e| format!("can't reach the cluster: {e}"))?;
        #[allow(deprecated)]
        let ixs = loader::deploy_with_max_program_len(&payer.pubkey(), &id, &buffer.pubkey(), &payer.pubkey(), lamports, program.len())
            .map_err(|e| e.to_string())?;
        send(&rpc, &ixs, &payer, &[&payer, &program_kp])?
    };
    println!("{} {id}", if exists { "upgraded" } else { "deployed" });
    println!("transaction {sig}");
    println!("check it: rattle verify {id} --cluster {cluster}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mainnet_needs_the_flag() {
        assert!(cluster_url("mainnet", false).unwrap_err().contains("--i-know-this-is-mainnet"));
        assert!(cluster_url("https://api.mainnet-beta.solana.com", false).is_err());
        assert!(cluster_url("mainnet", true).is_ok());
        assert_eq!(cluster_url("devnet", false).unwrap(), "https://api.devnet.solana.com");
        assert!(cluster_url("devnot", false).unwrap_err().contains("unknown cluster"));
    }
}

//! `rattle`: the command-line tool for writing Solana programs in Rattle.
//!
//! The compiler (rattle-svm) turns one program into an sBPF binary; this
//! tool is the workflow around it: projects, the standard library, tests,
//! deploys, byte-for-byte verification and client generation.

mod client;
mod compile;
mod deploy;
mod new;
mod project;
mod verify;

use std::process::ExitCode;

const HELP: &str = "\
rattle: write Solana programs in Rattle

USAGE:
    rattle <COMMAND> [OPTIONS]

COMMANDS:
    new <name> [--template counter|token|amm]
                    Create a project: Rattle.toml, src/lib.rt, tests, an IDL
    build           Compile the project to target/deploy/<name>.so (and copy
                    its IDL to target/idl/<name>.json)
    test            Build, then run the project's tests in Solana's VM
    deploy --cluster <devnet|testnet|localnet|URL> --keypair <payer.json>
           [--program-keypair <file>]
                    Deploy, or upgrade if the program exists. Mainnet needs
                    --i-know-this-is-mainnet
    verify <program-id> --cluster <devnet|testnet|localnet|URL> [--so <file>]
                    Download the deployed program and compare it byte for
                    byte with the project built from source (or a .so file)
    client [--idl <file>] [--out <file>]
                    Generate a TypeScript client from the IDL
    help            Show this

Run commands inside a project (a folder with Rattle.toml, or below one).
Docs: https://github.com/RattleSolana/Rattler/tree/main/docs
";

fn main() -> ExitCode {
    // The compiler recurses over the syntax tree: give it the stack the
    // rattle-svm command gives it.
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(run)
        .expect("start")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("rattle {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("new") => new::run(&args[1..]),
        Some("build") => compile::run(&args[1..]).map(|_| ()),
        Some("test") => compile::test(&args[1..]),
        Some("deploy") => deploy::run(&args[1..]),
        Some("verify") => verify::run(&args[1..]),
        Some("client") => client::run(&args[1..]),
        Some(other) => Err(format!("unknown command `{other}`; `rattle help` lists them")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rattle: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Options after a command: `--flag value` pairs, `--switch`es and
/// positional arguments.
pub struct Opts {
    pub positional: Vec<String>,
    pairs: Vec<(String, String)>,
    switches: Vec<String>,
}

impl Opts {
    /// Parses `args`; `with_value` names the flags that take a value, and
    /// `switches` the ones that don't. Anything else is an error.
    pub fn parse(args: &[String], with_value: &[&str], switches: &[&str]) -> Result<Opts, String> {
        let mut o = Opts { positional: vec![], pairs: vec![], switches: vec![] };
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if let Some(flag) = a.strip_prefix("--") {
                if with_value.contains(&flag) {
                    let v = args.get(i + 1).ok_or(format!("`--{flag}` needs a value"))?;
                    o.pairs.push((flag.to_string(), v.clone()));
                    i += 2;
                    continue;
                }
                if switches.contains(&flag) {
                    o.switches.push(flag.to_string());
                    i += 1;
                    continue;
                }
                return Err(format!("unknown option `{a}`; `rattle help` lists the options"));
            }
            o.positional.push(a.clone());
            i += 1;
        }
        Ok(o)
    }

    pub fn get(&self, flag: &str) -> Option<&str> {
        self.pairs.iter().find(|p| p.0 == flag).map(|p| p.1.as_str())
    }

    pub fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }
}

//! `rattle`: the command-line tool for writing Solana programs in Rattle.
//!
//! The compiler (rattlec) turns one program into an sBPF binary; this
//! tool is the workflow around it: projects, the standard library, tests,
//! deploys, byte-for-byte verification and client generation.

mod authority;
mod lsp;
mod bench;
mod client;
mod compile;
mod deploy;
mod new;
mod project;
mod style;
mod tools;
mod verify;

use std::process::ExitCode;

const HELP: &str = "\
rattle: write Solana programs in Rattle

USAGE:
    rattle <COMMAND> [OPTIONS]

COMMANDS:
    new <name> [--template counter|blank|fees|token|amm|escrow|vault|staking|multisig]
                    Create a project: Rattle.toml, src/lib.rt, tests, an IDL
    build [--strict|--require-proofs] [--quiet]
                    Compile the project to target/deploy/<name>.so (and copy
                    its IDL to target/idl/<name>.json)
    prove [--function module::name] [--emit-smt2 Proof.smt2]
                    Check pure contracts with Z3 and show failing inputs.
                    No deployment, keypair or cluster access.
    test [--ts]     Build, then run the project's tests in Solana's VM: the
                    Rust tests, or with --ts the TypeScript ones in tests/ts
    bench [--json] [--save <file>] [--baseline <file>] [--max-regression <pct>]
                    Compute units per instruction, from the tests' calls, and
                    the program's size; fails on growth past the baseline
    deploy --cluster <devnet|testnet|localnet|URL> --keypair <payer.json>
           [--program-keypair <file>]
                    Deploy, or upgrade if the program exists. Mainnet needs
                    --i-know-this-is-mainnet
    upgrade --cluster <...> --keypair <payer.json>
                    Like deploy, but only for a program already deployed
    verify <program-id> --cluster <devnet|testnet|localnet|URL> [--so <file>]
                    Download the deployed program and compare it byte for
                    byte with the project built from source (or a .so file)
    authority show [<program-id>] --cluster <...>
                    Who can upgrade the program: a wallet, a program address
                    (a multisig's vault) or nobody
    authority transfer [<program-id>] --to <address> --cluster <...>
              --keypair <authority.json> [--new-authority-keypair <file>]
    authority make-immutable [<program-id>] --cluster <...> --keypair <...>
                    Hand the upgrade authority on, or give it up for good;
                    each asks for the program's address typed back (or
                    --confirm <program-id>). Mainnet needs
                    --i-know-this-is-mainnet
    client [--idl <file>] [--out <file>]
                    Generate a TypeScript client from the IDL
    idl [--format rattle|anchor] [--out <file>]
                    Build, then print the program's IDL (or write it);
                    --format anchor: Anchor's IDL format (spec 0.1.0), for
                    Codama and Anchor's client generators
    fmt [--check] [<file.rt>..]
                    Format the project's .rt files (or these) in place;
                    --check lists the unformatted ones and fails;
                    --stdin formats standard input to standard output
    lsp             The language server, on standard input and output, for
                    editors: diagnostics, hover, go to definition
    keys            Show the program's id
    clean [--all]   Remove build output (keeps the program keypair);
                    --all also removes the tests' build folder
    doctor          Check the tools rattle uses
    help            Show this

Use --strict with build, test, bench, idl, client, deploy, upgrade or verify
to fail on warnings, including unchecked proof annotations. Most templates
set warnings = \"deny\" in [program]. Strict mode requires a source build.
Use --require-proofs or warnings = \"prove\" to check all annotated functions
with Z3 before emitting a program. An empty scope or any other warning fails.
The proof covers the source model. Keep executable guards and VM tests.

Run commands inside a project (a folder with Rattle.toml, or below one).
Docs: https://github.com/RattleSolana/Rattler/tree/main/docs
";

fn main() -> ExitCode {
    // `rattle idl | head` should end quietly when the reader goes away, as
    // other command-line tools do, rather than panic on the broken pipe:
    // Rust ignores SIGPIPE, so restore its default.
    #[cfg(unix)]
    {
        extern "C" {
            fn signal(signum: i32, handler: usize) -> usize;
        }
        const SIGPIPE: i32 = 13;
        const SIG_DFL: usize = 0;
        // SAFETY: sets one signal's disposition to its default, before any
        // other thread starts.
        unsafe {
            signal(SIGPIPE, SIG_DFL);
        }
    }
    // The compiler recurses over the syntax tree: give it the stack the
    // rattlec command gives it.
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
        Some("bench") => bench::run(&args[1..]),
        Some("deploy") => deploy::run(&args[1..]),
        Some("prove") => tools::prove(&args[1..]),
        Some("verify") => verify::run(&args[1..]),
        Some("authority") => authority::run(&args[1..]),
        Some("client") => client::run(&args[1..]),
        Some("upgrade") => deploy::upgrade(&args[1..]),
        Some("idl") => tools::idl(&args[1..]),
        Some("fmt") => tools::fmt(&args[1..]),
        Some("lsp") => lsp::run(&args[1..]),
        Some("keys") => tools::keys(&args[1..]),
        Some("clean") => tools::clean(&args[1..]),
        Some("doctor") => tools::doctor(&args[1..]),
        Some(other) => Err(match closest(other) {
            Some(c) => format!("unknown command `{other}`; did you mean `rattle {c}`?"),
            None => format!("unknown command `{other}`; `rattle help` lists them"),
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{} {e}", style::error("rattle:"));
            ExitCode::FAILURE
        }
    }
}

const COMMANDS: [&str; 17] = ["new", "build", "prove", "test", "bench", "deploy", "upgrade", "verify", "authority", "client", "idl", "fmt", "lsp", "keys", "clean", "doctor", "help"];

/// The command closest to a mistyped one, if it's close enough to be a typo.
fn closest(typed: &str) -> Option<&'static str> {
    // Edit distance, counting a swap of two neighbouring letters as one.
    let dist = |a: &str, b: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        for (i, row) in d.iter_mut().enumerate() {
            row[0] = i;
        }
        for j in 0..=b.len() {
            d[0][j] = j;
        }
        for i in 1..=a.len() {
            for j in 1..=b.len() {
                d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
                }
            }
        }
        d[a.len()][b.len()]
    };
    COMMANDS.iter().map(|c| (dist(typed, c), *c)).filter(|(d, c)| *d <= (c.len() / 3).max(1)).min().map(|(_, c)| c)
}

#[cfg(test)]
mod tests {
    #[test]
    fn suggests_commands() {
        assert_eq!(super::closest("biuld"), Some("build"));
        assert_eq!(super::closest("depoly"), Some("deploy"));
        assert_eq!(super::closest("tset"), Some("test"));
        assert_eq!(super::closest("frobnicate"), None);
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
                    let v = args.get(i + 1).filter(|v| !v.is_empty() && !v.starts_with("--"))
                        .ok_or_else(|| format!("`--{flag}` needs a value"))?;
                    o.pairs.push((flag.to_string(), v.clone()));
                    i += 2;
                    continue;
                }
                if switches.contains(&flag) {
                    if matches!(flag, "strict" | "require-proofs") && (o.has("strict") || o.has("require-proofs")) {
                        return Err("choose just one build policy, --strict or --require-proofs".into());
                    }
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

//! `rattle new <name> [--template <template>]` creates a project from a
//! template. Templates live in templates/ and are built into the tool;
//! `{{name}}` and `{{template}}` in them become the project's name and the
//! template's.

use crate::project::check_name;
use crate::Opts;
use std::path::Path;

/// Files every project gets: (path in the project, contents).
const COMMON: &[(&str, &str)] = &[
    ("Rattle.toml", include_str!("../../../templates/common/Rattle.toml")),
    ("README.md", include_str!("../../../templates/common/README.md")),
    (".gitignore", include_str!("../../../templates/common/gitignore")),
    ("tests/Cargo.toml", include_str!("../../../templates/common/tests-Cargo.toml")),
    ("tests/Cargo.lock", include_str!("../../../templates/common/tests-Cargo.lock")),
    ("tests/rust-toolchain.toml", include_str!("../../../templates/common/tests-rust-toolchain.toml")),
    ("tests/src/lib.rs", include_str!("../../../templates/common/tests-lib.rs")),
    (".github/workflows/ci.yml", include_str!("../../../templates/common/ci.yml")),
    ("tests/ts/package.json", include_str!("../../../templates/common/ts-package.json")),
    ("tests/ts/package-lock.json", include_str!("../../../templates/common/ts-package-lock.json")),
    ("tests/ts/harness.ts", include_str!("../../../templates/common/ts-harness.ts")),
];

/// Each template's own files.
pub const TEMPLATES: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "blank",
        "a program to build from requirements: spec.md, a reference model (model/), differential and attack tests, REVIEW.md (docs/building-from-requirements.md)",
        &[
            ("spec.md", include_str!("../../../templates/blank/spec.md")),
            ("REVIEW.md", include_str!("../../../templates/blank/REVIEW.md")),
            ("src/lib.rt", include_str!("../../../templates/blank/src/lib.rt")),
            ("model/Cargo.toml", include_str!("../../../templates/blank/model/Cargo.toml")),
            ("model/src/lib.rs", include_str!("../../../templates/blank/model/src/lib.rs")),
            ("tests/Cargo.toml", include_str!("../../../templates/blank/tests/Cargo.toml")),
            ("tests/Cargo.lock", include_str!("../../../templates/blank/tests/Cargo.lock")),
            ("tests/tests/common/mod.rs", include_str!("../../../templates/blank/tests/tests/common/mod.rs")),
            ("tests/tests/program.rs", include_str!("../../../templates/blank/tests/tests/program.rs")),
            ("tests/tests/differential.rs", include_str!("../../../templates/blank/tests/tests/differential.rs")),
            ("tests/tests/attacks.rs", include_str!("../../../templates/blank/tests/tests/attacks.rs")),
            ("tests/ts/program.test.ts", include_str!("../../../templates/blank/tests/ts/program.test.ts")),
            ("bench.json", include_str!("../../../templates/blank/bench.json")),
        ],
    ),
    (
        "counter",
        "a counter only its authority can add to: declared accounts and instructions, and an IDL the compiler writes",
        &[
            // No idl.json: the compiler writes the IDL from the declarations.
            ("src/lib.rt", include_str!("../../../templates/counter/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/counter/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/counter/bench.json")),
            ("tests/ts/counter.test.ts", include_str!("../../../templates/counter/tests/ts/counter.test.ts")),
        ],
    ),
    (
        "fees",
        "a signed fee quote with rounding contracts checked on every build (requires Z3)",
        &[
            ("Rattle.toml", include_str!("../../../templates/fees/Rattle.toml")),
            ("README.md", include_str!("../../../templates/fees/README.md")),
            ("src/lib.rt", include_str!("../../../templates/fees/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/fees/tests/tests/program.rs")),
            ("tests/ts/fees.test.ts", include_str!("../../../templates/fees/tests/ts/fees.test.ts")),
            ("bench.json", include_str!("../../../templates/fees/bench.json")),
        ],
    ),
    (
        "token",
        "an SPL token whose mint authority is the program: program addresses, SPL Token, associated accounts",
        &[
            ("src/lib.rt", include_str!("../../../templates/token/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/token/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/token/bench.json")),
            ("tests/ts/token.test.ts", include_str!("../../../templates/token/tests/ts/token.test.ts")),
        ],
    ),
    (
        "amm",
        "a constant-product pool of two SPL tokens: vaults, signed transfers, rounding in the pool's favour",
        &[
            ("src/lib.rt", include_str!("../../../templates/amm/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/amm/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/amm/bench.json")),
            ("tests/ts/amm.test.ts", include_str!("../../../templates/amm/tests/ts/amm.test.ts")),
        ],
    ),
    (
        "escrow",
        "a token swap between two people: a vault its program address owns, signed transfers and closes, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/escrow/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/escrow/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/escrow/bench.json")),
            ("tests/ts/escrow.test.ts", include_str!("../../../templates/escrow/tests/ts/escrow.test.ts")),
        ],
    ),
    (
        "vault",
        "a SOL vault at a program address that unlocks at a time: the clock sysvar, lamports moved by the program, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/vault/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/vault/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/vault/bench.json")),
            ("tests/ts/vault.test.ts", include_str!("../../../templates/vault/tests/ts/vault.test.ts")),
        ],
    ),
    (
        "staking",
        "staking a mint for rewards per second: a reward-per-token accumulator, u128 maths, a cooldown before unstaking, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/staking/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/staking/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/staking/bench.json")),
            ("tests/ts/staking.test.ts", include_str!("../../../templates/staking/tests/ts/staking.test.ts")),
        ],
    ),
    (
        "multisig",
        "an m-of-n multisig that runs a stored call to another program: accounts after the declared ones, a vault that signs, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/multisig/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/multisig/tests/tests/program.rs")),
            ("bench.json", include_str!("../../../templates/multisig/bench.json")),
            ("tests/ts/multisig.test.ts", include_str!("../../../templates/multisig/tests/ts/multisig.test.ts")),
        ],
    ),
];

/// Writes a new project named `name` from `template` into `dir`.
pub fn create(dir: &Path, name: &str, template: &str) -> Result<(), String> {
    check_name(name)?;
    let files = TEMPLATES
        .iter()
        .find(|t| t.0 == template)
        .ok_or_else(|| format!("no template `{template}`; there are {}", TEMPLATES.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")))?
        .2;
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    let (selector, pin) = match option_env!("RATTLER_REVISION") {
        Some(id) => ("--rev", id),
        None => ("--tag", concat!("v", env!("CARGO_PKG_VERSION"))),
    };
    let proof_setup = if template == "fees" {
        "      - run: sudo apt-get update && sudo apt-get install -y z3\n"
    } else {
        ""
    };
    for (path, text) in COMMON.iter().chain(files.iter()) {
        let out = dir.join(path);
        std::fs::create_dir_all(out.parent().unwrap()).map_err(|e| format!("can't create {}: {e}", out.display()))?;
        let mut text = text.replace("{{name}}", name).replace("{{template}}", template);
        if *path == ".github/workflows/ci.yml" {
            text = text
                .replace("{{selector}}", selector)
                .replace("{{pin}}", pin)
                .replace("      # {{proof_setup}}\n", proof_setup);
        }
        std::fs::write(&out, text).map_err(|e| format!("can't write {}: {e}", out.display()))?;
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["template"], &[])?;
    let name = o.positional.first().ok_or("`rattle new` needs a name: `rattle new my-program [--template counter|blank|fees|token|amm|escrow|vault|staking|multisig]`")?;
    let template = o.get("template").unwrap_or("counter");
    create(Path::new(name), name, template)?;
    let about = TEMPLATES.iter().find(|t| t.0 == template).map(|t| t.1).unwrap_or("");
    println!("created {name}/ from the {template} template: {about}");
    print!("{}", whats_next(Path::new(name), name));
    Ok(())
}

/// One screen on the new program: its instructions and errors, from the
/// IDL the compiler writes, then the commands to run next.
fn whats_next(dir: &Path, name: &str) -> String {
    use rattle_build::idl::{Idl, Seed, Ty};
    use std::fmt::Write as _;
    let mut o = String::new();
    let idl = rattle_build::declared_idl(&dir.join("src").join("lib.rt"), name).ok().and_then(|text| Idl::parse(&text).ok());
    if let Some(idl) = idl.filter(|i| !i.instructions.is_empty()) {
        let ty = |t: &Ty| t.rust();
        let _ = writeln!(o, "\nits instructions (src/lib.rt; the IDL lists them in full: rattle idl):");
        for ix in &idl.instructions {
            let args: Vec<String> = ix.args.iter().map(|f| format!("{}: {}", f.name, ty(&f.ty))).collect();
            let accounts: Vec<String> = ix
                .accounts
                .iter()
                .map(|a| {
                    let mut marks = String::new();
                    if a.signer {
                        marks.push('s');
                    }
                    if a.writable {
                        marks.push('w');
                    }
                    let seeds = a.seeds.as_ref().map(|s| {
                        let parts: Vec<String> = s
                            .iter()
                            .map(|seed| match seed {
                                Seed::Const(c) => format!("{c:?}"),
                                Seed::Account(n) => n.clone(),
                                Seed::Arg(n) => format!("args.{n}"),
                            })
                            .collect();
                        format!(" @({})", parts.join(", "))
                    });
                    format!("{}{}{}", a.name, if marks.is_empty() { String::new() } else { format!(" {marks}") }, seeds.unwrap_or_default())
                })
                .collect();
            let d = ix.discriminator.first().copied().unwrap_or(0);
            let _ = writeln!(o, "  {d}  {}({})", ix.name, args.join(", "));
            let _ = writeln!(o, "       [{}]", accounts.join(", "));
        }
        let own: Vec<&str> = idl.errors.iter().filter(|e| e.code >= 6000).map(|e| e.name.as_str()).collect();
        if !own.is_empty() {
            let _ = writeln!(o, "  errors: {}", own.join(", "));
        }
        let _ = writeln!(o, "  (s: signer, w: writable, @(..): a program address from these seeds)");
    }
    let _ = writeln!(o, "\nnext:");
    let _ = writeln!(o, "  cd {name}");
    let _ = writeln!(o, "  rattle test        build, then the tests in tests/ against it (the first run compiles");
    let _ = writeln!(o, "                     the test harness: a few minutes; then seconds)");
    let _ = writeln!(o, "  rattle client      a TypeScript client, in target/client/");
    let _ = writeln!(o, "  rattle deploy --cluster devnet --keypair <payer.json>");
    o
}

#[cfg(test)]
mod whats_next_tests {
    use super::*;

    #[test]
    fn lists_the_new_programs_instructions_and_the_next_commands() {
        let dir = std::env::temp_dir().join(format!("rattle-new-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        create(&dir, "my-vault", "vault").unwrap();
        let screen = whats_next(&dir, "my-vault");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(screen.contains("0  open(unlock_at: u64)"), "{screen}");
        assert!(screen.contains("vault w @(\"vault\", owner)"), "{screen}");
        assert!(screen.contains("errors: StillLocked, WouldEmptyVault"), "{screen}");
        assert!(screen.contains("rattle test"), "{screen}");
        assert!(screen.lines().count() <= 24, "one screen: {screen}");
    }
}

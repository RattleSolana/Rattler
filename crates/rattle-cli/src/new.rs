//! `rattle new <name> [--template counter|token|amm|escrow|vault]`: a project from a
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
];

/// Each template's own files.
pub const TEMPLATES: &[(&str, &str, &[(&str, &str)])] = &[
    (
        "counter",
        "a counter only its authority can add to: declared accounts and instructions, and an IDL the compiler writes",
        &[
            // No idl.json: the compiler writes the IDL from the declarations.
            ("src/lib.rt", include_str!("../../../templates/counter/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/counter/tests/tests/program.rs")),
        ],
    ),
    (
        "token",
        "an SPL token whose mint authority is the program: program addresses, SPL Token, associated accounts",
        &[
            ("src/lib.rt", include_str!("../../../templates/token/src/lib.rt")),
            ("idl.json", include_str!("../../../templates/token/idl.json")),
            ("tests/tests/program.rs", include_str!("../../../templates/token/tests/tests/program.rs")),
        ],
    ),
    (
        "amm",
        "a constant-product pool of two SPL tokens: vaults, signed transfers, rounding in the pool's favour",
        &[
            ("src/lib.rt", include_str!("../../../templates/amm/src/lib.rt")),
            ("idl.json", include_str!("../../../templates/amm/idl.json")),
            ("tests/tests/program.rs", include_str!("../../../templates/amm/tests/tests/program.rs")),
        ],
    ),
    (
        "escrow",
        "a token swap between two people: a vault its program address owns, signed transfers and closes, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/escrow/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/escrow/tests/tests/program.rs")),
        ],
    ),
    (
        "vault",
        "a SOL vault at a program address that unlocks at a time: the clock sysvar, lamports moved by the program, attack tests",
        &[
            ("src/lib.rt", include_str!("../../../templates/vault/src/lib.rt")),
            ("tests/tests/program.rs", include_str!("../../../templates/vault/tests/tests/program.rs")),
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
    for (path, text) in COMMON.iter().chain(files.iter()) {
        let out = dir.join(path);
        std::fs::create_dir_all(out.parent().unwrap()).map_err(|e| format!("can't create {}: {e}", out.display()))?;
        let text = text.replace("{{name}}", name).replace("{{template}}", template);
        std::fs::write(&out, text).map_err(|e| format!("can't write {}: {e}", out.display()))?;
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["template"], &[])?;
    let name = o.positional.first().ok_or("`rattle new` needs a name: `rattle new my-program [--template counter|token|amm|escrow|vault]`")?;
    let template = o.get("template").unwrap_or("counter");
    create(Path::new(name), name, template)?;
    let about = TEMPLATES.iter().find(|t| t.0 == template).map(|t| t.1).unwrap_or("");
    println!("created {name}/ from the {template} template: {about}");
    println!("next: cd {name} && rattle test");
    Ok(())
}

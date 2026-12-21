//! rattle-build: compiles Rattle programs with the standard library, and
//! reads IDLs. Shared by the `rattle` command and the standard library's
//! tests; the only crate of the framework that depends on the compiler.

pub mod idl;

use std::path::Path;

/// The compiler, for what Rattler serves from it directly (the language
/// server).
pub use rattlec;
pub use rattlec::WarningPolicy;

/// The standard library, built in: a program's `mod rattle;` finds these
/// files when there's no `rattle` folder next to its root file.
pub const STD: &[(&str, &str)] = &[
    ("mod.rt", include_str!("../../../std/rattle/mod.rt")),
    ("accounts.rt", include_str!("../../../std/rattle/accounts.rt")),
    ("pda.rt", include_str!("../../../std/rattle/pda.rt")),
    ("cpi.rt", include_str!("../../../std/rattle/cpi.rt")),
    ("token.rt", include_str!("../../../std/rattle/token.rt")),
    ("math.rt", include_str!("../../../std/rattle/math.rt")),
    ("logging.rt", include_str!("../../../std/rattle/logging.rt")),
    ("sysvar.rt", include_str!("../../../std/rattle/sysvar.rt")),
];

/// The pinned compiler's typed CPI helpers in `lib/cpi.rt`,
/// `lib/system.rt` and `lib/token.rt` (unchanged copies; CI checks them
/// against the pinned compiler). A program loads them from `rattlec/`
/// next to its root file:
///
/// ```text
/// #[path = "rattlec/cpi.rt"]
/// mod cpi;
/// #[path = "rattlec/token.rt"]
/// mod token;
/// ```
pub const RATTLEC_LIB: &[(&str, &str)] = &[
    ("cpi.rt", include_str!("../../../std/rattlec/cpi.rt")),
    ("system.rt", include_str!("../../../std/rattlec/system.rt")),
    ("token.rt", include_str!("../../../std/rattlec/token.rt")),
];

/// The built-in folders next to a program's root file, and their files.
pub const BUILT_IN: &[(&str, &[(&str, &str)])] = &[("rattle", STD), ("rattlec", RATTLEC_LIB)];

/// Reads a program's files: from disk, or, for a `rattle/` or `rattlec/`
/// file next to the root that isn't on disk, from the built-in ones.
fn reader(source: &Path) -> impl FnMut(&str) -> Option<String> {
    // rattlec simplifies ./ and foo/../ before asking for a module. Use
    // the same spelling for the bundled files, whose directories need
    // not exist on disk. Preserve leading .. in relative paths.
    let mut root_dir = std::path::PathBuf::new();
    for part in source.parent().unwrap_or(Path::new("")).components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if root_dir.file_name().is_some() => {
                root_dir.pop();
            }
            _ => root_dir.push(part),
        }
    }
    move |name: &str| -> Option<String> {
        if let Ok(s) = std::fs::read_to_string(name) {
            return Some(s);
        }
        let path = Path::new(name);
        let file = path.file_name()?.to_str()?;
        for (dir, files) in BUILT_IN {
            if path.parent() == Some(root_dir.join(dir).as_path()) {
                return files.iter().find(|(f, _)| *f == file).map(|(_, s)| s.to_string());
            }
        }
        None
    }
}

fn root(source: &Path) -> Result<(String, String), String> {
    let root_name = source.to_string_lossy().to_string();
    let src = std::fs::read_to_string(source).map_err(|e| format!("can't read {root_name}: {e}"))?;
    Ok((root_name, src))
}

fn render(root_name: &str, mut e: rattlec::Error) -> String {
    e.file.get_or_insert_with(|| root_name.to_string());
    for other in &mut e.more {
        other.file.get_or_insert_with(|| root_name.to_string());
    }
    e.render()
}

/// Compiles the program whose root file is `source` to an sBPF program's
/// bytes, with the standard library available as `mod rattle;`. Errors are
/// rendered with their file, line and a caret. This byte-only helper drops
/// warnings on success. Use [`build`] for user-facing builds.
pub fn compile(source: &Path) -> Result<Vec<u8>, String> {
    let (root_name, src) = root(source)?;
    rattlec::compile_files(&root_name, &src, &mut reader(source), rattlec::Options::default())
        .map(|out| rattlec::elf::write(&out))
        .map_err(|e| render(&root_name, e))
}

/// A program and its diagnostics from the same compilation.
#[must_use]
#[derive(Debug)]
pub struct Build {
    pub program: Vec<u8>,
    pub declared_idl: String,
    pub warnings: Vec<String>,
    /// Present only if every source obligation was required and discharged.
    pub proof: Option<rattlec::prove::Report>,
}

/// Compile with a warning policy. In strict mode a warning is a build error
/// before any program bytes, IDL or keypair are written.
pub fn build(source: &Path, name: &str, policy: WarningPolicy) -> Result<Build, String> {
    let (root_name, src) = root(source)?;
    let result = rattlec::build_files(&root_name, &src, &mut reader(source), rattlec::Options::default(), policy)
        .map_err(|e| render(&root_name, e))?;
    Ok(Build {
        program: rattlec::elf::write(&result.output),
        declared_idl: result.idl(name),
        warnings: result.warnings.into_iter().map(|w| render(&root_name, w)).collect(),
        proof: result.proof,
    })
}

/// Check source contracts with the same module reader as a build. This
/// never creates a program, keypair or IDL on disk. Source builds can
/// require the same checks through [`WarningPolicy::RequireProofs`].
pub fn prove(source: &Path, function: Option<&str>) -> Result<rattlec::prove::Report, String> {
    let (root_name, src) = root(source)?;
    rattlec::prove::prove_files(&root_name, &src, &mut reader(source), function)
        .map_err(|e| render(&root_name, *e))
}

/// What compiles but is likely a mistake (such as a store into the memory
/// the generated code uses), rendered like errors; empty when the program
/// doesn't compile.
pub fn warnings(source: &Path) -> Result<Vec<String>, String> {
    let (root_name, src) = root(source)?;
    Ok(rattlec::warnings_files(&root_name, &src, &mut reader(source)).into_iter().map(|w| render(&root_name, w)).collect())
}

/// The IDL the compiler writes from the program's declarations
/// (`#[accounts]`, `#[instruction(N)]`, `#[error]`), as JSON. A program
/// without them gets one with no instructions.
pub fn declared_idl(source: &Path, name: &str) -> Result<String, String> {
    let (root_name, src) = root(source)?;
    rattlec::idl_files(&root_name, &src, &mut reader(source), name).map_err(|e| render(&root_name, e))
}

/// The standard library's files, by name (`mod.rt`, `cpi.rt`, ...).
pub fn std_files() -> &'static [(&'static str, &'static str)] {
    STD
}

/// A built-in file's text: a standard library file by name (`cpi.rt`),
/// or one of the compiler's helpers by `rattlec/` and its name.
pub fn std_file(name: &str) -> Option<&'static str> {
    let (files, name) = match name.strip_prefix("rattlec/") {
        Some(n) => (RATTLEC_LIB, n),
        None => (STD, name),
    };
    files.iter().find(|(f, _)| *f == name).map(|(_, t)| *t)
}

/// The program's interface in Anchor's IDL format (spec 0.1.0), for
/// Codama and Anchor's client generators; `address` is the program's
/// address, base58.
pub fn anchor_idl(source: &Path, name: &str, address: &str) -> Result<String, String> {
    let (root_name, src) = root(source)?;
    rattlec::anchor_idl_files(&root_name, &src, &mut reader(source), name, address).map_err(|e| render(&root_name, e))
}

/// `src` formatted as `rattlec fmt` formats it; None if it doesn't
/// parse.
pub fn format(src: &str) -> Option<String> {
    rattlec::fmt::format(src)
}

/// The compiler this build of Rattler uses: the rattlec commit the
/// workspace pins, shortened.
pub fn compiler_version() -> String {
    const MANIFEST: &str = include_str!("../../../Cargo.toml");
    MANIFEST
        .lines()
        .find(|l| l.trim_start().starts_with("rattlec "))
        .and_then(|l| l.split("rev = \"").nth(1))
        .map(|r| r.chars().take(7).collect())
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program in a fresh folder loads the compiler's typed CPI helpers
    /// from `rattlec/`, which isn't on disk, and std from `rattle/`.
    #[test]
    fn serves_the_compilers_lib_beside_the_root() {
        let dir = std::env::temp_dir().join(format!("rattle-build-lib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.join("lib.rt");
        std::fs::write(
            &root,
            r#"use sol::*;
mod rattle;
#[path = "rattlec/cpi.rt"]
mod cpi;
#[path = "rattlec/system.rt"]
mod system;
#[path = "rattlec/token.rt"]
mod token;
#[accounts]
struct Check { token: Account }
#[instruction(0)]
fn check(a: &Check) -> u64 { token::require_classic(a.token as u64) }
"#,
        )
        .unwrap();
        let out = compile(&root);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.is_ok(), "{}", out.unwrap_err());
    }
}

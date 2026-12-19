//! rattle-build: compiles Rattle programs with the standard library, and
//! reads IDLs. Shared by the `rattle` command and the standard library's
//! tests; the only crate of the framework that depends on the compiler.

pub mod idl;

use std::path::Path;

/// The compiler, for what Rattler serves from it directly (the language
/// server).
pub use rattlec;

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

/// Reads a program's files: from disk, or, for a `rattle/` file next to the
/// root that isn't on disk, from the built-in standard library.
fn reader(source: &Path) -> impl FnMut(&str) -> Option<String> {
    let std_dir = source.parent().map(|d| d.join("rattle")).unwrap_or_default();
    move |name: &str| -> Option<String> {
        if let Ok(s) = std::fs::read_to_string(name) {
            return Some(s);
        }
        let path = Path::new(name);
        if path.parent() == Some(std_dir.as_path()) {
            let file = path.file_name()?.to_str()?;
            return STD.iter().find(|(f, _)| *f == file).map(|(_, s)| s.to_string());
        }
        None
    }
}

fn root(source: &Path) -> Result<(String, String), String> {
    let root_name = source.to_string_lossy().to_string();
    let src = std::fs::read_to_string(source).map_err(|e| format!("can't read {root_name}: {e}"))?;
    Ok((root_name, src))
}

fn render(root_name: &str, e: rattlec::Error) -> String {
    let rendered = e.render();
    if e.file.is_some() { rendered } else { format!("{root_name}:{rendered}") }
}

/// Compiles the program whose root file is `source` to an sBPF program's
/// bytes, with the standard library available as `mod rattle;`. Errors are
/// rendered with their file, line and a caret.
pub fn compile(source: &Path) -> Result<Vec<u8>, String> {
    let (root_name, src) = root(source)?;
    let out = rattlec::compile_files(&root_name, &src, &mut reader(source), rattlec::Options::default()).map_err(|e| render(&root_name, e))?;
    Ok(rattlec::elf::write(&out))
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

/// A standard library file's text.
pub fn std_file(name: &str) -> Option<&'static str> {
    STD.iter().find(|(f, _)| *f == name).map(|(_, t)| *t)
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

//! rattle-build: compiles Rattle programs with the standard library, and
//! reads IDLs. Shared by the `rattle` command and the standard library's
//! tests; the only crate of the framework that depends on the compiler.

pub mod idl;

use std::path::Path;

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
];

/// Compiles the program whose root file is `source` to an sBPF program's
/// bytes. Other files come from disk; a `rattle/` file next to the root
/// that isn't on disk comes from the built-in standard library. Errors are
/// rendered with their file, line and a caret.
pub fn compile(source: &Path) -> Result<Vec<u8>, String> {
    let root_name = source.to_string_lossy().to_string();
    let src = std::fs::read_to_string(source).map_err(|e| format!("can't read {root_name}: {e}"))?;
    let std_dir = source.parent().map(|d| d.join("rattle")).unwrap_or_default();
    let mut read = |name: &str| -> Option<String> {
        if let Ok(s) = std::fs::read_to_string(name) {
            return Some(s);
        }
        let path = Path::new(name);
        if path.parent() == Some(std_dir.as_path()) {
            let file = path.file_name()?.to_str()?;
            return STD.iter().find(|(f, _)| *f == file).map(|(_, s)| s.to_string());
        }
        None
    };
    let out = rattle_svm::compile_files(&root_name, &src, &mut read, rattle_svm::Options::default()).map_err(|e| {
        let rendered = e.render();
        if e.file.is_some() { rendered } else { format!("{root_name}:{rendered}") }
    })?;
    Ok(rattle_svm::elf::write(&out))
}

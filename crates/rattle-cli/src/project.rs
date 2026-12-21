//! A Rattle project: a folder with a Rattle.toml.
//!
//! ```toml
//! [program]
//! name = "counter"          # the .so is target/deploy/counter.so
//! source = "src/lib.rt"     # optional; this is the default
//! warnings = "deny"         # "warn" (default), "deny" or "prove"
//!
//! [test]
//! command = "cargo test --release"   # optional; run in tests/
//! ```
//!
//! Only `key = "value"` lines in these two tables are read; anything else
//! is an error, so a typo doesn't pass silently.

use rattle_build::WarningPolicy;
use std::path::{Path, PathBuf};

pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub source: PathBuf,
    pub test_command: Option<String>,
    pub warnings: WarningPolicy,
}

impl Project {
    /// The project whose Rattle.toml is in `dir` or the nearest folder above.
    pub fn find(dir: &Path) -> Result<Project, String> {
        let mut at = dir.to_path_buf();
        loop {
            let toml = at.join("Rattle.toml");
            if toml.is_file() {
                return Project::load(&at, &std::fs::read_to_string(&toml).map_err(|e| format!("can't read {}: {e}", toml.display()))?);
            }
            if !at.pop() {
                return Err("no Rattle.toml here or above; `rattle new <name>` makes a project".into());
            }
        }
    }

    pub fn here() -> Result<Project, String> {
        Project::find(&std::env::current_dir().map_err(|e| e.to_string())?)
    }

    fn load(root: &Path, text: &str) -> Result<Project, String> {
        let mut table = String::new();
        let (mut name, mut source, mut test_command) = (None, None, None);
        let mut warnings = None;
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split(" #").next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = || format!("Rattle.toml:{}", n + 1);
            if line.starts_with('[') {
                table = line.trim_matches(|c| c == '[' || c == ']').trim().to_string();
                if table != "program" && table != "test" {
                    return Err(format!("{}: unknown table [{table}]; Rattle.toml has [program] and [test]", at()));
                }
                continue;
            }
            let (k, v) = line.split_once('=').ok_or(format!("{}: expected `key = \"value\"`", at()))?;
            let (k, v) = (k.trim(), v.trim());
            let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).ok_or(format!("{}: the value must be in double quotes", at()))?;
            match (table.as_str(), k) {
                ("program", "name") => name = Some(v.to_string()),
                ("program", "source") => source = Some(v.to_string()),
                ("program", "warnings") => {
                    if warnings.is_some() {
                        return Err(format!("{}: duplicate `warnings` setting", at()));
                    }
                    warnings = Some(match v {
                        "deny" => WarningPolicy::Deny,
                        "warn" => WarningPolicy::Warn,
                        "prove" => WarningPolicy::RequireProofs,
                        _ => return Err(format!("{}: `warnings` must be \"deny\", \"warn\" or \"prove\"", at())),
                    });
                }
                ("test", "command") => test_command = Some(v.to_string()),
                _ => return Err(format!("{}: unknown key `{k}` in [{table}]", at())),
            }
        }
        let name = name.ok_or("Rattle.toml: [program] needs a name")?;
        check_name(&name)?;
        Ok(Project {
            root: root.to_path_buf(),
            source: root.join(source.unwrap_or_else(|| "src/lib.rt".into())),
            name,
            test_command,
            warnings: warnings.unwrap_or_default(),
        })
    }

    pub fn deploy_dir(&self) -> PathBuf {
        self.root.join("target").join("deploy")
    }

    pub fn so_path(&self) -> PathBuf {
        self.deploy_dir().join(format!("{}.so", self.name))
    }

    pub fn keypair_path(&self) -> PathBuf {
        self.deploy_dir().join(format!("{}-keypair.json", self.name))
    }

    pub fn idl_source(&self) -> PathBuf {
        self.root.join("idl.json")
    }

    pub fn idl_path(&self) -> PathBuf {
        self.root.join("target").join("idl").join(format!("{}.json", self.name))
    }
}

/// A program name: lower-case letters, digits, `-` and `_`, starting with
/// a letter.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && name.len() <= 40;
    if ok {
        Ok(())
    } else {
        Err(format!("`{name}` isn't a usable program name: use lower-case letters, digits, `-` and `_`, starting with a letter"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rattle_toml() {
        let p = Project::load(Path::new("/p"), "[program]\nname = \"swap\" # comment\nsource = \"src/main.rt\"\n\n[test]\ncommand = \"cargo test\"\n").unwrap();
        assert_eq!((p.name.as_str(), p.source.to_str().unwrap(), p.test_command.as_deref()), ("swap", "/p/src/main.rt", Some("cargo test")));
        assert_eq!(Project::load(Path::new("/p"), "[program]\nname = \"a\"\n").unwrap().source.to_str().unwrap(), "/p/src/lib.rt");
    }

    #[test]
    fn refuses_mistakes() {
        for (text, want) in [
            ("[program]\nnmae = \"a\"\n", "unknown key `nmae`"),
            ("[programs]\nname = \"a\"\n", "unknown table"),
            ("[program]\nname = a\n", "double quotes"),
            ("[test]\ncommand = \"x\"\n", "needs a name"),
            ("[program]\nname = \"Bad Name\"\n", "isn't a usable program name"),
            ("[program]\nname = \"demo\"\nwarnings = \"ignore\"\n", "`warnings` must be"),
            ("[program]\nname = \"demo\"\nwarnings = \"deny\"\nwarnings = \"warn\"\n", "duplicate `warnings`"),
        ] {
            let e = Project::load(Path::new("/p"), text).err().unwrap();
            assert!(e.contains(want), "{text}: {e}");
        }
    }
}

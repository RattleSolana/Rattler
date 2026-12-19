//! `rattle build` and `rattle test`.

use crate::project::Project;
use crate::Opts;
use solana_keypair::Keypair;
use solana_signer::Signer;
use std::path::Path;
use std::process::Command;

/// Builds the project: target/deploy/<name>.so, a program keypair if there
/// isn't one, and the IDL. Returns the project.
pub fn run(args: &[String]) -> Result<Project, String> {
    let o = Opts::parse(args, &[], &["quiet"])?;
    if let Some(p) = o.positional.first() {
        return Err(format!("`rattle build` takes no arguments (got `{p}`); run it in the project"));
    }
    let project = Project::here()?;
    build(&project, o.has("quiet"))?;
    Ok(project)
}

pub fn build(project: &Project, quiet: bool) -> Result<(), String> {
    let so = rattle_build::compile(&project.source)?;
    let dir = project.deploy_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    std::fs::write(project.so_path(), &so).map_err(|e| format!("can't write {}: {e}", project.so_path().display()))?;
    // The program's address: a keypair made once, kept in target/deploy.
    let kp_path = project.keypair_path();
    if !kp_path.exists() {
        let kp = Keypair::new();
        let json = format!("[{}]", kp.to_bytes().iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","));
        std::fs::write(&kp_path, json).map_err(|e| format!("can't write {}: {e}", kp_path.display()))?;
    }
    let id = crate::deploy::read_keypair(&kp_path)?.pubkey();
    // The IDL: the compiler's, from the program's declarations, if it
    // declares instructions; otherwise the project's idl.json, checked.
    let declared = rattle_build::declared_idl(&project.source, &project.name)?;
    let parsed = rattle_build::idl::Idl::parse(&declared).map_err(|e| format!("the compiler's IDL: {e}"))?;
    let hand = project.idl_source();
    let idl_from = if !parsed.instructions.is_empty() {
        if hand.exists() && !quiet {
            println!("note: idl.json is not used: the compiler writes the IDL from the program's declarations");
        }
        Some((declared, "the program's declarations"))
    } else if hand.exists() {
        let text = std::fs::read_to_string(&hand).map_err(|e| format!("can't read {}: {e}", hand.display()))?;
        rattle_build::idl::Idl::parse(&text).map_err(|e| format!("idl.json: {e}"))?;
        Some((text, "idl.json"))
    } else {
        None
    };
    if let Some((text, from)) = &idl_from {
        let out = project.idl_path();
        std::fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&out, text).map_err(|e| format!("can't write {}: {e}", out.display()))?;
        if !quiet {
            println!("IDL {} (from {from})", rel(project, &out));
        }
    }
    if !quiet {
        println!("built {} ({} bytes)", rel(project, &project.so_path()), so.len());
        println!("program id {id} (from {})", rel(project, &kp_path));
    }
    Ok(())
}

fn rel(project: &Project, p: &Path) -> String {
    p.strip_prefix(&project.root).unwrap_or(p).display().to_string()
}

/// `rattle test`: build, then run the tests in tests/ with RATTLE_PROGRAM
/// set to the built program's path.
pub fn test(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[], &[])?;
    let project = Project::here()?;
    build(&project, false)?;
    let tests = project.root.join("tests");
    if !tests.is_dir() {
        return Err("no tests/ folder in this project".into());
    }
    let command = project.test_command.clone().unwrap_or_else(|| "cargo test --release".into());
    let mut parts: Vec<String> = command.split_whitespace().map(String::from).collect();
    parts.extend(o.positional.iter().cloned());
    println!("running `{}` in tests/", parts.join(" "));
    let status = Command::new(&parts[0])
        .args(&parts[1..])
        .current_dir(&tests)
        .env("RATTLE_PROGRAM", project.so_path())
        .status()
        .map_err(|e| format!("can't run `{}`: {e}", parts[0]))?;
    if status.success() { Ok(()) } else { Err("tests failed".into()) }
}

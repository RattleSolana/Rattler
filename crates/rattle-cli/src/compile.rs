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
    // Shown even with --quiet: each is likely a bug.
    for w in rattle_build::warnings(&project.source)? {
        eprintln!("{}: {w}", crate::style::warn("warning"));
    }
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
/// set to the built program's path. With `--ts`, the TypeScript tests in
/// tests/ts/ instead, against the generated client.
pub fn test(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[], &["ts"])?;
    let project = Project::here()?;
    build(&project, false)?;
    if o.has("ts") {
        return ts_tests(&project, &o.positional);
    }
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

fn npm() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// The TypeScript tests: tests/ts/*.test.ts (or the files named), run by
/// Node's test runner with the generated client at tests/ts/client.ts.
fn ts_tests(project: &Project, files: &[String]) -> Result<(), String> {
    let dir = project.root.join("tests").join("ts");
    if !dir.join("package.json").is_file() {
        return Err("no tests/ts/package.json: the TypeScript tests live in tests/ts/ (`rattle new` makes an example)".into());
    }
    // Node runs .ts files itself from 22.6 (with --experimental-strip-types).
    let version = Command::new("node").arg("--version").output().map_err(|_| "`rattle test --ts` needs Node.js 22.6 or later on the PATH".to_string())?;
    let v = String::from_utf8_lossy(&version.stdout).trim().trim_start_matches('v').to_string();
    let mut parts = v.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    if (major, minor) < (22, 6) {
        return Err(format!("`rattle test --ts` needs Node.js 22.6 or later; this is {v}"));
    }
    let idl_path = project.idl_path();
    let text = std::fs::read_to_string(&idl_path).map_err(|e| format!("can't read the IDL {}: {e}", idl_path.display()))?;
    let idl = rattle_build::idl::Idl::parse(&text).map_err(|e| format!("the IDL: {e}"))?;
    std::fs::write(dir.join("client.ts"), crate::client::typescript(&idl)).map_err(|e| format!("can't write tests/ts/client.ts: {e}"))?;
    println!("wrote tests/ts/client.ts from the IDL");
    if !dir.join("node_modules").is_dir() {
        let install = if dir.join("package-lock.json").is_file() { "ci" } else { "install" };
        println!("running `npm {install}` in tests/ts/");
        let status = Command::new(npm()).args([install, "--no-audit", "--no-fund"]).current_dir(&dir).status().map_err(|e| format!("can't run npm: {e}"))?;
        if !status.success() {
            return Err(format!("`npm {install}` failed in tests/ts/"));
        }
    }
    let mut tests: Vec<String> = files.to_vec();
    if tests.is_empty() {
        let mut found: Vec<String> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".test.ts"))
            .collect();
        found.sort();
        tests = found;
    }
    if tests.is_empty() {
        return Err("no tests/ts/*.test.ts".into());
    }
    println!("running {} in tests/ts/ with Node's test runner", tests.join(", "));
    let status = Command::new("node")
        .args(["--experimental-strip-types", "--no-warnings", "--test"])
        .args(&tests)
        .current_dir(&dir)
        .env("RATTLE_PROGRAM", project.so_path())
        .status()
        .map_err(|e| format!("can't run node: {e}"))?;
    if status.success() { Ok(()) } else { Err("TypeScript tests failed".into()) }
}

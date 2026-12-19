//! The smaller commands: `keys`, `idl`, `clean` and `doctor`.

use crate::project::Project;
use crate::Opts;
use solana_signer::Signer;
use std::process::Command;

/// `rattle keys`: the program's id, from its keypair in target/deploy.
pub fn keys(args: &[String]) -> Result<(), String> {
    Opts::parse(args, &[], &[])?;
    let project = Project::here()?;
    let path = project.keypair_path();
    if !path.exists() {
        return Err("no program keypair yet: `rattle build` makes one (target/deploy/<name>-keypair.json)".into());
    }
    let id = crate::deploy::read_keypair(&path)?.pubkey();
    println!("{}: {id}", project.name);
    Ok(())
}

/// `rattle idl`: builds, then prints the IDL (or writes it with --out).
pub fn idl(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["out"], &[])?;
    let project = Project::here()?;
    crate::compile::build(&project, true)?;
    let path = project.idl_path();
    let text = std::fs::read_to_string(&path).map_err(|_| {
        "this program has no IDL: declare its instructions (#[instruction(N)] with #[accounts]) or keep an idl.json".to_string()
    })?;
    match o.get("out") {
        Some(out) => {
            std::fs::write(out, &text).map_err(|e| format!("can't write {out}: {e}"))?;
            println!("wrote {out}");
        }
        None => print!("{text}"),
    }
    Ok(())
}

/// `rattle clean`: removes what `rattle build` and `rattle client` wrote,
/// but keeps the program keypair: it is the program's address.
/// `--all` also removes the tests' build folder.
pub fn clean(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[], &["all"])?;
    let project = Project::here()?;
    let target = project.root.join("target");
    let mut removed = vec![];
    for dir in ["idl", "client"] {
        let p = target.join(dir);
        if p.exists() {
            std::fs::remove_dir_all(&p).map_err(|e| format!("can't remove {}: {e}", p.display()))?;
            removed.push(format!("target/{dir}"));
        }
    }
    let so = project.so_path();
    if so.exists() {
        std::fs::remove_file(&so).map_err(|e| format!("can't remove {}: {e}", so.display()))?;
        removed.push(format!("target/deploy/{}.so", project.name));
    }
    if o.has("all") {
        let p = project.root.join("tests").join("target");
        if p.exists() {
            std::fs::remove_dir_all(&p).map_err(|e| format!("can't remove {}: {e}", p.display()))?;
            removed.push("tests/target".into());
        }
    }
    if removed.is_empty() {
        println!("nothing to clean");
    } else {
        println!("removed {}", removed.join(", "));
    }
    if project.keypair_path().exists() {
        println!("kept target/deploy/{}-keypair.json (the program's address)", project.name);
    }
    Ok(())
}

/// `rattle doctor`: checks the tools the workflow uses.
pub fn doctor(args: &[String]) -> Result<(), String> {
    Opts::parse(args, &[], &[])?;
    println!("rattle {} (compiler rattle-svm {})", env!("CARGO_PKG_VERSION"), rattle_build::compiler_version());
    let mut missing_required = false;
    let checks: [(&str, &[&str], bool, &str); 4] = [
        ("cargo", &["--version"], true, "`rattle test` runs the tests with it: https://rustup.rs"),
        ("rustc", &["--version"], true, "comes with cargo: https://rustup.rs"),
        ("node", &["--version"], false, "for generated TypeScript clients: https://nodejs.org"),
        ("solana", &["--version"], false, "optional: rattle deploys and verifies on its own"),
    ];
    for (tool, args, required, why) in checks {
        match Command::new(tool).args(args).output() {
            Ok(out) if out.status.success() => {
                let v = String::from_utf8_lossy(&out.stdout);
                println!("{} {tool}: {}", crate::style::ok("ok"), v.lines().next().unwrap_or("").trim());
            }
            _ => {
                let mark = if required { crate::style::bad("missing") } else { crate::style::warn("not found") };
                println!("{mark} {tool}: {why}");
                missing_required |= required;
            }
        }
    }
    match Project::here() {
        Ok(p) => println!("{} project `{}` ({})", crate::style::ok("ok"), p.name, crate::style::shown(&p.source)),
        Err(_) => println!("{} not inside a project (that's fine outside one)", crate::style::warn("note")),
    }
    if missing_required { Err("a required tool is missing".into()) } else { Ok(()) }
}

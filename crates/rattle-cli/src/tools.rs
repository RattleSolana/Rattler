//! The smaller commands: `prove`, `keys`, `idl`, `fmt`, `clean` and `doctor`.

use crate::project::Project;
use crate::Opts;
use solana_signer::Signer;
use std::process::Command;

/// Check a project's pure source contracts independently of build policy.
pub fn prove(args: &[String]) -> Result<(), String> {
    let options = rattle_build::rattlec::prove::Flags::parse(args)
        .ok_or("usage: rattle prove [--function module::name] [--emit-smt2 Proof.smt2]")?;
    let project = Project::here()?;
    let report = rattle_build::prove(&project.source, options.function)?;
    print!("{}", report.render(options.emit_smt2)?);
    Ok(())
}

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

/// `rattle idl`: builds, then prints the IDL (or writes it with --out);
/// `--format anchor` gives it in Anchor's IDL format instead, from the
/// compiler, with the program's address from its keypair.
pub fn idl(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["out", "format"], &["strict", "require-proofs"])?;
    let (project, idl) = crate::compile::with_idl(&o, true)?;
    let text = match o.get("format").unwrap_or("rattle") {
        "rattle" => idl,
        "anchor" => {
            if project.idl_source().exists() {
                return Err("--format anchor needs the IDL the compiler writes from the program's declarations, not a kept idl.json".into());
            }
            let id = crate::deploy::read_keypair(&project.keypair_path())?.pubkey();
            let mut json = rattle_build::rattlec::anchor_idl::from_idl(&idl, &id.to_string(), "0.1.0")?;
            if !json.ends_with('\n') {
                json.push('\n');
            }
            json
        }
        other => return Err(format!("unknown IDL format `{other}`: rattle or anchor")),
    };
    match o.get("out") {
        Some(out) => {
            std::fs::write(out, &text).map_err(|e| format!("can't write {out}: {e}"))?;
            println!("wrote {out}");
        }
        None => print!("{text}"),
    }
    Ok(())
}

/// `rattle fmt`: formats the project's .rt files (or the ones named) in
/// place, as `rattlec fmt` does; `--check` lists those that aren't
/// formatted and fails; `--stdin` formats standard input to standard
/// output, for editors.
pub fn fmt(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &[], &["check", "stdin"])?;
    if o.has("stdin") {
        if !o.positional.is_empty() || o.has("check") {
            return Err("--stdin formats standard input: no files, no --check".into());
        }
        let mut src = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut src).map_err(|e| format!("can't read standard input: {e}"))?;
        let out = rattle_build::format(&src).ok_or("an unterminated string or comment; not formatted")?;
        print!("{out}");
        return Ok(());
    }
    let files: Vec<std::path::PathBuf> = if o.positional.is_empty() {
        let project = Project::here()?;
        let mut found = vec![];
        rattle_files(&project.root, &mut found)?;
        found.sort();
        found
    } else {
        o.positional.iter().map(std::path::PathBuf::from).collect()
    };
    let mut unformatted = vec![];
    for path in &files {
        let shown = crate::style::shown(path);
        let src = std::fs::read_to_string(path).map_err(|e| format!("can't read {shown}: {e}"))?;
        let out = rattle_build::format(&src).ok_or(format!("{shown}: an unterminated string or comment; not formatted"))?;
        if out == src {
            continue;
        }
        if o.has("check") {
            println!("{shown}");
            unformatted.push(shown);
        } else {
            std::fs::write(path, out).map_err(|e| format!("can't write {shown}: {e}"))?;
            println!("formatted {shown}");
        }
    }
    if !unformatted.is_empty() {
        return Err(format!("{} not formatted: `rattle fmt` formats them", if unformatted.len() == 1 { "1 file".to_string() } else { format!("{} files", unformatted.len()) }));
    }
    Ok(())
}

/// The .rt files under `dir`, skipping build output and dependencies.
fn rattle_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("can't read {}: {e}", dir.display()))?;
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if p.is_dir() {
            if !name.starts_with('.') && name != "target" && name != "node_modules" {
                rattle_files(&p, out)?;
            }
        } else if name.ends_with(".rt") {
            out.push(p);
        }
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
    println!("rattle {} (compiler rattlec {})", env!("CARGO_PKG_VERSION"), rattle_build::compiler_version());
    let mut missing_required = false;
    let checks: [(&str, &[&str], bool, &str); 5] = [
        ("z3", &["-version"], false, "for rattle prove and builds that require proofs"),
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
    // The standalone compiler is optional: rattle has it built in. Its
    // binary is `rattlec`; v0.4.0 also ships it as `rattle-svm`, the old name.
    let found = ["rattlec", "rattle-svm"].into_iter().find_map(|tool| {
        let out = Command::new(tool).arg("--version").output().ok().filter(|o| o.status.success())?;
        Some((tool, String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_string()))
    });
    match found {
        Some(("rattlec", v)) => println!("{} rattlec: {v}", crate::style::ok("ok")),
        Some((old, v)) => println!("{} {old}: {v} (the compiler's old name; it's `rattlec` from v0.4.0)", crate::style::warn("note")),
        None => println!("{} rattlec: optional, rattle has the compiler built in", crate::style::warn("not found")),
    }
    match Project::here() {
        Ok(p) => println!("{} project `{}` ({})", crate::style::ok("ok"), p.name, crate::style::shown(&p.source)),
        Err(_) => println!("{} not inside a project (that's fine outside one)", crate::style::warn("note")),
    }
    if missing_required { Err("a required tool is missing".into()) } else { Ok(()) }
}

//! Check diagnostics and outputs through the same binary a project runs.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct ProjectDir(PathBuf);

impl ProjectDir {
    fn new(name: &str, settings: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("rattle-declarations-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let project = Self(path);
        fs::create_dir(project.0.join("src")).unwrap();
        fs::write(
            project.0.join("Rattle.toml"),
            format!("[program]\nname = \"demo\"\n{settings}\n"),
        )
        .unwrap();
        fs::write(
            project.0.join("src/lib.rt"),
            "mod logic; fn entrypoint() -> u64 { logic::run() }",
        )
        .unwrap();
        fs::write(
            project.0.join("src/logic.rt"),
            "pub fn run() -> u64\n    ensures { false }\n{ 0 }",
        )
        .unwrap();
        project
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rattle"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for ProjectDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn quiet_build_still_explains_unchecked_contracts() {
    let p = ProjectDir::new("warn", "");
    let run = p.run(&["build", "--quiet"]);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success() && run.stdout.is_empty(), "{stderr}");
    assert!(
        stderr.contains("warning:")
            && stderr.contains("logic.rt:2:5:")
            && stderr.contains("unchecked"),
        "{stderr}"
    );
    assert!(p.0.join("target/deploy/demo.so").is_file());
}

#[test]
fn strict_commands_stop_before_creating_outputs_or_running_tests() {
    for (case, settings, flag) in [
        ("flag", "", true),
        ("project", "warnings = \"deny\"", false),
    ] {
        let p = ProjectDir::new(case, settings);
        // An ephemeral payer allows the deploy paths to reach the build.
        // A missing program keypair prevents submission even on a regression.
        let payer = solana_keypair::Keypair::new();
        fs::write(
            p.0.join("payer.json"),
            serde_json::to_vec(&payer.to_bytes().as_slice()).unwrap(),
        )
        .unwrap();
        for command in [
            "build", "test", "idl", "client", "bench", "deploy", "upgrade", "verify",
        ] {
            let mut args = vec![command];
            match command {
                "deploy" | "upgrade" => args.extend([
                    "--cluster",
                    "localnet",
                    "--keypair",
                    "payer.json",
                    "--program-keypair",
                    "missing.json",
                ]),
                "verify" => args.extend([
                    "11111111111111111111111111111111",
                    "--cluster",
                    "http://127.0.0.1:0",
                ]),
                _ => {}
            }
            if flag {
                args.push("--strict");
            }
            let run = p.run(&args);
            let stderr = String::from_utf8_lossy(&run.stderr);
            assert!(
                !run.status.success()
                    && stderr.contains("logic.rt:2:5:")
                    && stderr.contains("unchecked"),
                "{case} {command}: {stderr}"
            );
            assert!(!p.0.join("target").exists());
        }
    }
}

#[test]
fn strict_flag_overrides_warn_and_preserves_previous_outputs() {
    let p = ProjectDir::new("previous", "warnings = \"warn\"");
    fs::create_dir_all(p.0.join("target/deploy")).unwrap();
    fs::create_dir_all(p.0.join("target/idl")).unwrap();
    let paths = ["target/deploy/demo.so", "target/idl/demo.json"];
    for path in paths {
        fs::write(p.0.join(path), "previous").unwrap();
    }
    fs::write(
        p.0.join("src/lib.rt"),
        "fn entrypoint() -> u64\n requires { false }\n ensures { false }\n{ 0 }",
    )
    .unwrap();
    let run = p.run(&["build", "--strict", "--quiet"]);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success() && run.stdout.is_empty());
    assert!(
        stderr.contains("lib.rt:2:2:") && stderr.contains("lib.rt:3:2:"),
        "{stderr}"
    );
    for path in paths {
        assert_eq!(fs::read(p.0.join(path)).unwrap(), b"previous");
    }
    assert!(!p.0.join("target/deploy/demo-keypair.json").exists());
}

#[test]
fn strict_flag_cannot_validate_an_external_artifact() {
    let p = ProjectDir::new("external", "");
    for args in [
        ["client", "--strict", "--idl", "external.json"],
        ["verify", "--strict", "--so", "external.so"],
    ] {
        let run = p.run(&args);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            !run.status.success() && stderr.contains("needs a source build"),
            "{stderr}"
        );
        assert!(!p.0.join("target").exists());
    }
}

#[test]
fn commands_never_reuse_an_idl_from_a_previous_program() {
    let p = ProjectDir::new("old-idl", "warnings = \"deny\"");
    let path = p.0.join("target/idl/demo.json");
    fs::write(p.0.join("src/lib.rt"),
        "#[accounts] struct Pay { #[signer] payer: Account } #[instruction(0)] fn pay(a: &Pay) -> u64 { 0 }"
    ).unwrap();
    for format in ["rattle", "anchor"] {
        let run = p.run(&["idl", "--format", format]);
        let text = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && text.contains("\"payer\""),
            "{format}: {text}"
        );
    }
    let old = fs::read(&path).unwrap();
    fs::write(p.0.join("src/lib.rt"), "fn entrypoint() -> u64 { 0 }").unwrap();
    for command in ["idl", "client", "bench"] {
        let run = p.run(&[command, "--strict"]);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            !run.status.success() && stderr.contains("has no IDL"),
            "{command}: {stderr}"
        );
    }
    assert!(!p.0.join("target/client/demo.ts").exists());
    fs::write(p.0.join("idl.json"), &old).unwrap();
    let hand = p.run(&["idl", "--strict"]);
    assert!(hand.status.success());
    assert_eq!(hand.stdout, old);
}

#[test]
fn a_new_project_treats_warnings_as_errors() {
    let p = ProjectDir::new("new", "");
    let new = p.run(&["new", "sample"]);
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let sample = ProjectDir(p.0.join("sample"));
    fs::write(
        sample.0.join("src/lib.rt"),
        "fn entrypoint() -> u64 requires { false } { 0 }",
    )
    .unwrap();
    let build = sample.run(&["build"]);
    assert!(
        !build.status.success() && String::from_utf8_lossy(&build.stderr).contains("unchecked")
    );
}

#[test]
fn prove_checks_the_project_without_a_build_or_a_keypair() {
    let p = ProjectDir::new("proof", "warnings = \"deny\"");
    let out = p.run(&["prove", "--function", "run"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains("no proof obligations"),
        "{err}"
    );
    for args in [
        vec![
            "prove",
            "--function",
            "logic::run",
            "--function",
            "logic::run",
        ],
        vec!["prove", "logic::run"],
        vec!["prove", "--function", "--emit-smt2"],
        vec!["prove", "--strict"],
        vec!["prove", "--emit-smt2", "a", "--emit-smt2", "b"],
    ] {
        let out = p.run(&args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && err.contains("rattle prove"),
            "{args:?}: {err}"
        );
    }
    fs::write(
        p.0.join("src/logic.rt"),
        "pub fn run() -> u64\n requires { missing > 0 }\n{ 0 }",
    )
    .unwrap();
    let out = p.run(&["prove", "--emit-smt2", "Invalid.smt2"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success()
            && err.contains("logic.rt:2:")
            && err.contains("unknown contract name"),
        "{err}"
    );
    assert!(!p.0.join("Invalid.smt2").exists());
    assert!(!p.0.join("target").exists());
}

#[test]
#[ignore = "needs Z3"]
fn proves_across_project_files_and_the_bundled_standard_library() {
    let p = ProjectDir::new("smt", "warnings = \"deny\"");
    let guide = include_str!("../../../docs/source-proofs.md");
    let mut snippets = guide
        .split("```rust\n")
        .skip(1)
        .map(|block| block.split_once("```").unwrap().0);
    fs::write(p.0.join("src/lib.rt"), snippets.next().unwrap()).unwrap();
    let source = snippets.next().unwrap();
    fs::write(p.0.join("src/logic.rt"), source).unwrap();
    let run = p.run(&[
        "prove",
        "--function",
        "logic::limit",
        "--emit-smt2",
        "Limit.smt2",
    ]);
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        stdout.contains("proved logic::limit")
            && stdout.contains("call sites only: rattle::math::min"),
        "{stdout}"
    );
    let proof = fs::read_to_string(p.0.join("Limit.smt2")).unwrap();
    let program = rattle_build::compile(&p.0.join("src/lib.rt")).unwrap();
    let hash = rattle_build::rattlec::sha256::digest(&program)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert!(proof.contains(&hash) && stdout.contains(&hash));
    assert!(!proof.contains(p.0.to_str().unwrap()));
    let strict = p.run(&["build"]);
    assert!(
        !strict.status.success() && String::from_utf8_lossy(&strict.stderr).contains("unchecked")
    );
    assert!(!p.0.join("target").exists());

    // The other helper has the same signature. The bounded result is now false.
    fs::write(
        p.0.join("src/logic.rt"),
        source.replace("math::min", "math::max"),
    )
    .unwrap();
    let run = p.run(&["prove", "--emit-smt2", "Wrong.smt2"]);
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(
        !run.status.success()
            && err.contains("logic.rt:2:5:")
            && err.contains("unproved logic::limit")
            && err.contains("bounded"),
        "{err}"
    );
    assert!(!p.0.join("Wrong.smt2").exists());
    assert!(!p.0.join("target").exists());
}

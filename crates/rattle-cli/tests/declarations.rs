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
    reject_commands("flag", "", Some("--strict"), "unchecked");
    reject_commands("project", "warnings = \"deny\"", None, "unchecked");
}

#[test]
#[ignore = "needs Z3"]
fn required_proof_failure_stops_every_source_build_before_side_effects() {
    reject_commands(
        "proof-flag",
        "warnings = \"deny\"",
        Some("--require-proofs"),
        "unproved logic::run",
    );
    reject_commands(
        "proof-config",
        "warnings = \"prove\"",
        None,
        "unproved logic::run",
    );
}

fn reject_commands(case: &str, settings: &str, flag: Option<&str>, reason: &str) {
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
        if let Some(flag) = flag {
            args.push(flag);
        }
        let run = p.run(&args);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            !run.status.success() && stderr.contains("logic.rt:2:5:") && stderr.contains(reason),
            "{case} {command}: {stderr}"
        );
        assert!(!p.0.join("target").exists());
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
        ["client", "--require-proofs", "--idl", "external.json"],
        ["verify", "--require-proofs", "--so", "external.so"],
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
fn proof_policy_is_unambiguous_and_cannot_succeed_without_obligations() {
    let p = ProjectDir::new("empty", "warnings = \"prove\"");
    fs::write(p.0.join("src/lib.rt"), "fn entrypoint() -> u64 { 0 }").unwrap();
    for (args, why) in [
        (vec!["build"], "no proof obligations"),
        (vec!["build", "--strict"], "conflicts"),
        (
            vec!["build", "--strict", "--require-proofs"],
            "one build policy",
        ),
        (
            vec!["build", "--require-proofs", "--strict"],
            "one build policy",
        ),
        (
            vec!["build", "--require-proofs", "--require-proofs"],
            "one build policy",
        ),
        (vec!["client", "--out", "--require-proofs"], "needs a value"),
        (vec!["build", "--function", "logic::run"], "unknown option"),
    ] {
        let output = p.run(&args);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && err.contains(why),
            "{args:?} {err}"
        );
        assert!(!p.0.join("target").exists());
    }
    fs::write(
        p.0.join("src/lib.rt"),
        "fn entrypoint() -> u64 ensures { true } { 0 }",
    )
    .unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_rattle"))
        .arg("build")
        .current_dir(&p.0)
        .env("PATH", &p.0)
        .output()
        .unwrap();
    assert!(!missing.status.success() && String::from_utf8_lossy(&missing.stderr).contains("Z3"));
    assert!(!p.0.join("target").exists());
}

#[test]
#[ignore = "needs Z3"]
fn proof_build_uses_current_modules_and_preserves_good_outputs() {
    let p = ProjectDir::new("required", "warnings = \"prove\"");
    fs::write(
        p.0.join("src/lib.rt"),
        r#"
        mod logic;
        #[accounts] struct View { #[signer] viewer: Account }
        #[instruction(0)] fn show(a: &View, x: u64) -> u64 { logic::run(x) }
    "#,
    )
    .unwrap();
    let helper = p.0.join("src/logic.rt");
    let good = "pub fn run(x: u64) -> u64 ensures same { result == x } { x }";
    fs::write(&helper, good).unwrap();
    let out = p.run(&["idl"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success()
            && stderr.contains("3 source obligations")
            && !stderr.contains("warning:"),
        "{stderr}"
    );
    assert!(serde_json::from_slice::<serde_json::Value>(&out.stdout).is_ok());
    let quiet = p.run(&["build", "--require-proofs", "--quiet"]);
    assert!(quiet.status.success() && quiet.stdout.is_empty() && quiet.stderr.is_empty());
    let read = || {
        [
            "deploy/demo.so",
            "deploy/demo-keypair.json",
            "idl/demo.json",
        ]
        .map(|path| fs::read(p.0.join("target").join(path)).unwrap())
    };
    let previous = read();
    let hash: String = rattle_build::rattlec::sha256::digest(&previous[0])
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert!(stderr.contains(&hash));
    for (src, why) in [
        (good.replace("result == x", "result > x"), "counterexample"),
        (format!("{good} ghost {{ ignored }};"), "ghost"),
        (
            format!("{good} pub fn skipped() -> u64 ensures {{ false }} {{ 0 }}"),
            "unproved logic::skipped",
        ),
    ] {
        fs::write(&helper, src).unwrap();
        let out = p.run(&["build", "--quiet"]);
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && text.contains(why), "{text}");
        assert!(
            read() == previous,
            "a failed proof replaced a build artifact"
        );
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
fn template_workflows_pin_the_cli_and_only_install_z3_where_needed() {
    let p = ProjectDir::new("ci", "");
    for name in ["fees", "counter"] {
        let new = p.run(&["new", name, "--template", name]);
        assert!(
            new.status.success(),
            "{}",
            String::from_utf8_lossy(&new.stderr)
        );
        let ci = fs::read_to_string(p.0.join(name).join(".github/workflows/ci.yml")).unwrap();
        let pin = match option_env!("RATTLER_REVISION") {
            Some(id) => format!("--rev {id}"),
            None => format!("--tag v{}", env!("CARGO_PKG_VERSION")),
        };
        assert!(ci.contains(&format!("{pin} rattle-cli")), "{ci}");
        assert_eq!(ci.contains("install -y z3"), name == "fees", "{ci}");
        assert!(
            !ci.contains("{{proof_setup}}") && !ci.contains("{{pin}}"),
            "{ci}"
        );
    }
}

#[test]
#[ignore = "needs Z3"]
fn fees_template_requires_a_valid_rounding_contract() {
    let parent = ProjectDir::new("fees", "");
    let new = parent.run(&["new", "quotes", "--template", "fees"]);
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let p = ProjectDir(parent.0.join("quotes"));
    let build = p.run(&["build"]);
    let report = String::from_utf8_lossy(&build.stderr);
    assert!(
        build.status.success() && report.contains("5 source obligations"),
        "{report}"
    );
    let program = p.0.join("target/deploy/quotes.so");
    let original = fs::read(&program).unwrap();
    let path = p.0.join("src/lib.rt");
    let src = fs::read_to_string(&path).unwrap();
    fs::write(&path, src.replace("bps_up", "bps_down")).unwrap();
    let broken = p.run(&["build"]);
    let error = String::from_utf8_lossy(&broken.stderr);
    assert!(
        !broken.status.success()
            && error.contains("ensures covers")
            && error.contains("counterexample"),
        "{error}"
    );
    assert!(fs::read(program).unwrap() == original);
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
fn checks_rounding_contracts_against_the_bundled_math_module() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../std/tests/programs/math_proofs.rt");
    let build =
        rattle_build::build(&source, "math", rattle_build::WarningPolicy::RequireProofs).unwrap();
    let proof = build.proof.unwrap();
    assert_eq!(proof.proved.len(), 41, "{:?}", proof.proved);
    assert!(proof.outside.is_empty());
    assert!(build.warnings.is_empty());
    for name in [
        "half_up",
        "narrow",
        "min",
        "max",
        "bps_up",
        "bps_down",
        "mul_div_up",
        "mul_div_down",
        "mul_div_up_128",
        "mul_div_down_128",
    ] {
        assert!(
            proof.helpers.contains(&format!("rattle::math::{name}")),
            "{:?}",
            proof.helpers
        );
    }
}

#[test]
#[ignore = "needs Z3"]
fn identifies_the_input_that_used_to_abort_integer_square_root() {
    let project = ProjectDir::new("estimate", "warnings = \"prove\"");
    let proofs = include_str!("../../../std/tests/programs/math_proofs.rt");
    fs::write(project.0.join("src/lib.rt"), proofs).unwrap();
    let dir = project.0.join("src/rattle");
    fs::create_dir(&dir).unwrap();
    let math = include_str!("../../../std/rattle/math.rt");
    fs::write(
        dir.join("math.rt"),
        math.replace("x / 2 + x % 2", "(x + 1) / 2"),
    )
    .unwrap();
    let output = project.run(&["build"]);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{error}");
    assert!(
        error.contains("unproved estimate") && error.contains(&format!("x = {}", u128::MAX)),
        "{error}"
    );
    assert!(!project.0.join("target").exists());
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

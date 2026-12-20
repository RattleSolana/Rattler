# Proving a project helper

`rattle prove` reads the source named in `Rattle.toml` with the same
module loader as `rattle build`, including the built-in `rattle` and
`rattlec` libraries. It checks pure source contracts locally. No wallet,
project keypair, deployment or cluster connection is needed.

Install [Z3](https://github.com/Z3Prover/z3) and check that
`z3 -version` works from your shell.

## Try it in a scratch project

Run `rattle new proof-example --template blank`. In the new project,
use this as `src/lib.rt`.

```rust
mod rattle;
mod logic;

fn entrypoint() -> u64 {
    if logic::limit(101, 100) == 100 { 0 } else { 1 }
}
```

Create `src/logic.rt` with the function to check.

```rust
pub fn limit(x: u64, cap: u64) -> u64
    ensures bounded { result ≤ cap ∧ result ≤ x }
    ensures attained { result ≡ x ∨ result ≡ cap }
{
    crate::rattle::math::min(x, cap)
}
```

From the project directory, run the following command.

```sh
rattle prove --function logic::limit --emit-smt2 RattleProof.smt2
```

The report covers four obligations. It gives a witness for the input
domain, checks arithmetic and the function call, and proves both
postconditions. `rattle::math::min` is checked at this call site. The
entrypoint lies outside the selected scope.

Replace `math::min` with `math::max` and run `rattle prove`. The bounded
result no longer follows. The diagnostic points to `ensures bounded` in
`src/logic.rt`. The [CLI tests](../crates/rattle-cli/tests/declarations.rs)
run both versions against the bundled library.

## What success covers

Without `--function` the command checks all functions with `requires`,
`ensures`, `#[total]` or `#[never_panics]`. Selection takes a fully
qualified name and follows calls, including the preconditions of
annotated callees. A helper's own `requires` clauses remain assumptions
for callers outside that scope. The compiler needs a concrete input
satisfying them and proves the conclusions for **all** such inputs.

The supported subset includes `u64` and `bool`, checked arithmetic,
comparisons, immutable bindings, conditional expressions and acyclic
pure calls. Unsupported constructs, unrelated build warnings, a missing
witness, an empty scope or a proof failure stop the command. A solver
timeout or an inconclusive result also fails the command.

The optional SMT-LIB file includes the input hashes, source model,
queries and the digest of the ordinary optimized program. Choose a
fresh name for each export. Recheck the queries with
`z3 -smt2 RattleProof.smt2`. See the
[compiler proof guide](https://github.com/RattleSolana/rattlec/blob/5f2bfc3c0967b9103b782235d6552bd7cc6d0a15/docs/PROOFS.md)
for the grammar, trusted components and manual replay steps.

## How this fits the build

| Command | What it checks |
|---|---|
| `rattle prove` | The selected source properties. It leaves `target/` alone. |
| `rattle build --strict` | All build warnings are errors, including proof annotations. A previous proof never suppresses them. |
| `rattle test` | Project tests against the compiled program in the VM, subject to the project's build policy. |
| `rattle verify` | Whether a deployed program matches the expected bytes. |

Proofs run independently of `warnings = "deny"`. A project retaining
annotations for ordinary builds can explicitly select `warnings = "warn"`
and review the warnings. No contract inserts executable checks. Keep
runtime guards and [account checks](security-model.md) in the program.
The model excludes code generation, VM execution and external callers.

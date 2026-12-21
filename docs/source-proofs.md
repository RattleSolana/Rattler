# Proving a project helper

`rattle prove` reads the source named in `Rattle.toml` with the same
module loader as `rattle build`, including the built-in `rattle` and
`rattlec` libraries. It checks pure source contracts locally. No wallet,
project keypair, deployment or cluster connection is needed.

Install [Z3](https://github.com/Z3Prover/z3) and check that
`z3 -version` works from your shell.

## Require proofs on every build

Create a project with `rattle new quotes --template fees` and run
`rattle build` inside it. Its [configuration](../templates/fees/Rattle.toml)
sets `warnings = "prove"` under `[program]`. For an existing project,
`rattle build --require-proofs` enables the same policy for one command.

The build checks all annotated functions in the sources used for the
program and IDL. It requires at least one proof obligation. An unchecked
warning, a failed property, a missing solver or an inconclusive result
stops the build before replacing any output. A previous successful build
can still be on disk. Always check the exit status.

## Integer square root

The first estimate in [`isqrt`](../std/rattle/math.rt) once used
`(x + 1) / 2`. That fails at the largest `u128` because the addition
overflows before division. The new `half_up` computes `x / 2 + x % 2`.

The [source test](../std/tests/programs/math_proofs.rt) checks that
doubling the estimate covers the input and that any smaller integer
would fall short. It also checks that the arithmetic completes. When
the [regression test](../crates/rattle-cli/tests/declarations.rs)
restores the old expression in a temporary copy, the build stops with
the following counterexample.

```text
x = 340282366920938463463374607431768211455
```

To reproduce both checks from a checkout of Rattler, run

```sh
cargo test --release --locked -p rattle-cli --test declarations -- --ignored
(cd std/tests && cargo test --release --locked --test std integer_square_root)
```

The proof covers the initial estimate. The [VM test](../std/tests/tests/std.rs)
executes the entire square-root loop on 13 inputs and compares each
result with Rust's integer square root. The proof fixture also checks
rounding, narrowing, minimum and maximum across ten math helpers in total.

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

The supported subset includes `u64`, `u128`, `bool`, unsigned casts,
checked arithmetic, abort guards,
comparisons, immutable bindings, conditional expressions and acyclic
pure calls. Unsupported constructs, unrelated build warnings, a missing
witness, an empty scope or a proof failure stop the command. A solver
timeout or an inconclusive result also fails the command.

The optional SMT-LIB file includes the input hashes, source model,
queries and the digest of the ordinary optimized program. Choose a
fresh name for each export. Recheck the queries with
`z3 -smt2 RattleProof.smt2`. See the
[compiler proof guide](https://github.com/RattleSolana/rattlec/blob/35110d3c13d1686f3be198c75ee42656a5c41c5f/docs/PROOFS.md)
for the grammar, trusted components and manual replay steps.

## How this fits the build

| Command | What it checks |
|---|---|
| `rattle prove` | The selected source properties. It leaves `target/` alone. |
| `rattle build --require-proofs` | All annotated functions in the build, using Z3. A successful build emits the program and any declared IDL. |
| `rattle build --strict` | All build warnings are errors, including proof annotations. A previous proof never suppresses them. |
| `rattle test` | Project tests against the compiled program in the VM, subject to the project's build policy. |
| `rattle verify` | Whether a deployed program matches the expected bytes. |

The standalone `prove` command never changes the project's policy.
A proof never inserts executable checks. Keep runtime guards and
[account checks](security-model.md) in the program.
The model excludes code generation, VM execution and external callers.

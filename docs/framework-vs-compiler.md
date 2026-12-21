# Framework and compiler

Rattle is two projects.

**[rattlec](https://github.com/RattleSolana/rattlec)** is the
compiler: Rattle source in, an sBPF program out. It owns the language:
syntax, types, checked arithmetic, structs and modules, what's an error,
and everything that must be decided while compiling, such as
declarations the compiler checks or generates code from.

**Rattler** (this repository) is the framework: what you use to write,
test, ship and call programs. It has no language features of its own.

| | Where | Why there |
|---|---|---|
| The language, its checks, errors and builtins | compiler | they decide what a program means |
| Declarations that generate code (account checks, dispatch, error enums) | compiler | Rattle has no user macros, so code that writes code lives in the compiler |
| Writing the IDL from those declarations | compiler | only the compiler sees them |
| The standard library (`std/rattle`) | Rattler | ordinary Rattle code: anyone could write it, and it changes faster than the language |
| `rattle new / build / test / deploy / verify` | Rattler | tools around the compiler |
| Clients from the IDL | Rattler | they read the IDL, whoever wrote it |
| Templates and this guide | Rattler | |

Because the standard library is plain Rattle, you can read it, copy it,
or replace it: put your own `rattle/` folder next to `src/lib.rt` and
`mod rattle;` loads that instead of the built-in copy.

## The compiler inside `rattle`

`rattle` uses the compiler as a library, pinned to one commit of
rattlec in Rattler's `Cargo.toml`. That's what makes builds
reproducible: one `rattle` version, one compiler, the same bytes. A new
Rattler release moves the pin forward after the full test suite (the
standard library in the VM, every template, the clients) passes on it.

## Executable declarations and specifications

Every template uses `#[accounts]` groups and `#[instruction(N)]` handlers.
The compiler generates the dispatcher, the checks on loaded accounts and
the IDL. Rattler uses that build's IDL, including its error names and
messages, for clients, tests and benchmarks. A program with a manual
entry point may supply its own `idl.json`. An old file in `target/idl`
cannot substitute for either.

The compiler accepts specifications such as `requires` and `ensures`.
It issues a warning at each unchecked annotation. The framework reports
those warnings even for quiet builds, and takes the policy from
`[program]` in `Rattle.toml`.

| Setting | Build result on a warning |
|---|---|
| `warnings = "deny"` (most templates) | Fail before writing the program, IDL or keypair |
| `warnings = "warn"` or no setting (existing projects) | Show the warning and continue |
| `warnings = "prove"` (fees template) | Require a nonempty set of proven source contracts and reject remaining warnings |
| `--strict` | Deny warnings for one build. Conflicts with a project that requires proofs. |
| `--require-proofs` | Check every annotated function and reject other warnings for one build |

The framework uses the same policy for commands that build as part of
another operation. An external program or IDL has no source diagnostics,
so `verify --so` and `client --idl` reject both policy flags. Strict mode
does not prove source properties. To enforce a rule, use a
[declared check](accounts.md#declaring-them-instead) or write the guard
in the handler and test both outcomes.

[`rattle prove`](source-proofs.md) uses the compiler's source model and
the same module loader as the framework's build. It can run in a strict
project without producing deployment artifacts. The existing `verify`
command compares bytes with a deployment.

The [security model](security-model.md) describes what the checks cover.
`rattle::accounts::adopt` makes the loaded accounts available to standard
library calls. `begin` remains available for programs that read their own
input.

See [ROADMAP.md](../ROADMAP.md).

# Framework and compiler

Rattle is two projects.

**[Rattle-Svm](https://github.com/RattleSolana/Rattle-Svm)** is the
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
Rattle-Svm in Rattler's `Cargo.toml`. That's what makes builds
reproducible: one `rattle` version, one compiler, the same bytes. A new
Rattler release moves the pin forward after the full test suite (the
standard library in the VM, every template, the clients) passes on it.

## Today, and next

The compiler has `#[accounts]` declarations (checks generated from a struct
of accounts), `#[instruction(N)]` dispatch and IDL output. So:

* `rattle build` writes the compiler's IDL for a program that declares its
  instructions, and falls back to a hand-kept idl.json otherwise;
* the counter template is declared; the token and amm templates still
  spell out their checks with `rattle::accounts`, and move over as the
  declarations cover program addresses and token accounts;
* `rattle::accounts::adopt` lets declared handlers use the standard
  library's calls; `begin` and friends stay, for programs that want to do
  it by hand.

Coming in the compiler: `#[error]` enums, whose codes and messages the IDL
will carry into clients. The heap is shared: the standard library uses its
first 2 KiB, the declarations its last 2 KiB.

See [ROADMAP.md](../ROADMAP.md).

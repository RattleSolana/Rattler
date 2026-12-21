<p align="center">
  <img src="assets/rattler.svg" alt="Rattler: a pixel-art coiled rattlesnake" width="240">
</p>

<h1 align="center">Rattler</h1>

<p align="center">
  <strong>Build, test and verify Solana programs written in Rattle.</strong>
</p>

<p align="center">
  <a href="https://github.com/RattleSolana/Rattler/actions/workflows/ci.yml"><img src="https://github.com/RattleSolana/Rattler/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/RattleSolana/rattlec"><img src="https://img.shields.io/badge/compiler-rattlec-d36a45" alt="Compiler: rattlec"></a>
  <img src="https://img.shields.io/badge/network-devnet-d36a45" alt="Network: devnet">
</p>

Rattler packages the [rattlec compiler](https://github.com/RattleSolana/rattlec)
with a standard library, project templates, generated TypeScript clients
and a test harness that runs your compiled program in Solana's VM.

```console
cargo install --locked --git https://github.com/RattleSolana/Rattler rattle-cli

rattle new my-amm --template amm
cd my-amm
rattle test                           # build, then tests in Solana's VM
rattle deploy --cluster devnet --keypair payer.json
rattle verify <program-id> --cluster devnet
rattle client                         # target/client/my-amm.ts
```

**Start with the [five-minute tutorial](docs/tutorial.md)**, then the [guide](docs/README.md).

The [compiler comparison](benchmarks/) rebuilds every template with
rattlec v0.4.0 and the pinned compiler. The eight existing programs
shrank by 6.1% in total. The new fees program stayed the same size.

## Check the arithmetic before you build

The [fees template](templates/fees) quotes a fee in basis points.
With [Z3](https://github.com/Z3Prover/z3) installed, try this in a new
directory using the CLI built from the current source.

```sh
rattle new quotes --template fees
cd quotes
rattle build
rattle test
rattle test --ts
```

The build checks that the fee rounds up to the smallest whole unit
covering the exact charge and never exceeds the amount. Change `bps_up`
to `bps_down` in `src/lib.rt` and rebuild. The compiler prints a failing
input and leaves the previous program intact. Restore `bps_up` to pass.

The VM tests exercise the compiled code, including the signature and
rate checks. The TypeScript client decodes the resulting event. See
[how to reproduce a real overflow](docs/source-proofs.md#integer-square-root)
in the standard library.

## What's here

| | |
|---|---|
| [`crates/rattle-cli`](crates/rattle-cli) | the `rattle` command |
| [`crates/rattle-build`](crates/rattle-build) | building with the standard library, and the IDL; the only crate that uses the compiler |
| [`std/`](std) | the standard library: accounts, program addresses, calls to the system program, SPL Token and associated token accounts, token layouts, rounding maths, logging; with its tests in Solana's VM |
| [`templates/`](templates) | `counter`, `blank`, `fees`, `token`, `amm`, `escrow`, `vault`, `staking` and `multisig`, with Rust and TypeScript tests and compute baselines |
| [`clients/`](clients) | tests of the generated TypeScript clients |
| [`docs/`](docs) | the guide |

## The commands

| | |
|---|---|
| `rattle new <name> [--template counter\|blank\|fees\|token\|amm\|escrow\|vault\|staking\|multisig]` | a project: Rattle.toml, src/lib.rt, tests, README; every template declares its accounts and instructions, so the compiler writes the IDL |
| `rattle build [--strict\|--require-proofs] [--quiet]` | compiles to `target/deploy/<name>.so`; makes the program's keypair on first build; checks and copies the IDL |
| [`rattle prove [--function module::name] [--emit-smt2 Proof.smt2]`](docs/source-proofs.md) | checks pure source contracts locally with Z3 |
| `rattle test` | builds, then runs the project's tests (litesvm) against the build |
| `rattle deploy --cluster devnet --keypair payer.json` | deploys with the upgradeable loader, or upgrades if the program exists; mainnet only with `--i-know-this-is-mainnet` |
| `rattle verify <program-id> --cluster devnet` | downloads the deployed program and compares it byte for byte with the build |
| `rattle authority show\|transfer --to <address>\|make-immutable` | who can upgrade a deployed program; hand that on or give it up, with the program's address typed back to confirm ([going to mainnet](docs/going-to-mainnet.md)) |
| `rattle client` | a TypeScript client for `@solana/web3.js` from the IDL |
| `rattle upgrade --cluster devnet --keypair payer.json` | like deploy, but refuses a program that isn't deployed yet |
| `rattle idl [--format anchor] [--out file]` | builds, then prints (or writes) the IDL; `--format anchor` in Anchor's format, for Codama and Anchor's client generators |
| `rattle fmt [--check]` | formats the project's `.rt` files |
| `rattle lsp` | the language server for editors: errors as you type, hover, go to definition (the VS Code extension runs it) |
| `rattle keys` | the program's id |
| `rattle clean [--all]` | removes build output, keeping the program keypair (its address) |
| `rattle doctor` | reports the compiler revision and checks Cargo, Rust, Node, Z3 and the Solana CLI |

## Build policy

Each source build reads `warnings` from `[program]` in `Rattle.toml`.

| Policy | Effect |
|---|---|
| `"warn"` or omitted | Report unchecked contracts and account warnings on stderr, including with `--quiet`. |
| `"deny"` | Reject every warning. Most templates use this setting. |
| `"prove"` | Require Z3 to check every annotated function and reject remaining warnings. An empty proof scope fails. The fees template uses this setting. |

Use `--strict` or `--require-proofs` for a single run. These flags apply to
`build`, `test`, `bench`, `idl`, `client`, `deploy`, `upgrade` and `verify`
when they compile source. Use [`rattle prove`](docs/source-proofs.md)
to check a specific function or save the solver queries without a build.
Contracts generate no runtime checks.

For executable rules, see [Accounts](docs/accounts.md#declaring-them-instead)
and the [security model](docs/security-model.md).

## Rattler and the compiler

[rattlec](https://github.com/RattleSolana/rattlec) is the compiler:
the language, its checks, and code generated from declarations. Rattler is
everything around it, and has no language features of its own; see
[Framework and compiler](docs/framework-vs-compiler.md).

`rattle` has the compiler built in, pinned to one commit of rattlec
(`[workspace.dependencies]` in [Cargo.toml](Cargo.toml)), so a given
`rattle` always builds the same bytes from the same source: that is what
makes `rattle verify` work. To move to a newer compiler, change `rev`
there, run `cargo update -p rattlec` here and in `std/tests`, and run every
check below.

When the CLI is built from a Git checkout, generated CI installs the
same commit from Rattler. Use a published commit before sharing a
generated workflow. For builds from a release archive without Git
metadata, the workflow uses the matching version tag.

## Checks

```console
cargo test --release --locked -- --include-ignored  # includes the Z3 checks
(cd std/tests && cargo test --release --locked)  # the standard library in the VM
for t in counter blank fees token amm escrow vault staking multisig; do
  rattle new my-$t --template $t && (cd my-$t && rattle test && rattle test --ts && rattle bench --baseline bench.json)
done
(cd clients && npm ci && npm test)               # the generated clients
```

CI runs all of them on every push.

## Status

> **Security: upgrade to v0.2.0.** Projects made from an earlier
> template can be blocked by anyone who prefunds an account's address,
> and the staking and multisig templates had more; see the
> [changelog](CHANGELOG.md#020-2026-12-19), which says what to change in
> an existing project. v0.1.0's generated `Account<T>` checks didn't
> distinguish account types of the same size (fixed in v0.1.1).

Young and unaudited. The templates show the checks a program needs, and
their tests try to break them, but use devnet until you've had your own
program reviewed.

Licensed under [Apache-2.0](LICENSE).

<p align="center">
  <img src="assets/rattler.svg" alt="Rattler: a pixel-art coiled rattlesnake" width="240">
</p>

<h1 align="center">Rattler</h1>

<p align="center">
  <strong>Write Solana programs in Rattle: small, cheap, checked by default, and verifiable byte for byte.</strong>
</p>

<p align="center">
  <a href="https://github.com/RattleSolana/Rattler/actions/workflows/ci.yml"><img src="https://github.com/RattleSolana/Rattler/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/RattleSolana/rattlec"><img src="https://img.shields.io/badge/compiler-rattlec-d36a45" alt="Compiler: rattlec"></a>
  <img src="https://img.shields.io/badge/network-devnet-d36a45" alt="Network: devnet">
</p>

The framework for writing Solana programs in
[Rattle](https://github.com/RattleSolana/rattlec): a `rattle` command
that makes, builds, tests, deploys and verifies programs, a standard
library, TypeScript clients, and templates.

```console
cargo install --locked --git https://github.com/RattleSolana/Rattler rattle-cli

rattle new my-amm --template amm      # or counter, token, escrow, vault, staking, multisig
cd my-amm
rattle test                           # build, then tests in Solana's VM
rattle deploy --cluster devnet --keypair payer.json
rattle verify <program-id> --cluster devnet
rattle client                         # target/client/my-amm.ts
```

**Start with the [five-minute tutorial](docs/tutorial.md)**, then the [guide](docs/README.md).

## What's here

| | |
|---|---|
| [`crates/rattle-cli`](crates/rattle-cli) | the `rattle` command |
| [`crates/rattle-build`](crates/rattle-build) | building with the standard library, and the IDL; the only crate that uses the compiler |
| [`std/`](std) | the standard library: accounts, program addresses, calls to the system program, SPL Token and associated token accounts, token layouts, rounding maths, logging; with its tests in Solana's VM |
| [`templates/`](templates) | `counter`, `token`, `amm`, `escrow`, `vault`, `staking`, `multisig`: what `rattle new` makes, each with attack tests in Rust, a TypeScript example and a compute-unit baseline |
| [`clients/`](clients) | tests of the generated TypeScript clients |
| [`docs/`](docs) | the guide |

## The commands

| | |
|---|---|
| `rattle new <name> [--template counter\|blank\|token\|amm\|escrow\|vault\|staking\|multisig]` | a project: Rattle.toml, src/lib.rt, tests, README; every template declares its accounts and instructions, so the compiler writes the IDL |
| `rattle build [--strict] [--quiet]` | compiles to `target/deploy/<name>.so`; makes the program's keypair on first build; checks and copies the IDL |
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
| `rattle doctor` | checks cargo, rustc, node and the Solana CLI |

## Build warnings

A `requires` or `ensures` clause describes an intended property. The
ordinary build generates no proof or runtime check from it. It reports
each unchecked annotation and each unused account group, including in
imported files. Warnings go to standard error even with `--quiet`.

New projects set `warnings = "deny"` under `[program]` in `Rattle.toml`.
Projects without this setting default to `"warn"`. Use `rattle build --strict`
or `rattle test --strict` to reject every warning on a single run. The same
flag works on source builds for `bench`, `idl`, `client`, `deploy`, `upgrade`
and `verify`. An existing IDL or program supplied with `client --idl` or
`verify --so` cannot be checked for source warnings.

Run [`rattle prove`](docs/source-proofs.md) separately for pure functions.
It checks callee preconditions and postconditions in the source model
and leaves the project's build policy unchanged.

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

A generated project's CI installs the release tag matching the CLI's
version. When testing unreleased templates, use the same locally built
CLI for creation and tests. Before publishing, check that the new CLI
tag includes support for the settings in the generated `Rattle.toml`.

## Checks

```console
cargo test --release --locked                    # the tool and the IDL
(cd std/tests && cargo test --release --locked)  # the standard library in the VM
for t in counter token amm escrow vault staking multisig; do   # each template, as a user gets it
  rattle new my-$t --template $t && (cd my-$t && rattle test)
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

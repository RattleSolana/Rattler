# Getting started

Five minutes from nothing to a program on devnet. For the same, step by
step with real output, see the [tutorial](tutorial.md).

## Install

You need Rust (rustup). Then:

```console
cargo install --locked --git https://github.com/RattleSolana/Rattler rattle-cli
```

That installs `rattle`. It has the Rattle compiler built in, so there is
nothing else to install.

Or download `rattle` from the
[releases](https://github.com/RattleSolana/Rattler/releases), for Linux
(x86_64), macOS (Apple silicon) or Windows (x86_64), unpack it, and put it
on your PATH. `rattle test` still needs Rust: the tests are a Rust crate.
`rattle doctor` checks what's there.

### Your editor

`editors/vscode/` is a VS Code extension: highlighting, snippets, errors
as you type, hover, go to definition, format on save (`rattle fmt`), and
build errors in the Problems panel. Other editors can run `rattle lsp`, a
language server on standard input and output. Each
[release](https://github.com/RattleSolana/Rattler/releases) attaches it as a
`.vsix`: install it with **Extensions: Install from VSIX...**.

## Make a project

```console
rattle new my-counter               # or --template token, amm, escrow, vault
cd my-counter
```

```
my-counter/
  Rattle.toml        the program's name, root file, test command
  src/lib.rt         the program
  tests/             tests in Solana's VM (litesvm)
  README.md
```

## Build and test

```console
rattle build     # target/deploy/my-counter.so, and its address
rattle test      # build, then cargo test --release in tests/
```

The counter project rejects compiler warnings through `warnings = "deny"` under
`[program]` in `Rattle.toml`. For older projects use `rattle test --strict`
to try the same policy. An unchecked `requires` or `ensures` needs an
executable check if the program relies on it. See the
[security model](security-model.md). To check a pure helper's contract
separately, try [`rattle prove`](source-proofs.md).

To check source contracts on every build, install Z3 and run
`rattle new quotes --template fees` in a fresh directory. This template
sets `warnings = "prove"` and checks an example fee calculation against
its rounding rules. Run `rattle test` inside `quotes` to execute it in
the VM as well.

The first build makes `target/deploy/my-counter-keypair.json`: the
program's address. Keep it, and keep it out of git (the project's
.gitignore does): it is what lets you upgrade the same program later.

The first `rattle test` compiles litesvm, which takes a minute or two;
after that, tests start in seconds.

## Deploy to devnet

```console
solana-keygen new -o payer.json         # or use a wallet you have
solana airdrop 2 $(solana-keygen pubkey payer.json) --url devnet
rattle deploy --cluster devnet --keypair payer.json
```

Deploying the counter costs about 0.02 SOL in rent (most of it back if you
close the program). Run `rattle deploy` again after a change to upgrade the
program in place.

## Verify

```console
rattle verify <program-id> --cluster devnet
```

downloads the deployed program and compares it byte for byte with what your
source builds to. Rattle builds are reproducible, so anyone with the source
and the same `rattle` can check a deployment.

## Talk to it from TypeScript

```console
rattle client            # target/client/my-counter.ts
```

gives functions that build each instruction and decode each account, for
`@solana/web3.js`. See [Clients and the IDL](clients.md).

## Next

* [Accounts](accounts.md): reading accounts and checking them.
* [Program addresses](pdas.md).
* [Calling other programs, and tokens](cpi-and-tokens.md).
* [Testing](testing.md), [Deploying and verifying](deploying-and-verifying.md).
* [Framework and compiler](framework-vs-compiler.md): what's where, and why.
* The language itself: [LANGUAGE.md](https://github.com/RattleSolana/rattlec/blob/main/docs/LANGUAGE.md) in rattlec.

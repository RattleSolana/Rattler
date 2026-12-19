# Getting started

Five minutes from nothing to a program on devnet.

## Install

You need Rust (rustup). Then:

```console
cargo install --locked --git https://github.com/RattleSolana/Rattler rattle-cli
```

That installs `rattle`. It has the Rattle compiler built in, so there is
nothing else to install. (Prebuilt binaries for Linux, macOS and Windows
will be attached to Rattler's releases from the first tagged version.)

## Make a project

```console
rattle new my-counter               # or --template token, amm, escrow, vault
cd my-counter
```

```
my-counter/
  Rattle.toml        the program's name, root file, test command
  src/lib.rt         the program
  idl.json           its interface, for clients (token and amm; the
                     counter declares its instructions, and the
                     compiler writes its IDL)
  tests/             tests in Solana's VM (litesvm)
  README.md
```

## Build and test

```console
rattle build     # target/deploy/my-counter.so, and its address
rattle test      # build, then cargo test --release in tests/
```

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
* The language itself: [LANGUAGE.md](https://github.com/RattleSolana/Rattle-Svm/blob/main/docs/LANGUAGE.md) in Rattle-Svm.

# The Rattler guide

Rattler is the framework for writing Solana programs in Rattle: the
`rattle` tool, a standard library, TypeScript clients and templates, on the
[rattlec](https://github.com/RattleSolana/rattlec) compiler.

## Start here

* **[Tutorial: a program in five minutes](tutorial.md).** A counter, a new
  instruction and its test, a client, then devnet and byte-for-byte
  verification, with the real output of each step.
* **[Getting started](getting-started.md).** Installing, the project
  layout, and each command in turn.

## Writing programs

| | |
|---|---|
| [Accounts](accounts.md) | declaring accounts and what the compiler checks; reading and writing account data |
| [Program addresses](pdas.md) | seeds, finding and checking addresses, signing with them |
| [Calling other programs, and tokens](cpi-and-tokens.md) | the system program, SPL Token and Token-2022, associated token accounts, sysvars, the compiler's typed helpers |
| [The standard library](../std/README.md) | each module of `mod rattle;` |

## Shipping them

| | |
|---|---|
| [Building from requirements](building-from-requirements.md) | one path from a spec to a reviewed program: the `blank` template's spec, model, differential and attack tests, and review checklist |
| [Worked example: vesting](worked-example-vesting.md) | that path followed for a real program, from a spec to a filled-in review |
| [Testing](testing.md) | tests in Solana's VM with litesvm, and attack tests |
| [Deploying and verifying](deploying-and-verifying.md) | devnet, upgrades, and proving a deployed program is your source |
| [Going to mainnet](going-to-mainnet.md) | a checklist: audit, upgrade authority, verifiable build, RPC, monitoring, bug bounty |
| [Clients and the IDL](clients.md) | the IDL the compiler writes, and the TypeScript client made from it |
| [Security model](security-model.md) | what the generated checks guarantee, and what is left to you |

## Background

* [Framework and compiler](framework-vs-compiler.md): what lives in
  Rattler, what in the compiler, and why.
* [Coming from Anchor](coming-from-anchor.md): each Anchor attribute and
  its Rattler equivalent, and what isn't supported yet.

## The templates

`rattle new <name> --template <t>` makes each of these, with its tests:

| Template | Shows |
|---|---|
| `counter` | declared accounts and instructions, an `#[error]` enum, the IDL |
| [`fees`](../templates/fees) | [required source proofs](source-proofs.md) for rounding, signed requests, a typed quote event and VM tests |
| `blank` | the start of a program built from requirements: `spec.md`, a reference model, a differential test against it, attack tests, `REVIEW.md` ([the path](building-from-requirements.md)) |
| `token` | an SPL token whose mint authority is a program address; only the program's upgrade authority may create it |
| `amm` | a constant-product pool: vaults, signed transfers, rounding in the pool's favour |
| `escrow` | a token swap between two people, through a vault the program owns; attack tests |
| `vault` | SOL that unlocks at a time, from the clock sysvar; attack tests |
| `staking` | staking a mint for rewards per second: a reward-per-token accumulator, u128 maths, a cooldown; attack tests |
| `multisig` | m-of-n owners approve a stored call to another program, which the multisig's vault signs; cancel and close give the rent back; accounts after the declared ones; attack tests |

## The commands

`rattle help` lists them: `new`, `build`, `test`, `bench`, `deploy`,
`upgrade`, `verify`, `authority`, `client`, `idl`, `fmt`, `lsp`, `keys`,
`clean`, `doctor`. A mistyped command
gets a suggestion.

Rattler is young and unaudited: use it on devnet, and read the
[README](../README.md#status)'s status first.

# Changelog

## Unreleased

On Rattle-Svm 201c5d2 (not to be released on: see its security fixes).

* Templates declare their program addresses (`#[seeds]`), mints and token
  accounts, and type addresses as `Pubkey`: the token template's hand
  checks are all gone, and the vault's address check is the compiler's.
  The counter's error is now `NotTheAuthority` (the compiler's check 2010
  is `WrongAuthority`).
* Clients: `find<Account>Address` for every declared program address, and
  instructions derive seeded accounts left out; `pubkey` fields are
  `PublicKey`s.
* Standard library: `rent_exempt` is the runtime's exact minimum
  (`sol::rent_minimum`); `pda::with_bump` signs with an address the
  compiler checked.
* Release workflow: `macos-latest`; v0.1.0's macOS job never started, so
  it has Linux and Windows binaries only.

## 0.1.0 (2026-12-19)

The first release, on Rattle-Svm 96d7187.

* Docs: a [five-minute tutorial](docs/tutorial.md) with real output (new,
  a mistake the compiler catches, a test, the IDL and client, devnet deploy
  and verify), and a new guide index. `rattle client` and `rattle doctor`
  print paths relative to where you are.

* The `token` and `amm` templates now declare their accounts and
  instructions and name their errors in `#[error]` enums, like the others:
  the compiler writes their IDLs, so they no longer keep an `idl.json`, and
  failures log the error's name. Their program addresses and token
  accounts are still checked by hand, until the compiler can declare them.
  Their errors' codes are now 6000 onward. Until the compiler's IDL has a
  pubkey type and error messages, their clients read keys as 32 bytes and
  errors by name only.

* Templates: `escrow` (a token swap between two people, through a vault
  owned by the escrow's program address) and `vault` (SOL that unlocks at a
  time, read from the clock sysvar), both on declared accounts and
  `#[error]` enums, with attack tests: paying into the taker's own account,
  the wrong mint, a fake escrow or vault, a fake clock, someone else
  cancelling or withdrawing, emptying a vault below its rent.
* Standard library: `token_close_account`. `rent_exempt`'s documentation
  now says what it is: enough for any cluster's rent, more than the minimum
  where rent is lower (`sysvar::minimum_balance` gives the exact minimum).

* Standard library: `token_transfer_checked` and `token_mint_to_checked`,
  for SPL Token or Token-2022; `rattle::sysvar` reads the clock (slot,
  epoch, Unix time) and rent (the rent-exempt minimum) from their accounts.
  Tested in the VM against both token programs and the runtime's sysvars.

* `rattle upgrade` (deploy, but only over a program already deployed),
  `rattle idl`, `rattle keys`, `rattle clean` (keeps the program keypair)
  and `rattle doctor`. A mistyped command gets a suggestion, and errors and
  `doctor` use colour in a terminal (not with NO_COLOR).

* Compiler pinned to Rattle-Svm `96d7187` (enums and `match`, `#[error]`
  enums, `for` loops, array fields). The counter template's error is an
  `#[error]` enum, so its name is in the IDL and the log.
* Generated clients: `fetchX(connection, address)` for every account type,
  and `explainError(e)`, which names the program error behind whatever
  web3.js threw.

The framework moves into its own repository, from Rattle-Svm.

* `rattle`: `new` (counter, token and amm templates), `build`, `test`,
  `deploy` (upgradeable loader; upgrades in place; mainnet only with an
  explicit flag), `verify` (byte-for-byte against the deployed program) and
  `client`.
* The standard library: `accounts`, `pda`, `cpi`, `token`, `math`,
  `logging`, tested in Solana's VM; built into `rattle`, so `mod rattle;` is
  all a program needs. `accounts::rent_exempt`.
* A draft IDL format and TypeScript client generation for `@solana/web3.js`.
* Templates: a counter with an authority, an SPL token minted through a
  program address, and a constant-product pool of two SPL tokens.
* The guide, in docs/.
* The compiler is pinned to Rattle-Svm 94f8aad, with declared accounts and
  instructions: `rattle build` writes the compiler's IDL for programs that
  declare them, and reads a hand-kept idl.json otherwise. The IDL reader
  takes both dialects; clients fill in accounts whose address the IDL fixes.
* The counter template is declared (`#[accounts]`, `#[instruction(N)]`),
  and uses the standard library through `accounts::adopt`.

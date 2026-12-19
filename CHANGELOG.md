# Changelog

## Unreleased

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

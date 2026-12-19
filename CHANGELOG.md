# Changelog

## Unreleased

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

# Roadmap

## Next

* **The compiler's declarations, the rest of the way.** Declared accounts,
  dispatch and the compiler's IDL are in (the counter template uses them).
  Next: move the token and amm templates over as declarations cover program
  addresses and token accounts, and carry `#[error]` enums' messages into
  clients when they land.
* **First release.** Tag v0.1.0: binaries for Linux, macOS and Windows from
  the release workflow, and an install line that doesn't need Rust.
* **Devnet in CI.** Deploy a template, verify it and call it through its
  generated client, on a schedule.

## Then

* More of SPL Token (close, freeze, Token-2022's extensions) and the
  associated token program in `std`.
* `rattle test` for Node tests out of the box (the generated client against
  litesvm).
* A Rust client from the IDL.
* Templates: an escrow, a vesting schedule, a staking pool.
* `rattle verify` against a release: build with a named `rattle` version.

## Not planned

* Language features in the framework. Rattle has no user macros; code that
  writes code belongs in the compiler.

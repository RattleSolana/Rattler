# Roadmap

## In the current tree

* All eight templates use declared accounts and generated IDLs. The
  TypeScript clients include the program's named errors. The test command
  supports both Rust and Node.
* Builds report unchecked specifications. New projects reject warnings
  by default. See the [build policy](docs/framework-vs-compiler.md).

## Next

* **Devnet in CI.** Deploy a template, verify it and call it through its
  generated client, on a schedule.

## Then

* More of SPL Token (close, freeze, Token-2022's extensions) and the
  associated token program in `std`.
* A Rust client from the IDL.
* A vesting template based on the existing example.
* `rattle verify` against a release: build with a named `rattle` version.

## Not planned

* Language features in the framework. Rattle has no user macros; code that
  writes code belongs in the compiler.

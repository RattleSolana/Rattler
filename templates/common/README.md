# {{name}}

A Solana program written in [Rattle](https://github.com/RattleSolana/rattlec),
made with [Rattler](https://github.com/RattleSolana/Rattler) from the
`{{template}}` template.

```console
rattle build                                  # target/deploy/{{name}}.so
rattle test                                   # build, then the tests in Solana's VM
rattle test --ts                              # the TypeScript tests (tests/ts), through the client
rattle bench --baseline bench.json            # compute units per instruction, against bench.json
rattle deploy --cluster devnet --keypair <payer.json>
rattle verify <program-id> --cluster devnet   # deployed bytes == this source?
rattle client                                 # TypeScript client from the IDL
```

The project sets `warnings = "deny"` in `Rattle.toml`. Its builds fail
on unused account groups, unchecked specifications and other compiler
warnings. Write runtime rules as executable checks. For example,
`#[signer]` checks a signature, `#[has_one(authority)]` compares a stored
authority with that account, and a handler can reject a zero amount.
A `requires` or `ensures` clause adds no runtime check. To check pure
helpers at build time, install Z3 and use `rattle build --require-proofs`
after adding contracts. See the [proof guide](https://github.com/RattleSolana/Rattler/blob/main/docs/source-proofs.md).

* `src/lib.rt`: the program. `mod rattle;` loads Rattler's standard library.
* The IDL (`target/idl/{{name}}.json`, for clients; `rattle idl` prints
  it): the compiler writes it from the program's declarations
  (`#[accounts]`, `#[instruction(N)]`, `#[error]`). A program that parses
  its input by hand keeps an `idl.json` instead, which `rattle build`
  checks and copies.
* `tests/`: tests in litesvm, with mainnet's features; `tests/ts/`, the
  same in TypeScript through the generated client.
* `bench.json`: the compute units each instruction used, which CI
  (`.github/workflows/ci.yml`) checks with `rattle bench`. Save a new one
  with `rattle bench --save bench.json` after a change you mean.
* `target/deploy/{{name}}-keypair.json`: the program's address, made by the
  first build. Keep it (and don't commit it) to upgrade the same program.

Not audited. Try it on devnet first.

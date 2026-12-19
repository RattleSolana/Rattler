# {{name}}

A Solana program written in [Rattle](https://github.com/RattleSolana/Rattle-Svm),
made with [Rattler](https://github.com/RattleSolana/Rattler) from the
`{{template}}` template.

```console
rattle build                                  # target/deploy/{{name}}.so
rattle test                                   # build, then the tests in Solana's VM
rattle deploy --cluster devnet --keypair ~/.config/solana/id.json
rattle verify <program-id> --cluster devnet   # deployed bytes == this source?
rattle client                                 # TypeScript client from idl.json
```

* `src/lib.rt`: the program. `mod rattle;` loads Rattler's standard library.
* The IDL (`target/idl/{{name}}.json`, for clients): the compiler writes it
  when the program declares its instructions (`#[accounts]`,
  `#[instruction(N)]`); otherwise `rattle build` copies `idl.json`, which
  you keep in step with the program.
* `tests/`: tests in litesvm, with mainnet's features.
* `target/deploy/{{name}}-keypair.json`: the program's address, made by the
  first build. Keep it (and don't commit it) to upgrade the same program.

Not audited. Try it on devnet first.

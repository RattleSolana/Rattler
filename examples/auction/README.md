# auction

An English auction of one lot of an SPL token, for SOL: bids rise by a
minimum step above a reserve, a bid near the end extends it, outbid
bidders take their SOL back themselves, and anyone can settle once it
ends (the winner gets the tokens, the seller the SOL) or return an unsold
lot. Every account closes, its rent back to whoever paid it.

The second pilot of [building a program from
requirements](../../docs/building-from-requirements.md), made from the
`blank` template, in order:

* [REQUIREMENTS.md](REQUIREMENTS.md): what a customer asked for, one
  paragraph.
* [spec.md](spec.md): the rules, invariants and threats.
* [model/](model/): the reference model, in plain Rust.
* [src/lib.rt](src/lib.rt): the program, in Rattle.
* [tests/](tests/): the spec's examples, the program against the model on
  random sequences, an attack test for each threat, and a TypeScript test
  through the generated client.
* [REVIEW.md](REVIEW.md): the review checklist, filled in.
* [PROCESS-NOTES.md](PROCESS-NOTES.md): what each step took, the two bugs
  the tests and the review found, and where the docs and the template
  didn't help.

Not audited. One independent review (no critical, high or medium findings; its two Low are fixed, see REVIEW.md); devnet only.

A Solana program written in [Rattle](https://github.com/RattleSolana/rattlec),
made with [Rattler](https://github.com/RattleSolana/Rattler).

```console
rattle build                                  # target/deploy/auction.so
rattle test                                   # build, then the tests in Solana's VM
rattle test --ts                              # the TypeScript tests (tests/ts), through the client
rattle bench --baseline bench.json            # compute units per instruction, against bench.json
rattle deploy --cluster devnet --keypair ~/.config/solana/id.json
rattle verify <program-id> --cluster devnet   # deployed bytes == this source?
rattle client                                 # TypeScript client from the IDL
```

* `src/lib.rt`: the program. `mod rattle;` loads Rattler's standard library.
* The IDL (`target/idl/auction.json`, for clients; `rattle idl` prints
  it): the compiler writes it from the program's declarations
  (`#[accounts]`, `#[instruction(N)]`, `#[error]`). A program that parses
  its input by hand keeps an `idl.json` instead, which `rattle build`
  checks and copies.
* `tests/`: tests in litesvm, with mainnet's features; `tests/ts/`, the
  same in TypeScript through the generated client.
* `bench.json`: the compute units each instruction used, which CI
  (`.github/workflows/ci.yml`) checks with `rattle bench`. Save a new one
  with `rattle bench --save bench.json` after a change you mean.
* `target/deploy/auction-keypair.json`: the program's address, made by the
  first build. Keep it (and don't commit it) to upgrade the same program.

Not audited. Try it on devnet first.

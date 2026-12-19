# vesting

Rattler's worked example: a vesting program built from a spec through the
`blank` template's whole process. A grantor locks SPL tokens for a
beneficiary in up to eight tranches, each released at its own slot; the
beneficiary claims what has unlocked, the grantor can take back what
hasn't, and a grant with nothing left locked closes, its rent back to the
grantor.

The walk-through, step by step, is
[docs/worked-example-vesting.md](../../docs/worked-example-vesting.md).
Read the files in the order they were written:

1. [`spec.md`](spec.md): what it must do, with ids (R-n, INV-n, ATK-n).
2. [`model/src/lib.rs`](model/src/lib.rs): the spec in plain Rust.
3. [`tests/tests/`](tests/tests): the spec's examples (`program.rs`), the
   program against the model (`differential.rs`), and the attacks
   (`attacks.rs`); [`tests/ts/`](tests/ts), through the generated client.
4. [`src/lib.rt`](src/lib.rt): the program.
5. [`REVIEW.md`](REVIEW.md): the checklist, filled in, with what an
   independent review of the first version found and what changed.

It uses rattlec 0.4.0's `List<T, N>` of held structs, `for x in`, and
the compiler's typed CPI helpers (`rattlec/token.rt`), which Rattler
serves beside the program.

```console
rattle test                          # build, then the tests in Solana's VM
rattle test --ts                     # the TypeScript test, through the client
rattle bench --baseline bench.json   # compute units per instruction
DIFF_CASES=500 rattle test differential
```

An example: not deployed and not audited.

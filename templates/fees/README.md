# {{name}}

Quote a fee in basis points, rounded up to the next whole unit. The viewer
signs the request. The program emits a `Quoted` event and moves no funds.

Install [Z3](https://github.com/Z3Prover/z3) and check that `z3 -version`
works. This project uses `warnings = "prove"` in `Rattle.toml`.

```sh
rattle build
rattle test
rattle test --ts
rattle bench --baseline bench.json
```

## Try a change

In `src/lib.rt`, change `bps_up` to `bps_down` and run `rattle build`.
Rounding down breaks the `covers` rule. With an amount of 1 and a rate
of 1 basis point it would charge zero. The compiler reports a failing
input and leaves the last successful build intact. Restore `bps_up`
and rebuild before using the program.

The proof covers `fee` for rates up to 10,000 basis points. The handler
enforces that limit at runtime. The Rust tests compare the compiled code
with integer division in the VM and check invalid rates and missing
signatures. The TypeScript tests use the generated client to read events.
The [source proof guide](https://github.com/RattleSolana/Rattler/blob/main/docs/source-proofs.md)
explains the scope of the checks.

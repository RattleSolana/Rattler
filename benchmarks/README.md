# How the compiler changes a Rattler program

![Program size reductions for eight Rattler templates, with values in the table below](program-size.png)

We built the same template sources with
[rattlec v0.4.0](https://github.com/RattleSolana/rattlec/tree/v0.4.0)
and [`35110d3`](https://github.com/RattleSolana/rattlec/commit/35110d3c13d1686f3be198c75ee42656a5c41c5f).
The eight existing templates produced **6.1% less sBPF program data in total**.
That is 417,200 bytes across eight programs, down from 444,472 bytes.
The new fees example has the same size and median compute cost on both.

For the eight existing templates, 24 of 33 instruction types used fewer
median compute units (CU) and nine were unchanged. We measured **562
successful calls per compiler** for these templates. The fees example
adds 48 calls and one unchanged instruction type.

| Template | v0.4.0 bytes | 35110d3 bytes | Reduction | Calls per compiler | Lower median CU | Same median CU |
|---|---:|---:|---:|---:|---:|---:|
| counter | 17,384 | 16,224 | 6.7% | 12 | 1 | 1 |
| blank | 19,576 | 17,752 | 9.3% | 224 | 1 | 2 |
| token | 72,056 | 66,848 | 7.2% | 20 | 4 | 0 |
| amm | 58,200 | 55,624 | 4.4% | 21 | 4 | 0 |
| escrow | 70,112 | 64,016 | 8.7% | 15 | 3 | 0 |
| vault | 36,760 | 34,680 | 5.7% | 25 | 2 | 1 |
| staking | 104,472 | 98,672 | 5.6% | 199 | 7 | 1 |
| multisig | 65,912 | 63,384 | 3.8% | 46 | 2 | 4 |
| fees | 15,552 | 15,552 | 0.0% | 48 | 0 | 1 |

For example, initializing the counter went from 3,286 to 2,973 CU.
Incrementing it stayed at 559 CU. In escrow, the median cost of taking
an offer went from 6,191 to 6,028 CU. See [results.json](results.json)
for all program hashes, counts, minima, medians and maxima.

## Method

[compare.mjs](compare.mjs) creates each project once and gives both
compilers its source and the same standard library. Both use their
default optimizer. The candidate output must match the program produced
by the pinned Rattler build byte for byte. The fees project also checks
its source contracts during that Rattler build.

The same Rust test suite runs against each program in LiteSVM 0.18.4
with mainnet features and reproducible test keys. The harness records
compute units for successful transactions. Each measurement goes to
the first instruction for the tested program. We use the lower middle
observation for an even number of samples, just like `rattle bench`.
Every instruction needs at least one sample and the call counts must match.

These results describe these test workloads. The three smaller standalone
[rattlec benchmarks](https://github.com/RattleSolana/rattlec/tree/eee9c6d/benchmarks)
showed no change in program size or compute between the same revisions.
The measurements say nothing about transaction throughput or network fees.

## Reproduce

Run the following from this Rattler checkout with Rust, Node 22 or later
and Z3 installed. The two compiler binaries are installed under `target`.

```sh
cargo build --release --locked
cargo install --locked --git https://github.com/RattleSolana/rattlec --tag v0.4.0 --root target/before --bin rattlec rattlec
cargo install --locked --git https://github.com/RattleSolana/rattlec --rev 35110d3c13d1686f3be198c75ee42656a5c41c5f --root target/after --bin rattlec rattlec
node benchmarks/compare.mjs target/before/bin/rattlec target/after/bin/rattlec > target/comparison.json
diff -u benchmarks/results.json target/comparison.json
```

The runner builds projects in a temporary directory and removes them
afterwards. Set `CARGO_TARGET_DIR` to reuse compiled test dependencies.
No deployment, cluster or payer is needed.

To regenerate the figure from the recorded results, run
`node benchmarks/chart.mjs | rsvg-convert -o benchmarks/program-size.png`.
The table includes exact byte counts before rounding.

# Testing

A project's `tests/` is a Rust crate that runs the built program in
[litesvm](https://github.com/LiteSVM/litesvm), a fast in-process Solana VM,
with mainnet's features (which include SPL Token and the associated token
account program). `rattle test` builds the program, then runs
`cargo test --release` in `tests/` with `RATTLE_PROGRAM` set to the built
`.so`.

```rust
let mut svm = LiteSVM::new().with_mainnet_features();
let id = Address::new_unique();
svm.add_program(id, &std::fs::read(std::env::var("RATTLE_PROGRAM")?)?)?;
```

The templates' tests are the place to start: each has a small harness
(`send`, helpers per instruction) and tests of both what should work and
what must be refused.

## What to test

The checks are the program. For each instruction, test that it refuses:

* a signer that didn't sign;
* an account owned by someone else, holding data that would pass if it
  were trusted (`refuses_a_fake_config` in the token template);
* the wrong program address, the wrong vault, a vault the wrong way round
  (`refuses_vaults_that_arent_the_pools` in the amm template);
* an account passed twice (the library refuses these; worth one test);
* instruction data of the wrong length;
* arithmetic at the edges: `u64::MAX`, zero, an empty pool.

Assert the custom error code (`Custom(5)`), not just that it failed: a
test that passes because the transaction failed for another reason proves
nothing.

## Setting up state

litesvm lets a test write any account directly (`svm.set_account`). The amm
template makes its SPL mints and token accounts that way, which is quicker
than creating them through transactions. To test the program the way it's
really called, go through instructions.

## Changing the command

`Rattle.toml`'s `[test] command` is what `rattle test` runs in `tests/`;
point it at anything (a Node script, a shell script) that reads
`RATTLE_PROGRAM`.

## The standard library's own tests

`std/tests` in Rattler runs every module of the standard library in the VM:
maths at its edges, account parsing after resizes, refused duplicates and
fake programs, and an SPL Token flow end to end.

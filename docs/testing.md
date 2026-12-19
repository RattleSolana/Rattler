# Testing

A project's `tests/` is a Rust crate that runs the built program in
[litesvm](https://github.com/LiteSVM/litesvm), a fast in-process Solana VM,
with mainnet's features (which include SPL Token and the associated token
account program). `rattle test` builds the program, then runs
`cargo test --release` in `tests/` with `RATTLE_PROGRAM` set to the built
`.so`.

```rust
let mut svm = LiteSVM::new().with_mainnet_features();
let id = harness::address();
harness::add_program(&mut svm, id);
```

`tests/src/lib.rs` is the harness every project gets: `add_program`
loads the program, `send` sends a transaction (and records its compute
units for `rattle bench`), and `keypair` and `address` make keys that are
the same on every run, so a program address's bump, and the compute units
its check takes, don't change between runs. The templates' tests are the
place to start: each has helpers per instruction and tests of both what
should work and what must be refused.

## TypeScript tests

`rattle test --ts` runs the TypeScript tests in `tests/ts/` instead: it
builds the program, writes the generated client to `tests/ts/client.ts`,
installs `tests/ts/package.json`'s packages the first time, and runs each
`*.test.ts` with Node's test runner (Node 22.6 or later runs TypeScript
itself). The tests use the client the way an app would, against the
program in litesvm's Node bindings:

```ts
const { svm, programId } = setup();           // tests/ts/harness.ts
const owner = funded(svm);
const r = send(svm, open(programId, { owner: owner.publicKey }, { unlockAt }), [owner]);
assert.equal(!r.ok && r.name, "StillLocked"); // the error's name, from the client
```

`tests/ts/harness.ts` has `setup`, `funded`, `send` (success, or the
error's code and name), `account`, `setAccount`, and SPL Token fixtures
(`putMint`, `putTokenAccount`, `ata`, `tokenAmount`). Each template has an
example. litesvm's Node bindings are built for Linux and macOS, not
Windows.

## Compute units: `rattle bench`

`rattle bench` runs the tests and reports, for each instruction, how many
times the tests called it successfully and the compute units it used
(min, median, max), and the program's size:

```console
$ rattle bench
  instruction           calls    min CU    median    max CU
  open                      9      4138      5638     10138
  deposit                  10      1800      1800      1800
  withdraw                  3      2533      2533      7033
```

The spread within one instruction is mostly the program-address checks:
finding an address's bump costs about 1,500 units per try, and the number
of tries depends on the keys. With the harness's keys it is the same on
every run.

`rattle bench --save bench.json` keeps a run; `rattle bench --baseline
bench.json` compares with it and fails if an instruction's median, or the
program's size, grew more than `--max-regression` percent (5 by default).
`--json` prints the run as JSON. Every template comes with its
`bench.json`, and with a GitHub Actions workflow
(`.github/workflows/ci.yml`) that runs `rattle test` and `rattle bench
--baseline bench.json`: after a change you mean, save a new baseline and
commit it.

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
nothing. Which code an account gets when several checks would fail
depends on their order: see [Accounts](accounts.md).

A failure with no code (the runtime refusing an unbalanced instruction,
a system account left below rent, a call to another program) is
explained only in its logs: `harness::last_failure()` returns the last
failed transaction's error and logs, and `RATTLE_LOGS=1 rattle test`
prints every failed transaction's (shown for the tests that fail).

## Lamports, exactly

A program that holds SOL is tested best with every lamport accounted for.
Pay fees from a key of their own (the blank template's `T` has one,
`fees`), take rents from the VM
(`svm.minimum_balance_for_rent_exemption(len)`), and model the rent rule:
a system account holds none or at least an empty account's rent. The
[auction example](../examples/auction/) compares every balance exactly
after every step of its differential test.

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

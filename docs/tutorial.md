# Tutorial: a program in five minutes

From nothing to a tested program on devnet, verified byte for byte. Every
output below is real, from one session (trimmed where marked; your
addresses will differ). You need Rust and the `rattle` tool (see
[Getting started](getting-started.md#install)); the Solana CLI only to
deploy.

## 1. A project

```console
$ rattle new hello
created hello/ from the counter template: a counter only its authority can add to: declared accounts and instructions, and an IDL the compiler writes
next: cd hello && rattle test
$ cd hello
```

`src/lib.rt` is the program: a counter, created by its authority, which
only that authority may add to. Its accounts are declared, so the compiler
checks them and writes the dispatch:

```rust
#[accounts]
struct Increment {
    // Account<Counter>: owned by this program, with a Counter's worth of data.
    #[writable]
    counter: Account<Counter>,
    #[signer]
    authority: Account,
}

#[instruction(1)]
fn increment(a: &Increment, amount: u64) -> u64 {
    if !key_eq(a.counter.authority.as_ptr(), a.authority.key.as_ptr()) {
        return CounterError::NotTheAuthority;
    }
    // Checked: adding past u64::MAX aborts the transaction.
    a.counter.count += amount;
    log_u64(a.counter.count, 0, 0, 0, 0);
    0
}
```

## 2. Build and test

```console
$ rattle build
IDL target/idl/hello.json (from the program's declarations)
built target/deploy/hello.so (15672 bytes)
program id 2wMBHxD9GzWFBmfsT6kT2UjhhWRCCQGz9xrRqowM9Uvd (from target/deploy/hello-keypair.json)
$ rattle test
running `cargo test --release` in tests/
    Finished `release` profile [optimized] target(s) in 2m 25s
running 6 tests
test refuses_a_counter_it_doesnt_own ... ok
test counts ... ok
test only_the_authority_adds ... ok
test refuses_an_unsigned_authority_and_a_fake_system_program ... ok
test refuses_bad_instruction_data ... ok
test overflow_aborts ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

(Trimmed.) The first `rattle test` compiles the test harness, litesvm, once:
about two and a half minutes. After that a run takes seconds. The tests run
the built program in Solana's VM, with mainnet's features.

## 3. A new instruction

Add a `reset` to the end of `src/lib.rt`, with a mistake in it: the
counter isn't declared `#[writable]`.

```rust
#[accounts]
struct Reset {
    counter: Account<Counter>,
    #[signer]
    authority: Account,
}

/// Sets the counter back to zero; only its authority may.
#[instruction(2)]
fn reset(a: &Reset) -> u64 {
    if !key_eq(a.counter.authority.as_ptr(), a.authority.key.as_ptr()) {
        return CounterError::NotTheAuthority;
    }
    a.counter.count = 0;
    0
}
```

```console
$ rattle build
rattle: …/hello/src/lib.rt:103:21: writing a field needs a `&mut Counter`, not a `&Counter`
    |
103 |     a.counter.count = 0;
    |                     ^
```

An account not checked writable is read-only in the program, so the write
doesn't compile; on chain it would have failed. Add `#[writable]` above
`counter`, then a test to `tests/tests/program.rs`, using the helpers
already there:

```rust
#[test]
fn only_the_authority_resets() {
    let mut t = setup();
    let counter = Keypair::new();
    t.initialize(&counter).unwrap();
    let payer = t.payer.insecure_clone();
    t.increment(&counter.pubkey(), &payer, 5).unwrap();
    let reset = |who: &Keypair| vec![AccountMeta::new(counter.pubkey(), false), AccountMeta::new_readonly(who.pubkey(), true)];
    // A stranger can't.
    let stranger = Keypair::new();
    t.svm.airdrop(&stranger.pubkey(), 1_000_000_000).unwrap();
    let err = t.send(vec![2], reset(&stranger), &[&stranger]).unwrap_err();
    assert!(err.contains("error: NotTheAuthority"), "{err}");
    // The authority can.
    t.send(vec![2], reset(&payer), &[&payer]).unwrap();
    assert_eq!(t.count(&counter.pubkey()), 0);
}
```

```console
$ rattle test
IDL target/idl/hello.json (from the program's declarations)
built target/deploy/hello.so (17592 bytes)
running `cargo test --release` in tests/
test only_the_authority_resets ... ok
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

(Trimmed; 2.8 seconds in all.) A failed check logs the error's name, which
is what the test looks for: `error: NotTheAuthority`.

## 4. The IDL and a client

The compiler described the new instruction in the IDL:

```console
$ rattle idl
```
```json
{
  "name": "reset",
  "discriminator": 2,
  "accounts": [
    { "name": "counter", "signer": false, "writable": true, "owner": "program", "data": "Counter" },
    { "name": "authority", "signer": true, "writable": false }
  ],
  "args": []
}
```

(One instruction of three shown.) A TypeScript client for
`@solana/web3.js` comes from it:

```console
$ rattle client
wrote target/client/hello.ts (3 instructions, 1 account type, 11 errors)
```

It has `reset(programId, { counter, authority }, {})`, `fetchCounter`, and
`explainError`, which turns a failed transaction back into
`NotTheAuthority`. See [Clients and the IDL](clients.md).

## 5. Devnet, and proof it's this source

```console
$ rattle deploy --cluster devnet --keypair payer.json
buffer GWfQFjKRjJtVXWtTBPhDNyUK6tQdKQ1fx2oRq67YakeP created
17592 bytes written
deployed 2wMBHxD9GzWFBmfsT6kT2UjhhWRCCQGz9xrRqowM9Uvd
transaction 5uTDZGdptBACsbZ39HxtwL1ETJgrnndEZYUgAum8Cz9gwAavA5H7u8cqtcnWoZX1g122kRXbHQq1XnjbQxQWJfRa
check it: rattle verify 2wMBHxD9GzWFBmfsT6kT2UjhhWRCCQGz9xrRqowM9Uvd --cluster devnet
$ rattle verify 2wMBHxD9GzWFBmfsT6kT2UjhhWRCCQGz9xrRqowM9Uvd --cluster devnet
✓ match: all 17592 bytes match; upgrade authority: …
```

The deploy took about a minute and a half. `rattle verify` downloads the
deployed program and compares it with a fresh build of this source: the
compiler is deterministic, so anyone with the source and the same `rattle`
can check the program on chain is this code. Later changes go out with
`rattle upgrade`, which refuses a program that isn't deployed yet.

## Next

* `rattle new my-escrow --template escrow` (or `vault`, `token`, `amm`):
  larger programs, with attack tests.
* [Accounts](accounts.md), [Program addresses](pdas.md), and
  [Calling other programs](cpi-and-tokens.md).
* `rattle doctor` if something's off with the toolchain.

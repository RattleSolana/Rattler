# Building a program from requirements

One path from "here is what it must do" to a program someone can review,
the same every time. Each step leaves a file behind, and each file answers
to the one before it:

```text
spec.md  ->  model/  ->  src/lib.rt  ->  tests/ (examples, differential, attacks)  ->  REVIEW.md
 what        the same     the program     each checked against the others              what a
 it must     in plain                                                                  person
 do          Rust                                                                      checks
```

The `blank` template starts a project with all of it in place, wired
together and passing, around a small example (a tally an admin adds to and
takes from, up to a cap). You replace the example step by step; the tests
tell you when the pieces disagree.

```console
rattle new my-program --template blank
cd my-program
rattle test          # the examples, the differential test, the attacks
```

```text
my-program/
  spec.md                       1. the requirements
  model/src/lib.rs              2. the reference model
  src/lib.rt                    3. the program
  tests/tests/program.rs        4. the spec's examples
  tests/tests/differential.rs   5. the program against the model
  tests/tests/attacks.rs        6. the attacks
  tests/tests/common/mod.rs        what the tests share
  tests/ts/program.test.ts         the program through its client
  REVIEW.md                     7. the review checklist
  bench.json                       compute units, for CI
```

[`examples/vesting`](../examples/vesting) went all the way through it: a
grantor's tokens released to a beneficiary in up to eight tranches, from a
spec to a filled-in `REVIEW.md`. [The worked example](worked-example-vesting.md)
walks through it step by step.

Not audited; neither is anything this produces. The path makes a program
easier to get right and to review. An external audit before mainnet is
still the last step.

## 1. The spec (`spec.md`)

Write what the program must do before writing it. The template's
`spec.md` has the sections to fill in, each a question the spec has to
answer:

1. **Purpose**: who uses it, for what, and what it holds.
2. **Actors**: every kind of key that signs, and what it's trusted with.
   Anyone not listed is an attacker.
3. **State**: every account the program owns, with its address. Say why
   the address is unique and why no one can create it first: seeds made
   only of public values (two mints, a constant) let anyone take them.
4. **Instructions**: for each, the accounts, the arguments, the rules in
   the order they're checked, and the errors.
5. **Invariants**: what's true after every instruction, whatever was sent.
6. **Threats**: what an attacker would try, and which rule stops it.
7. **Out of scope**: what it deliberately doesn't do.
8. **Examples**: concrete cases, each of which becomes a test.
9. **Open questions**: the program isn't ready for review while there are
   any.

Then answer the design questions the template's section 6 lists: closing
and rent (and whether anything left at a reused address can be mistaken
for new), stuck funds (including what anyone can send straight to the
program's accounts), lifetime counters, collections that fill up,
external authorities, recipients that can't be paid, and deadlines or
limits that can be extended (counting one party under several keys).
They're `REVIEW.md`'s questions, asked here because the answers shape the
state and the rules. In the [auction pilot](../examples/auction/), each
of the four bugs found after the spec was written was one of these
questions the spec hadn't answered.

Give every rule an id: `R-1` for rules, `INV-1` for invariants, `ATK-1`
for threats. The model, the program and the tests cite them, so a reviewer
can go from a sentence of the spec to the line that enforces it and the
test that proves it.

## 2. The reference model (`model/`)

The spec again, as a plain Rust library: the state as ordinary structs and
maps, and one function, `apply`, that takes an instruction and either
changes the state or returns why it can't. There's no Solana in it: no
accounts, bytes or signatures. It's the version of the program you can
read in one sitting and believe.

* Write the rules in the spec's order, and check them in the order the
  program will: the account checks the compiler generates first (they run
  as the accounts load), then the handler's.
* No clever encodings: if the model and the program disagree, it should
  be because the program is wrong.
* Check every sum, as the program does. Rattle's arithmetic aborts on an
  overflow; Rust's `+` in a release build wraps, so a model with plain
  `+` holds a wrapped number where the program stopped. Return
  `Error::Aborted` (its code is `None`: an abort has none) and the
  differential test fails if the model ever does, since the spec should
  say nothing overflows.
* Store what's outstanding, not lifetime totals. A total that only grows
  (everything ever deposited) overflows through cycles of deposit and
  withdrawal even when no balance is large. The vesting example's first
  version kept one, and an independent review found it.
* Each error has the program's code (`Error::code`): the spec's errors
  from 6000 in the order of the program's `#[error]` enum, and the
  compiler's generated checks (`rattle idl` lists them) for the rules the
  program declares instead of writing.
* `check_invariants` checks every invariant over the whole state.

`cargo test --manifest-path model/Cargo.toml` runs the model's own tests:
the spec's examples, against the model alone.

## 3. The program (`src/lib.rt`)

Now write the program. Declare what can be declared, and the compiler
writes and checks it:

| The spec says | Write |
|---|---|
| a key must sign | `#[signer]` |
| an account of a type, owned by the program | `Account<T>` |
| the account at an address from seeds | `#[seeds(..)]` |
| create it, paid by someone | `#[init(payer = p)]` (tolerates a prefunded address) |
| a stored key must match an account passed | `#[has_one(field, E::X)]` |
| a condition on an account | `#[constraint(cond, E::X)]` |
| close it, rent to someone | `#[close(to = d)]` |
| an error | a variant of the `#[error]` enum, in the spec's order |
| a record inside an account | a `#[repr(C)]` struct as a field: read and written in place |
| up to N of something in an account | `List<T, N>`, `T` a number, `Pubkey` or `#[repr(C)]` struct; `push`, `push_zeroed`, `swap_remove`, `contains`, `l[i]` |
| for each of them | `for x in a.acct.list { .. }` (a struct element is a reference: assigning to it changes the account) |
| only SPL Token, not Token-2022 | `token::require_classic(a.token_program as u64)` |
| move tokens, a program address signing | `token::transfer_checked(.., cpi::signer_for(n, a.program_id, key))` |

The last two come from the compiler's typed CPI helpers, which Rattler
serves beside your program (see
[Calling other programs](cpi-and-tokens.md#the-compilers-typed-helpers)):

```rust
#[path = "rattlec/cpi.rt"] mod cpi;
#[path = "rattlec/token.rt"] mod token;
```

A list's N is the account's size and the bound of every loop over it:
the spec states it, a full list is a rule with its own error (check
`len()` before `push`; an unchecked `push` on a full list aborts), and the
benchmark's worst case is measured with the list full.

Write the rest in the handlers, and cite the spec's id beside each rule.
See [Accounts](accounts.md), [Program addresses](pdas.md) and
[Calling other programs](cpi-and-tokens.md).

## 4. The examples (`tests/tests/program.rs`)

One test per example in the spec, through the real program in Solana's VM
(litesvm, with mainnet's features). They show the program does what the
spec says in the cases someone thought of.

## 5. The differential test (`tests/tests/differential.rs`)

This covers the cases nobody thought of. It generates random sequences of
instructions, from several signers, on their own accounts and on each
other's, with amounts chosen near the edges (0, 1, the cap, one past what's
held). Each step goes through both the model and the program. After every
step, the test checks that:

* the results match: both succeeded, or both failed with the same code;
* every account holds what the model holds;
* the model's invariants hold.

Draw amounts at the edges of what the program accepts, not only of what
the spec names: 0, 1, all an account holds and one more, and the edges of
a u64 (`u64::MAX`, just past half of it), with an actor holding nearly
all of a mint whose supply is `u64::MAX`. A model and a program that agree
on small numbers can disagree near the top.

A program that holds or moves SOL needs its lamports compared exactly,
and that takes three things. A separate key pays every transaction's
fee (the template's `T::send` does this), so an actor's lamports change
only by what the program does. The rents come from the VM
(`svm.minimum_balance_for_rent_exemption`), passed into the model. And
the model knows the runtime's rent rule: a system account can't be left
with fewer lamports than an empty account's rent (890,880) unless it has
none, and the refusal has no error code (the test sees `Err(None)`). The
[auction example](../examples/auction/)'s model has all three.

A failure with no error code says why only in its logs:
`harness::last_failure()` has the last failed transaction's, which the
template's differential test prints, and `RATTLE_LOGS=1 rattle test`
prints every failed one's.

Set the slot before anything that depends on it. litesvm doesn't start at
slot 0 (the TypeScript one starts at slot 479,520,000), so an unlock "in
the future" at slot 10 is long past.
`harness::warp(&mut svm, slot)` (and `warp(svm, slot)` in `tests/ts`)
moves the clock and checks it got there.

A failure prints the case's seed, the step, and every step before it:

```text
seed 0, step 3: the program and the model disagree
  0: signer 1 on 1's tally: Sub(1000000000000) -> model Err(Some(2004)), program Err(Some(2004))
  1: signer 0 on 0's tally: Open -> model Ok(()), program Ok(())
  2: signer 2 on 2's tally: Add(1) -> model Err(Some(2004)), program Err(Some(2004))
  3: signer 0 on 0's tally: Add(1000000000000) -> model Ok(()), program Err(Some(6001))
```

(That one is an off-by-one, `>=` for `>` in the cap check, planted to show
the test catches it.) `DIFF_SEED=0 rattle test differential` replays that
case alone; `DIFF_CASES=1000 rattle test differential` runs more cases
than the quick default.

To adapt it to your spec, change two functions: `pick`, which chooses an
instruction and its arguments, and `run`, which sends that instruction to
the program. Then compare whatever state your spec has. A disagreement is
a bug in the program, the model or the spec. Find out which, and fix it
there.

A comparison only says something about the outcomes it reaches. Count
them (each instruction's success, and each error), and fail if one the
spec names is never reached: then a `pick` that never fills a list or
never finds an account that exists shows up as a failing test, not as
false comfort. In the vesting example the first version of `pick` sent
two thirds of its steps to grants that didn't exist and never filled
one; the count caught it. Invariants about a step rather than a state (a
record never changes back, an entry never goes away) need the state
before it as well: the vesting model's `check_step` takes both.

## 6. The attacks (`tests/tests/attacks.rs`)

The differential test checks the program does what the spec says. The
attack tests check it refuses what the spec forbids when an attacker
crafts the accounts and the bytes. They also check every account check
the compiler generates is actually declared. The template has one test for
each class `REVIEW.md` lists that applies to the example:

| | Tries | Must |
|---|---|---|
| ATK-1 | the admin's key without the admin's signature | fail: missing signature |
| ATK-2 | someone else's account, signed by the attacker | fail: `NotTheAdmin` |
| ATK-3 | creating someone's account before they do | land on the attacker's own address |
| ATK-4 | initializing again, to reset it | fail: account in use; nothing changes |
| ATK-5 | sending lamports to the address first, so it can't be created | still create it |
| ATK-6 | a forged account with the right bytes, owned by another program, or this one without the type's discriminator | fail: owner, then type |
| ATK-7 | an address that isn't from the seeds | fail |
| ATK-8 | arithmetic one past each edge | fail with the spec's errors, never wrap |

Aim each at every instruction it applies to, and add the ones your spec
adds (closing, time, other programs). A program that moves tokens adds
one for the token program: Token-2022, and a program of the attacker's
own, passed in its place (the vesting example's ATK-9). See
[Testing](testing.md).

## 7. The review (`REVIEW.md`)

A checklist of what goes wrong in programs like this, most of it from real
reviews (its design questions were answered at the spec; check the
answers against the code): each account's signer, owner, type and relations; squatting and
front-running at creation; prefunding; closing, rent, and accounts whose
bounded collections fill up for good; stuck funds; overflow, lifetime
counters and the model's aborts; rounding and rounding-based griefing;
unbounded accrual; deadlines and limits that can be extended; bounded
collections (capacity, compute, order);
external authorities (a mint's freeze authority, delegates) as trust
assumptions; recipients that can't be paid; time; calls to other programs, including which token
programs it takes; deploying. For each item, write where it's handled or why
it doesn't apply. An item left blank is a finding.

Go through it yourself first, then have someone else go through it, then
an external auditor.

## Then

* `rattle bench --save bench.json` once the program does what the spec
  says; CI fails if an instruction's compute units grow past it.
* `rattle client` for the frontend; `tests/ts/program.test.ts` shows it
  in use.
* Devnet ([Deploying and verifying](deploying-and-verifying.md)), then
  [Going to mainnet](going-to-mainnet.md).

When the spec changes, go round again in the same order: the spec, the
model, the program. The tests say when they agree.

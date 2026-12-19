# Worked example: vesting

[Building from requirements](building-from-requirements.md) describes a
path; this page follows it once, for a program with tokens, a collection
and a program address that signs. Everything it describes is in
[`examples/vesting`](../examples/vesting), which CI builds and tests like
the templates. It's an example: not deployed and not audited.

## The requirement

> A grantor locks tokens for a beneficiary, released in steps. The
> beneficiary takes each step once it's due; the grantor can take back
> the steps that aren't due yet.

## 1. The spec

`rattle new vesting --template blank`, then [`spec.md`](../examples/vesting/spec.md)
section by section. The sections are questions, and answering them made
the decisions the requirement left open:

* **How many steps?** At most eight (R-5). The tranches live in the
  grant's account as a `List<Tranche, 8>`, so the count is the account's
  size (368 bytes, rent paid once) and the bound on every loop. A ninth
  is the spec's error, `TooManyTranches`, not an abort.
* **Due when?** At a slot (§7 says so, and what a version by time would
  change).
* **Which tokens?** SPL Token only (R-2). Token-2022's transfer fees
  would leave the vault short of its tranches, and its hooks would run
  the mint's code on every payout. Writing that down made it a rule, a
  threat (ATK-9) and a test.
* **Who can create a grant, and at what address?** Its grantor, at
  ("grant", grantor, beneficiary, mint): the grantor is in the seeds and
  signs, so no one can take the address first (ATK-3).
* **What can the grantor take back?** Only what's still locked: a
  tranche that has unlocked is the beneficiary's, claimed or not (R-7).
  A claim and a revoke in the same slot split the tranches by `<=` and
  `>`, so none goes to both or to neither.
* **What isn't handled?** Tokens transferred to the vault directly belong
  to no tranche and stay there; nothing closes (§7). These went in the
  spec rather than being found by a reviewer.

## 2. The model

[`model/src/lib.rs`](../examples/vesting/model/src/lib.rs) is the spec in
plain Rust: grants in a `BTreeMap`, tranches in a `Vec`, balances in
another map, and `apply` checking the rules in the order the program
will (the generated account checks first, then the handler's). Two
errors come from outside the spec's enum, and have their codes there:
AccountInUse (2015) from `#[init]`, and SPL Token's insufficient funds
(1). Writing the model raised one more case the spec had missed: a grant
to oneself passes the same account twice, which the compiler refuses
(DuplicateAccount, 2001); R-1 now says so.

`check_invariants` checks INV-1, INV-2 and INV-5 over a state. INV-3 and
INV-4 (a tranche keeps its amount; one that left Locked never changes
again) are about a step, so `check_step` takes the state before and
after.

## 3. The tests, before the program

* [`program.rs`](../examples/vesting/tests/tests/program.rs): the
  spec's three examples.
* [`differential.rs`](../examples/vesting/tests/tests/differential.rs):
  three actors creating, funding, claiming and revoking each other's
  grants while the slot moves on, against the model. After every step it
  compares every grant (decoded from its bytes, tranches and all) and
  every token balance.
* [`attacks.rs`](../examples/vesting/tests/tests/attacks.rs): ATK-1 to
  ATK-9, one test each.
* [`tests/ts/program.test.ts`](../examples/vesting/tests/ts/program.test.ts):
  the same through the generated client, which decodes the tranche list
  into an array of objects.

## 4. The program

[`src/lib.rt`](../examples/vesting/src/lib.rt), with the spec's ids beside
each rule. The parts that are new in rattlec 0.4.0:

```rust
#[path = "rattlec/cpi.rt"] mod cpi;      // the compiler's typed CPI helpers,
#[path = "rattlec/token.rt"] mod token;  // served by Rattler

#[repr(C)]
struct Tranche { unlock_slot: u64, amount: u64, state: u8 }

#[repr(C)]
struct Grant { /* keys and totals */ tranches: List<Tranche, 8> }
```

```rust
fn claim(a: &mut Claim) -> u64 {
    let e = token::require_classic(a.token_program as u64);   // R-2
    if e != 0 { return e; }
    let now = slot();
    let mut total = 0;
    for t in a.grant.tranches {             // t is a reference into the account
        if t.state == LOCKED && t.unlock_slot <= now {
            t.state = CLAIMED;
            total += t.amount;
        }
    }
    ...
}
```

The grant signs payouts as its address: `pay_out` sets its four seeds
with `cpi::cpi_seed`, and `cpi::signer_for` checks they give the grant's
own address (R-8: bytes copied to any other address can't be signed for)
before `token::transfer_checked`.

## 5. What the tests caught

Nothing in the program, this time. The examples, the differential test
and the attacks passed on its first build. That's what passing tests
look like; the question is whether they could have failed. So the
differential test now counts how each instruction ended (each success,
each error) over all its cases, and fails if one the spec names never
happens. Its first run failed that check:

```text
"AddTranche -> Err(Some(2004))": 334,
"AddTranche -> Ok(())": 30,
...
the cases never reached AddTranche -> Err(Some(6005))
```

Two thirds of its steps went to grants that didn't exist, and no grant
ever filled up, so `TooManyTranches` and the full list's edge were never
compared. `pick` now chooses mostly grants that exist, signed by the role
the instruction needs, with small amounts, and the check passes: every
outcome is reached in the default 24 cases, and 500 cases agree.

The TypeScript test failed once too: it assumed the VM starts below slot
10, and litesvm's TypeScript VM starts at slot 479,520,000 (the Rust
one starts at 0). It now sets the slot first. A
test that depends on where the clock starts should set it.

## 6. The review

[`REVIEW.md`](../examples/vesting/REVIEW.md) is the template's checklist,
filled in: each item ticked with where it's handled, or left open with
why. Open: stuck funds (rent, and direct transfers to a vault, both by
the spec's choice), and everything under Deploying, since it isn't
deployed. That's the author's own pass; the next steps would be someone
else's, then an audit's.

```console
cd examples/vesting
rattle test                          # examples, differential, attacks
rattle test --ts                     # through the client
rattle bench --baseline bench.json   # create ~22k CU, add ~3k, claim and revoke ~4.6k (medians)
```

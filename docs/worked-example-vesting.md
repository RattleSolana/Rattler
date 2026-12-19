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
  size (360 bytes, rent paid once) and the bound on every loop. A ninth
  is the spec's error, `TooManyTranches`, not an abort.
* **And when all eight are used?** The grant is finished: once no
  tranche is Locked the grantor closes it, gets its rent and the vault's
  back (R-9), and makes another. Grants have an id in their address, so
  there can be another. (The first version answered neither question;
  see [the review](#7-the-independent-review).)
* **Due when?** At a slot (§7 says so, and what a version by time would
  change).
* **Which tokens?** SPL Token only (R-2). Token-2022's transfer fees
  would leave the vault short of its tranches, and its hooks would run
  the mint's code on every payout. Writing that down made it a rule, a
  threat (ATK-9) and a test.
* **Who can create a grant, and at what address?** Its grantor, at
  ("grant", grantor, beneficiary, mint, id): the grantor is in the seeds
  and signs, so no one can take the address first (ATK-3).
* **What does the grant store?** What's outstanding: `locked`, the
  Locked tranches' total, at most what the vault holds. Not lifetime
  totals, which grow with every cycle of adding and revoking (INV-2).
* **What can the grantor take back?** Only what's still locked: a
  tranche that has unlocked is the beneficiary's, claimed or not (R-7).
  A claim and a revoke in the same slot split the tranches by `<=` and
  `>`, so none goes to both or to neither.
* **Whom does a grant trust?** The mint's freeze authority, which can
  freeze the vault: a trust assumption in §7, with a test showing it.
* **What isn't handled?** A grant whose beneficiary never claims a due
  tranche can't close (§7).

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

Every sum in the model is checked, as the program's are. An overflow is
`Error::Aborted`, whose code is `None` as the program's abort has none,
and the differential test fails if the model ever aborts: the spec says
nothing overflows (INV-2).

`check_invariants` checks INV-1 and INV-5 over a state. INV-3 and INV-4
(a tranche keeps its amount; one that left Locked never changes again; a
grant goes only by closing) are about a step, so `check_step` takes the
state before and after.

## 3. The tests, before the program

* [`program.rs`](../examples/vesting/tests/tests/program.rs): the
  spec's three examples.
* [`differential.rs`](../examples/vesting/tests/tests/differential.rs):
  three actors creating, funding, claiming, revoking and closing each
  other's grants, and sending tokens straight to vaults, while the slot
  moves on, against the model. One holds nearly all of a mint whose
  supply is u64::MAX, and amounts are drawn up to it. After every step it
  compares every grant (decoded from its bytes, tranches and all) and
  every token balance.
* [`attacks.rs`](../examples/vesting/tests/tests/attacks.rs): ATK-1 to
  ATK-10, one test each, and one showing the freeze-authority trust
  assumption.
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
struct Grant { /* keys */ id: [u8; 8], locked: u64, decimals: u8, tranches: List<Tranche, 8> }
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

The grant signs payouts as its address: `grant_signer` sets its five
seeds with `cpi::cpi_seed`, and `cpi::signer_for` checks they give the
grant's own address (R-8: bytes copied to any other address can't be
signed for) before `token::transfer_checked` or, at close,
`token::close_account`; `#[close(to = grantor)]` closes the grant itself.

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
10, and litesvm's TypeScript VM starts at slot 479,520,000. Both
harnesses now have a `warp` that moves the clock and checks it got there,
and the tests set the slot before anything that depends on it. It now sets the slot first. A
test that depends on where the clock starts should set it.

## 6. The review

[`REVIEW.md`](../examples/vesting/REVIEW.md) is the template's checklist,
filled in: each item ticked with where it's handled, or left open with
why. Open: stuck funds (a grant whose beneficiary never claims can't
close, by the spec's choice), and everything under Deploying, since it
isn't deployed.

## 7. The independent review

Then someone else went through it. No critical, high or medium findings,
and every attack test held; two Low and two Info:

* **L-1.** The first version stored lifetime totals: `deposited`,
  `claimed`, `revoked`. Every add raised `deposited`, and a revoke didn't
  lower it, so adding and revoking tranches the size of a large mint's
  supply overflowed it after a few cycles, and the instruction aborted.
  `REVIEW.md` said the totals were bounded by the supply; the real bound
  was eight times it. The model hadn't caught it: its `+=` wrapped in a
  release build where the program aborted, and the differential test
  never drew amounts that large.
* **L-2.** One grant per grantor, beneficiary and mint, and no way to
  close one: after eight tranches that pair was done for good, with its
  rent locked.
* **I-1.** The mint's freeze authority can freeze the vault, blocking
  every payout.
* **I-2.** A Token-2022 mint passed with SPL Token's program was refused
  only by SPL Token, not by the program's own check.

The fixes are in the example: `locked` instead of lifetime totals; an id
in the grant's seeds and a `close`; the freeze authority named as a trust
assumption; the mint's owner checked at `create`. With a lifetime sum put
back into the program on purpose, the new differential test fails (seed 1,
step 107).

Each finding was a hole in the process, not only in this program, so
the process changed too:

* **The model aborts where the program does**: checked sums, and
  `Error::Aborted`, in the `blank` template's model; its differential test
  fails if the model aborts, and draws amounts up to u64::MAX.
* **The review asks**: lifetime counters or outstanding amounts? Can
  every account close and refund its rent, and what happens when a
  bounded collection fills up for good? Which external authorities
  (freeze, mint, delegate) does the program trust?
* **The harness** sets the slot and checks it.

```console
cd examples/vesting
rattle test                          # examples, differential, attacks
rattle test --ts                     # through the client
rattle bench --baseline bench.json   # medians: create ~22.6k CU, add ~3k, claim ~4.6k, revoke ~5.9k, close ~7.8k
```

# Process notes: the auction pilot

The second program built from requirements by following
[docs/building-from-requirements.md](../../docs/building-from-requirements.md)
with the `blank` template, after [vesting](../vesting/). The point was to
test the process on a different kind of program, one that holds SOL and
moves lamports itself, and to write down every place it didn't help.

The requirements were written first, as a customer would
([REQUIREMENTS.md](REQUIREMENTS.md), one paragraph), and nothing was
looked up in other auction programs.

## Effort, step by step

Counted in tool calls (one call: one command, one file written, one
look-up), as a rough measure of effort. Each step's count includes its
fixes.

| Step | Calls | What took them |
|---|---:|---|
| Before starting: how lamports move | 4 | three look-ups in the docs, one in the std library's code |
| 0. Requirements, `rattle new` | 1 | |
| 1. Spec | 3 | writing it; looking up `#[token]` in the compiler's docs; revising |
| 2. Model | 3 | writing it; one failed example (the seller had no tokens for a second auction) |
| 3. Program | 5 | looking up `S::at`; writing it; reading the IDL for a discriminator and computing it |
| 4. Examples | 5 | the harness; a settle that failed with no error code (below) |
| 5. Differential | 20 | coverage: 4 rounds steering the random steps until every outcome was reached; a failure that didn't replay alone (3); the bug it found, R-11, in the program, model, harness and spec (4) |
| 6. Attacks | 8 | one test file; 7 of 15 tests first failed, all on the test's side: wrong expectations of which check fires first, or the seller out of tokens |
| TypeScript test, benchmark | 5 | passed first time |
| 7. Review | 12 | the freeze authority's test; ATK-16 found, fixed and fuzzed (7); the checklist |
| Total | 66 | about 30 of them on the differential and its two bugs |

Vesting, the first pilot, had no count. The rough comparison: the spec,
model and program took 11 calls here, few for a first draft; the tests
took most of the time, and found both bugs.

## The bugs, and what found them

* **R-11, a bid account from an earlier auction at the same address**
  (the differential test, seed 393 of 500, step 85). After an auction
  closes, the seller can create one again at the same address (same
  mint and id). Losing bid accounts that were never withdrawn are still
  there, at the same addresses, and their old `amount` counted as a bid
  in the new auction. The spec's ATK-14 had looked at this and reasoned
  it was fine, but only for `withdraw`. Fixed with `created_slot` and
  `opened_slot`: an old bid account can only be withdrawn.
* **ATK-16, tokens sent to the vault block settling for good** (filling in
  REVIEW.md's "stuck funds" item). `settle` moved exactly `lot` out, then
  closed the vault; SPL Token won't close a token account that isn't
  empty, so one token sent to the vault made every settle fail, and the
  winner can't withdraw (they're the highest bidder): their SOL and the
  lot stuck forever. Neither the spec's threats nor the differential test
  had tokens sent to the vault; the model already paid out the vault's
  whole balance, but no step put more in. Fixed by moving everything in
  the vault, and `GiftTokens` added to the differential test, which then
  caught the bug at once when it was put back (seed 0, step 6).

Both are the same kind of gap: something outside the program (an old
account, a stray transfer) that the spec's threat list didn't name, and
that the differential test couldn't reach until a step was added for it.

## Where the docs were unclear, or the template got in the way

1. **Moving lamports.** docs/accounts.md says `move_lamports` works
   "between accounts this program owns"; std's code says only the
   account debited must be the program's. The second is right (the
   runtime's rule): the docs should say so, and say the account credited
   must be writable.
2. **Lamports before a call to another program.** `settle` first moved the
   winning bid to the seller, then called SPL Token, and the runtime
   refused the whole instruction ("sum of account balances before and
   after instruction do not match", UnbalancedInstruction), with no error
   code: the test saw `Err(None)`. The fix is to move lamports after the
   calls. Nothing in the docs mentions it, and the harness hides the logs:
   I added a switch to this example's `send` to find out (since
   replaced by the harness's `last_failure()`).
   Both belong in the template and the guide.
3. **The runtime's rent rule.** A system account can't be left with
   fewer lamports than an empty account's rent unless it has none; the
   failure has no error code. The model has to know it (`rent_rule`) for
   the differential test to agree with the program on bids of "all I
   have". The guide doesn't mention it.
4. **Exact lamports in the differential test.** The template's harness
   pays fees from the first signer, which makes exact lamport comparison
   impossible; this example adds a separate fee payer, and takes the rents
   from the VM. A program that holds SOL needs both; the guide's step 5
   could say so.
5. **The review checklist is needed earlier.** Its design questions
   (closing and rent, lifetime counters, external authorities, stuck
   funds) are what the spec has to answer, but the guide sends you to
   REVIEW.md at the end. ATK-16 was found there, and would have been
   found at the spec if its "stuck funds" item had been read then.
6. **"Is this account a live Account<T>?"** `withdraw` takes an auction
   that may be closed, so it can't be `Account<Auction>` (2004 when it's
   gone). Checking it by hand needs the discriminator, which I took from
   the IDL and computed (the first 8 bytes of SHA-256 of
   "account:Auction"). A constant from the compiler (`Auction::DISCRIMINATOR`)
   would remove the copying.
7. **Language features outside Rattler's docs.** `#[token(mint, authority)]`
   and `S::at(addr)` are in the compiler's LANGUAGE.md but not in Rattler's
   docs; I found them by searching.
8. **Which generated check fires first.** Three attack tests first
   expected the wrong code: the `#[token]` check (2009) runs before the
   auction's `has_one`s, a `Bid` passed as an `Auction` is DataTooSmall
   (2005) before its discriminator is read, and a duplicate account
   (2001) before anything. All are refusals, so nothing was wrong, but the
   order isn't written down; a spec can't say which error a bad call gets
   without it.
9. **A differential failure that didn't replay.** Seed 393 failed in the
   500-case run but passed alone with `DIFF_SEED=393`: the harness's keys
   depend on how many it has made, so a case's keys depended on the
   cases before it. Fixed in the template: `harness::restart_keys(seed)`
   at the start of each case (blank template, vesting and this example).
10. **Coverage takes steering.** Uniformly random steps almost never
    reached a settle with a winner, or a stale bid: most picks named an
    auction that didn't exist. The template's differential test has no
    pattern for "mostly valid steps, sometimes anything"; this one's
    `pick` is the pattern, and the coverage list at the end of the test
    said when it was missing something.
11. **Settling and the payer.** Settle and return take no signer, so that
    the seller (who receives) needn't also be the payer, which the
    duplicate-account rule would refuse. The guide could say that an
    instruction which pays someone is easier with the payer not among its
    accounts.

## The independent review, and what changed

The review of fc36401 found no critical, high or medium issue; R-11 and
ATK-16's fixes held, and the lamport accounting was exact. Two Low:

* **L-1, extensions without end.** One party with two keys outbidding
  itself in each last window could keep the auction open past
  MAX_DURATION (50 bids, two days, 49 lamports). Now the end stops at
  `latest_end`, a day past where create set it (R-6, INV-7), and each
  raise is at least 1% of the highest bid (R-5): ATK-17.
* **L-2, the winner's SOL held by a frozen vault.** The seller may be the
  mint's freeze authority. Now, a day after the end, an auction no one
  settled lets its highest bidder withdraw, and the seller can then
  return the lot (R-12): ATK-18. The same escape covers a seller who
  deploys a program at their key, which the review asked about: the
  runtime then refuses settle's payment to the seller (ATK-19); a program
  at the winner's key blocks nothing.

The Info items: shill bidding is in spec §7; the hand-copied
discriminator has a test against the compiler's, and a TODO to use the
compiler's `Auction::DISCRIMINATOR` once Rattler is on rattlec v0.5.0.

Both Lows were answers the spec hadn't given to questions the checklist
asks, extendable deadlines and recipients that can't be paid, and so
were R-11 and ATK-16 (reused addresses, stuck funds). The process changes
that followed: the blank template's spec now asks those questions while
it's written (notes 5 and 11 above), its checklist asks about
extendable deadlines and unpayable recipients, and notes 1 to 4 and 8 are
in the docs and the harness: moving lamports and the order of the account
checks in docs/accounts.md, the rent rule and exact lamports in
docs/testing.md and the guide's step 5, a fee payer of its own in the
template's tests, and `harness::last_failure()` for the logs of a
failure with no code.

## What worked

* Writing the spec's threats before the code: 14 of 16 were right first
  time, and each became one test.
* The model holding exact lamports: every balance compared after every
  step, which is what made both bugs visible as numbers.
* The coverage list in the differential test: it named what wasn't
  reached, instead of passing quietly.
* `#[init]`, `#[close]`, `#[has_one]`, `#[token]` and the typed CPI
  helpers: the program has no hand-written account check but one
  (`withdraw`'s auction, note 6).

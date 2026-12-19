# vesting: review checklist

The `blank` template's checklist, filled in for this program: each item
ticked with where it's handled, or left open with why. An item left blank
is a finding. Line references are to `src/lib.rt`.

This is the author's own pass, not an independent review or an audit.

## The spec

- [x] `spec.md` has no open questions left (section 9).
- [x] Every rule (R-n) and invariant (INV-n) is enforced by a line of
      `src/lib.rt` that cites it, and modelled in `model/`. R-1:
      `#[seeds]`/`#[init]` on `Create::grant`; R-2: `require_classic`
      first in every handler; R-3..R-7: the `#[has_one]`s and the
      handlers' checks; R-8: `pay_out`. INV-1, INV-2, INV-5:
      `Model::check_invariants`; INV-3, INV-4: `model::check_step`. Both
      run after every step of the differential test, which also compares
      every grant and balance.
- [x] Every threat (ATK-n) has a test in `tests/tests/attacks.rs`
      (ATK-1..ATK-9, one test each).
- [x] The model's errors are the program's, with the same codes
      (`model::Error::code`). The differential test fails if any step
      disagrees, and fails if its cases never reach one of the outcomes
      it lists: every success and every refusal the spec names.

## Each instruction's accounts

- [x] **Signer**: grantor (create, add_tranche, revoke) and beneficiary
      (claim) are `#[signer]`; ATK-1 passes each without its signature.
- [x] **Writable**: grant, vault and the token accounts that move are
      writable; the mint, the beneficiary in create and the programs are
      not.
- [x] **Owner and type**: the grant is `Account<Grant>` everywhere (owner
      and discriminator; ATK-6); the mint is `#[mint]` in create, where its
      decimals are read. Elsewhere the mint, vault and token accounts are
      checked by `#[has_one]` against the grant and by SPL Token itself
      (`transfer_checked` checks mint and decimals).
- [x] **Relations**: every instruction after create checks the grant's
      grantor or beneficiary, mint and vault (`#[has_one]`; ATK-2, ATK-7).
- [x] **Program addresses**: the grant by `#[seeds]` (ATK-3); the vault by
      the associated token program at create, and by `#[has_one]` after;
      the token program by `token::require_classic` (ATK-9); the
      associated token and system programs by `#[address]`.
- [x] **Duplicates**: the compiler refuses a declared account passed
      twice; a grant to oneself fails so (2001, in the model and the
      differential test).

## Creating, closing, resizing

- [x] **Squatting**: the grant's seeds hold the grantor, who signs
      (ATK-3). Anyone can create the vault (an associated token account)
      first; `create_ata_idempotent` accepts it.
- [x] **Front-running initialization**: no one-time setup; each grant is
      its grantor's.
- [x] **Prefunding**: `#[init(payer = grantor)]` and the idempotent
      associated-account create (ATK-5).
- [x] **Re-initialization**: `#[init]` refuses an existing grant (ATK-4).
- [x] **Closing**: nothing closes (spec §7).
- [ ] **Stuck funds**: open, accepted. Rent of a grant and its vault stays
      (no close), and tokens transferred to a vault directly belong to no
      tranche and stay (spec §7). Every deposited token has a way out:
      claim once unlocked, or revoke before.

## Arithmetic

- [x] **Overflow**: Rattle's `+=` aborts on overflow; the totals are sums
      of deposited amounts, so they're bounded by the mint's supply
      (ATK-8).
- [x] **Rounding**: no division.
- [x] **Griefing by rounding**: no division.
- [x] **Accrual**: nothing accrues; a payout is whole tranches.
- [x] **Edges**: 0, 1, all held, one more, `u64::MAX`, the ninth tranche
      (the differential test's `amount`, and ATK-8).

## Bounded collections (`List<T, N>`)

- [x] **Capacity**: `add_tranche` checks `len() >= MAX_TRANCHES` before
      `push_zeroed` (R-5), so a full list is the spec's error, not an
      abort. The account's size is fixed at 8 tranches (spec §3).
- [x] **Compute**: the loops in claim and revoke run at most 8 times.
      The measured worst cases (`bench.json`) are 41,929 units for create
      (it creates the vault) and 25,357 for claim, far under a
      transaction's limit.
- [x] **Order**: removal would reorder a list (`swap_remove`); nothing is
      removed here, and tranches are matched by state, not by position.

## Time and order

- [x] **Clock**: unlocks are by slot (`slot()`, the clock sysvar). A
      claim and a revoke in the same slot split the tranches between them
      by `<=` and `>`, so nothing is paid twice or to neither (INV-4).
      Jumps of time are in the differential test.
- [x] **Ordering**: the differential test runs random orders of every
      instruction across three actors and their grants.

## Calls to other programs

- [x] Every program called is the real one: SPL Token by
      `require_classic` (Token-2022 too is refused, spec R-2), the
      associated token program by `#[address]`.
- [x] Program addresses sign only for what the program means them to: the
      grant signs only the vault transfers in `pay_out`, for the totals
      just marked.
- [x] After a call, the program re-reads anything the call could have
      changed: the state is written before the payout, and nothing is read
      after it.

## Deploying

- [ ] The build is reproducible: `rattle verify` matches the deployed
      program. Not deployed: an example.
- [ ] The upgrade authority is planned. Not deployed.
- [ ] The program has been run on devnet through its client. Only in
      litesvm (`tests/ts`).
- [ ] An external audit, before it holds anyone's money. None.

# vesting: review checklist

The `blank` template's checklist, filled in for this program: each item
ticked with where it's handled, or left open with why. An item left blank
is a finding.

This is the author's own pass, revised after an independent review of
the first version (two Low, two Info; see "What the review found" at the
end). It isn't an audit.

## The spec

- [x] `spec.md` has no open questions left (section 9).
- [x] Every rule (R-n) and invariant (INV-n) is enforced by a line of
      `src/lib.rt` that cites it, and modelled in `model/`. R-1:
      `#[seeds]`/`#[init]` on `Create::grant`; R-2: `require_classic`
      first in every handler, and the mint's owner in `create`; R-3..R-7,
      R-9: the `#[has_one]`s and the handlers' checks; R-8:
      `grant_signer`. INV-1, INV-5: `Model::check_invariants`; INV-3,
      INV-4: `model::check_step`; INV-2: the model's checked sums, with
      an overflow failing the differential test. All run after every
      step of the differential test, which also compares every grant and
      balance.
- [x] Every threat (ATK-n) has a test in `tests/tests/attacks.rs`
      (ATK-1..ATK-10, one test each).
- [x] The model's errors are the program's, with the same codes
      (`model::Error::code`; an abort is `None`, as the program's has no
      code). The differential test fails if any step disagrees, and if
      its cases never reach one of the outcomes it lists.

## Each instruction's accounts

- [x] **Signer**: grantor (create, add_tranche, revoke, close) and
      beneficiary (claim) are `#[signer]`; ATK-1.
- [x] **Writable**: grant, vault and the token accounts that move are
      writable, and the grantor where it pays or takes rent (create,
      close); the mint and the programs are not.
- [x] **Owner and type**: the grant is `Account<Grant>` everywhere (ATK-6);
      the mint is `#[mint]` and SPL Token's in create, where its decimals
      are read (ATK-9). Elsewhere the mint and vault are checked against
      the grant by `#[has_one]`, and SPL Token checks the token accounts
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
      (ATK-3, at several ids). Anyone can create the vault (an associated
      token account) first; `create_ata_idempotent` accepts it.
- [x] **Front-running initialization**: no one-time setup; each grant is
      its grantor's.
- [x] **Prefunding**: `#[init(payer = grantor)]` and the idempotent
      associated-account create (ATK-5).
- [x] **Re-initialization**: `#[init]` refuses an existing grant (ATK-4).
      A closed grant's id can be created again, as a new, empty grant
      (example 4): nothing of the old one is left to reuse.
- [x] **Closing and rent**: `close` (R-9) refunds the grant's rent by
      `#[close(to = grantor)]` and the vault's by SPL Token's
      CloseAccount, after sweeping what was sent to it directly. It
      refuses while any tranche is Locked (ATK-10). A closed grant is the
      system program's, empty: any later use fails (2004, example 4).
- [x] **A bounded collection that fills up for good**: 8 tranches is the
      most a grant ever holds; tranches aren't removed. A full grant is
      finished, not stuck: once none is Locked it closes, and the grantor
      makes another with a new id (the first version had no id and no
      close, so a grantor, beneficiary and mint had one grant forever).
- [ ] **Stuck funds**: open, accepted. A grant with a due tranche the
      beneficiary never claims can't close, so its rent waits on the
      beneficiary (spec §7). Every token has a way out: claim once
      unlocked, revoke before, and anything else in the vault at close.

## Arithmetic

- [x] **Overflow**: Rattle's `+=` and `-=` abort on overflow. The only
      stored total is `locked`, at most what the vault holds, so at most
      the supply (INV-2); a claim's or revoke's sum is part of it.
      Lifetime totals were removed: with tranches the size of a large
      mint's supply, added and revoked again and again, a lifetime total
      of deposits passes u64::MAX after a few cycles even though the vault
      never holds more than the supply (ATK-8 adds and revokes u64::MAX
      eight times, in each of three grants).
- [x] **Lifetime counters vs outstanding amounts**: no counter only
      grows. Each stored number is a balance that cycles bring back down.
- [x] **Rounding**: no division.
- [x] **Griefing by rounding**: no division.
- [x] **Accrual**: nothing accrues; a payout is whole tranches.
- [x] **Edges**: 0, 1, all held and one more, u64::MAX, past half of it,
      with one actor holding nearly all of a u64::MAX supply (the
      differential test's `amount`), and the ninth tranche (ATK-8). The
      model's sums are checked as the program's are, and an overflow in
      the model fails the test. Putting a lifetime sum back into the
      program makes the differential test fail (seed 1, step 107).

## Bounded collections (`List<T, N>`)

- [x] **Capacity**: `add_tranche` checks `len() >= MAX_TRANCHES` before
      `push_zeroed` (R-5), so a full list is the spec's error, not an
      abort. The account's size is fixed at 8 tranches (spec §3).
- [x] **Compute**: the loops in claim, revoke and close run at most 8
      times. The measured worst cases (`bench.json`) are 36,087 units for
      create (it creates the vault) and 20,476 for close, far under a
      transaction's limit.
- [x] **Order**: nothing is removed; tranches are matched by state, not
      by position.

## External authorities

- [x] **The mint's freeze authority**: it can freeze the vault and block
      every payout. Named in spec §7 as a trust assumption, not refused
      (most stablecoins have one); `a_frozen_vault_blocks_payouts` shows
      it. SPL Token mints have no permanent delegate or close authority
      over token accounts; Token-2022's are refused (R-2).
- [x] **The vault's own authorities**: the grant owns it, and the
      program never approves a delegate or sets another authority on it.

## Time and order

- [x] **Clock**: unlocks are by slot (`slot()`, the clock sysvar). A
      claim and a revoke in the same slot split the tranches between them
      by `<=` and `>`, so nothing is paid twice or to neither (INV-4).
      Jumps of time are in the differential test. The tests set the slot
      before relying on it (`harness::warp`, which checks it): litesvm
      doesn't start at slot 0.
- [x] **Ordering**: the differential test runs random orders of every
      instruction, and direct transfers to vaults, across three actors
      and their grants.

## Calls to other programs

- [x] Every program called is the real one: SPL Token by
      `require_classic` (Token-2022 too is refused, spec R-2), the
      associated token program by `#[address]`.
- [x] Program addresses sign only for what the program means them to: the
      grant signs the vault transfers for the totals just marked, and at
      close the sweep and the vault's close.
- [x] After a call, the program re-reads anything the call could have
      changed: the state is written before the payout; close reads the
      vault's amount before its own transfer, and nothing after.

## Deploying

- [ ] The build is reproducible: `rattle verify` matches the deployed
      program. Not deployed: an example.
- [ ] The upgrade authority is planned. Not deployed.
- [ ] The program has been run on devnet through its client. Only in
      litesvm (`tests/ts`).
- [ ] An external audit, before it holds anyone's money. None.

## What the review found

An independent review of the first version found no critical, high or
medium issues; every attack test held. It found:

| | Finding | Now |
|---|---|---|
| L-1 | Lifetime totals (`deposited`, `claimed`, `revoked`) could overflow with add/revoke cycles in a mint with a supply above about u64::MAX/8, aborting; this checklist said they were bounded by the supply (the bound was 8× it). The model's `+=` wrapped where the program aborts. | Only `locked` is kept (INV-2); the model's sums are checked and an overflow fails the test; the differential test draws amounts near u64::MAX; ATK-8 cycles u64::MAX. |
| L-2 | One grant per grantor, beneficiary and mint, with no close: after 8 tranches the pair was finished for good and the rent locked. | An id in the seeds, and `close` (R-9, ATK-10, example 4). |
| I-1 | The mint's freeze authority can freeze the vault. | A trust assumption in spec §7, with a test showing it. |
| I-2 | A Token-2022 mint with SPL Token's program was refused only by SPL Token. | `create` checks the mint's owner (3000); in ATK-9. |

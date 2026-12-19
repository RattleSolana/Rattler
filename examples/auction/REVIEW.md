# auction: review checklist

The `blank` template's checklist, filled in for this program: each item
ticked with where it's handled, or left open with why. An item left blank
is a finding.

This is the author's own pass, the last step of building the program from
[REQUIREMENTS.md](REQUIREMENTS.md) by
[docs/building-from-requirements.md](../../docs/building-from-requirements.md).
It isn't an audit. Filling it in found one bug (ATK-16, below); the
differential test had found another (R-11) before it. An independent
review of that version (fc36401) then found no critical, high or medium
issue, and two Low: bids could extend the end without limit (L-1, now
R-5's 1% step and R-6's cap, ATK-17) and a frozen vault held the
winner's SOL with no way out (L-2, now R-12's grace, ATK-18, ATK-19).
All are fixed; see [PROCESS-NOTES.md](PROCESS-NOTES.md).

## The spec

- [x] `spec.md` has no open questions left (section 9).
- [x] Every rule (R-n) and invariant (INV-n) is enforced by a line of
      `src/lib.rt` that cites it, and modelled in `model/`. R-1:
      `#[seeds]`/`#[init]` on `Create::auction`; R-2: `require_classic`
      first in every handler that touches tokens, and the mint's owner in
      `create`; R-3..R-9, R-11: the handlers' checks and the `#[has_one]`s;
      R-10: `release`'s `signer_for`. INV-1, INV-2, INV-3, INV-5:
      `Model::check_invariants`; INV-4: `model::check_step`; INV-6: the
      model's checked sums, with an overflow failing the differential test.
      All run after every step of the differential test, which also
      compares every auction, bid account and balance, in lamports exactly.
- [x] Every threat (ATK-n) has a test in `tests/tests/attacks.rs`
      (ATK-1..ATK-19, at least one test each).
- [x] The model's errors are the program's, in the same order, with the
      same codes: the differential test compares every outcome, and
      fails unless each success and each refusal the spec names was
      reached (`differential.rs`, the list at the end).

## Each instruction's accounts

- [x] **Signer**: `create`'s seller, and `open_bid`, `bid` and
      `withdraw`'s bidder are `#[signer]` (ATK-1, ATK-3). `settle` and
      `return_lot` have no signer, on purpose: anyone may finish an auction
      that has ended, and every account they move value to is fixed by
      the auction (`has_one`) or by seeds.
- [x] **Writable**: what each instruction changes, and nothing else; the
      auction in `open_bid` and `withdraw` and the mint everywhere are
      read-only.
- [x] **Owner and type**: the auction and bid accounts are
      `Account<Auction>`/`Account<Bid>`, except `withdraw`'s auction,
      which may be closed: it's checked by hand (the program's, an
      Auction's size, its discriminator) and only read to ask "is this
      bidder winning a live auction?" (R-7, ATK-6). The mint is `#[mint]`
      in `create`; the winner's and seller's token accounts are `#[token]`.
      The vault is checked by `has_one(vault)` against the address made at
      create, where the associated token program checked it. The
      discriminator `withdraw` checks by hand is copied from the IDL; a
      test (`the_hand_copied_discriminator_is_the_compilers`) checks it
      against what the compiler writes.
- [x] **Relations**: `has_one(seller)`, `has_one(mint)`, `has_one(vault)`
      on settle and return (ATK-2, ATK-7); the winner against
      `highest_bidder` (`WrongWinner`); a bid account's seeds hold its
      auction and bidder.
- [x] **Program addresses**: the auction and bid accounts by `#[seeds]`;
      the system and associated token programs by `#[address]`; the token
      program by `require_classic` (ATK-9).
- [x] **Duplicates**: the compiler refuses a declared account passed twice
      (2001). The seller can't bid (R-4), because settle would need the
      seller and the winner as two accounts.

## Creating, closing, resizing

- [x] **Squatting**: the auction's seeds hold its seller, who signs
      (ATK-3); a bid account's hold its bidder, who signs.
- [x] **Front-running initialization**: there is no one-time setup.
- [x] **Prefunding**: `#[init(payer)]` for the auction and bid accounts,
      the idempotent associated-account create for the vault (ATK-5,
      which checks the lamports sent ahead go back).
- [x] **Re-initialization**: `#[init]` refuses an account that exists
      (2015, ATK-4). An auction closed and created again at its address is
      a new auction; bid accounts left from the old one can't bid in it
      (R-11, ATK-14).
- [x] **Closing**: `#[close(to = ..)]`: the auction and vault to the
      seller, a bid account to its bidder, or the winning one to the winner
      after the bid moves to the seller (ATK-11, ATK-13).
- [x] **Stuck funds**: every lamport and token has a way out: bids by
      withdraw or settle, lots by settle or return, rent by closing; SOL
      sent to the auction goes to the seller at close, SOL sent to a bid
      account to its bidder; tokens sent to the vault go out with the lot
      (ATK-16: before the fix, they blocked the vault from closing, and
      with it the winner's SOL, for good). A vault that can't be emptied
      (frozen) or a seller who can't be paid (a program at their key)
      holds the winner's SOL only until GRACE after the end (R-12, ATK-18,
      ATK-19).
- [x] **Closing and rent**: every account closes: the auction and vault at
      settle or return, every bid account at withdraw or settle. The
      auction's address has an id in its seeds, and is free again once it
      closes.
- [x] **A bounded collection that fills up for good**: no `List`.

## Arithmetic

- [x] **Overflow**: bids are compared by difference (`total - highest >=
      increment`, after `total >= highest`), so no sum of two amounts is
      computed (INV-6); the anti-sniping end is the current slot plus at
      most MAX_WINDOW. Lamport sums are of lamports that exist. ATK-8 tests
      u64::MAX bids and increments.
- [x] **Lifetime counters vs outstanding amounts**: none: `highest_bid` is
      the current bid, and each bid account holds its own amount.
- [x] **The model aborts where the program does**: its sums are checked
      (`add`), an overflow is `Error::Aborted` and fails the differential
      test, which draws u64::MAX and the edges of each bidder's lamports.
- [x] **Rounding**: no division.
- [x] **Griefing by rounding**: no division.
- [x] **Accrual**: nothing accrues.
- [x] **Deadlines and limits that can be extended**: the end, by bids in
      the last window. Capped at `latest_end`, MAX_EXTENSION past the end
      create set (R-6, INV-7), and each extension costs the bidder a 1%
      raise (R-5): one party under two keys reaches the cap in about 25
      bids, paying a quarter more if it wins (ATK-17). Nothing else can be
      extended.
- [x] **Edges**: the differential test draws, for a bid: the floor, one
      under, the bidder's whole balance and one either side of it, that
      less an empty account's rent (the runtime's rule), and u64::MAX; for
      terms: zero, one, and one past each limit.

## Bounded collections (`List<T, N>`)

- [x] Not used.

## External authorities

- [x] **The mint's freeze authority** can freeze the vault or the winner's
      token account: settling fails until it thaws, and the winner's SOL
      waits until GRACE after the end, then they may take it back (R-12,
      ATK-18). A trust assumption, in spec §7. Not refused: that would
      refuse most stablecoins.
- [x] **Shill bidding**: a seller bidding under other keys can't be told
      apart on chain; spec §7 says so, and the reserve is the honest floor.
- [x] **Mint authority**: can mint more of the token; nothing here
      depends on the supply.
- [x] **Delegates and close authorities**: the vault is the auction's own
      associated account, made by the program, with no delegate; the
      winner closing their own token account only delays settling until
      anyone makes it again (ATK-15).
- [x] **Token-2022**: refused (R-2, ATK-9).

## Time and order

- [x] **Clock**: slots from the clock sysvar. The tests set the slot with
      `harness::warp` before anything due. Two instructions in one slot:
      a bid account opened in the slot its auction was created counts
      (R-11 is `opened_slot < created_slot`, not `<=`); one from an
      earlier auction at the address was opened before that auction ended,
      so before any settle, so before the next create: always strictly
      earlier.
- [x] **Ordering**: the differential test runs random orders of every
      instruction, with token and SOL sent to the program's accounts in
      between, and slots that do and don't move.

## Calls to other programs

- [x] Every program called is the real one: SPL Token
      (`require_classic`), the system program and the associated token
      program (`#[address]`).
- [x] **Token programs**: SPL Token only (`require_classic`, and the mint's
      owner at create).
- [x] The auction signs only for its own vault, as ("auction", seller,
      mint, id) (R-10, ATK-6).
- [x] After a call: `settle` moves the winning bid's lamports after its
      calls to SPL Token, not before. Moving them first failed in the
      runtime (UnbalancedInstruction: the runtime checks the lamports of
      the accounts it knows add up at each call). The vault's balance is
      read before the transfer and nothing after it.

## Deploying

- [ ] The build is reproducible: not deployed.
- [ ] The upgrade authority is planned: not deployed.
- [ ] The program has been run on devnet through its client: not yet; the
      TypeScript test runs it through its client in litesvm.
- [ ] An external audit, before it holds anyone's money: none. An
      independent review is next.

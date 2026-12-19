# auction: specification

What the program must do, written before the code, from
[`REQUIREMENTS.md`](REQUIREMENTS.md). `model/` restates it in plain Rust,
`src/lib.rt` implements it, the tests check one against the other, and
`REVIEW.md` checks it against the ways programs like it get broken. Each
rule has an id (R-1, INV-1, ATK-1) that the code and the tests cite.

## 1. Purpose

An English auction of one lot of an SPL token for SOL. The seller puts
the lot in the auction's vault and sets a reserve, a minimum step and an
end slot. Anyone bids until the end; a bid in the last `window` slots
moves the end back so that `window` slots remain. Each bidder's SOL is
held in a bid account of their own; an outbid bidder withdraws theirs
whenever they like. After the end anyone settles: the lot goes to the
highest bidder and their SOL to the seller, or, with no bids, the lot back
to the seller. Settling closes the auction and its vault, their rent to
the seller; withdrawing closes a bid account, its rent to its bidder.

## 2. Actors

| Actor | Who | Trusted to |
|---|---|---|
| seller | the key that created an auction | nothing after creating it: settling doesn't need them |
| bidder | any key with a bid account in an auction | bid more; withdraw once outbid or once the auction is settled |
| anyone | any key | create an auction of their own; settle an auction that has ended |

Settling needs no signature, so that neither side depends on the other:
a seller who never settles would otherwise hold the winner's SOL and the
lot forever. Where the lot and the SOL go is fixed by the auction, not by
who sends the transaction. The lot goes to the winner's token account
of the mint, which has to exist; anyone can create a key's associated
token account, so whoever settles can create it first, in the same
transaction, and the winner can't block settling by closing theirs.

## 3. State

| Account | Address | Fields | Rent |
|---|---|---|---|
| Auction | ("auction", seller, mint, id), `id` a u64 the seller picks: the seller in the seeds and signing, so no one else can create it first | seller, mint, vault, highest_bidder: Pubkey; id: [u8; 8]; lot, reserve, increment, end_slot, window, highest_bid, created_slot, latest_end: u64; decimals: u8 | the seller, at create; back to the seller at settle |
| vault | the auction's associated token account of the mint (SPL Token's) | the lot, until settled | the seller, at create; back to the seller at settle |
| Bid | ("bid", auction, bidder): one per bidder per auction | auction, bidder: Pubkey; amount, opened_slot: u64 | the bidder, at open_bid; back to the bidder at withdraw, or to the winner at settle |

A bid account holds its bidder's SOL: its rent, plus `amount`, plus any
lamports someone sent it directly. Nothing else holds bidders' SOL, so
there's no shared pool and no total of all bids to keep.

`highest_bid` is the current best bid, 0 before the first; nothing is a
lifetime total. `highest_bidder` is all zeroes before the first bid.

An auction that has been settled or returned can be created again at the
same address (same seller, mint and id), and bid accounts its bidders
didn't withdraw are still there, at the same addresses. `created_slot`
and `opened_slot` tell them apart: a bid account opened before its
auction was created belongs to an earlier one (R-11).

Limits: `end_slot` at most MAX_DURATION (6,480,000 slots, about 30 days)
after create; `window` at most MAX_WINDOW (9,000 slots, about an hour);
bids in the last window move the end at most MAX_EXTENSION (216,000
slots, about a day) past where create set it, to `latest_end`; GRACE
(216,000 slots, about a day) after the end, an unsettled auction's
highest bidder may leave (R-12).

## 4. Instructions

Every instruction that touches tokens takes the token program and refuses
any but SPL Token (**R-2**, 3000, `token::require_classic`); `create` also
refuses a mint SPL Token doesn't own (3000). Token-2022's transfer fees
would leave the vault short of the lot.

### 0 `create(id, lot, reserve, increment, end_slot, window)`

Accounts: seller (signer, writable, pays), mint, auction (writable, the
address above), vault (writable), from (writable, the seller's tokens),
the token program, the associated token program, the system program.

* **R-1** Anyone creates an auction of their own, once per mint and id
  (AccountInUse, 2015).
* **R-3** The terms: `lot`, `reserve` and `increment` more than zero
  (`ZeroAmount`); `end_slot` after the current slot and at most
  MAX_DURATION after it, and `window` at most MAX_WINDOW (`BadTerms`).
* The vault is created if it isn't there (the associated token program
  checks its address) and `lot` moves into it from `from`.

### 1 `open_bid()`

Accounts: bidder (signer, writable, pays), auction, bid (writable,
("bid", auction, bidder)), the system program.

* **R-4** A bidder opens their bid account in an auction that hasn't
  ended (`AuctionEnded`), once (2015), unless they're its seller
  (`SellerCannotBid`: settling pays the seller from the winner's bid, and
  the two can't be one account). It starts at 0.

### 2 `bid(total: u64)`

Accounts: bidder (signer, writable), auction (writable), bid (writable,
the bidder's, in this auction), the system program.

* **R-5** Before the end (`AuctionEnded`), a bidder raises their bid to
  `total`: at least the reserve (`BelowReserve`), and more than the
  highest bid by at least the step (`TooLow`; `total - highest >= step`,
  so no sum can overflow). The step is the increment, or 1% of the
  highest bid (rounded down) if that's more: each bid in the last window
  costs the bidder more (ATK-17). The difference from what their
  bid account holds moves in from the bidder by the system program, which
  refuses more than they have (1); and the runtime refuses to leave the
  bidder with fewer lamports than an empty account's rent unless it's
  none. They become the highest bidder.
* **R-12** The escape: if an auction is still there GRACE slots after its
  end (no one settled it: its vault frozen, or a seller who can't be
  paid, ATK-18, ATK-19), its highest bidder may withdraw too. The
  auction's highest bid and bidder are cleared, so it has no bids and
  the seller can return the lot. Settling is open to anyone, the winner
  and the seller included, for the whole grace, so no one can back out
  of a sale that can be settled.
* **R-11** A bid account opened before the auction was created
  (`opened_slot < created_slot`) is from an earlier auction at this
  address; it can't bid (`StaleBid`), only withdraw. Without this, its
  old `amount` would count in the new auction: a bidder could top it up
  by only the difference, and INV-2 would compare amounts from two
  auctions. (Found by the differential test, seed 393: see
  PROCESS-NOTES.md.)
* **R-6** Anti-sniping: if fewer than `window` slots are left, the end
  moves to the current slot plus `window`, but never past `latest_end`
  (the end create set, plus MAX_EXTENSION).

### 3 `withdraw()`

Accounts: bidder (signer, writable), auction (not checked as an Auction:
it may be closed), bid (writable, the bidder's, at ("bid", auction,
bidder)).

* **R-7** A bidder withdraws, closing their bid account and taking all
  its lamports, unless they're the highest bidder of the live auction
  (`StillWinning`), within its grace (R-12). Once the auction is settled (closed), every bid
  account left is a losing one. A live auction is the program's account
  of an Auction's size at the bid's address; anything else there means
  the auction is gone.

### 4 `settle()`

Accounts, none of them signing: seller (writable), auction (writable),
mint, vault (writable), winner (writable), winner_tokens (writable, a
token account of the mint owned by the winner), winning bid (writable,
("bid", auction, winner)), the token program.

* **R-8** After the end (`NotEnded`), with a bid (`NoBids`), the
  auction's seller, mint, vault and highest bidder passed
  (`WrongSeller`, `WrongMint`, `WrongVault`, `WrongWinner`): the winning
  bid's `amount` in lamports moves from the bid account to the seller;
  everything in the vault (the lot, and any tokens sent to it) moves to
  the winner's token account; the vault closes, and the
  auction closes,
  their rent to the seller; the bid account closes, the rest of its
  lamports (its rent, and any sent to it directly) to the winner.

### 5 `return_lot()`

Accounts, none of them signing: seller (writable), auction (writable),
mint, vault (writable), seller_tokens (writable, a token account of the
mint owned by the seller), the token program.

* **R-9** After the end (`NotEnded`), with no bids (`HasBids`), the
  auction's seller, mint and vault passed: everything in the vault
  goes to `seller_tokens`; the vault and the auction close, their rent to the
  seller.

* **R-10** The auction signs for its vault as ("auction", seller, mint,
  id); bytes at any other address can't be signed for
  (`NotAtItsAddress`).

Errors, in order (codes from 6000): `WrongSeller`, `WrongMint`,
`WrongVault`, `WrongWinner`, `ZeroAmount`, `BadTerms`, `AuctionEnded`,
`BelowReserve`, `TooLow`, `StillWinning`, `NotEnded`, `NoBids`,
`HasBids`, `NotAtItsAddress`, `SellerCannotBid`, `StaleBid`.

## 5. Invariants

* **INV-1** A bid account holds at least its rent plus `amount` in
  lamports.
* **INV-2** The auction's `highest_bid` is the largest `amount` of its bid
  accounts opened since it was created (except once its highest bidder
  has left by R-12: then there's no highest, and the losing bids wait), and `highest_bidder`'s bid account holds it; every other bid
  account's `amount` is less. 0 and no bidder before the first bid.
* **INV-3** The vault holds at least the lot from create until settle or
  return (more if tokens were sent to it), and is empty when it closes.
* **INV-4** `end_slot` only moves later, and only by R-6.
* **INV-5** No lamport or token is made or lost: actors' balances, bid
  accounts, the auction and its vault add up to what there was, less
  nothing (fees are paid by a separate fee payer in the tests).
* **INV-7** `end_slot` is never past `latest_end`.
* **INV-6** No sum overflows: amounts are compared by difference, and
  every total is of lamports that exist.

## 6. Threats

* **ATK-1** Bid or withdraw with someone's key but not their signature:
  the signer checks. (Settling needs none: ATK-2, ATK-7, ATK-11.)
* **ATK-2** Withdraw someone else's bid, or settle to the wrong seller or
  winner: the bid's seeds and `has_one`s; R-8's checks.
* **ATK-3** Create someone else's auction first: the seller is in the seeds
  and signs.
* **ATK-4** Re-initialize an auction or a bid account to reset it: `#[init]`.
* **ATK-5** Prefund an auction's, vault's or bid account's address: `#[init]`
  and the idempotent associated-account create take it; extra lamports
  in a bid account go to its bidder (or the winner) at close.
* **ATK-6** A forged auction or bid account: the owner and discriminator
  checks, and R-10 for the vault; for `withdraw`, a forged "auction" can't
  make a bid account the program didn't create, whose address is from
  the real auction's key.
* **ATK-7** The wrong vault or mint at settle or return.
* **ATK-8** Arithmetic at the edges: bids near u64::MAX lamports (the
  system program refuses what isn't there), `increment` of u64::MAX.
* **ATK-9** Another token program, or a Token-2022 mint.
* **ATK-10** Withdraw as the highest bidder, before or after the end, to
  leave the auction with a winner and no SOL: R-7.
* **ATK-11** Settle twice, or settle and return: the first closes the
  auction.
* **ATK-12** Snipe: a bid in the last slot moves the end (R-6); bid after
  the end: refused.
* **ATK-13** Lamports: settle moving more than the bid's `amount` to the
  seller, or a closed account's lamports to anyone but its payer: INV-1,
  INV-5, the `#[close]` targets.
* **ATK-15** Block settling: close the winner's token account (anyone can
  create it again first), or bid as the seller (R-4).
* **ATK-16** Block settling for good: send tokens straight to the vault.
  SPL Token won't close a token account that isn't empty, so moving only
  `lot` out would make every settle and return fail, and the winner's SOL
  would be stuck (R-7). Everything in the vault moves out (R-8, R-9).
  (Found while filling in REVIEW.md: see PROCESS-NOTES.md.)
* **ATK-17** Keep the auction open: one party with two keys outbids
  itself in each last window, moving the end each time. (Found by the
  independent review, L-1: 50 bids moved the end about two days past
  MAX_DURATION for 49 lamports.) The end stops at `latest_end` (R-6), and
  each bid raises the price by 1% (R-5): about 25 bids reach the cap,
  and the price is then over a quarter higher, which the party pays if
  it wins.
* **ATK-18** Hold the winner's SOL: freeze the vault (the mint's freeze
  authority, who may be the seller). Settling fails; after the grace the
  winner leaves with their SOL (R-12). (The independent review, L-2.)
* **ATK-19** Block settling with a program at a recipient's key: the
  seller deploys a program at their own key. The runtime then refuses
  settle's changes to the seller's lamports, so settling fails; after the
  grace the winner leaves (R-12). A program at the winner's key doesn't
  block settling.
* **ATK-14** An auction settled and created again at the same address
  (same seller, mint and id), with old bid accounts still open: bidding
  from one is refused (R-11), so its old amount can't count in the new
  auction; withdrawing it is allowed, since its bidder can't be the new
  auction's highest bidder, and its lamports are theirs either way.

## 7. Out of scope

* Cancelling an auction; changing its terms.
* A losing bidder who never withdraws keeps their own bid account open;
  it's their SOL and their rent. It never blocks settling.
* **Trust assumption: the mint's freeze authority** can freeze the vault
  or the winner's token account, and then settling fails until it thaws.
  The winner's SOL waits in their bid account until the grace is over
  (R-12, ATK-18); the lot waits in the vault until it thaws. A seller
  choosing a mint chooses its freeze authority; bidders should check it.
  (Refusing mints with a freeze authority would refuse most stablecoins.)
* **Shill bidding**: a seller can bid under another key to push the price
  up, as in any auction where keys cost nothing. The reserve is the
  seller's honest way to set a floor; a shill bid that wins pays the
  seller their own SOL back and keeps the lot, at the cost of the rent
  and fees. Nothing on chain can tell a shill's key from a bidder's.
* Bidding in SPL tokens; more than one lot.
* An auction extended again and again by bids in its last window: each
  bid must beat the last by the increment, so this ends when bidders
  stop.

## 8. Examples

1. Lot 1,000, reserve 1 SOL, increment 0.1 SOL, end slot 100, window 10.
   A bids 1 SOL, B bids 1.5 SOL; A withdraws and gets back 1 SOL and
   their bid account's rent. At slot 100 the seller settles: B gets the
   1,000 tokens, the seller 1.5 SOL plus the auction's and vault's rent,
   and B their bid account's rent.
2. A bid below the reserve, a bid that doesn't beat the highest by the
   increment, B withdrawing while highest, settling before the end, a bid
   after the end: each refused with its error.
3. A bid at slot 95, with the end at 100 and window 10, moves the end to
   105; a bid at slot 103 is then accepted.
4. No bids: after the end, `return_lot` gives the lot back and closes the
   auction and vault; settle fails (`NoBids`).

## 9. Open questions

* (none)

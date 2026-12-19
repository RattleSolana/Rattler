# vesting: specification

What the program must do, written before the code. Everything else in this
project answers to it: `model/` restates it in plain Rust, `src/lib.rt`
implements it, the tests check one against the other, and `REVIEW.md`
checks it against the ways programs like it get broken. Each rule has an
id (R-1, INV-1, ATK-1) that the code and the tests cite.

This is Rattler's worked example of the `blank` template's process; the
walk-through is [docs/worked-example-vesting.md](../../docs/worked-example-vesting.md).

## 1. Purpose

A grantor locks SPL tokens for one beneficiary, in up to eight tranches,
each released at its own slot. The beneficiary claims what has unlocked;
the grantor can take back what hasn't. Each grant holds its tokens in a
vault of its own (its associated token account), and the rent of its
account.

## 2. Actors

| Actor | Who | Trusted to |
|---|---|---|
| grantor | the key that created a grant | add tranches to it; revoke its tranches still locked |
| beneficiary | the key a grant names | claim its tranches once unlocked |
| anyone | any key | create a grant of their own to someone else |

## 3. State

| Account | Address | Fields | Rent |
|---|---|---|---|
| Grant | ("grant", grantor, beneficiary, mint): one per grantor, beneficiary and mint; the grantor in the seeds and signing, so no one else can create it first | grantor, beneficiary, mint, vault: Pubkey; deposited, claimed, revoked: u64; decimals: u8; tranches: up to 8 of (unlock_slot: u64, amount: u64, state: u8) | the grantor, at create |
| vault | the grant's associated token account of the mint (SPL Token's, not this program's) | a token account the grant owns | the grantor, at create |

A tranche's state is Locked (0), Claimed (1) or Revoked (2). It starts
Locked and leaves it at most once.

The tranches are a `List<Tranche, 8>` in the account: its size is fixed
(368 bytes with the discriminator) however many tranches there are, and
the bound keeps each instruction's loop over them short.

## 4. Instructions

For each: who signs, the accounts, the arguments, the rules in the order
they're checked, and what changes.

Every instruction takes the token program, and refuses any but SPL Token
(**R-2**, error 3000 from rattlec's `token::require_classic`): a
Token-2022 mint's transfer fees would leave the vault holding less than
its tranches, and its transfer hooks would run code of the mint's choosing
on every payout.

### 0 `create()`

Accounts: grantor (signer, writable, pays), beneficiary, mint (an
initialized mint), grant (writable, the address above), vault (writable),
the token program, the associated token program, the system program.

* **R-1** Anyone creates a grant of their own to someone else, once per
  beneficiary and mint. Creating it again fails (AccountInUse, 2015); a
  grant to oneself passes the same account twice (DuplicateAccount, 2001).
  The vault is created if it isn't there yet (the associated token
  program checks its address); it starts empty, with no tranches.

### 1 `add_tranche(unlock_slot: u64, amount: u64)`

Accounts: grantor (signer), grant (writable), mint, from (writable, the
grantor's tokens), vault (writable), the token program.

* **R-3** Only the grant's grantor adds (`NotTheGrantor`), with the
  grant's mint and vault (`WrongMint`, `WrongVault`).
* **R-4** The amount is more than zero: `ZeroAmount`.
* **R-5** A grant has at most 8 tranches: `TooManyTranches`.
* `amount` moves from `from` to the vault (SPL Token refuses more than
  `from` holds, error 1), and a Locked tranche of it, unlocking at
  `unlock_slot`, is added. An unlock slot already past is allowed: the
  tranche is claimable at once.

### 2 `claim()`

Accounts: beneficiary (signer), grant (writable), mint, vault (writable),
to (writable, any account of the mint), the token program.

* **R-6** Only the grant's beneficiary claims (`NotTheBeneficiary`), with
  the grant's mint and vault. Every Locked tranche whose unlock slot is at
  or before the current slot becomes Claimed, and their total moves from
  the vault to `to`. If there are none: `NothingToClaim`.

### 3 `revoke()`

Accounts: grantor (signer), grant (writable), mint, vault (writable), to
(writable, any account of the mint), the token program.

* **R-7** Only the grant's grantor revokes (`NotTheGrantor`), with the
  grant's mint and vault. Every Locked tranche whose unlock slot is after
  the current slot becomes Revoked, and their total moves from the vault
  to `to`. A tranche that has unlocked stays the beneficiary's, claimed or
  not. If there are none: `NothingToRevoke`.

* **R-8** Payouts (R-6, R-7) are signed by the grant, as its address
  ("grant", grantor, beneficiary, mint). An account with a grant's data
  at any other address can't be signed for: `NotAtItsAddress`.

Errors, in order (codes from 6000): `NotTheGrantor`, `NotTheBeneficiary`,
`WrongVault`, `WrongMint`, `ZeroAmount`, `TooManyTranches`,
`NothingToClaim`, `NothingToRevoke`, `NotAtItsAddress`.

## 5. Invariants

* **INV-1** A grant's vault holds at least its Locked tranches' total:
  deposited − claimed − revoked. (Exactly that, unless someone transfers
  tokens to the vault directly; see §7.)
* **INV-2** `claimed` and `revoked` are the totals of the tranches in
  those states; `deposited` is the total of all its tranches.
* **INV-3** A grant has at most 8 tranches, and a tranche, once added,
  keeps its unlock slot and amount.
* **INV-4** A tranche leaves Locked at most once: nothing is paid twice.
* **INV-5** No token is made or lost: the grantors', beneficiaries' and
  vaults' balances add up to what they held at the start.

## 6. Threats

`REVIEW.md` lists the classes to consider; `tests/tests/attacks.rs` has a
test for each.

* **ATK-1** Claim or revoke with the beneficiary's or grantor's key but
  not their signature: the signer checks.
* **ATK-2** Claim, revoke or add on someone else's grant with your own
  signature: R-3, R-6, R-7.
* **ATK-3** Create someone else's grant first, to own its address: the
  grantor is in the seeds and signs (R-1).
* **ATK-4** Create a grant again, to reset its tranches and strand the
  vault: R-1.
* **ATK-5** Send lamports to a grant's or vault's address first, so it
  can't be created: `#[init]` and the idempotent associated-account create
  take a prefunded address.
* **ATK-6** Pass a forged grant naming the attacker as beneficiary: the
  owner and discriminator checks, and R-8 for bytes at a wrong address.
* **ATK-7** Pay out of another grant's vault, or deposit a worthless
  mint: R-3, R-6, R-7 (`WrongVault`, `WrongMint`).
* **ATK-8** Overflow, or a ninth tranche: amounts are what was deposited,
  so no total passes the mint's supply; R-5.
* **ATK-9** Pass Token-2022 or a program of one's own as the token
  program: R-2.

## 7. Out of scope

* Closing a grant: its account's rent and the vault's stay.
* Tokens sent to the vault directly, not through `add_tranche`, belong to
  no tranche and stay in the vault.
* Changing the beneficiary, or the grantor.
* Linear (continuous) vesting: a schedule is up to 8 steps.
* Time in seconds: unlocks are by slot. A version by time would read the
  clock's unix timestamp instead.
* Token-2022 mints (R-2).

## 8. Examples

Concrete cases, each a test in `tests/tests/program.rs`.

1. At slot 5, tranches of 100 at slot 10 and 200 at slot 20: a claim
   fails (`NothingToClaim`); at slot 10 the claim pays 100; at slot 15 a
   revoke returns 200 to the grantor; the vault is empty; another revoke
   fails (`NothingToRevoke`), and so does another claim.
2. The beneficiary can't add or revoke and the grantor can't claim;
   creating twice fails (2015); 0 fails (`ZeroAmount`); more than the
   grantor holds fails (SPL Token's 1); a ninth tranche fails
   (`TooManyTranches`).
3. Tranches at slots 3, 1, 2 and 50: one claim at slot 3 pays the first
   three together.

## 9. Open questions

* (none)

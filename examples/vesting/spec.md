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
the grantor can take back what hasn't, and close the grant once nothing
is left locked, to get its rent back. Each grant holds its tokens in a
vault of its own (its associated token account).

## 2. Actors

| Actor | Who | Trusted to |
|---|---|---|
| grantor | the key that created a grant | add tranches to it; revoke its tranches still locked; close it once none is |
| beneficiary | the key a grant names | claim its tranches once unlocked |
| anyone | any key | create a grant of their own to someone else |

## 3. State

| Account | Address | Fields | Rent |
|---|---|---|---|
| Grant | ("grant", grantor, beneficiary, mint, id), `id` a u64 the grantor picks, little-endian: any number of grants per grantor, beneficiary and mint; the grantor in the seeds and signing, so no one else can create one first | grantor, beneficiary, mint, vault: Pubkey; id: [u8; 8]; locked: u64; decimals: u8; tranches: up to 8 of (unlock_slot: u64, amount: u64, state: u8) | the grantor, at create; back to the grantor at close |
| vault | the grant's associated token account of the mint (SPL Token's, not this program's) | a token account the grant owns | the grantor, at create; back to the grantor at close |

A tranche's state is Locked (0), Claimed (1) or Revoked (2). It starts
Locked and leaves it at most once.

The tranches are a `List<Tranche, 8>` in the account: its size is fixed
(360 bytes with the discriminator) however many tranches there are, and
the bound keeps each instruction's loop over them short. A grant whose 8
tranches are used is finished: the grantor closes it (R-9) and makes
another, with another id.

`locked` is what the vault owes: the Locked tranches' total. The grant
keeps no lifetime totals (deposited, claimed, revoked): those grow with
every add and revoke, and with tranches the size of a large mint's
supply they can pass a u64 even though no more than the supply is ever
in the vault. `locked` can't: see INV-2.

## 4. Instructions

For each: who signs, the accounts, the arguments, the rules in the order
they're checked, and what changes.

Every instruction takes the token program, and refuses any but SPL Token
(**R-2**, error 3000 from rattlec's `token::require_classic`): a
Token-2022 mint's transfer fees would leave the vault holding less than
its tranches, and its transfer hooks would run code of the mint's choosing
on every payout. `create` also refuses a mint SPL Token doesn't own (3000):
`#[mint]` accepts Token-2022 mints. The later instructions take only the
grant's own mint.

### 0 `create(id: u64)`

Accounts: grantor (signer, writable, pays), beneficiary, mint (an
initialized mint), grant (writable, the address above), vault (writable),
the token program, the associated token program, the system program.

* **R-1** Anyone creates a grant of their own to someone else, once per
  beneficiary, mint and id. Creating it again fails (AccountInUse, 2015); a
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

### 4 `close()`

Accounts: grantor (signer, writable, takes the rent), grant (writable),
mint, vault (writable), to (writable, any account of the mint), the token
program.

* **R-9** Only the grant's grantor closes (`NotTheGrantor`), with the
  grant's mint and vault, and only when no tranche is Locked
  (`StillLocked`): every tranche claimed or revoked. Tokens in the vault
  (only what was sent to it directly, past `add_tranche`) go to `to`; the
  vault closes and the grant closes, their rent to the grantor. The id can
  be used again, for a new grant.

* **R-8** Payouts (R-6, R-7, R-9) are signed by the grant, as its address
  ("grant", grantor, beneficiary, mint, id). An account with a grant's
  data at any other address can't be signed for: `NotAtItsAddress`.

Errors, in order (codes from 6000): `NotTheGrantor`, `NotTheBeneficiary`,
`WrongVault`, `WrongMint`, `ZeroAmount`, `TooManyTranches`,
`NothingToClaim`, `NothingToRevoke`, `NotAtItsAddress`, `StillLocked`.

## 5. Invariants

* **INV-1** A grant's `locked` is its Locked tranches' total, and its
  vault holds at least that (more if someone transfers tokens to it
  directly).
* **INV-2** No sum overflows. `locked` is at most what the vault holds,
  so at most the mint's supply, a u64; a claim's or revoke's total is a
  part of `locked`. So however many tranches are added and revoked, over
  however many grants, every sum fits.
* **INV-3** A grant has at most 8 tranches, and a tranche, once added,
  keeps its unlock slot and amount. A grant goes away only by closing,
  with no tranche Locked.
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
* **ATK-8** Overflow, or a ninth tranche: INV-2 and R-5. Tranches of the
  whole supply of a u64::MAX mint, added and revoked again and again, never
  overflow.
* **ATK-9** Pass Token-2022 or a program of one's own as the token
  program, or a Token-2022 mint with SPL Token's program: R-2.
* **ATK-10** Close a grant early, to take the vault's tokens or end the
  grant: R-9 (`StillLocked`), whether the Locked tranche is due or not.

## 7. Out of scope

* Tokens sent to the vault directly, not through `add_tranche`, belong to
  no tranche; they go to the grantor when the grant closes (R-9).
* A grant with a due tranche its beneficiary never claims can't close:
  its rent waits on the beneficiary. The grantor can't take a tranche
  that has unlocked.
* **Trust assumption: the mint's freeze authority.** A mint with one can
  freeze the vault, and then no claim, revoke or close goes through until
  it thaws it. The program doesn't refuse such mints (most stablecoins
  have a freeze authority); a grant in one trusts its freeze authority.
  `a_frozen_vault_blocks_payouts` in the attacks shows what it means.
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
4. A grant with 8 tranches, some claimed and the rest revoked, and 3
   tokens sent to its vault directly: it can't close while any is Locked
   (`StillLocked`) or by the beneficiary (`NotTheGrantor`); the grantor
   closes it and gets its rent, the vault's rent and the 3 tokens. Grant
   id 1 is created next, and id 0 again, as new.

## 9. Open questions

* (none)

# {{name}}: specification

What the program must do, written before the code. Everything else in this
project answers to it: `model/` restates it in plain Rust, `src/lib.rt`
implements it, the tests check one against the other, and `REVIEW.md`
checks it against the ways programs like it get broken. Each rule has an
id (R-1, INV-1, ATK-1) that the code and the tests cite, so a reviewer can
go from a sentence here to the line that enforces it and the test that
proves it.

The path, step by step, is in Rattler's
[docs/building-from-requirements.md](https://github.com/RattleSolana/Rattler/blob/main/docs/building-from-requirements.md).

What's filled in below is the example the project starts with (a tally);
replace it section by section with yours. Keep the headings: each one is a
question the spec has to answer.

## 1. Purpose

One paragraph: who uses it, for what, and what it holds.

> A tally: each admin keeps one number, which they add to and take from,
> between 0 and a cap. It holds no tokens or SOL beyond its own rent.

## 2. Actors

Every kind of key that signs an instruction, and what it's trusted with.
Anyone not listed is an attacker, and can sign anything they like.

| Actor | Who | Trusted to |
|---|---|---|
| admin | the key that opened a tally | change that tally, nothing else |
| anyone | any key | open a tally of their own |

## 3. State

Every account the program owns: its address (seeds, and why they're
unique and can't be taken first), its fields, and who pays its rent.
A collection in an account is a `List<T, N>`: write its N here, with
why it's enough. N fixes the account's size and bounds every loop over
it, and a full list is a rule with an error of its own, in section 4.

| Account | Address | Fields | Rent |
|---|---|---|---|
| Tally | ("tally", admin): one per admin; the admin in the seeds, so no one else can create it first | admin: Pubkey, value: u64 | the admin, at open |

## 4. Instructions

For each: who signs, the accounts, the arguments, the rules (each with an
id) in the order they're checked, and what changes. Errors are named here
and become the program's `#[error]` enum, in this order (codes from 6000).

### 0 `open()`

Accounts: admin (signer, writable, pays), tally (writable, ("tally",
admin)), the system program.

* **R-1** Anyone opens their own tally, once; it starts at 0 with them as
  its admin. Opening it again fails (AccountInUse, 2015).

### 1 `add(amount: u64)` and 2 `sub(amount: u64)`

Accounts: admin (signer), tally (writable).

* **R-2** Only the tally's admin may change it: `NotTheAdmin`.
* **R-3** The amount is more than zero: `ZeroAmount`.
* `add`: the value plus `amount`, unless that passes CAP (INV-1):
  `OverCap`.
* `sub`: the value minus `amount`, unless that is below 0 (INV-2):
  `NotEnough`.

Errors, in order: `NotTheAdmin`, `OverCap`, `NotEnough`, `ZeroAmount`.

## 5. Invariants

What must be true after every instruction, whatever was sent. The model
checks these after every step of the differential test.

* **INV-1** A tally's value is never above CAP (10^12).
* **INV-2** A tally's value is never below 0 (it's unsigned: no
  instruction wraps it).
* **INV-3** A tally's admin is the key its address comes from, and never
  changes.

## 6. Threats

What an attacker would try, and which rule stops it. `REVIEW.md` lists the
classes to consider; `tests/tests/attacks.rs` has a test for each one that
applies.

Answer these here, in the spec, before the code: each has been a real
bug in a program built this way, and `REVIEW.md` asks them again at the
end, when changing the answer costs more.

* **Closing and rent**: does every account the program creates close
  when it's done with, its rent back to whoever paid? Can an address be
  used again once closed, and if so, can anything left from its last use
  (an old record at a derived address) be mistaken for the new one?
* **Stuck funds**: does every token and lamport have a way out, including
  ones sent straight to the program's accounts by anyone? An account
  that must be empty to close can be kept from closing by one stray
  token.
* **Lifetime counters**: is any stored number a total that only grows?
  Store what's outstanding instead.
* **Collections that fill up**: what happens when a `List` is full for
  good?
* **External authorities**: a mint's freeze or mint authority, a
  delegate: what can each do to the program's accounts, and what's the
  way out for users when it does?
* **Recipients that can't be paid**: an account the program pays can be
  frozen, closed, or become a program. Does that block everyone else, and
  is there a way out after a time?
* **Deadlines and limits that can be extended**: can any deadline or limit
  be pushed back without end, and at what cost to an attacker, counting
  one party acting under several keys?

For the tally: it closes nowhere (one account per admin, rent its own);
it holds no tokens or SOL; its value is outstanding, not a total; no
lists, authorities or payments; nothing has a deadline.

* **ATK-1** Change a tally without the admin's signature: R-2, the signer
  check.
* **ATK-2** Change someone else's tally with your own signature: R-2.
* **ATK-3** Open someone's tally before they do: its address has the admin
  in its seeds.
* **ATK-4** Open a tally again to reset it: R-1.
* **ATK-5** Send lamports to a tally's address first so it can't be
  created: `#[init]` takes a prefunded address.
* **ATK-6** Pass a forged account with a tally's bytes: the owner and
  discriminator checks.
* **ATK-7** Pass an address that isn't ("tally", admin): the seeds check.
* **ATK-8** Overflow or underflow the value: INV-1, INV-2.

## 7. Out of scope

What it deliberately doesn't do, so no one assumes it does.

* Closing a tally (its rent stays in it).
* Transferring a tally to another admin.

## 8. Examples

Concrete cases, each a test in `tests/tests/program.rs`.

1. Open; add 7; take off 3: the value is 4.
2. Add CAP; adding 1 more fails (`OverCap`); take off CAP; taking off 1
   more fails (`NotEnough`); adding 0 fails (`ZeroAmount`).

## 9. Open questions

Anything not decided yet. The program isn't ready for review while this
section has entries.

* (none)

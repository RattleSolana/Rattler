# {{name}}: review checklist

Go through this before anyone else reviews the program, and again before
an external audit. For each item: tick it, and write where it's handled
(the line, the attribute, the test), or why it can't apply. An item left
blank is a finding. Most come from bugs found in real reviews of programs
like this one; the ones that look obvious are the ones that get missed.

The tests make some of this mechanical. `rattle test` runs the spec's
examples (`tests/tests/program.rs`), the program against its model
(`tests/tests/differential.rs`) and the attacks (`tests/tests/attacks.rs`).
The rest needs a person reading the code next to `spec.md`.

## The spec

- [ ] `spec.md` has no open questions left (section 9).
- [ ] Every rule (R-n) and invariant (INV-n) is enforced by a line of
      `src/lib.rt` that cites it, and modelled in `model/`.
- [ ] Every threat (ATK-n) has a test in `tests/tests/attacks.rs`.
- [ ] The model's errors are the program's, in the same order, with the
      same codes (`model::Error::code`).

## Each instruction's accounts

For every account of every instruction:

- [ ] **Signer**: every key whose authority the instruction uses signs
      (`#[signer]`). (Missing signer.)
- [ ] **Writable**: only what the instruction changes is `#[writable]`.
- [ ] **Owner and type**: every account the program reads data from is
      `Account<T>` (owner and discriminator checked), or a declared token
      account or mint (`#[token]`, `#[mint]`). (Forged account.)
- [ ] **Relations**: a stored key the instruction relies on is checked
      against the account passed (`#[has_one]`). (Someone else's account.)
- [ ] **Program addresses**: every derived account is checked against its
      seeds (`#[seeds]`), and every program called is checked
      (`#[address]`, or the standard library's checked calls). (Wrong
      derived address; fake program.)
- [ ] **Duplicates**: the same account passed twice can't be used as two
      (the compiler refuses repeats of declared accounts; check any read
      with `nth_account`).

## Creating, closing, resizing

- [ ] **Squatting**: no account a user needs can be created first by
      someone else. Seeds that are only public values (mints, a constant)
      let anyone take the address: put the owner's key in them, or make
      creation permissionless with nothing to gain by being first.
- [ ] **Front-running initialization**: a one-time setup (a config, an
      admin) can't be called by someone else between the deploy and the
      deployer's call: require the program's upgrade authority, or fix the
      admin in the program.
- [ ] **Prefunding**: every create tolerates lamports already at the
      address (`#[init(payer)]` or `create_or_adopt`, never a bare
      `system_create_account`).
- [ ] **Re-initialization**: an account can't be initialized again to
      reset it.
- [ ] **Closing**: a closed account's lamports go to the right key, its
      data is zeroed, and nothing later in the same transaction can use it
      (`#[close]`).
- [ ] **Stuck funds**: every token and lamport the program takes in has a
      way out for someone entitled to it: rent of closed records, forfeited
      or leftover rewards, dust from rounding.
- [ ] **Closing and rent**: every account the program creates can be
      closed once it's done with, its rent refunded to whoever paid it.
      An account at an address from fixed seeds that can't close is that
      address used up for good: put an id in the seeds, or close it.
- [ ] **A bounded collection that fills up for good**: when a `List` is
      full and its entries are never removed, what happens next? The
      account is finished (it closes, and another is made) or entries are
      removed; never a user stuck with a full account they can't replace.

## Arithmetic

- [ ] **Overflow**: every addition and multiplication is checked (Rattle's
      are, and abort) or proven bounded, including in u128; no `as`
      narrowing that can drop bits. Write the bound down: "bounded by the
      supply" is only true of what's held, not of what has passed through.
- [ ] **Lifetime counters vs outstanding amounts**: a stored number that
      only grows (total deposited, total claimed, a count) can overflow
      through cycles (deposit, withdraw, deposit again) even when no
      balance is ever large. Store what's outstanding instead, or prove
      the counter's bound over any sequence of instructions.
- [ ] **The model aborts where the program does**: its sums are checked,
      an overflow is `Error::Aborted`, and the differential test draws
      amounts near u64::MAX and near the largest supply a mint can have.
- [ ] **Rounding**: every division rounds in the program's favour, and
      the direction is written down.
- [ ] **Griefing by rounding**: an operation anyone can call often (an
      update, a crank) can't shrink what others get by rounding each time:
      carry remainders forward.
- [ ] **Accrual**: nothing accrues without a bound (a cap, a funded
      amount, an end time), and reward maths can never block a user's
      principal from coming out.
- [ ] **Deadlines and limits that can be extended**: can any deadline
      or limit (an end time, a cap, a lock) be pushed back without end,
      and at what cost to an attacker, counting one party acting under
      several keys? An extension needs a hard limit, and each step a real
      cost.
- [ ] **Edges**: 0, 1, the maximum, and one past each, are tested for
      every amount argument (the differential test picks them).

## Bounded collections (`List<T, N>`)

- [ ] **Capacity**: every `push` and `push_zeroed` is after a check for
      a full list that returns the spec's error; an unchecked one aborts
      the instruction, which is right only when the spec says a full list
      can't happen.
- [ ] **Compute**: every loop over a list (`for x in`, or `0..len()`)
      fits in a transaction at the list's capacity: the benchmark's worst
      case for each instruction, with the list full.
- [ ] **Order**: `swap_remove` moves the last element into the hole; no
      index stored elsewhere (in another account, in a client) points into
      a list that's removed from.

## External authorities

- [ ] **Recipients that can't be paid**: an account the program pays
      (or closes an account to) can be frozen, closed, or have a program
      deployed at its key, which the runtime won't let the program pay.
      For each: does it block others' funds, and what's the way out?
- [ ] **Authorities on accounts the program doesn't control**: a mint's
      freeze authority (can freeze a vault and block payouts), mint
      authority (can mint more), a token account's delegate or close
      authority, Token-2022's permanent delegate. For each: refused, or
      named in the spec as a trust assumption, with a test showing what
      it can do.

## Time and order

- [ ] **Clock**: times come from the clock sysvar, and the logic is right
      when time jumps (no blocks for hours) or doesn't move (two
      instructions in one slot). The tests set the slot (`harness::warp`,
      which checks the clock moved) before anything that depends on it:
      litesvm doesn't start at slot 0, so a "future" slot in a test that
      didn't set one is long past.
- [ ] **Ordering**: any two instructions in either order, or in one
      transaction, leave a state the spec allows.

## Calls to other programs

- [ ] Every program called is the real one (checked address).
- [ ] **Token programs**: the program says which it takes. SPL Token
      only: `token::require_classic` (rattlec/token.rt) on every
      instruction that touches tokens. Token-2022 too: its mints'
      extensions are handled (transfer fees mean less arrives than was
      sent; transfer hooks run the mint's code; a permanent delegate can
      take a vault's tokens) or refused.
- [ ] Program addresses sign only for what the program means them to.
- [ ] After a call, the program re-reads anything the call could have
      changed (balances, lengths) before relying on it.

## Deploying

- [ ] The build is reproducible: `rattle verify` matches the deployed
      program.
- [ ] The upgrade authority is planned: a multisig with a timelock, or
      none ([going to mainnet](https://github.com/RattleSolana/Rattler/blob/main/docs/going-to-mainnet.md)).
- [ ] The program has been run on devnet through its client.
- [ ] An external audit, before it holds anyone's money.

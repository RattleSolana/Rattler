# Accounts

A Solana program gets one block of input: each account (its flags, key,
owner, lamports and data), then the instruction data, then its own address.
`rattle::accounts` reads it.

```rust
use sol::*;
mod rattle;
use rattle::accounts::*;

fn entrypoint(input: u64) -> u64 {
    if !begin(input, 2) { return 1; }      // exactly two accounts, no repeats
    let vault = account(input, 0);         // &mut Account
    let owner = account(input, 1);
    if !owner.is_signer { return 2; }
    if !writable_owned(vault, program_id(input), 40) { return 3; }
    let amount = load_u64(ix_data(input) + 1);
    ...
}
```

## The rules it keeps

* **Call `begin` first.** It checks the number of accounts and refuses any
  account passed twice. Programs that trust two account positions to be
  different accounts (a source and a destination, say) are a classic way to
  lose funds; `begin` rules that out for every program that uses it.
* **Positions survive resizes.** Each account's data length can change
  during a call (a cross-program call can grow it). Accounts after it must
  still be found where the runtime put them, so `begin` records each
  account's original length and `account(input, i)` uses that, not the
  current one.
* **Check owners.** Data in an account your program doesn't own can say
  anything. `owned_by(a, program_id(input))` and `writable_owned` (owned,
  writable, and at least as long as the struct you'll read) are the checks
  to make before you trust an account's data.

## The functions

| | |
|---|---|
| `begin(input, n)` | exactly `n` accounts, none repeated; records original lengths |
| `count(input)` | how many accounts there are |
| `account(input, i)` | the `i`th account, as `&mut Account` |
| `data(a)` | the address of its data |
| `ix_data(input)`, `ix_len(input)` | the instruction data |
| `program_id(input)` | the address of this program's id |
| `key(a)`, `key_is(a, k)`, `key_eq(k1, k2)` | addresses |
| `owned_by(a, program)`, `has_data(a, len)`, `writable_owned(a, program, len)` | checks |
| `move_lamports(from, to, n)` | from an account this program owns to any writable one (see below) |
| `rent_exempt(space)` | lamports a new account of `space` bytes needs |

`Account`'s fields: `is_signer`, `is_writable`, `executable`, `key`,
`owner`, `lamports`, `data_len`.

## Moving lamports

A program can change an account's lamports directly, without the system
program, within the runtime's rules:

* **Only the program's own accounts can lose lamports.** The account
  debited must be owned by this program and writable; the account
  credited can be anyone's, but must be writable. (`move_lamports`
  checks both, and the arithmetic.)
* **After calls to other programs, not before.** In the auction example,
  settling moved a bid's lamports to the seller and then called SPL
  Token, and the runtime refused the instruction as unbalanced
  (`UnbalancedInstruction`, no error code), though the program returned
  0. Moved after the calls, it works. Do the calls first.
* **A system account can't be left below rent.** An account the system
  program owns must hold none, or at least an empty account's rent
  (890,880 lamports); anything between fails the transaction, with no
  error code. That applies to a payer the program debits by a system
  transfer, too.
* **A program at the recipient's key.** Someone can deploy a program at
  a key the program pays (the keypair is theirs): the auction example's
  tests show the runtime then refusing the instruction that credits it.
  If paying that account is what lets others' funds out, give them
  another way out after a time.

## Declaring them instead

The compiler can write all of the above for you. Declare an instruction's
accounts as a struct, and its handler:

```rust
#[accounts]
struct Increment {
    #[writable]
    counter: Account<Counter>,     // owned by this program, data at least a Counter
    #[signer]
    authority: Account,
}

#[instruction(1)]
fn increment(a: &Increment, amount: u64) -> u64 {
    a.counter.count += amount;
    0
}
```

The compiler generates the entry point: it dispatches on the first byte of
the instruction data, checks the data's length, loads the accounts, refuses
duplicates, checks each attribute, and decodes the arguments:

| Attribute | Checks |
|---|---|
| `#[signer]`, `#[writable]` | the account signed; it was passed writable |
| `#[owner(program)]`, `#[owner("..")]` | who owns it (`Account<T>` defaults to this program) |
| `#[address("..")]` | it is that address |
| `#[seeds("vault", user)]` | it is this program's address for these seeds (strings, or other accounts' keys); its bump is `a.vault_bump` |
| `#[mint]` | it is an initialized SPL token mint (Token or Token-2022): never a token account or a multisig |
| `#[token(mint = m, authority = u)]` | it is an initialized, unfrozen token account, under its mint's token program, of mint `m`, owned by `u` (each optional; `allow_frozen` accepts a frozen one, `no_extensions` refuses Token-2022 extensions) |
| `#[discriminator(N)]` | its data starts with `N` instead of its type's discriminator (never 0, never another type's; needed where two types share a name) |
| `#[init]` | an `Account<T>` being made a `T`: all of its data is still 0, and loading writes the discriminator; it must also be `#[signer]` (a new keypair account) or `#[seeds(..)]` |

Every `Account<T>` starts with its type's discriminator, the first 8 bytes
of SHA-256(`"account:T"`), and the `T` follows at byte 8: so an account of
another type can't be passed as a `T`, whatever its size. A handler that
creates the account itself writes it:

```rust
create_or_adopt(payer, counter, system, 8 + Counter::SIZE, a.program_id, 0);
set_discriminator(counter, "account:Counter");
let c = Counter::at(typed_data(counter));   // the Counter, after the 8 bytes
```

A failed check returns its own code (2000 and up) and logs which account
failed and why. The checks run in this order, and the first to fail
gives the code:

1. the number of accounts (2000);
2. each account in the order the struct declares them: passed twice
   (2001), `#[signer]` (2002), `#[writable]` (2003), then its own: still
   empty for `#[init]` (2015), `#[address]` (2006), the owner (2004), the
   size (2005), and the discriminator (2007, or all zeros for `#[init]`,
   2014);
3. again in order, what involves other accounts or the arguments: a
   `#[mint]`'s or `#[token]`'s owner, kind, state and fields (2004, 2011,
   2012, 2013, 2009, 2010), then `#[seeds]` (2008);
4. once all are loaded, `#[has_one]` (2017, or the error given) and
   `#[constraint]` (2018), in order;
5. the handler; then `#[close]` (2016 if an account closes into itself).

So a `#[token]` account of the wrong mint fails with 2009 before an
`Account<T>`'s `has_one` is looked at, and an account too small for its
type fails with 2005 before its discriminator is read. `rattle build` then writes the IDL from the declarations,
seeds included, so clients derive the addresses. Every template is written
this way; the language reference (rattlec's docs/LANGUAGE.md) has the
details. A field typed `Pubkey` (32 bytes) is an address to the IDL, so
clients read it as a `PublicKey`.

To use the standard library's calls from a handler, give it the accounts
with `adopt`:

```rust
let payer = adopt(a.payer as u64);            // an Account field
let pool = adopt(a.pool_info as u64);          // an Account<T> field's header
create_or_adopt(payer, ..., a.program_id, 0);
```

Adopt the accounts before any call that could resize one (it records each
data length as the original, as `begin` does).

## Your own account types

Lay the data out as a `#[repr(C)]` struct and view it in place:

```rust
#[repr(C)]
struct Counter { authority: [u8; 32], count: u64 }

let c = Counter::at(data(counter));       // &mut Counter over the data
c.count += 1;                             // checked: overflow aborts
```

`Counter::SIZE` is its size, for `has_data` and for creating the account.
Describe the same struct in idl.json (`"layout": "c"`) so clients can read
it.

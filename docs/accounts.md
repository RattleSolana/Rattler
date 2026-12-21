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

Declare the accounts an instruction needs and bind the expected authority
to its signer. The handler still checks the amount.

```rust
#[repr(C)]
struct Counter {
    authority: Pubkey,
    count: u64,
}

#[error]
enum CounterError { ZeroAmount }

#[accounts]
struct Increment {
    #[writable]
    #[has_one(authority)]
    counter: Account<Counter>,
    #[signer]
    authority: Account,
}

#[instruction(1)]
fn increment(a: &mut Increment, amount: u64) -> u64 {
    if amount == 0 { return CounterError::ZeroAmount; }
    a.counter.count += amount;
    0
}
```

The generated entry point selects the handler by the first byte, decodes
its arguments and loads its accounts. Here `#[signer]` requires a signature.
`#[has_one(authority)]` also requires that account's key to match the
counter's stored authority. Both checks run before `increment`. Replacing
the amount guard with `requires { amount > 0 }` would remove the runtime
check and produce a compiler warning.

| Attribute | Checks |
|---|---|
| `#[signer]`, `#[writable]` or `#[mut]` | require the signer or writable flag, respectively |
| `#[owner(program)]`, `#[owner("..")]` | who owns it (`Account<T>` defaults to this program) |
| `#[address("..")]` | it is that address |
| `#[seeds("vault", user, args.id)]` | derive this program's address from literals, account keys or instruction arguments. For a field named `vault`, the bump is `a.vault_bump` |
| `#[mint]` | it is an initialized SPL token mint (Token or Token-2022): never a token account or a multisig |
| `#[token(mint = m, authority = u)]` | it is an initialized, unfrozen token account, under its mint's token program, of mint `m`, owned by `u` (each optional; `allow_frozen` accepts a frozen one, `no_extensions` refuses Token-2022 extensions) |
| `#[discriminator(N)]` | its data starts with `N` instead of its type's discriminator (never 0, never another type's; needed where two types share a name) |
| `#[init]` | an `Account<T>` being made a `T`: all of its data is still 0, and loading writes the discriminator; it must also be `#[signer]` (a new keypair account) or `#[seeds(..)]` |
| `#[init(payer = user)]` | create or adopt the account before initialisation, funded by `user` |
| `#[has_one(authority)]` | match the stored key against account `authority` |
| `#[constraint(!vault.locked)]` | check the expression after loading the accounts |
| `#[realloc(space = N, payer = user, zero)]` | resize during loading, zero new bytes and settle any rent refund after success |
| `#[close(to = user)]` | after success, transfer the balance to `user`, clear the data and release ownership |

A declaration alone runs no checks. A manual entry point must call
`Group::load(input)`. The compiler warns about unused groups and paths
that can report success without loading any declared group. Confirm
that each path loads the correct group before using its accounts.
Argument seeds, payer-funded
initialisation, resizing and closing require `#[instruction]` dispatch.

Every `Account<T>` starts with its type's discriminator, the first 8 bytes
of SHA-256(`"account:T"`), and the `T` follows at byte 8: so an account of
another type can't be passed as a `T`, whatever its size. A handler that
creates the account itself writes it:

```rust
create_or_adopt(payer, counter, system, 8 + Counter::SIZE, a.program_id, 0);
set_discriminator(counter, "account:Counter");
let c = Counter::at(typed_data(counter));   // the Counter, after the 8 bytes
```

When an account check fails, the program logs the reason and returns
the corresponding code. The first failing check determines the result.

1. Check that enough accounts were supplied (2000).
2. For each declared field check duplicates (2001), signer (2002) and
   writability (2003). Check a fixed address (2006), owner (2004), size
   (2005) and discriminator (2007) where required. Initialisation has
   separate freshness checks (2014 and 2015).
3. Check token and mint properties (2004 and 2009–2013), then seeds (2008)
   for each field. Perform any required creation or resizing (2019 for
   excessive growth) during loading. Write initial discriminators.
4. For each loaded account, check `#[has_one]` (2017) followed by
   `#[constraint]` (2018). Either may specify its own error code.
5. Run the handler. After success the dispatcher settles any resizing
   refunds and handles `#[close]` (2016 if an account closes into itself).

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

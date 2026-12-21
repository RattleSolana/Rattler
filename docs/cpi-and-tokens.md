# Calling other programs, and tokens

`rattle::cpi` builds calls to other programs in the heap and makes them
with `invoke_signed`. Each named call **checks the program account it is
given is the real program** (executable, with the right id) and fails with
`cpi::WRONG_PROGRAM` otherwise: a program that calls whatever "token
program" its caller passes can be tricked into calling the caller's.

## The system program

```rust
system_transfer(from, to, system, lamports, n_seeds)
create_or_adopt(payer, new, system, space, owner, n_seeds)
system_create_account(payer, new, system, lamports, space, owner, n_seeds)
```

`new` must sign: a keypair in the transaction, or a program address whose
seeds you've set (`n_seeds` of them).

Use `create_or_adopt` to create accounts. It's rent-exempt by itself.
Unlike `system_create_account`, it also works when someone has sent
lamports to the address first. For an address anyone can work out (any
program address), that would otherwise block the instruction for good.
It tops the account up to the rent minimum, then allocates and assigns
it. An account that already has data or another owner gets
`cpi::ACCOUNT_IN_USE`.

## SPL Token

```rust
token_initialize_mint(mint, token, decimals, authority_key)   // no freeze authority
token_mint_to(mint, destination, authority, token, amount, n_seeds)
token_transfer(source, destination, authority, token, amount, n_seeds)
token_burn(source, mint, authority, token, amount, n_seeds)
token_approve(source, delegate, owner, token, amount, n_seeds)
token_close_account(account, destination, owner, token, n_seeds)  // empty accounts only; rent to destination
```

With `n_seeds = 0` the authority signs the transaction itself; with a
program address as authority, set its seeds first and pass their count
(see [Program addresses](pdas.md)).

## Token-2022, or either token program

The "checked" calls take the mint's decimals, which the token program
checks, and work with SPL Token or Token-2022, whichever program account
you pass (anything else is refused with `WRONG_PROGRAM`):

```rust
token_transfer_checked(source, mint, destination, authority, token, amount, decimals, n_seeds)
token_mint_to_checked(mint, destination, authority, token, amount, decimals, n_seeds)
is_token_program(token)   // SPL Token or Token-2022
```

With Token-2022, a mint with a transfer fee delivers less than `amount`,
and one with a transfer hook needs more accounts than these calls pass, so
they fail with it. Check the mint's extensions if your program accepts any
Token-2022 mint.

## The compiler's typed helpers

rattlec ships its own CPI helpers (`lib/cpi.rt`, `lib/system.rt`,
`lib/token.rt`), and Rattler serves the copies of the compiler it pins
beside every program, under `rattlec/`, without a file on disk:

```rust
#[path = "rattlec/cpi.rt"] mod cpi;
#[path = "rattlec/system.rt"] mod system;   // transfer, create_account, allocate, assign, create_or_adopt
#[path = "rattlec/token.rt"] mod token;     // transfer_checked, mint_to, burn, close_account, approve,
                                            // set_authority, create_ata_idempotent, ...
```

Each takes accounts as `a.name as u64` (`a.name_info as u64` for an
`Account<T>`), checks the program account it calls, and returns 0 or an
error code (`WRONG_PROGRAM`, 3000). `token::require_classic(token)` is 0
only for SPL Token: Token-2022 too gets 3000, for a program that doesn't
handle Token-2022's extensions. To sign as a program address, set its
seeds and take the count:

```rust
cpi::cpi_seed(0, "grant".as_ptr(), 5);
cpi::cpi_seed(1, g.grantor.as_ptr(), 32);
let n = cpi::signer_for(2, a.program_id, a.grant_info as u64 + cpi::ACC_KEY);  // 0: not the address
token::transfer_checked(vault, mint, to, a.grant_info as u64, token, amount, decimals, n)
```

They keep their seeds and call in the heap's first 1,377 bytes, which this
library's calls use too. Either set is fine, and both in one program, as
long as each call's seeds are set with the helpers of the set that makes
it. [examples/vesting](../examples/vesting) uses them. CI checks the copies
are byte for byte the pinned compiler's.

## Sysvars

`rattle::sysvar` reads the clock and rent from their sysvar accounts,
passed to the instruction:

```rust
let clock = account(input, 3);
if !sysvar::is_clock(clock) { return WRONG_SYSVAR; }
let now = sysvar::unix_timestamp(clock);          // also clock_slot, epoch
let rent = account(input, 4);
if !sysvar::is_rent(rent) { return WRONG_SYSVAR; }
let lamports = sysvar::minimum_balance(rent, 165); // rent-exempt minimum
```

`sol::slot()` gives the slot with no account.

## Associated token accounts

```rust
ata_create(payer, ata, owner, mint, system, token, ata_program)
```

creates `owner`'s associated token account for `mint` (idempotently: it
succeeds if it exists). The associated token program checks the address.

## Reading token accounts

`rattle::token` lays out SPL Token's accounts as packed structs:

```rust
if !is_token_account_of(vault, key(mint), key(authority)) { return WRONG_VAULT; }
let reserve = token_account(vault).amount;
let supply = mint(mint_acc).supply;
```

`is_mint` and `is_token_account` check the owner is SPL Token, the length is
exact and the account is initialized before you read it.

## Rounding

`rattle::math` does the arithmetic token programs need, in u128 where it
matters, with the rounding direction in the name:

```rust
mul_div_down(a, b, c)        // a * b / c, rounded down
mul_div_up(a, b, c)          // rounded up
bps_up(amount, 30)           // 0.3%, rounded up (a fee)
half_up(x)                   // ceil(x / 2) across the full u128 range
isqrt(x)                     // floor of the square root
```

Round in the program's favour: fees up, payouts down. A result that doesn't
fit a u64 aborts rather than wrapping. The amm template's `quote` is an
example.

## Limits

One call at a time: a call's accounts, metas and data live in the heap's
first 2 KiB (up to 12 accounts and 512 bytes of data), which the library
reserves; your own heap use should start at `rattle::USER_HEAP`.

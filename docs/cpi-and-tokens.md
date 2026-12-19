# Calling other programs, and tokens

`rattle::cpi` builds calls to other programs in the heap and makes them
with `invoke_signed`. Each named call **checks the program account it is
given is the real program** (executable, with the right id) and fails with
`cpi::WRONG_PROGRAM` otherwise: a program that calls whatever "token
program" its caller passes can be tricked into calling the caller's.

## The system program

```rust
system_transfer(from, to, system, lamports, n_seeds)
system_create_account(payer, new, system, lamports, space, owner, n_seeds)
```

`new` must sign: a keypair in the transaction, or a program address whose
seeds you've set (`n_seeds` of them). Fund it with
`rent_exempt(space)`.

## SPL Token

```rust
token_initialize_mint(mint, token, decimals, authority_key)   // no freeze authority
token_mint_to(mint, destination, authority, token, amount, n_seeds)
token_transfer(source, destination, authority, token, amount, n_seeds)
token_burn(source, mint, authority, token, amount, n_seeds)
token_approve(source, delegate, owner, token, amount, n_seeds)
```

With `n_seeds = 0` the authority signs the transaction itself; with a
program address as authority, set its seeds first and pass their count
(see [Program addresses](pdas.md)).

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
isqrt(x)                     // floor of the square root
```

Round in the program's favour: fees up, payouts down. A result that doesn't
fit a u64 aborts rather than wrapping. The amm template's `quote` is an
example.

## Limits

One call at a time: a call's accounts, metas and data live in the heap's
first 2 KiB (up to 12 accounts and 512 bytes of data), which the library
reserves; your own heap use should start at `rattle::USER_HEAP`.

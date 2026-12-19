# Program addresses

A program address is derived from seeds and a program's id, and has no
private key: only that program can sign for it, in a call it makes. They
hold a program's state (one config, one pool per pair of mints) and its
funds (a vault's authority).

`rattle::pda` keeps up to eight seeds in a table in the heap:

```rust
use rattle::pda;

pda::seed(0, "pool".as_ptr(), 4);
pda::seed(1, key(mint_a), 32);
pda::seed(2, key(mint_b), 32);
if !pda::is(pool, 3, program_id(input)) { return WRONG_ADDRESS; }
let bump = load_u8(pda::BUMP);
```

`is` finds the address (and its bump) and compares it with the account's
key. It also appends the bump as the next seed, so the table is ready to
sign: pass `n_seeds = 4` (three seeds and the bump) to the call that needs
the pool's signature, such as creating it:

```rust
system_create_account(payer, pool, system, rent_exempt(Pool::SIZE), Pool::SIZE, program_id(input), 4);
```

## Store the bump

Finding an address searches bumps from 255 down; it costs compute. Store
the bump when you create the account, and later use

```rust
pda::is_with_bump(pool, 3, p.bump, program_id(input))
```

which derives once. It leaves the same table ready to sign.

## Notes

* Seeds are at most 32 bytes each. A seed points at memory: a string
  literal, an account's key, a field; it must still hold the same bytes
  when the call that signs is made.
* Setting seeds again overwrites the table, so set up the address you need
  to sign with right before the call. The templates' `authority_signs`
  does exactly that.
* `pda::find(n, program)` gives the bump without comparing, with the address
  in `pda::ADDRESS`.

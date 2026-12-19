# Program addresses

A program address is derived from seeds and a program's id, and has no
private key: only that program can sign for it, in a call it makes. They
hold a program's state (one config, one pool per pair of mints) and its
funds (a vault's authority).

## Declared

With declared accounts, the compiler checks the address and finds its
bump:

```rust
#[accounts]
struct Open {
    #[signer] #[writable] owner: Account,
    #[seeds("vault", owner)] #[writable] vault: Account,
    #[address("11111111111111111111111111111111")] system_program: Account,
}
```

A seed is a string or another of the instruction's accounts (its key). The
bump is `a.vault_bump`. To sign with the address, set the same seeds and
the bump, then pass their count:

```rust
pda::seed(0, "vault".as_ptr(), 5);
pda::seed(1, key(owner), 32);
pda::with_bump(2, a.vault_bump as u8);
create_or_adopt(owner, vault, system, 8 + Vault::SIZE, a.program_id, 3);
set_discriminator(vault, "account:Vault");   // now an Account<Vault>
```

A seed can also be one of the instruction's arguments, `args.id`: its
bytes in the instruction data, little-endian (the escrow template's
`#[seeds("escrow", maker, args.id)]`).

The IDL lists the seeds, and the generated client derives the address
(`findVaultAddress`), filling it in when you leave it out.

## By hand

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
create_or_adopt(payer, pool, system, Pool::SIZE, program_id(input), 4);
```

Create accounts at program addresses with `create_or_adopt`, not
`system_create_account`. Anyone can work out a program address and send
it lamports before you create the account. The system program then
refuses to create it, for good, and an instruction that only creates is
blocked: no vault for that owner, no next proposal. `create_or_adopt`
tops such an account up to rent, allocates and assigns it instead.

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

# Coming from Anchor

If you know Anchor, most of Rattle will look familiar: accounts are
declared on a struct, attributes say what to check, errors are an enum
and the IDL is written for you. This page maps Anchor's pieces to
Rattler's, one at a time, and says plainly where Rattler has no
equivalent yet.

Rattle is not Rust, and it doesn't run Anchor programs. A program is
written again in Rattle. Its account layouts can match an Anchor
program's, because the account discriminator is the same (below).

Some rows say **coming in compiler 0.3.0**: those attributes are being
added to the Rattle-Svm compiler now. Until a Rattler release pins that
compiler, write those checks by hand, as the templates do.

## Accounts

| Anchor | Rattler | Notes |
|---|---|---|
| `#[derive(Accounts)] struct Ctx<'info>` | `#[accounts] struct Ctx` | The compiler writes the loading and checks; the handler gets `a: &Ctx`. [Accounts](accounts.md) |
| `Account<'info, T>` | `Account<T>` | Owned by this program, starting with T's discriminator, then `T` read in place (no copy). |
| `#[account]` on the data type | `#[repr(C)] struct T` | A plain fixed-size struct; fields are integers, `bool`, `Pubkey`, arrays. |
| `AccountLoader` / `zero_copy` | `Account<T>` | Every `Account<T>` is zero-copy already. |
| `UncheckedAccount`, `AccountInfo` | `Account` | Checked only by the attributes you put on it. |
| `Signer<'info>` | `#[signer] x: Account` | |
| `#[account(mut)]` | `#[writable]` | Writing through a field that isn't `#[writable]` doesn't compile. |
| `Program<'info, System>`, `Program<'info, Token>` | `#[address("1111…")]` on an `Account` | The templates do this for each program they call. |
| `Sysvar<'info, Clock>` | `#[address("SysvarC1ock…")]` plus `rattle::sysvar` | The clock and rent can also be read without an account: `sol::rent_minimum`. |
| `owner = p` | `#[owner(p)]` | |
| `address = k` | `#[address("…")]` | |
| `seeds = [b"vault", user.key().as_ref()], bump` | `#[seeds("vault", user)]` | Canonical bump, found by the check; it is `a.vault_bump`. A seed is a string, another account or `args.x`, an instruction argument. [Program addresses](pdas.md) |
| `bump = state.bump` (stored bump) | not yet | The check always searches for the canonical bump. |
| `#[instruction(id: u64)]` for seeds | `args.id` in `#[seeds(..)]` | The argument is read from this instruction's data. |
| `mint::…`, `Account<'info, Mint>` | `#[mint]` | An initialized mint of either token program; never a token account or multisig. |
| `token::mint = m, token::authority = u`, `Account<'info, TokenAccount>` | `#[token(mint = m, authority = u)]` | Also checks initialized, not frozen (`allow_frozen` to accept) and the same token program as the mint. |
| `InterfaceAccount` (Token-2022 extensions) | accepted by default | `no_extensions` refuses extended accounts. [Security model](security-model.md) |
| `associated_token::…` | `rattle::cpi::ata_create`, then `#[token(..)]` | No attribute derives the address. |
| `init, payer = p, space = n` | **coming in compiler 0.3.0** as `#[init(payer = p, space = n)]` | Today: `create_or_adopt` (which also takes an address someone prefunded, as Anchor's `init` does) and `set_discriminator` in the handler, as every template does, or `#[init]` on an account created earlier in the transaction (it must be `#[signer]` or `#[seeds]`, all zeros). |
| `init_if_needed` | not supported | Deliberately: an account is created by one instruction. |
| `close = dest` | **coming in compiler 0.3.0** as `#[close(to = dest)]` | Today: move the lamports out and zero the data by hand; `rattle::cpi::token_close_account` for token accounts. |
| `realloc = n, realloc::payer = p` | **coming in compiler 0.3.0** as `#[realloc]` | Today: not supported. |
| `has_one = authority` | **coming in compiler 0.3.0** as `#[has_one]` | Today: `key_eq(a.state.authority.as_ptr(), a.authority.key.as_ptr())` in the handler, returning your error. |
| `constraint = expr @ Err` | **coming in compiler 0.3.0** as `#[constraint]` | Today: an `if` at the top of the handler. |
| `remaining_accounts` | `rattle::accounts::nth_account(i)`, `account_count()` | More accounts may follow the declared ones; the standard library's `nth_account` reads any of them by index (a repeated one resolves to its first appearance). They have no generated checks: check owner, key and flags yourself, as the `multisig` template does. |

The checks run in the order the fields are declared, and no account may
be passed twice among the declared ones, where Anchor allows it in some
cases. See the [security model](security-model.md) for what
the checks guarantee.

## Instructions

| Anchor | Rattler | Notes |
|---|---|---|
| `pub fn name(ctx: Context<Ctx>, x: u64) -> Result<()>` | `#[instruction(N)] fn name(a: &Ctx, x: u64) -> u64` | Returns 0 for success or an error code. |
| 8-byte instruction discriminator, `sha256("global:name")` | one byte, the `N` you choose | Not compatible with Anchor clients: use the generated client. |
| `ctx.accounts.x`, `ctx.bumps.x` | `a.x`, `a.x_bump` | |
| `ctx.program_id` | `a.program_id` | The address of the 32-byte id. |
| argument types | integers (`u8`…`u128`, `i8`…`i128`), `bool`, `Pubkey`, `[u8; N]` | No strings, vectors or options as arguments. |

## Data and errors

| Anchor | Rattler | Notes |
|---|---|---|
| account discriminator, `sha256("account:T")[..8]` | the same | An Anchor account of type `T` with the same layout reads as Rattle's `Account<T>`. |
| `#[error_code] enum E { #[msg("…")] X }` | `#[error] enum E { /// … X }` | Codes from 6000, as Anchor's; the doc comment is the message, in the IDL and the generated client. |
| `require!(cond, E::X)` | `if !cond { return E::X; }` | |
| Anchor's own errors (2000–2999 for constraints) | the compiler's checks, 2000–2014 | Different numbers: `rattle idl` lists them. |
| `#[event]`, `emit!` | **coming in compiler 0.3.0** as `#[event]` / `emit!` | Today: `log` and `rattle::logging`. |
| `msg!` | `log`, `log_u64`, `rattle::logging::log_value` | |

## CPI

| Anchor | Rattler | Notes |
|---|---|---|
| `CpiContext::new(..)` + `system_program::transfer` | `rattle::cpi::system_transfer` | |
| `token::transfer_checked`, `mint_to`, `burn`, `close_account` | `rattle::cpi::token_transfer_checked`, … | Both token programs; [Calling other programs](cpi-and-tokens.md). |
| `CpiContext::new_with_signer(.., seeds)` | the same call with `n_seeds`, after setting the seeds with `rattle::pda` | The templates' `*_signs` functions show it. |
| any other program | `rattle::cpi::meta`, `info`, `call` | Build the instruction and call it. |

## IDL, clients and tests

| Anchor | Rattler | Notes |
|---|---|---|
| `anchor build` writes `target/idl/*.json` | `rattle build` writes `target/idl/<name>.json` | Its own format, not Anchor's: instructions, accounts with checks and seeds, types with offsets, errors. |
| `@coral-xyz/anchor` `Program` client | `rattle client` | A TypeScript file for `@solana/web3.js`: instruction builders that derive seeded accounts, account decoders, `find…Address`, error messages. [Clients](clients.md) |
| `anchor test` (TypeScript, a local validator) | `rattle test` | Rust tests in Solana's VM via litesvm; no validator. |
| `anchor deploy`, `anchor upgrade` | `rattle deploy`, `rattle upgrade` | Devnet. |
| `anchor verify` | `rattle verify` | Rebuilds and compares byte for byte. |
| `declare_id!` | the keypair in `target/deploy/` | `rattle keys` shows it. |

## Not supported yet

Besides the rows marked above:

* Strings, vectors and options in arguments or account data: data is
  fixed-size.
* Anchor's IDL format and clients: use `rattle client`.
* Upgrading an Anchor program in place to a Rattle one works only if you
  keep its instruction encoding, which Rattle's one-byte discriminators
  don't.

Rattler is young and unaudited: devnet only, for now.

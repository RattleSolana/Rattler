# Security model

What the checks the compiler generates from `#[accounts]` promise, and
what they leave to you. The language reference,
[Rattle-Svm's docs/LANGUAGE.md](https://github.com/RattleSolana/Rattle-Svm/blob/main/docs/LANGUAGE.md),
states each check exactly; [Accounts](accounts.md) shows them in use.

Rattler and the compiler are young and **not audited**. Use them on devnet.

## What the generated checks guarantee

Before your handler runs, the generated entry point refuses the
instruction, with a code from 2000 up and a log line naming the account,
unless:

* **The accounts are distinct and all there.** There are enough of them
  (2000), and no declared account is passed twice (2001), so one account
  cannot play two roles: `from` and `to`, or `vault` and `destination`.
* **Signers signed and writable accounts were passed writable** (2002,
  2003).
* **Owners are right** (2004). An `Account<T>` is owned by this program
  unless `#[owner(..)]` says otherwise.
* **Each `Account<T>` is a `T`.** Its data starts with `T`'s 8-byte
  discriminator (2007) and is big enough for one (2005). Another account
  type this program owns can't pose as a `T`, whatever its size.
* **Addresses are the ones you named.** `#[address(..)]` is that key
  (2006); `#[seeds(..)]` is this program's address for those seeds,
  canonical bump, with `args.x` seeds read from this instruction's own
  arguments (2008).
* **Token accounts are what they claim.**
  * `#[mint]` is an initialized mint.
  * `#[token]` is an initialized token account: not frozen unless you add
    `allow_frozen`, of the mint and authority you named (2009, 2010), and
    under the same token program as its mint.
  * Neither can be passed as the other, and neither can be a multisig
    (2011 for the wrong kind of account, 2012 uninitialized, 2013 frozen).
* **`#[init]` makes a new account.** Every byte of its data is zero, and
  it is bound to the caller: it is `#[signer]` (a fresh keypair account,
  created in the same transaction) or `#[seeds(..)]` (an address only this
  program can sign for). Loading then writes the discriminator.

The attack tests in each template (`tests/` of `rattle new --template
escrow`, say) pass the wrong account for each check and expect its code.

## What they don't guarantee

* **Your program's logic.** The checks are about the accounts you were
  passed, not what you do with them. Who may call an instruction (an admin
  field compared with a signer), amounts, rounding, slippage and state
  transitions are yours: each template shows one way, with its own
  `#[error]`s.
* **Token-2022 extensions.** By default `#[mint]` and `#[token]` accept
  Token-2022 accounts with extensions, and several change what a transfer
  means:
  * a transfer fee makes the receiver get less than was sent;
  * a permanent delegate can move tokens out of your vault;
  * a transfer hook runs another program, and may refuse the transfer;
  * a default frozen state or a freeze authority can freeze your vault;
  * a mint close authority can close the mint.

  Add `no_extensions` (`#[mint(no_extensions)]`, `#[token(.., no_extensions)]`)
  to accept only plain 82- and 165-byte accounts. If you take extensions,
  read the ones that matter to you and measure balances before and after a
  transfer, rather than trusting the amount you sent.
* **That creating an account succeeds.** An address can be given lamports
  before your program creates an account there. The system program's
  `create_account` then fails, so whoever pays first can block a seeded
  account whose seeds they can guess. This is a denial of service, not a
  takeover: `#[init]` binds the account to a signer or to seeds either way.
  Where that matters, put something the caller chooses in the seeds (an
  `args.id`, their key) or fund the address with transfer, allocate and
  assign.
* **One meaning per type name across modules.** An `Account<T>`'s
  discriminator comes from `T`'s name without its module, so
  `treasury::State` and `notes::State` would share one. The compiler
  refuses that unless each declares its own `#[discriminator(N)]`, and it
  refuses `#[discriminator(0)]` and two types with the same discriminator.
  Accounts written by another program, or by an earlier version of yours
  with a different layout, are not told apart by these checks.
* **The programs you call.** A call goes to the program id you give it.
  Declare program accounts with `#[address(..)]` so a lookalike is
  refused, as the templates do for the system and token programs.
* **Closed accounts.** Closing one (`token_close_account`, or moving out
  all of a program account's lamports) doesn't erase it within the same
  transaction. Zero the data, or check that it can't be reused, before you
  rely on it being gone.

## Versions

The guarantees above describe the compiler after its Security fixes:
`#[init]` bound to a signer or seeds, multisigs refused as mints and token
accounts, no zero or shared discriminators, and structs found by their
full module path. Rattler 0.1.0, on an earlier compiler, has none of
these; the [changelog](../CHANGELOG.md) says which Rattler release
includes them. Report a problem through the repository's issues, and
don't put funds behind a program built with Rattler.

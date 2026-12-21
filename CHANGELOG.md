# Changelog

## Unreleased

### Program size and compute

* The eight existing templates compile to 417,200 bytes in total,
  down from 444,472 with rattlec v0.4.0. Across 562 successful calls
  per compiler, 24 instruction types used fewer median compute units
  and nine were unchanged. The new fees template was unchanged on
  both measures. See the [comparison and reproduction steps](benchmarks/).

### Standard library

* Fixed `rattle::math::isqrt(u128::MAX)`. The initial estimate used to
  overflow before the first iteration. It now calls `half_up`, which
  divides before rounding. A VM test compares 13 inputs with Rust's
  integer square root, including the largest `u128`.

### Security

* Pinned the compiler to [`35110d3`](https://github.com/RattleSolana/rattlec/commit/35110d3c13d1686f3be198c75ee42656a5c41c5f). Unchecked specifications and
  unused account groups produce warnings with source locations. Invalid
  declarations fail even in projects that allow warnings.
* Manual entry points warn when they can return success without loading
  declared accounts. Sibling imports keep local build paths out of
  compiled panic messages. The auction now uses `Auction::DISCRIMINATOR`
  and tests the resulting account bytes against the original format.
* All source builds support `--strict`. New projects reject warnings
  through `Rattle.toml`. Existing projects show warnings by default, including
  in quiet builds. See [build policy](docs/framework-vs-compiler.md).
* The CLI uses the program, diagnostics and declared interface from one
  compilation. IDL commands, clients, TypeScript tests and benchmarks
  no longer reuse a previous build's IDL when declarations disappear.
* The VS Code extension shows compiler warnings in the Problems panel.
  The language server explains unchecked annotations on hover.

### Source proofs

* Use `--require-proofs` on a source build or `warnings = "prove"` in
  `Rattle.toml`. The build requires a nonempty set of checked contracts
  and stops on an unproved property or other warning before writing
  files. The [standard library tests](docs/source-proofs.md#integer-square-root)
  check 41 obligations over ten math helpers, including `u128` rounding.
* [`rattle new quotes --template fees`](templates/fees) generates a
  proof-checked quote program, VM tests, a TypeScript event test and
  a compute baseline. CI generated from a Git build installs that CLI
  revision. The fees workflow also installs Z3.
* [`rattle prove`](docs/source-proofs.md) checks contracts of pure
  functions with Z3, using the same sources and standard library as a
  project build. Use `--function` to select a function and `--emit-smt2`
  to export the queries. Reports include the scope and input witnesses.
  This command leaves build warnings and deployment files unchanged.

## 0.3.2 (2026-12-19)

On rattlec 0.4.0 (f8f0eee). The second factory pilot (examples/auction),
its review fixes, and what both taught the blank template and the docs.

### Added

* `examples/auction`: the second pilot of building from requirements, an
  English auction of SPL tokens for SOL, with its process notes. Checked
  in CI like `examples/vesting`.
* `harness::restart_keys(seed)`: a differential test's case gets keys
  that depend only on its seed, so a failing seed replays alone
  (`DIFF_SEED`). The blank template's differential test and the vesting
  example call it.
* `harness::last_failure()`: the last failed transaction's error and
  logs, which the differential tests now print when they fail;
  `RATTLE_LOGS=1` prints every failed transaction's.
* Docs: moving lamports directly (who can be debited, after calls to
  other programs, the rent rule, programs at a recipient's key), the
  order of the generated account checks, and testing lamports exactly.

### Changed

* The blank template's spec asks the design questions (closing and
  rent, stuck funds, lifetime counters, full collections, external
  authorities, recipients that can't be paid, extendable deadlines)
  while it's written, not only at review; its checklist adds the last
  two. Its tests pay fees from a key of their own (`T::fees`), so
  balances can be compared exactly.
* `examples/auction`, after an independent review (no critical, high or
  medium; two Low): bids extend the end at most a day past where create
  set it, each raise is at least 1% of the highest bid, and an auction
  no one settled a day after its end lets its highest bidder take their
  SOL back.

## 0.3.1 (2026-12-19)

On rattlec 0.4.0 (f8f0eee). Projects made by `rattle new --template blank`
before this release keep `Error::code() -> u32`; new ones return
`Option<u32>` (see Changed).

### Added

* The compiler's typed CPI helpers, served beside every program:
  `#[path = "rattlec/cpi.rt"] mod cpi;` (and `rattlec/system.rt`,
  `rattlec/token.rt`) loads rattlec's own `lib/` files, copies of the
  pinned compiler's, with no file on disk; `rattle lsp` serves them too
  (`rattle-std:rattlec/token.rt`). They include
  `token::require_classic`, which refuses Token-2022 for a program that
  doesn't handle its extensions. CI checks the copies are byte for byte
  the pinned compiler's.
* `examples/vesting`, a worked example of building from requirements: a
  grantor's SPL tokens released to a beneficiary in up to eight tranches,
  from `spec.md` through the model, the tests and the program to a
  filled-in `REVIEW.md`. It uses a `List` of held structs, `for x in`,
  and the typed helpers. [docs/worked-example-vesting.md](docs/worked-example-vesting.md)
  walks through it; CI tests it as it tests the templates. Revised after
  an independent review (two Low, two Info): it stores what's
  outstanding instead of lifetime totals that cycles could overflow,
  grants have an id and close, the mint's freeze authority is a stated
  trust assumption, and `create` checks the mint is SPL Token's.
* `harness::warp` and `harness::slot` in every project's tests, and
  `warp` in `tests/ts`: move the clock and check it got there. litesvm
  doesn't start at slot 0.

### Changed

* `docs/building-from-requirements.md`: rattlec 0.4.0's lists, held
  structs, `for x in` and typed helpers in the table of what to declare;
  counting the differential test's outcomes, so a comparison that never
  reaches an outcome fails; the token-program attack.
* The `blank` template: its program's header lists those features and
  how to load the helpers; its spec asks for each list's capacity; its
  `REVIEW.md` adds bounded collections (capacity, compute, order), which
  token programs a program takes, lifetime counters against outstanding
  amounts, closing and rent (and collections that fill up for good), and
  external authorities as trust assumptions. Its model's sums are
  checked with an overflow as `Error::Aborted` (`Error::code` is now an
  `Option`), and its differential test fails if the model aborts and
  draws amounts up to `u64::MAX`.

## 0.3.0 (2026-12-19)

On rattlec 0.4.0 (f8f0eee).

### Added

* `rattle lsp`: the compiler's language server, with Rattler's standard
  library built in (its files open as `rattle-std:` documents): errors as
  you type, hover, go to definition. `rattle fmt` formats the project's
  `.rt` files (`--check` to list the unformatted ones, `--stdin` for
  editors). The VS Code extension uses both: diagnostics, hover and
  definitions from `rattle lsp`, and **Format Document** and format on
  save from `rattle fmt`.
* `rattle idl --format anchor`: the IDL in Anchor's format (spec 0.1.0),
  from the compiler, for Codama and Anchor's client generators.
* Generated clients take every argument type the compiler does, encoded as
  Borsh encodes them: `string`, bytes, `Option<T>` (`T | null`), `Vec<T>`
  and struct arguments (the client exports each struct's interface and
  `encode<Struct>`), besides `Pubkey` and `[u8; N]`. A seed from a string
  or bytes argument is its contents. `clients/args` checks them in Solana's
  VM against a program made of the compiler's own argument tests: what the
  program decodes is what those tests expect, and the bytes are the
  `borsh` crate's.
* Generated clients read structs held in place in account data, arrays
  of them, and `List<T, N>`s (an array of the slots in use; a stored
  length past the capacity is refused): each held struct gets an
  interface and a reader, from the IDL's `layouts`. `clients/held` checks
  them against an order book written by a program in Solana's VM.
* `rattle build` prints the compiler's warnings, such as a store into the
  memory its generated code uses (`0x3_0000_7000` to `0x3_0000_8000`).
* `rattle doctor` looks for a standalone compiler, `rattlec`, or
  `rattle-svm`, its name before v0.4.0. It's optional: `rattle` has the
  compiler built in.
* `rattle new --template blank`: the start of a program built from
  requirements, with every piece wired together and passing around a
  small example. It has `spec.md` (requirements with ids the code and
  tests cite), `model/` (the spec as a plain Rust reference model), a
  differential test that runs random instruction sequences through the
  model and the program and requires the same results and state, attack
  tests for eight classes of attack, and `REVIEW.md` (a review checklist
  drawn from real findings). [Building from
  requirements](docs/building-from-requirements.md) describes the path
  end to end.

### Changes

* On rattlec 0.4.0 (f8f0eee): the compiler's crate is `rattlec` now, and
  the docs call it that. Programs get its `List<T, N>`, structs held in
  place, `for x in` loops, and its lib/system.rt and lib/token.rt CPI
  helpers; names that start with `__` are the compiler's (none of std or
  the templates used one). std keeps its own `create_or_adopt`, which
  refuses an account in use with ACCOUNT_IN_USE before any call. Its instruction arguments
  are Borsh's layout, decoded strictly (data that is too short, too long
  or malformed is refused with 101), which costs simple instructions about
  20 compute units; every template's bench baseline is re-saved.
* The multisig template's `propose(index, data)` takes the call's data
  as bytes (at most 64), not a length and four u128 words. A test checks
  that 65 bytes are refused. Projects made from the earlier template keep
  the old interface.
* The compiler's repository is now
  [RattleSolana/rattlec](https://github.com/RattleSolana/rattlec) (the old
  address redirects): the dependency, the lockfiles and the docs point
  there.

## 0.2.0 (2026-12-19)

On Rattle-Svm 0.3.0 (c19be20).

**Projects made from an earlier template keep its bugs**: `rattle new`
copies a template into the project, and upgrading `rattle` doesn't
change it. The Security entries below say what to change; each
template's tests in this release show the attacks.

### Security

* `staking` template: what `emergency_unstake` forfeits stayed in the
  reward vault for good, owed to no one, once funding ran out. It goes
  back to the pool now, to accrue to the stakers who stay (its unsettled
  part only when counting it can't overflow, so the principal still
  can't be blocked). From an independent re-check.
* Standard library: `nth_account`, `instruction_data` and `adopt` misread
  every account after one that `#[init]` created in the same
  instruction. The compiler's loading records each account's starting
  data length (0 for an empty one) before `#[init]` grows it; the library
  took a recorded 0 for "not recorded" and used the grown length. It now
  keeps the lengths the compiler recorded, when the compiler's loading
  ran (which it reads from the compiler's walk table). From an
  independent re-check.
* `token` template: `create` made its caller the admin, once, so anyone
  could call it between the deploy and the deployer's own call and own
  the token (front-running). It takes the program and its program-data
  account now, and only the program's upgrade authority may call it:
  create the token before making the program immutable. The test
  harnesses (Rust and TypeScript) gain `set_upgrade_authority` /
  `setUpgradeAuthority` and `program_data` / `programData`. From an
  independent re-check.
* `amm` template: the pool's address was ("pool", mint_a, mint_b), so
  whoever created a pair's pool first owned it, and only that admin can
  add or remove liquidity: an attacker could take every pair's canonical
  pool. The admin is in the seeds now, ("pool", admin, mint_a, mint_b),
  as in `staking`; clients pass the admin to `findPoolAddress`. From an
  independent re-check.
* Every template could be blocked by anyone sending lamports to an
  address before the program created an account there: the system
  program refuses to create an account that has lamports, for good. In
  `multisig`, prefunding the next proposal's address (about 0.0009 SOL)
  stopped every proposal after it, locking the vault; in `vault`,
  `staking` and `escrow` it blocked an owner's vault, a pool, a stake or
  an escrow id. The standard library's new `cpi::create_or_adopt` tops
  such an account up to rent, allocates and assigns it instead, and every
  template creates its accounts with it; each create path has a prefund
  attack test. (The associated token program already handles this for
  token accounts.) Found by an independent review.
* `staking` template, from the same review:
  * The pool's address was ("pool", stake_mint, reward_mint), so the first
    to create a pool for a pair of mints held it for good; it is now
    ("pool", admin, stake_mint, reward_mint).
  * A sole staker at the highest rate earned past u64 within months, and
    adding it up aborted: claim and request_unstake failed for good,
    locking the stake. Rewards now accrue only as far as the pool has been
    funded (time unfunded isn't paid after the fact), `earned` saturates,
    and a new `emergency_unstake` frees a stake without any reward maths,
    forfeiting its rewards.
  * Each update rounded the reward per token down and moved the clock on,
    so anyone claiming every second against a large stake rounded every
    reward away. The remainder is carried to the next update now, and the
    scale is 10^18 rather than 10^12.
  * The cooldown is at most 30 days.
* Standard library: `nth_account` treated an account whose recorded
  length was 0 as not recorded yet, so after a call grew an empty account
  (creating it), walking the accounts again used its new length and
  misread every account after it. A bitmap in the library's heap now
  marks which lengths are recorded; the first call records them all, and
  the account it returns too. (The templates read their accounts before
  creating any, so weren't affected.) From the same review.
* `multisig` template: a proposal's rent was locked in it for good. Now
  its proposer can `cancel` it before it's executed, and anyone can
  `close` an executed one; either way the rent goes back to the proposer,
  and the proposal can't be used again, even in the same transaction.
  What a production multisig also needs (expiry, owner changes that
  invalidate pending proposals, a timelock) is listed in the template.
  From the same review.

### Fixed

* A program with a signed integer (`i8`..`i128`) or an array field
  (`[T; N]`) in its instructions or accounts failed `rattle build`, `rattle
  client` and `rattle new`'s summary: the IDL reader didn't know the types
  compiler 0.2.0 writes for them. Clients now encode and read them (two's
  complement; arrays as lists).

### Added

* Rattle-Svm 0.3.0. `rattle idl` and the clients read what it adds:
  * an account's `init`, `payer`, `space`, `close`, `hasOne` and
    `realloc`, each noted in the generated client's account comments;
  * `events`: per `#[event]`, an interface, `decode<Event>Event` and its
    discriminator, plus `decodeEvent` and `eventsFromLogs(logs,
    programId?)`, which keeps only the lines the program logged itself;
  * the new generated checks' errors 2015–2019, which the clients know
    even from an older IDL.
* The templates use 0.3.0's attributes where they replace hand-written
  code. `#[init(payer)]` creates the counter, token config, vault,
  escrow and stake accounts. `#[has_one]` checks the counter's
  authority, the token and AMM admin, the escrow's maker and vault, and
  the multisig proposal's multisig and proposer. `#[close]` closes the
  escrow and cancelled or closed proposals. The counter emits
  `Incremented`, which its TypeScript test reads with `eventsFromLogs`.
  The generated code is larger than the hand-written code it replaces
  (counter smaller; token, escrow and vault 15–30% larger), and costs
  more compute in places: `#[close]` about 940 CU, `#[init]` about 640.
  The bench baselines are re-saved.

* `rattle bench`: each instruction's compute units (calls, min, median,
  max) and the program's size, from the project's tests; `--json`,
  `--save <file>`, and `--baseline <file> --max-regression <percent>`,
  which fails when an instruction or the program grew past the limit.
  New projects get a CI workflow that runs it against their `bench.json`.
* `rattle test --ts`: Node tests against litesvm's JS bindings, using the
  generated TypeScript client; each template has an example.
* A test harness in new projects' tests (`harness::send`, deterministic
  keys), so compute units and program addresses repeat run to run.
* Templates `staking` (rewards per second by stake, claim, unstake after
  a cooldown) and `multisig` (m-of-n owners approve a stored call that
  the multisig's vault signs), each with attack tests.
* Standard library: `accounts::nth_account(i)` and `account_count()`,
  to read the accounts after the declared ones; `instruction_data()`.
* docs/coming-from-anchor.md: Anchor's attributes, one by one, and what
  Rattle has for each.
* `rattle authority show|transfer --to <address>|make-immutable`: who can
  upgrade a deployed program, and handing that on or giving it up. The
  changes check the key is the current authority, refuse addresses that
  can never sign, ask for the program's address typed back (or
  `--confirm`), need `--i-know-this-is-mainnet` on mainnet, and read the
  program again afterwards. Tested on a local validator.
* docs/going-to-mainnet.md: a checklist (external audit, upgrade authority
  behind a multisig and timelock or none, verifiable build, RPC,
  monitoring, bug bounty).

## 0.1.2 (2026-12-19)

On Rattle-Svm 0.2.0 (da7cd5e).

### Security

* The two compiler issues 0.1.1 listed are fixed: `a[i] op= v` evaluates
  its index once, and the compiler library's `next_account` aborts on a
  repeated account (use `account(input, i)` for one that may repeat).
  Neither affected Rattler's templates or standard library: the templates
  declare their accounts with `#[accounts]`, and the standard library's
  `begin` refuses repeated accounts before `account` reads any.
* From the compiler: a struct loaded by `#[accounts]` can't also be read
  by hand (`S::load`, `S::at`) beside the instructions, and an
  `Account<T>` can't hold reference fields.

### Changes

* The macOS (arm64) binary is cross-built on Linux: GitHub's macOS
  runners never picked up the v0.1.0 and v0.1.1 jobs, so neither release
  has one.
* The amm template picks a swap's vaults with a function returning a
  tuple, new in the compiler (as are local arrays and signed integers).

## 0.1.1 (2026-12-19)

On Rattle-Svm 629cfaa.

### Security

* **v0.1.0's generated `Account<T>` checks don't distinguish account types
  of the same size: upgrade to v0.1.1.** In v0.1.0 (Rattle-Svm 96d7187) an
  `Account<T>` was checked for its owner and size only, so in a program
  with two account types of one size, an account of one type passed as
  the other. Every `Account<T>` now starts with its type's 8-byte
  discriminator, which the generated checks compare (2007
  `WrongDiscriminator`). The v0.1.0 templates each have one type of
  account their program owns, so they aren't open to this; programs with
  more than one are, until rebuilt with v0.1.1. **Account layouts move 8
  bytes**: accounts made by a v0.1.0 program aren't readable by its v0.1.1
  build without migrating them.
* The compiler's declared token checks, new since v0.1.0, are fixed before
  any release uses them: `#[mint]` refuses token accounts (2011
  `WrongAccountType`), `#[token]` refuses Token-2022 mints padded to a
  token account's size and frozen or uninitialized accounts, `#[seeds]`
  takes at most 15 seeds, and `#[error]` codes stay clear of the
  generated checks'.
* Further fixes from the compiler's re-audits, also before any release
  uses them: a Token-2022 multisig (355 bytes) is neither a mint nor a
  token account; `#[init]` needs `#[signer]` or `#[seeds(..)]` and all-zero
  data; `#[discriminator(0)]` and two types sharing a discriminator are
  compile errors, and same-named types in different modules need their
  own; `#[accounts]` structs and `Account<T>` types are matched by their
  full module path, so seed arguments can't be read from another
  struct's table; error codes mean one thing across modules; the IDL
  gives each type its real discriminator.
* Every template tests these: a token account passed as a mint, a
  Token-2022 mint with extensions passed as a token account, and an
  account of another type passed as an `Account<T>`; amm and escrow a
  multisig passed as a mint (and, in escrow, as a token account); counter,
  token, amm, escrow and vault creating an existing account again to take
  it over.

### Changes

* Editor support: a VS Code extension in `editors/vscode/` with
  highlighting for `.rt`, snippets, and **Rattle: Build** / **Rattle: Test**
  tasks whose compile errors appear as problems. Each release attaches it
  as a `.vsix`; it is not on any marketplace.
* `rattle new` prints the new program's instructions, their accounts,
  seeds and errors, and the commands to run next.
* Docs: [Security model](docs/security-model.md), what the generated
  account checks guarantee and what they leave to the program.
* Standard library: `set_discriminator(a, "account:T")` makes an account
  the program just created an `Account<T>`; `typed_data(a)` is where its
  `T` starts. (An account created before the instruction can be declared
  `#[init]` instead.)
* The escrow's address is declared, `#[seeds("escrow", maker, args.id)]`,
  from its instruction's argument; its hand check is gone.
* Clients: errors carry the messages from the program's doc comments
  (`errorFor`, `explainError`); `<TYPE>_DISCRIMINATOR` for each account
  type, whose decoder checks it and reads the fields after it;
  `find<Account>Address` takes argument seeds too.
* Templates declare their program addresses (`#[seeds]`), mints and token
  accounts, and type addresses as `Pubkey`: the token template's hand
  checks are all gone, and the vault's address check is the compiler's.
  The counter's error is now `NotTheAuthority` (the compiler's check 2010
  is `WrongAuthority`).
* Clients: `find<Account>Address` for every declared program address, and
  instructions derive seeded accounts left out; `pubkey` fields are
  `PublicKey`s.
* Standard library: `rent_exempt` is the runtime's exact minimum
  (`sol::rent_minimum`); `pda::with_bump` signs with an address the
  compiler checked.
* Release workflow: `macos-latest`; v0.1.0's macOS job never started, so
  it has Linux and Windows binaries only.

## 0.1.0 (2026-12-19)

The first release, on Rattle-Svm 96d7187.

* Docs: a [five-minute tutorial](docs/tutorial.md) with real output (new,
  a mistake the compiler catches, a test, the IDL and client, devnet deploy
  and verify), and a new guide index. `rattle client` and `rattle doctor`
  print paths relative to where you are.

* The `token` and `amm` templates now declare their accounts and
  instructions and name their errors in `#[error]` enums, like the others:
  the compiler writes their IDLs, so they no longer keep an `idl.json`, and
  failures log the error's name. Their program addresses and token
  accounts are still checked by hand, until the compiler can declare them.
  Their errors' codes are now 6000 onward. Until the compiler's IDL has a
  pubkey type and error messages, their clients read keys as 32 bytes and
  errors by name only.

* Templates: `escrow` (a token swap between two people, through a vault
  owned by the escrow's program address) and `vault` (SOL that unlocks at a
  time, read from the clock sysvar), both on declared accounts and
  `#[error]` enums, with attack tests: paying into the taker's own account,
  the wrong mint, a fake escrow or vault, a fake clock, someone else
  cancelling or withdrawing, emptying a vault below its rent.
* Standard library: `token_close_account`. `rent_exempt`'s documentation
  now says what it is: enough for any cluster's rent, more than the minimum
  where rent is lower (`sysvar::minimum_balance` gives the exact minimum).

* Standard library: `token_transfer_checked` and `token_mint_to_checked`,
  for SPL Token or Token-2022; `rattle::sysvar` reads the clock (slot,
  epoch, Unix time) and rent (the rent-exempt minimum) from their accounts.
  Tested in the VM against both token programs and the runtime's sysvars.

* `rattle upgrade` (deploy, but only over a program already deployed),
  `rattle idl`, `rattle keys`, `rattle clean` (keeps the program keypair)
  and `rattle doctor`. A mistyped command gets a suggestion, and errors and
  `doctor` use colour in a terminal (not with NO_COLOR).

* Compiler pinned to Rattle-Svm `96d7187` (enums and `match`, `#[error]`
  enums, `for` loops, array fields). The counter template's error is an
  `#[error]` enum, so its name is in the IDL and the log.
* Generated clients: `fetchX(connection, address)` for every account type,
  and `explainError(e)`, which names the program error behind whatever
  web3.js threw.

The framework moves into its own repository, from Rattle-Svm.

* `rattle`: `new` (counter, token and amm templates), `build`, `test`,
  `deploy` (upgradeable loader; upgrades in place; mainnet only with an
  explicit flag), `verify` (byte-for-byte against the deployed program) and
  `client`.
* The standard library: `accounts`, `pda`, `cpi`, `token`, `math`,
  `logging`, tested in Solana's VM; built into `rattle`, so `mod rattle;` is
  all a program needs. `accounts::rent_exempt`.
* A draft IDL format and TypeScript client generation for `@solana/web3.js`.
* Templates: a counter with an authority, an SPL token minted through a
  program address, and a constant-product pool of two SPL tokens.
* The guide, in docs/.
* The compiler is pinned to Rattle-Svm 94f8aad, with declared accounts and
  instructions: `rattle build` writes the compiler's IDL for programs that
  declare them, and reads a hand-kept idl.json otherwise. The IDL reader
  takes both dialects; clients fill in accounts whose address the IDL fixes.
* The counter template is declared (`#[accounts]`, `#[instruction(N)]`),
  and uses the standard library through `accounts::adopt`.

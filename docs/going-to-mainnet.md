# Going to mainnet

Rattle and Rattler are young and **have not been audited**. Everything in
this repository has been tested on local validators and devnet only. If
you take a Rattle program to mainnet, the program and everything it holds
are yours to secure. This checklist is what we'd want done first; it
isn't a guarantee that doing it is enough.

## The checklist

### 1. An external audit

* Have the program reviewed by people who didn't write it and who audit
  Solana programs for a living. Give them the source, the IDL, the
  `rattle` and compiler versions you build with, and
  [security-model.md](security-model.md): what the generated checks
  guarantee and what they leave to your code.
* Fix what they find, and have the fixes reviewed. Deploy the exact
  commit they reviewed: `rattle verify` proves which source a deployed
  program is.
* Your own attack tests, in the templates' style (one test per way to
  cheat, each checking it failed for the right reason), make the review
  cheaper and catch regressions afterwards. They don't replace it.

### 2. The upgrade authority

Whoever holds the upgrade authority can replace the program's code, and
take everything it holds. `rattle deploy` makes the payer the authority;
that's fine on devnet, and not on mainnet. Choose one:

* **A multisig with a timelock**: several people must approve an upgrade,
  and it can only run some time (days) after it's approved, so users can
  see it coming and leave. Use an established, audited multisig program;
  the `multisig` template is a teaching example and is not that.
  Transfer the authority to the multisig's vault address:

  ```console
  rattle authority transfer <program-id> --to <vault-address> \
      --cluster mainnet --keypair deployer.json --i-know-this-is-mainnet
  ```

  Check the vault address in the multisig's own app first: the new
  authority can't sign this transfer, so nothing proves the address is
  right. Then upgrade once through the multisig, on devnet first, to
  prove the whole path works.
* **Immutable**: nobody can upgrade it again, so no bug can be fixed in
  place either. Right for small programs that are done; plan how users
  would move to a new program if they had to.

  ```console
  rattle authority make-immutable <program-id> --cluster mainnet \
      --keypair deployer.json --i-know-this-is-mainnet
  ```

Both ask you to type the program's address back (or take `--confirm
<program-id>` in a script). Check where things stand at any time with
`rattle authority show <program-id> --cluster mainnet`, which only reads.

Keep the deployer's key offline until then, and don't reuse it.

### 3. A verifiable build

* Publish the source at the commit you deploy, with its `Rattle.toml` and
  `Cargo.lock` (which pin the compiler), and the `rattle` version you
  built with.
* After deploying, run `rattle verify <program-id> --cluster mainnet`:
  it builds from source and compares byte for byte with the deployed
  program. Say in your README how anyone can do the same.

### 4. RPC

* The public `api.mainnet-beta.solana.com` endpoint is rate limited and
  not meant for production traffic. Use an RPC provider, or more than one,
  for your app and your scripts (`--cluster <url>` takes any RPC URL).
* Send transactions with a priority fee and confirm them; retry with a
  fresh blockhash, not the same transaction forever.
* Keep API keys out of the repository and out of front-end code where you
  can.

### 5. Monitoring

* Watch the program's accounts and logs: its custom errors (in the IDL),
  balances of its vaults, and unexpected instructions.
* Alert on any change to the upgrade authority or the program's data
  (`rattle authority show` in a scheduled job does for a start).
* Decide in advance who is woken up, and what they can do: if the program
  can be paused, who holds that key; if it can't, what you'll tell users.

### 6. A bug bounty and a way to report

* Publish a security contact (a `SECURITY.md`) and how to report
  privately.
* Offer a bounty in proportion to what the program holds, and say what's
  in scope.

### 7. Start small

* Limit what the program can hold at first (deposit caps, an allowlist),
  and raise the limits as it earns trust.
* Run it on devnet with real usage first, with the same client, RPC and
  monitoring you'll use on mainnet.

## What `rattle` does for mainnet

* `deploy`, `upgrade`, `authority transfer` and `authority
  make-immutable` refuse mainnet unless you add
  `--i-know-this-is-mainnet`.
* `authority transfer` and `make-immutable` check that your key is the
  current authority before asking, refuse addresses that can never sign
  (the system program, the program itself, its data account, the
  loader), and read the program again afterwards to confirm the change.
  `--new-authority-keypair <file>` has the new authority sign too, when
  it's a key you hold.
* `verify` and `authority show` only read, on any cluster.

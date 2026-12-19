# Deploying and verifying

## Deploy

```console
rattle deploy --cluster devnet --keypair payer.json
```

builds the project, then deploys `target/deploy/<name>.so` with the
upgradeable loader at the address in `target/deploy/<name>-keypair.json`:
it writes the program to a buffer (in chunks, one transaction each), then
deploys it. The payer pays and becomes the upgrade authority.

If the program already exists, `rattle deploy` upgrades it instead, growing
its account first if the new program is bigger. Only its upgrade authority
can.

`rattle upgrade` (same options) does only that: it refuses a program that
isn't deployed yet, so a mistyped cluster or keypair can't deploy a second
copy by accident.

* `--cluster`: `devnet`, `testnet`, `localnet`, or an RPC URL.
* `--program-keypair <file>`: deploy at another address.
* Mainnet is refused unless you add `--i-know-this-is-mainnet`. Rattle is
  young and unaudited: try everything on devnet first.

## Verify

```console
rattle verify <program-id> --cluster devnet
```

downloads the deployed program (its program account, then its program
data), builds the project, and compares them byte for byte. It reports the
first difference, or a match and the program's upgrade authority (who can
still change it). `--so <file>` compares with a file instead of
building.

This works because a Rattle build is reproducible: the same source and the
same version of `rattle` give the same bytes, on any machine. There is no
linker or toolchain version to match. To let others verify your program,
publish its source and the `rattle` version you built it with.

## Keys

* `target/deploy/<name>-keypair.json`: the program's address. Losing it
  doesn't lose the program (the upgrade authority upgrades it), but
  `rattle deploy` would deploy a new one; back it up.
* The payer is the upgrade authority. `rattle authority show <program-id>
  --cluster devnet` shows who it is; `rattle authority transfer --to
  <address>` hands it on (to a multisig's vault, say) and `rattle
  authority make-immutable` gives it up for good. Both ask for the
  program's address typed back. Before mainnet, read
  [going-to-mainnet.md](going-to-mainnet.md).

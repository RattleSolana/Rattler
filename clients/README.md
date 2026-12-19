# Client checks

`rattle client` turns a program's IDL into a TypeScript client for
`@solana/web3.js`; see [docs/clients.md](../docs/clients.md).

* `test.mjs` (`npm test`, in CI): makes a project from each template,
  generates its client, and checks instruction bytes, accounts, decoding,
  refused out-of-range values and the error table.
* `devnet.mjs`: drives a deployed counter with nothing but its generated
  client: creates a counter, adds 5 and 7, reads 12 back, and checks a
  stranger is refused.

```console
npm ci
rattle new my-counter && cd my-counter
rattle deploy --cluster devnet --keypair payer.json && rattle client
cd .. && node --experimental-strip-types devnet.mjs my-counter/target/client/my-counter.ts <program-id> payer.json
```

The projects must sit inside this folder (or one with `@solana/web3.js`
installed) so the client finds its dependency.

Last run: the counter template deployed on devnet at
`7wWAqa92bstfPQ6Dca8yA6U1VbJaqWCTXDoVWNNYkBgw`, verified byte for byte
with `rattle verify`, and driven by its generated client.

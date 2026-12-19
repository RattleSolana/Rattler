# Rattle for VS Code

Editor support for Rattle (`.rt`), the language of
[Rattler](https://github.com/RattleSolana/Rattler) Solana programs.

* **Highlighting:** keywords, attributes (`#[accounts]`, `#[seeds(..)]`,
  `#[token(mint = ..)]`, `#[error]`), types (`u128`, `Pubkey`,
  `Account<T>`), strings, numbers and comments.
* **Snippets:** `program` (a new program), `accounts` (an `#[accounts]`
  struct), `instruction`, `error` (an `#[error]` enum), `transfer` (a token
  transfer through the token program) and `transfer-sol`.
* **Errors as problems:** the commands **Rattle: Build** and
  **Rattle: Test** run `rattle build` and `rattle test` in the workspace,
  and each compile error (`rattle: file:line:col: message`) appears in the
  Problems panel and under the code. The tasks are also under
  *Terminal → Run Task → rattle*, and the `$rattle` problem matcher can be
  used in your own `tasks.json`:

  ```json
  { "label": "rattle build", "type": "shell", "command": "rattle build", "problemMatcher": "$rattle" }
  ```

The `rattle` tool must be on your PATH, or set `rattle.path` to it.

## Installing

The extension is not on a marketplace. Each
[release](https://github.com/RattleSolana/Rattler/releases) has a
`rattle-<version>.vsix`. Install it with **Extensions: Install from
VSIX...**, or:

```sh
code --install-extension rattle-0.1.2.vsix
```

## Developing

```sh
npm ci
npm test          # grammar assertions (test/syntax.rt), the problem matcher, every .rt in the repository
npm run package   # rattle-<version>.vsix
```

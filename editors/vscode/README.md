# Rattle for VS Code

Editor support for Rattle (`.rt`), the language of
[Rattler](https://github.com/RattleSolana/Rattler) Solana programs.

* **Highlighting:** keywords, attributes (`#[accounts]`, `#[seeds(..)]`,
  `#[token(mint = ..)]`, `#[error]`), types (`u128`, `Pubkey`,
  `Account<T>`), strings, numbers and comments.
* **Snippets:** `program` (a new program), `accounts` (an `#[accounts]`
  struct), `instruction`, `error` (an `#[error]` enum), `transfer` (a token
  transfer through the token program) and `transfer-sol`.
* **Build diagnostics.** The commands **Rattle: Build** and
  **Rattle: Test** run `rattle build` and `rattle test` in the workspace,
  and show compile errors and warnings in the Problems panel and under
  the code. The language server warns about unchecked specifications
  and unused account groups as you type. Projects with `warnings = "deny"`
  turn these warnings into build errors. With `warnings = "prove"` the
  build runs Z3 on annotated helpers and rejects remaining warnings.
  Editor diagnostics alone do not run the solver. The tasks are also under
  *Terminal → Run Task → rattle*, and the `$rattle` problem matcher can be
  used in your own `tasks.json`:

  ```json
  { "label": "rattle build", "type": "shell", "command": "rattle build", "problemMatcher": "$rattle" }
  ```

* **As you type:** `rattle lsp`, the compiler's language server with
  Rattler's standard library, reports errors in the open file without a
  build, shows a declaration's doc comment and type on hover, and goes to
  a definition (one in the standard library, which is built into
  `rattle`, opens read-only). Set `rattle.languageServer` to `false` to
  turn it off.
* **Formatting:** **Format Document** runs `rattle fmt --stdin`, and
  `.rt` files are formatted on save (`editor.formatOnSave` for
  `[rattle]`; set it to `false` to stop).

The `rattle` tool (0.3.0 or later for the language server and
formatting) must be on your PATH, or set `rattle.path` to it.

## Installing

The extension is not on a marketplace. Each
[release](https://github.com/RattleSolana/Rattler/releases) has a
`rattle-<version>.vsix`. Install it with **Extensions: Install from
VSIX...**, or:

```sh
code --install-extension rattle-0.3.2.vsix
```

## Developing

```sh
npm ci
npm test          # grammar assertions (test/syntax.rt), the problem matcher, every .rt in the
                  # repository, and the extension against a stand-in rattle
RATTLE=../../target/release/rattle node test/extension.test.mjs   # against a real one
npm run package   # rattle-<version>.vsix
```

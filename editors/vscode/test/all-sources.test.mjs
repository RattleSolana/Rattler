// Tokenises every .rt file in the repository (templates, std) and checks
// that no line leaves an attribute or string open: each line ends at the
// top level unless it is inside a block comment.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const vsctm = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const here = fileURLToPath(new URL(".", import.meta.url));
const root = join(here, "..", "..", "..");
const wasm = readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm")).buffer;
await oniguruma.loadWASM(wasm);
const registry = new vsctm.Registry({
  onigLib: Promise.resolve({ createOnigScanner: (s) => new oniguruma.OnigScanner(s), createOnigString: (s) => new oniguruma.OnigString(s) }),
  loadGrammar: async () => vsctm.parseRawGrammar(readFileSync(join(here, "..", "syntaxes", "rattle.tmLanguage.json"), "utf8"), "rattle.json"),
});
const grammar = await registry.loadGrammar("source.rattle");

function* sources(dir) {
  for (const name of readdirSync(dir)) {
    if (name === "node_modules" || name === "target" || name.startsWith(".")) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) yield* sources(path);
    else if (name.endsWith(".rt") && !path.startsWith(here)) yield path;
  }
}

let files = 0, lines = 0;
for (const path of sources(root)) {
  let stack = vsctm.INITIAL;
  readFileSync(path, "utf8").split("\n").forEach((line, i) => {
    const r = grammar.tokenizeLine(line, stack);
    stack = r.ruleStack;
    const open = r.tokens.at(-1)?.scopes ?? [];
    const top = stack === vsctm.INITIAL || stack.depth === 1;
    assert.ok(top || open.includes("comment.block.rattle"), `${relative(root, path)}:${i + 1}: the line ends inside ${open.join(" ")}`);
    lines++;
  });
  files++;
}
assert.ok(files >= 10, `only ${files} .rt files found`);
console.log(`grammar: ${files} .rt files, ${lines} lines, nothing left open`);

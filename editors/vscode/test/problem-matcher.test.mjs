// The problem matcher's pattern, from package.json, against what
// `rattle build` prints for a compile error.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url)));
const matcher = pkg.contributes.problemMatchers.find((m) => m.name === "rattle");
const p = matcher.pattern;
const re = new RegExp(p.regexp);

const cases = [
  ["src/lib.rt:3:2: strict build rejected a warning: `ensures` is unchecked by rattlec",
   ["src/lib.rt", "3", "2", "strict build rejected a warning: `ensures` is unchecked by rattlec"]],
  ["rattle: /home/me/vault/src/lib.rt:20:2: expected `fn`, `const`, `struct`, `enum`, `mod`, `use` or `ghost`, found `zz`",
   ["/home/me/vault/src/lib.rt", "20", "2", "expected `fn`, `const`, `struct`, `enum`, `mod`, `use` or `ghost`, found `zz`"]],
  ["rattle: src/lib.rt:246:30: unknown name `y`", ["src/lib.rt", "246", "30", "unknown name `y`"]],
  ["rattle: C:\\work\\vault\\src\\lib.rt:7:13: expected `;`: a:b", ["C:\\work\\vault\\src\\lib.rt", "7", "13", "expected `;`: a:b"]],
];
for (const [line, [file, ln, col, message]] of cases) {
  const m = re.exec(line);
  assert.ok(m, `no match: ${line}`);
  assert.deepEqual([m[p.file], m[p.line], m[p.column], m[p.message]], [file, ln, col, message]);
  assert.equal(m[p.severity] ?? matcher.severity, "error");
}
const warning = re.exec("warning: src/logic.rt:2:5: `ensures` is unchecked by rattlec");
assert.ok(warning, "build warning missing from Problems");
assert.deepEqual([warning[p.severity], warning[p.file], warning[p.line], warning[p.column]],
  ["warning", "src/logic.rt", "2", "5"]);
// Not a located error, and not the source excerpt under one.
for (const line of ["rattle: no Rattle.toml here or above", "20 |  zz", "   |  ^^", "error: something else"]) {
  assert.equal(re.exec(line), null, `matched: ${line}`);
}
console.log(`problem matcher: ${cases.length} errors and a warning matched, 4 other lines ignored`);

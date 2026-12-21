// Render a static figure from the same comparison as the table in README.md.
// node benchmarks/chart.mjs | rsvg-convert -o benchmarks/program-size.png
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const read = (file) => readFileSync(new URL(file, import.meta.url), "utf8");
const { fees, ...existing } = JSON.parse(read("./results.json"));
const rows = Object.entries(existing).map(([name, { before, after }]) => ({
  name: name === "amm" ? "AMM" : name,
  before: before.bytes,
  after: after.bytes,
  reduction: 100 * (1 - after.bytes / before.bytes),
})).sort((a, b) => b.reduction - a.reduction);
const total = (field) => rows.reduce((n, row) => n + row[field], 0);
const before = total("before");
const after = total("after");
const percent = (n) => n.toFixed(1) + "%";
const number = (n) => n.toLocaleString("en-US");
const mark = read("../assets/rattler.svg").match(/<path [^>]+>/g).join("");
const rev = read("../Cargo.toml").match(/^rattlec = .*rev = "([a-f0-9]{40})"/m)[1].slice(0, 7);
assert.equal(fees.before.bytes, fees.after.bytes);
assert.equal(rows.length, 8);
assert.ok(rows.every(({ reduction }) => reduction > 0 && reduction <= 10));

const lines = rows.map(({ name, reduction }, i) => `
  <g transform="translate(0 ${229 + 64 * i})">
    <text x="734" y="11" font-weight="500">${name}</text>
    <rect x="914" y="-13" width="${(reduction * 50).toFixed(2)}" height="26" fill="#227961"/>
    <text x="1520" y="11" text-anchor="end" font-weight="600">${percent(reduction)}</text>
  </g>`).join("");

console.log(`<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900">
  <title>Program size reductions across eight Rattler templates</title>
  <rect width="1600" height="900" fill="#f8f7f2"/>
  <g fill="#17241f" font-family="Helvetica Neue, Arial, sans-serif" font-size="32">
    <g transform="translate(78 42) scale(2)">${mark}</g>
    <text x="178" y="90" font-size="46" font-weight="700">rattlec</text>
    <text x="1520" y="84" text-anchor="end" font-family="Menlo, monospace" font-size="27">v0.4.0  →  ${rev}</text>
    <path d="M80 132H1520 M80 773H1520" stroke="#c5cfc8" stroke-width="2"/>
    <text x="75" y="260" font-size="66" font-weight="700">Same source.</text>
    <text x="75" y="339" font-size="66" font-weight="700">Smaller programs.</text>
    <text x="73" y="541" font-size="198" letter-spacing="-8" font-weight="700" fill="#14634e">${percent(100 * (1 - after / before))}</text>
    <text x="80" y="609" font-size="36" font-weight="500">smaller total program size</text>
    <text x="80" y="667" fill="#43564e">${number(before)} → ${number(after)} bytes</text>
    <text x="734" y="180" font-size="26" fill="#43564e" font-weight="500">Program size reduction by template</text>
    ${lines}
    <text x="80" y="829" font-size="27" font-weight="500">Eight existing Rattler templates</text>
    <text x="80" y="868" font-size="25" fill="#43564e">The new fees template was unchanged at ${number(fees.after.bytes)} bytes.</text>
    <text x="1520" y="847" text-anchor="end" font-size="26" font-family="Menlo, monospace" fill="#43564e">github.com/RattleSolana/Rattler</text>
  </g>
</svg>`);

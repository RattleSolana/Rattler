// Compare two rattlec binaries on the exact same template sources and VM tests.
// Run from a Rattler checkout after building the release profile of the CLI.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

if (process.argv.length !== 4) {
  throw new Error("usage: node benchmarks/compare.mjs <baseline-rattlec> <candidate-rattlec>");
}
const [baseline, candidate] = process.argv.slice(2).map((path) => resolve(path));
const repo = fileURLToPath(new URL("../", import.meta.url));
const rattle = join(repo, "target/release/rattle");
const projects = ["counter", "blank", "token", "amm", "escrow", "vault", "staking", "multisig", "fees"];
const root = mkdtempSync(join(tmpdir(), "rattle-bench-"));
const target = process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : join(root, "target");

function run(cwd, program, args, env = {}) {
  execFileSync(program, args, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "ignore", "inherit"] });
}

function measure(project, label, compiler) {
  const so = join(project, label + ".so");
  const idl = join(project, label + ".json");
  const trace = join(project, label + ".txt");
  run(join(project, "src"), compiler, ["build", "lib.rt", "-o", so, "--idl", idl]);
  const instructions = JSON.parse(readFileSync(idl, "utf8")).instructions;
  const tags = new Map(instructions.map((ix) => [ix.discriminator, ix.name]));
  assert.equal(tags.size, instructions.length);
  run(join(project, "tests"), "cargo", ["test", "--release", "--locked"], {
    CARGO_TARGET_DIR: target, RATTLE_PROGRAM: so, RATTLE_BENCH_OUT: trace,
  });
  const samples = new Map(instructions.map((ix) => [ix.name, []]));
  for (const line of readFileSync(trace, "utf8").trim().split("\n")) {
    assert.match(line, /^\d+ \d+$/);
    const [tag, units] = line.split(" ").map(Number);
    assert.ok(tags.has(tag), "unknown instruction in VM measurements");
    samples.get(tags.get(tag)).push(units);
  }
  const stats = {};
  for (const [name, values] of samples) {
    values.sort((a, b) => a - b);
    assert.ok(values.length, "missing VM samples for " + name);
    // Use the lower middle observation, as in rattle bench.
    const median = values[Math.floor((values.length - 1) / 2)];
    stats[name] = { calls: values.length, median, min: values[0], max: values.at(-1) };
  }
  const bytes = readFileSync(so);
  return { bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex"), instructions: stats };
}

const results = {};
try {
  for (const template of projects) {
    const name = "my-" + template;
    const project = join(root, name);
    run(root, rattle, ["new", name, "--template", template]);
    run(project, rattle, ["build", "--quiet"]);
    // Expose the same library to both standalone compilers. Only the
    // compiler binary changes between the two builds.
    for (const dir of ["rattle", "rattlec"]) {
      cpSync(join(repo, "std", dir), join(project, "src", dir), { recursive: true });
    }
    const before = measure(project, "before", baseline);
    const after = measure(project, "after", candidate);
    const calls = (result) => Object.entries(result.instructions).map(([name, stats]) => [name, stats.calls]);
    assert.deepEqual(calls(after), calls(before), "different VM workloads for " + template);
    const deployed = readFileSync(join(project, "target/deploy", name + ".so"));
    assert.ok(deployed.equals(readFileSync(join(project, "after.so"))), "candidate differs from the pinned build for " + template);
    results[template] = { before, after };
  }
  console.log(JSON.stringify(results, null, 2));
} finally {
  rmSync(root, { recursive: true });
}

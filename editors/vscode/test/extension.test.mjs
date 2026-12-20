// The extension against a stand-in for VS Code's API: it starts the
// language server and turns its answers into diagnostics, hovers and
// definitions (into the built-in standard library), and formats through
// `rattle fmt --stdin`. With RATTLE=<path to rattle>, against that rattle;
// otherwise against test/fake-rattle.mjs.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import Module from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const real = process.env.RATTLE;
const fake = path.join(here, "fake-rattle.mjs");
if (!real) fs.chmodSync(fake, 0o755);
const rattle = real || fake;

// ---- a stand-in for the parts of the vscode module the extension uses
const handlers = { open: [], change: [], close: [] };
const providers = {};
const diagnostics = new Map();
const disposable = { dispose() {} };
class Range {
  constructor(a, b, c, d) {
    Object.assign(this, typeof a === "object" ? { start: a, end: b } : { start: { line: a, character: b }, end: { line: c, character: d } });
  }
}
const Uri = {
  parse: (s) => {
    const u = new URL(s);
    return { scheme: u.protocol.slice(0, -1), path: decodeURIComponent(u.pathname), toString: () => s, fsPath: decodeURIComponent(u.pathname) };
  },
};
const documents = [];
const vscode = {
  Range,
  Uri,
  Location: class {
    constructor(uri, range) {
      Object.assign(this, { uri, range });
    }
  },
  Hover: class {
    constructor(contents, range) {
      Object.assign(this, { contents, range });
    }
  },
  MarkdownString: class {
    constructor(value) {
      this.value = value;
    }
  },
  Diagnostic: class {
    constructor(range, message, severity) {
      Object.assign(this, { range, message, severity });
    }
  },
  DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
  TextEdit: { replace: (range, newText) => ({ range, newText }) },
  TaskGroup: { Build: "build", Test: "test" },
  TaskScope: { Workspace: "workspace" },
  Task: class {},
  ShellExecution: class {},
  workspace: {
    workspaceFolders: undefined,
    textDocuments: documents,
    getConfiguration: () => ({ get: (k) => ({ path: rattle, languageServer: true })[k] }),
    getWorkspaceFolder: () => undefined,
    onDidOpenTextDocument: (f) => (handlers.open.push(f), disposable),
    onDidChangeTextDocument: (f) => (handlers.change.push(f), disposable),
    onDidCloseTextDocument: (f) => (handlers.close.push(f), disposable),
    registerTextDocumentContentProvider: (scheme, p) => ((providers.content = { scheme, p }), disposable),
  },
  languages: {
    createDiagnosticCollection: () => ({ set: (uri, list) => diagnostics.set(uri.toString(), list), delete: (uri) => diagnostics.delete(uri.toString()), dispose() {} }),
    registerHoverProvider: (_, p) => ((providers.hover = p), disposable),
    registerDefinitionProvider: (_, p) => ((providers.definition = p), disposable),
    registerDocumentFormattingEditProvider: (_, p) => ((providers.format = p), disposable),
  },
  window: {
    activeTextEditor: undefined,
    createOutputChannel: () => ({ append() {}, appendLine: (l) => process.stderr.write(`[server] ${l}\n`), dispose() {} }),
    showWarningMessage: (m) => process.stderr.write(`[warning] ${m}\n`),
    setStatusBarMessage: () => disposable,
  },
  tasks: { registerTaskProvider: () => disposable, executeTask() {} },
  commands: { registerCommand: () => disposable },
};
const load = Module._load;
Module._load = function (request, ...rest) {
  return request === "vscode" ? vscode : load.call(this, request, ...rest);
};

// ---- a program that uses the standard library, in a folder without it
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rattle ext "));
const file = path.join(dir, "lib.rt");
const good = "#![dialect(Rust)]\nuse sol::*;\nmod rattle;\nuse rattle::pda;\n\n/// Seeds it.\nfn go() {\n    pda::seed(0, 0, 0);\n}\n\n#[entrypoint]\nfn entrypoint(input: u64) -> u64 {\n    go();\n    0\n}\n";
const bad = "#![dialect(Rust)]\nmod rattle;\nfn go() -> u64 {\n    nothing\n}\n\n#[entrypoint]\nfn entrypoint(input: u64) -> u64 {\n    go()\n}\n";
const uri = pathToFileURL(file).href;
let text = good;
let version = 1;
const doc = {
  uri: Uri.parse(uri),
  languageId: "rattle",
  get version() {
    return version;
  },
  getText: () => text,
  positionAt: (offset) => {
    const before = text.slice(0, offset).split("\n");
    return { line: before.length - 1, character: before[before.length - 1].length };
  },
};
documents.push(doc);

const until = async (what, f) => {
  for (let i = 0; i < 200; i++) {
    const v = f();
    if (v) return v;
    await new Promise((r) => setTimeout(r, 25));
  }
  throw new Error(`timed out waiting for ${what}`);
};

const require = createRequire(import.meta.url);
const extension = require("../extension.js");
const subscriptions = [];
extension.activate({ subscriptions });

try {
  // Diagnostics: none for the good program (the standard library resolves).
  const first = await until("diagnostics", () => diagnostics.get(uri));
  assert.deepEqual(first, [], JSON.stringify(first));

  // Hover over `go` (line 6).
  const hover = await providers.hover.provideHover(doc, { line: 6, character: 4 });
  assert.ok(hover && hover.contents.value.includes("Seeds it."), JSON.stringify(hover));

  // Go to `seed` (line 7): a read-only document of the standard library.
  const [loc] = await providers.definition.provideDefinition(doc, { line: 7, character: 10 });
  assert.equal(loc.uri.toString(), "rattle-std:/pda.rt");
  assert.equal(providers.content.scheme, "rattle-std");
  const std = await providers.content.p.provideTextDocumentContent(loc.uri);
  assert.match(std, /pub fn seed/);

  // An error as it's typed.
  diagnostics.delete(uri);
  text = bad;
  version = 2;
  handlers.change.forEach((f) => f({ document: doc }));
  const second = await until("new diagnostics", () => diagnostics.get(uri));
  assert.ok(second.length > 0 && second[0].severity === vscode.DiagnosticSeverity.Error, JSON.stringify(second));
  assert.equal(second[0].range.start.line, 3);

  if (real) {
    diagnostics.delete(uri);
    text = good.replace("fn go() {", "fn go() ensures { false } {");
    version = 3;
    handlers.change.forEach((f) => f({ document: doc }));
    const warnings = await until("contract warning", () => diagnostics.get(uri));
    assert.equal(warnings.length, 1);
    assert.equal(warnings[0].severity, vscode.DiagnosticSeverity.Warning);
    assert.equal(warnings[0].range.start.line, 6);
    assert.match(warnings[0].message, /ensures.*unchecked/);
  }

  // Formatting: an unformatted program gets one whole-document edit; a
  // formatted one, none.
  text = good.replace("fn go() {", "fn go() {   ");
  const edits = await providers.format.provideDocumentFormattingEdits(doc);
  assert.equal(edits.length, 1);
  assert.equal(edits[0].newText, good);
  text = good;
  assert.deepEqual(await providers.format.provideDocumentFormattingEdits(doc), []);

  console.log(`extension: diagnostics, hover, definition, std documents and formatting work (${real ? "rattle " + real : "fake rattle"})`);
} finally {
  subscriptions.forEach((s) => s.dispose?.());
  fs.rmSync(dir, { recursive: true, force: true });
}

// Rattle for VS Code:
// * `rattle build` and `rattle test` as tasks whose errors
//   (rattle: file:line:col: message) become problems in the editor;
// * the language server, `rattle lsp` (the compiler's, with Rattler's
//   standard library): diagnostics as you type, hover, go to definition;
// * formatting with `rattle fmt` (format on save is on for .rt files).
const vscode = require("vscode");
const { spawn } = require("child_process");
const { LspClient, hoverText, locations } = require("./lsp-client.js");

const COMMANDS = { build: "Build", test: "Test" };
const STD_SCHEME = "rattle-std";

function tool(scope) {
  return vscode.workspace.getConfiguration("rattle", scope).get("path") || "rattle";
}

function task(command, folder) {
  const t = new vscode.Task(
    { type: "rattle", command },
    folder || vscode.TaskScope.Workspace,
    COMMANDS[command],
    "rattle",
    new vscode.ShellExecution(tool(folder), [command]),
    "$rattle",
  );
  if (command === "build") t.group = vscode.TaskGroup.Build;
  if (command === "test") t.group = vscode.TaskGroup.Test;
  return t;
}

function folder() {
  const doc = vscode.window.activeTextEditor?.document;
  return (doc && vscode.workspace.getWorkspaceFolder(doc.uri)) || vscode.workspace.workspaceFolders?.[0];
}

const isRattle = (doc) => doc.languageId === "rattle" && doc.uri.scheme === "file";

const toRange = (r) => new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);

const SEVERITY = [undefined, "Error", "Warning", "Information", "Hint"];

/** Starts the language server and connects it to the editor. */
function startLanguageServer(context) {
  const config = vscode.workspace.getConfiguration("rattle");
  if (config.get("languageServer") === false) return undefined;
  const output = vscode.window.createOutputChannel("Rattle language server");
  const diagnostics = vscode.languages.createDiagnosticCollection("rattle");
  const root = vscode.workspace.workspaceFolders?.[0];
  const client = new LspClient(tool(root), ["lsp"], { cwd: root?.uri.fsPath });
  client.on("stderr", (text) => output.append(text));
  client.on("failure", (err) => {
    output.appendLine(String(err.message || err));
    if (!client.warned) {
      client.warned = true;
      vscode.window.showWarningMessage(
        `Rattle: the language server (\`${tool(root)} lsp\`) isn't running: ${err.message}. Set rattle.path to a rattle that has \`lsp\` (0.2.0 or later).`,
      );
    }
  });
  client.on("notification", (method, params) => {
    if (method !== "textDocument/publishDiagnostics") return;
    const list = (params.diagnostics || []).map((d) => {
      const diag = new vscode.Diagnostic(toRange(d.range), d.message, vscode.DiagnosticSeverity[SEVERITY[d.severity || 1]]);
      diag.source = d.source || "rattle";
      return diag;
    });
    diagnostics.set(vscode.Uri.parse(params.uri), list);
  });
  const ready = client.initialize(root?.uri.toString()).catch(() => ({}));

  const versions = new Map();
  const open = (doc) => {
    if (!isRattle(doc) || versions.has(doc.uri.toString())) return;
    versions.set(doc.uri.toString(), doc.version);
    client.notify("textDocument/didOpen", { textDocument: { uri: doc.uri.toString(), languageId: "rattle", version: doc.version, text: doc.getText() } });
  };
  ready.then(() => vscode.workspace.textDocuments.forEach(open));
  context.subscriptions.push(
    diagnostics,
    output,
    vscode.workspace.onDidOpenTextDocument((doc) => ready.then(() => open(doc))),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (!versions.has(e.document.uri.toString())) return;
      versions.set(e.document.uri.toString(), e.document.version);
      client.notify("textDocument/didChange", {
        textDocument: { uri: e.document.uri.toString(), version: e.document.version },
        contentChanges: [{ text: e.document.getText() }],
      });
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (!versions.delete(doc.uri.toString())) return;
      client.notify("textDocument/didClose", { textDocument: { uri: doc.uri.toString() } });
      diagnostics.delete(doc.uri);
    }),
    vscode.languages.registerHoverProvider({ language: "rattle" }, {
      async provideHover(doc, pos) {
        if (!isRattle(doc)) return undefined;
        await ready;
        const r = await client.request("textDocument/hover", { textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character } }).catch(() => null);
        const text = r && hoverText(r.contents);
        return text ? new vscode.Hover(new vscode.MarkdownString(text), r.range ? toRange(r.range) : undefined) : undefined;
      },
    }),
    vscode.languages.registerDefinitionProvider({ language: "rattle" }, {
      async provideDefinition(doc, pos) {
        if (!isRattle(doc)) return undefined;
        await ready;
        const r = await client.request("textDocument/definition", { textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character } }).catch(() => null);
        return locations(r).map((l) => new vscode.Location(vscode.Uri.parse(l.uri), toRange(l.range)));
      },
    }),
    // The standard library is built into rattle: its files open read-only.
    vscode.workspace.registerTextDocumentContentProvider(STD_SCHEME, {
      async provideTextDocumentContent(uri) {
        await ready;
        const file = uri.path.replace(/^\//, "");
        return (await client.request("rattle/stdFile", { file }).catch(() => null)) ?? `// ${file}: not in this rattle's standard library\n`;
      },
    }),
    { dispose: () => client.stop() },
  );
  return client;
}

/** `rattle fmt --stdin`: the document's text formatted, or undefined. */
function format(doc, scope) {
  return new Promise((resolve) => {
    const p = spawn(tool(scope), ["fmt", "--stdin"], { cwd: scope?.uri.fsPath });
    let out = "";
    let err = "";
    p.stdout.on("data", (c) => (out += c));
    p.stderr.on("data", (c) => (err += c));
    p.on("error", (e) => {
      vscode.window.setStatusBarMessage(`Rattle: can't run ${tool(scope)} fmt: ${e.message}`, 5000);
      resolve(undefined);
    });
    p.on("close", (code) => {
      if (code !== 0) {
        vscode.window.setStatusBarMessage(`Rattle: not formatted: ${err.trim().replace(/^rattle: /, "")}`, 5000);
        resolve(undefined);
      } else resolve(out);
    });
    p.stdin.on("error", () => {});
    p.stdin.end(doc.getText());
  });
}

function activate(context) {
  context.subscriptions.push(
    vscode.tasks.registerTaskProvider("rattle", {
      provideTasks: () => (vscode.workspace.workspaceFolders || []).flatMap((f) => Object.keys(COMMANDS).map((c) => task(c, f))),
      resolveTask: (t) => (COMMANDS[t.definition.command] ? task(t.definition.command, t.scope) : undefined),
    }),
    vscode.languages.registerDocumentFormattingEditProvider({ language: "rattle" }, {
      async provideDocumentFormattingEdits(doc) {
        const out = await format(doc, vscode.workspace.getWorkspaceFolder(doc.uri));
        if (out === undefined || out === doc.getText()) return [];
        const all = new vscode.Range(doc.positionAt(0), doc.positionAt(doc.getText().length));
        return [vscode.TextEdit.replace(all, out)];
      },
    }),
  );
  for (const command of Object.keys(COMMANDS)) {
    context.subscriptions.push(
      vscode.commands.registerCommand(`rattle.${command}`, () => vscode.tasks.executeTask(task(command, folder()))),
    );
  }
  startLanguageServer(context);
}

function deactivate() {}

module.exports = { activate, deactivate };

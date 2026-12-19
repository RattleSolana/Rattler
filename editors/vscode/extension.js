// Rattle for VS Code: `rattle build` and `rattle test` as tasks whose
// errors (rattle: file:line:col: message) become problems in the editor.
const vscode = require("vscode");

const COMMANDS = { build: "Build", test: "Test" };

function task(command, folder) {
  const tool = vscode.workspace.getConfiguration("rattle", folder).get("path") || "rattle";
  const t = new vscode.Task(
    { type: "rattle", command },
    folder || vscode.TaskScope.Workspace,
    COMMANDS[command],
    "rattle",
    new vscode.ShellExecution(tool, [command]),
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

function activate(context) {
  context.subscriptions.push(
    vscode.tasks.registerTaskProvider("rattle", {
      provideTasks: () => (vscode.workspace.workspaceFolders || []).flatMap((f) => Object.keys(COMMANDS).map((c) => task(c, f))),
      resolveTask: (t) => (COMMANDS[t.definition.command] ? task(t.definition.command, t.scope) : undefined),
    }),
  );
  for (const command of Object.keys(COMMANDS)) {
    context.subscriptions.push(
      vscode.commands.registerCommand(`rattle.${command}`, () => vscode.tasks.executeTask(task(command, folder()))),
    );
  }
}

function deactivate() {}

module.exports = { activate, deactivate };

#!/usr/bin/env node
// Stands in for `rattle` in the extension's test when no real one is given
// (RATTLE unset): `lsp` answers like `rattle lsp`, `fmt --stdin` strips
// trailing spaces.
const [command, flag] = process.argv.slice(2);

if (command === "fmt" && flag === "--stdin") {
  let src = "";
  process.stdin.on("data", (c) => (src += c));
  process.stdin.on("end", () => process.stdout.write(src.replace(/[ \t]+$/gm, "")));
} else if (command === "lsp") {
  let buffer = Buffer.alloc(0);
  let shutdown = false;
  const send = (msg) => {
    const body = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...msg }));
    process.stdout.write(`Content-Length: ${body.length}\r\n\r\n`);
    process.stdout.write(body);
  };
  const range = (line, a, b) => ({ start: { line, character: a }, end: { line, character: b } });
  const diagnose = (uri, text) =>
    send({
      method: "textDocument/publishDiagnostics",
      params: {
        uri,
        diagnostics: text.includes("nothing") ? [{ range: range(3, 4, 11), severity: 1, source: "rattle-svm", message: "unknown name `nothing`" }] : [],
      },
    });
  const handle = (msg) => {
    const p = msg.params || {};
    switch (msg.method) {
      case "initialize":
        return send({ id: msg.id, result: { capabilities: { hoverProvider: true, definitionProvider: true } } });
      case "textDocument/didOpen":
        return diagnose(p.textDocument.uri, p.textDocument.text);
      case "textDocument/didChange":
        return diagnose(p.textDocument.uri, p.contentChanges[0].text);
      case "textDocument/hover":
        return send({ id: msg.id, result: { contents: { kind: "markdown", value: "```rattle\nfn go()\n```\nSeeds it." }, range: range(p.position.line, 3, 5) } });
      case "textDocument/definition":
        return send({ id: msg.id, result: { uri: "rattle-std:/pda.rt", range: range(10, 7, 11) } });
      case "rattle/stdFile":
        return send({ id: msg.id, result: p.file === "pda.rt" ? "pub fn seed(i: u64, p: u64, n: u64) {}\n" : null });
      case "shutdown":
        shutdown = true;
        return send({ id: msg.id, result: null });
      case "exit":
        return process.exit(shutdown ? 0 : 1);
    }
  };
  process.stdin.on("data", (chunk) => {
    buffer = Buffer.concat([buffer, chunk]);
    for (;;) {
      const end = buffer.indexOf("\r\n\r\n");
      if (end < 0) return;
      const length = Number(/Content-Length: (\d+)/.exec(buffer.subarray(0, end).toString())[1]);
      if (buffer.length < end + 4 + length) return;
      handle(JSON.parse(buffer.subarray(end + 4, end + 4 + length).toString()));
      buffer = buffer.subarray(end + 4 + length);
    }
  });
} else {
  process.stderr.write(`fake rattle: ${process.argv.slice(2).join(" ")}\n`);
  process.exit(2);
}

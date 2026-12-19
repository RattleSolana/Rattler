// A small language server client: JSON-RPC over a child process's
// standard input and output, with the protocol's Content-Length framing.
// No VS Code here, so it runs (and is tested) under plain Node; the
// extension maps its messages onto VS Code's providers.
const { spawn } = require("child_process");
const { EventEmitter } = require("events");

class LspClient extends EventEmitter {
  /** Starts `command args`; "notification" events carry what the server sends unasked. */
  constructor(command, args, options = {}) {
    super();
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = Buffer.alloc(0);
    this.exited = false;
    this.proc = spawn(command, args, { cwd: options.cwd, stdio: ["pipe", "pipe", "pipe"] });
    this.proc.stdout.on("data", (chunk) => this.receive(chunk));
    this.proc.stderr.on("data", (chunk) => this.emit("stderr", chunk.toString()));
    this.proc.on("error", (err) => this.fail(err));
    this.proc.on("exit", (code) => {
      this.exited = true;
      // After stop(), an exit is expected: nothing to report.
      if (!this.stopping) this.fail(new Error(`the language server exited (${code})`));
      this.emit("exit", code);
    });
    this.proc.stdin.on("error", () => {});
  }

  fail(err) {
    for (const { reject } of this.pending.values()) reject(err);
    this.pending.clear();
    this.emit("failure", err);
  }

  receive(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    for (;;) {
      const end = this.buffer.indexOf("\r\n\r\n");
      if (end < 0) return;
      const header = this.buffer.subarray(0, end).toString("ascii");
      const m = /Content-Length:\s*(\d+)/i.exec(header);
      if (!m) {
        this.buffer = this.buffer.subarray(end + 4);
        continue;
      }
      const length = Number(m[1]);
      if (this.buffer.length < end + 4 + length) return;
      const body = this.buffer.subarray(end + 4, end + 4 + length).toString("utf8");
      this.buffer = this.buffer.subarray(end + 4 + length);
      let msg;
      try {
        msg = JSON.parse(body);
      } catch {
        continue;
      }
      if (msg.id !== undefined && msg.id !== null && !msg.method && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result ?? null);
      } else if (msg.method) {
        this.emit("notification", msg.method, msg.params);
      }
    }
  }

  send(msg) {
    if (this.exited) return;
    const body = Buffer.from(JSON.stringify({ jsonrpc: "2.0", ...msg }), "utf8");
    this.proc.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
    this.proc.stdin.write(body);
  }

  /** A request's result (null when the server has none). */
  request(method, params) {
    if (this.exited) return Promise.reject(new Error("the language server isn't running"));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.send({ id, method, params });
    });
  }

  notify(method, params) {
    this.send({ method, params });
  }

  /** The protocol's handshake; the server's capabilities. */
  async initialize(rootUri) {
    const result = await this.request("initialize", { processId: process.pid, rootUri: rootUri ?? null, capabilities: {} });
    this.notify("initialized", {});
    return result?.capabilities ?? {};
  }

  async stop() {
    if (this.exited) return;
    this.stopping = true;
    try {
      await Promise.race([this.request("shutdown", null), new Promise((r) => setTimeout(r, 1000))]);
      this.notify("exit", null);
    } catch {
      // gone already
    }
    setTimeout(() => {
      if (!this.exited) this.proc.kill();
    }, 1000).unref();
  }
}

/** A hover result's text, as Markdown, whichever of the protocol's shapes it has. */
function hoverText(contents) {
  if (contents == null) return "";
  if (typeof contents === "string") return contents;
  if (Array.isArray(contents)) return contents.map(hoverText).filter(Boolean).join("\n\n");
  if (contents.kind !== undefined) return contents.value ?? "";
  if (contents.language !== undefined) return "```" + contents.language + "\n" + contents.value + "\n```";
  return "";
}

/** A definition result as a list of { uri, range }. */
function locations(result) {
  if (!result) return [];
  const list = Array.isArray(result) ? result : [result];
  return list
    .map((l) => (l.targetUri ? { uri: l.targetUri, range: l.targetSelectionRange ?? l.targetRange } : l))
    .filter((l) => l && l.uri && l.range);
}

module.exports = { LspClient, hoverText, locations };

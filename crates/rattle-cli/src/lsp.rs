//! `rattle lsp`: the compiler's language server, with Rattler's standard
//! library. The server (`rattlec::lsp`, what `rattlec lsp` runs)
//! reads a program's modules from the editor's open documents, then the
//! disk; Rattler's standard library is built into `rattle`, not on disk.
//! So when a document opens, this opens the standard library's files beside
//! it too (`<its folder>/rattle/*.rt`, those not on disk), as the build
//! finds them, and hides them again: no diagnostics for them, and a
//! definition inside one points to `rattle-std:/<file>`, whose text a
//! client gets with the `rattle/stdFile` request (`{ "file": "cpi.rt" }`).

use rattle_build::rattlec::json::{obj, s, Json};
use rattle_build::rattlec::lsp::Server;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::Path;

/// The scheme of the standard library's files, for clients.
pub const STD_SCHEME: &str = "rattle-std";

pub fn run(args: &[String]) -> Result<(), String> {
    crate::Opts::parse(args, &[], &["stdio"])?;
    let code = serve(&mut std::io::stdin().lock(), &mut std::io::stdout().lock());
    if code == 0 { Ok(()) } else { std::process::exit(code) }
}

/// Serves on `input` and `output` until `exit`; the exit code (0 after a
/// `shutdown`, as the protocol has it).
pub fn serve(input: &mut dyn BufRead, output: &mut dyn Write) -> i32 {
    let mut proxy = Proxy::default();
    while let Some(body) = read_message(input) {
        let Some(msg) = Json::parse(&body) else {
            let err = obj(vec![
                ("jsonrpc", s("2.0")),
                ("id", Json::Null),
                ("error", obj(vec![("code", Json::Num(-32700.0)), ("message", s("not JSON"))])),
            ]);
            if write_message(output, &err).is_err() {
                return 1;
            }
            continue;
        };
        if msg.get("method").str() == Some("exit") {
            return if proxy.shutdown { 0 } else { 1 };
        }
        for reply in proxy.handle(&msg) {
            if write_message(output, &reply).is_err() {
                return 1;
            }
        }
    }
    1
}

#[derive(Default)]
pub struct Proxy {
    server: Server,
    /// The standard library files opened for the server: URI to file name.
    injected: BTreeMap<String, String>,
    shutdown: bool,
}

impl Proxy {
    pub fn handle(&mut self, msg: &Json) -> Vec<Json> {
        let method = msg.get("method").str().unwrap_or("").to_string();
        if method == "shutdown" {
            self.shutdown = true;
        }
        if method == "rattle/stdFile" {
            let file = msg.get("params").get("file").str().unwrap_or("");
            let text = rattle_build::std_file(file).map(s).unwrap_or(Json::Null);
            return vec![obj(vec![("jsonrpc", s("2.0")), ("id", msg.get("id").clone()), ("result", text)])];
        }
        let mut out = vec![];
        if method == "textDocument/didOpen" {
            let uri = msg.get("params").get("textDocument").get("uri").str().unwrap_or("").to_string();
            self.inject_beside(&uri);
        }
        for reply in self.server.handle(msg) {
            if let Some(r) = self.rewrite(reply) {
                out.push(r);
            }
        }
        out
    }

    /// Opens the standard library's files beside the document at `uri`, if
    /// they aren't on disk there and aren't open yet.
    fn inject_beside(&mut self, uri: &str) {
        let Some(path) = uri.strip_prefix("file://").map(decode) else { return };
        let Some(dir) = Path::new(&path).parent() else { return };
        let built_in = rattle_build::BUILT_IN.iter().flat_map(|(folder, files)| files.iter().map(move |(f, text)| (*folder, *f, *text)));
        for (folder, file, text) in built_in {
            let p = dir.join(folder).join(file);
            // Named as `rattle/stdFile` takes it: std's by file name, the
            // compiler's helpers as `rattlec/<file>`.
            let file = if folder == "rattle" { file.to_string() } else { format!("{folder}/{file}") };
            let u = format!("file://{}", encode(&p.to_string_lossy()));
            if p.exists() || self.injected.contains_key(&u) {
                continue;
            }
            let open = obj(vec![
                ("jsonrpc", s("2.0")),
                ("method", s("textDocument/didOpen")),
                ("params", obj(vec![("textDocument", obj(vec![("uri", s(u.clone())), ("languageId", s("rattle")), ("version", Json::Num(0.0)), ("text", s(text))]))])),
            ]);
            // Its own diagnostics are dropped: the file isn't the user's.
            let _ = self.server.handle(&open);
            self.injected.insert(u, file);
        }
    }

    /// Hides the injected files from what the server sends: their
    /// diagnostics go, and locations in them become `rattle-std:` URIs.
    fn rewrite(&self, mut msg: Json) -> Option<Json> {
        if msg.get("method").str() == Some("textDocument/publishDiagnostics") {
            let uri = msg.get("params").get("uri").str().unwrap_or("");
            if self.injected.contains_key(uri) {
                return None;
            }
            return Some(msg);
        }
        self.relocate(&mut msg);
        Some(msg)
    }

    fn relocate(&self, v: &mut Json) {
        match v {
            Json::Obj(fields) => {
                for (k, field) in fields.iter_mut() {
                    if k == "uri" {
                        if let Json::Str(u) = field {
                            if let Some(file) = self.injected.get(u.as_str()) {
                                *u = format!("{STD_SCHEME}:/{file}");
                            }
                        }
                    } else {
                        self.relocate(field);
                    }
                }
            }
            Json::Arr(items) => items.iter_mut().for_each(|i| self.relocate(i)),
            _ => {}
        }
    }
}

/// A `file://` URI's path, its `%XX` escapes decoded.
fn decode(p: &str) -> String {
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A path as a URI's path, escaped the way editors do.
fn encode(p: &str) -> String {
    let mut out = String::new();
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn read_message(input: &mut dyn BufRead) -> Option<String> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            length = v.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0u8; length?];
    input.read_exact(&mut body).ok()?;
    String::from_utf8(body).ok()
}

fn write_message(out: &mut dyn Write, msg: &Json) -> std::io::Result<()> {
    let body = msg.text();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{v}", v.len())
    }

    fn replies(out: &[u8]) -> Vec<Json> {
        let mut r = std::io::BufReader::new(out);
        std::iter::from_fn(|| read_message(&mut r)).map(|b| Json::parse(&b).unwrap()).collect()
    }

    /// A program that uses the standard library, in a folder without it on
    /// disk: no errors, hover works, and going to a std function lands in
    /// a `rattle-std:` document whose text the client can ask for.
    #[test]
    fn serves_a_program_using_the_built_in_standard_library() {
        let dir = std::env::temp_dir().join(format!("rattle lsp {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.rt");
        let uri = format!("file://{}", encode(&path.to_string_lossy()));
        let src = "#![dialect(Rust)]\nuse sol::*;\nmod rattle;\nuse rattle::pda;\n\n/// Seeds it.\nfn go() {\n    pda::seed(0, 0, 0);\n}\n\n#[entrypoint]\nfn entrypoint(input: u64) -> u64 {\n    go();\n    0\n}\n";
        let bad = "#![dialect(Rust)]\nmod rattle;\nfn go() -> u64 {\n    nothing\n}\n";
        let open = |text: &str| format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"rattle","version":1,"text":{}}}}}}}"#, s(uri.clone()).text(), s(text).text());
        let mut input = String::new();
        input += &frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        input += &frame(&open(src));
        // `go`, line 6 (from 0), and `seed`, line 7.
        input += &frame(&format!(r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":6,"character":4}}}}}}"#, s(uri.clone()).text()));
        input += &frame(&format!(r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{{"textDocument":{{"uri":{}}},"position":{{"line":7,"character":10}}}}}}"#, s(uri.clone()).text()));
        input += &frame(r#"{"jsonrpc":"2.0","id":4,"method":"rattle/stdFile","params":{"file":"pda.rt"}}"#);
        input += &frame(r#"{"jsonrpc":"2.0","id":6,"method":"rattle/stdFile","params":{"file":"rattlec/token.rt"}}"#);
        input += &frame(&format!(r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":{},"version":2}},"contentChanges":[{{"text":{}}}]}}}}"#, s(uri.clone()).text(), s(bad).text()));
        input += &frame(r#"{"jsonrpc":"2.0","id":5,"method":"shutdown"}"#);
        input += &frame(r#"{"jsonrpc":"2.0","method":"exit"}"#);
        let mut out = vec![];
        let code = serve(&mut std::io::BufReader::new(input.as_bytes()), &mut out);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(code, 0);
        let all = replies(&out);
        let text: Vec<String> = all.iter().map(Json::text).collect();
        let diags: Vec<&Json> = all.iter().filter(|m| m.get("method").str() == Some("textDocument/publishDiagnostics")).collect();
        assert_eq!(diags.len(), 2, "only the user's document: {text:#?}");
        assert!(diags.iter().all(|d| d.get("params").get("uri").str() == Some(uri.as_str())));
        assert_eq!(diags[0].get("params").get("diagnostics").arr().len(), 0, "{}", diags[0].text());
        assert!(!diags[1].get("params").get("diagnostics").arr().is_empty(), "the bad version has an error");
        let by_id = |id: f64| all.iter().find(|m| m.get("id").num() == Some(id)).unwrap();
        assert!(by_id(1.0).get("result").get("capabilities").get("hoverProvider") == &Json::Bool(true));
        assert!(by_id(2.0).text().contains("Seeds it."), "{}", by_id(2.0).text());
        let def = by_id(3.0).get("result");
        let def = if let Json::Arr(v) = def { v[0].clone() } else { def.clone() };
        assert_eq!(def.get("uri").str(), Some("rattle-std:/pda.rt"), "{}", by_id(3.0).text());
        assert!(by_id(4.0).get("result").str().unwrap().contains("pub fn seed"));
        // The compiler's typed CPI helpers, by `rattlec/` and the name.
        assert!(by_id(6.0).get("result").str().unwrap().contains("pub fn require_classic"));
    }

    #[test]
    fn uris_round_trip() {
        let p = "/tmp/a b/c%d/ünï.rt";
        assert_eq!(decode(&encode(p)), p);
    }
}

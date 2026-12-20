//! Colour for terminal output: only when writing to a terminal, and never
//! with `NO_COLOR` set (<https://no-color.org>).

use std::io::IsTerminal;

fn paint(code: &str, s: &str, stderr: bool) -> String {
    let tty = if stderr { std::io::stderr().is_terminal() } else { std::io::stdout().is_terminal() };
    if tty && std::env::var_os("NO_COLOR").is_none() {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

pub fn ok(s: &str) -> String {
    paint("32", s, false)
}

pub fn warn(s: &str) -> String {
    paint("33", s, false)
}

pub fn bad(s: &str) -> String {
    paint("31", s, false)
}

/// For error messages on stderr.
pub fn error(s: &str) -> String {
    paint("1;31", s, true)
}

/// A path as the user would type it: relative to the current directory
/// when it's inside it.
pub fn shown(p: &std::path::Path) -> String {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| p.strip_prefix(cwd).ok().map(|r| r.display().to_string()))
        .unwrap_or_else(|| p.display().to_string())
}

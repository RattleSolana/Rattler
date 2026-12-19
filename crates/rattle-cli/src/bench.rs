//! `rattle bench`: the compute units each instruction uses, and the
//! program's size, measured by running the project's tests.
//!
//! The tests' harness (tests/src/lib.rs) records each successful call of
//! the program when RATTLE_BENCH_OUT is set: a line `<first byte of the
//! instruction data> <compute units>`. This names each by the IDL and
//! summarizes: calls, min, median and max. With `--baseline <file>` it
//! compares with a saved run (`--save <file>`) and fails if an
//! instruction's median, or the program's size, grew by more than
//! `--max-regression` percent (default 5).

use crate::compile;
use crate::project::Project;
use crate::Opts;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    pub calls: u64,
    pub min: u64,
    pub median: u64,
    pub max: u64,
}

/// Summarizes raw `tag units` lines by instruction name, in IDL order.
pub fn summarize(raw: &str, names: &[(u8, String)]) -> Result<Vec<(String, Stats)>, String> {
    let mut by_tag: BTreeMap<u8, Vec<u64>> = BTreeMap::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let (Some(tag), Some(units), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("unreadable bench line `{line}`"));
        };
        let tag: u8 = tag.parse().map_err(|_| format!("unreadable bench line `{line}`"))?;
        let units: u64 = units.parse().map_err(|_| format!("unreadable bench line `{line}`"))?;
        by_tag.entry(tag).or_default().push(units);
    }
    let mut out = Vec::new();
    for (tag, name) in names {
        if let Some(mut v) = by_tag.remove(tag) {
            v.sort_unstable();
            out.push((name.clone(), Stats { calls: v.len() as u64, min: v[0], median: v[(v.len() - 1) / 2], max: v[v.len() - 1] }));
        }
    }
    for (tag, mut v) in by_tag {
        v.sort_unstable();
        out.push((format!("#{tag}"), Stats { calls: v.len() as u64, min: v[0], median: v[(v.len() - 1) / 2], max: v[v.len() - 1] }));
    }
    Ok(out)
}

pub fn to_json(program: &str, size: u64, rows: &[(String, Stats)]) -> Value {
    let mut ix = Map::new();
    for (name, s) in rows {
        ix.insert(name.clone(), json!({ "calls": s.calls, "min": s.min, "median": s.median, "max": s.max }));
    }
    json!({ "program": program, "size": size, "instructions": ix })
}

/// One comparison's line, and whether it grew past `limit`%.
fn line(what: &str, new: u64, old: u64, limit: f64) -> (String, bool) {
    let pct = if old == 0 { 0.0 } else { (new as f64 - old as f64) * 100.0 / old as f64 };
    let bad = pct > limit;
    let mark = if bad { "REGRESSION" } else if new < old { "better" } else if new == old { "same" } else { "ok" };
    (format!("  {what:<24} {old:>9} -> {new:>9}  {pct:+6.1}%  {mark}"), bad)
}

/// Lines comparing `now` with `base`, and whether any grew past `limit`%.
pub fn compare(now: &Value, base: &Value, limit: f64) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut failed = false;
    if let (Some(n), Some(o)) = (now["size"].as_u64(), base["size"].as_u64()) {
        let (l, bad) = line("program size (bytes)", n, o, limit);
        lines.push(l);
        failed |= bad;
    }
    let empty = Map::new();
    let base_ix = base["instructions"].as_object().unwrap_or(&empty);
    for (name, s) in now["instructions"].as_object().unwrap_or(&empty) {
        let new = s["median"].as_u64().unwrap_or(0);
        let what = format!("{name} (median CU)");
        match base_ix.get(name).and_then(|b| b["median"].as_u64()) {
            Some(old) => {
                let (l, bad) = line(&what, new, old, limit);
                lines.push(l);
                failed |= bad;
            }
            None => lines.push(format!("  {what:<24} {:>9}    {new:>9}  new", "-")),
        }
    }
    for name in base_ix.keys() {
        if now["instructions"].get(name).is_none() {
            lines.push(format!("  {name:<24} no longer measured (no successful call in the tests)"));
        }
    }
    (lines, failed)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args, &["save", "baseline", "max-regression"], &["json"])?;
    if let Some(p) = o.positional.first() {
        return Err(format!("`rattle bench` takes no arguments (got `{p}`); run it in the project"));
    }
    let limit: f64 = match o.get("max-regression") {
        Some(v) => v.trim_end_matches('%').parse().map_err(|_| format!("--max-regression takes a percentage, not `{v}`"))?,
        None => 5.0,
    };
    let quiet = o.has("json");
    let project = Project::here()?;
    compile::build(&project, true)?;
    let size = std::fs::metadata(project.so_path()).map_err(|e| e.to_string())?.len();
    let idl_text = std::fs::read_to_string(project.idl_path()).map_err(|e| format!("can't read the IDL {}: {e}", project.idl_path().display()))?;
    let idl = rattle_build::idl::Idl::parse(&idl_text).map_err(|e| format!("the IDL: {e}"))?;
    let names: Vec<(u8, String)> = idl.instructions.iter().filter_map(|i| Some((*i.discriminator.first()?, i.name.clone()))).collect();

    let raw_path = project.root.join("target").join("bench").join("raw.txt");
    std::fs::create_dir_all(raw_path.parent().unwrap()).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&raw_path);
    let tests = project.root.join("tests");
    if !tests.is_dir() {
        return Err("no tests/ folder in this project: `rattle bench` measures the tests' calls".into());
    }
    let command = project.test_command.clone().unwrap_or_else(|| "cargo test --release".into());
    let parts: Vec<&str> = command.split_whitespace().collect();
    if !quiet {
        println!("running `{command}` in tests/ to measure the program's calls");
    }
    let out = Command::new(parts[0])
        .args(&parts[1..])
        .current_dir(&tests)
        .env("RATTLE_PROGRAM", project.so_path())
        .env("RATTLE_BENCH_OUT", &raw_path)
        .output()
        .map_err(|e| format!("can't run `{}`: {e}", parts[0]))?;
    if !out.status.success() {
        eprint!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        return Err("the tests failed, so nothing was measured".into());
    }
    let raw = std::fs::read_to_string(&raw_path).unwrap_or_default();
    if raw.trim().is_empty() {
        return Err("the tests made no successful call of the program that was recorded: do they send with `harness::send` (tests/src/lib.rs)?".into());
    }
    let rows = summarize(&raw, &names)?;
    let report = to_json(&project.name, size, &rows);

    if quiet {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!("\n{} ({size} bytes)\n", project.name);
        println!("  {:<20} {:>6} {:>9} {:>9} {:>9}", "instruction", "calls", "min CU", "median", "max CU");
        for (name, s) in &rows {
            println!("  {name:<20} {:>6} {:>9} {:>9} {:>9}", s.calls, s.min, s.median, s.max);
        }
    }
    if let Some(path) = o.get("save") {
        write(Path::new(path), &report)?;
        if !quiet {
            println!("\nsaved to {path}");
        }
    }
    if let Some(path) = o.get("baseline") {
        let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the baseline {path}: {e}"))?;
        let base: Value = serde_json::from_str(&text).map_err(|e| format!("the baseline {path}: {e}"))?;
        let (lines, failed) = compare(&report, &base, limit);
        // With --json the comparison goes to stderr, leaving stdout JSON.
        let out = |s: String| if quiet { eprintln!("{s}") } else { println!("{s}") };
        out(format!("\nagainst {path} (fails above +{limit}%):"));
        for l in lines {
            out(l);
        }
        if failed {
            return Err(format!("compute units or size grew more than {limit}% against {path}"));
        }
    }
    Ok(())
}

fn write(path: &Path, report: &Value) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, serde_json::to_string_pretty(report).unwrap() + "\n").map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<(u8, String)> {
        vec![(0, "open".into()), (1, "withdraw".into())]
    }

    #[test]
    fn summarizes_by_instruction_in_idl_order() {
        let rows = summarize("1 900\n0 5000\n0 5200\n0 5100\n7 10\n", &names()).unwrap();
        assert_eq!(rows[0], ("open".into(), Stats { calls: 3, min: 5000, median: 5100, max: 5200 }));
        assert_eq!(rows[1], ("withdraw".into(), Stats { calls: 1, min: 900, median: 900, max: 900 }));
        assert_eq!(rows[2].0, "#7", "an instruction the IDL doesn't name keeps its byte");
        assert!(summarize("0 x\n", &names()).is_err());
    }

    #[test]
    fn fails_only_on_growth_past_the_limit() {
        let base = to_json("p", 1000, &[("open".into(), Stats { calls: 1, min: 100, median: 100, max: 100 })]);
        let same = to_json("p", 1000, &[("open".into(), Stats { calls: 1, min: 104, median: 104, max: 104 })]);
        assert!(!compare(&same, &base, 5.0).1, "4% is within 5%");
        let worse = to_json("p", 1000, &[("open".into(), Stats { calls: 1, min: 106, median: 106, max: 106 })]);
        let (lines, failed) = compare(&worse, &base, 5.0);
        assert!(failed && lines.iter().any(|l| l.contains("REGRESSION")), "{lines:?}");
        let bigger = to_json("p", 1100, &[("open".into(), Stats { calls: 1, min: 90, median: 90, max: 90 })]);
        assert!(compare(&bigger, &base, 5.0).1, "the program grew 10%");
    }
}

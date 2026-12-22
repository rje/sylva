//! Gate 2: every test passes, nothing warns, and tests do not quietly disappear.

use crate::Status;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, Deserialize)]
pub struct TestLimits {
    pub count_min: usize,
    pub warnings_max: usize,
}

/// Combined output of a command, and whether it succeeded.
fn output(program: &str, args: &[&str], dir: &Path) -> Result<(bool, String)> {
    let out = Command::new(program).args(args).current_dir(dir).output().with_context(|| format!("run {program}"))?;
    let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).join("\n");
    Ok((out.status.success(), text))
}

/// Warnings and errors in `--message-format short` output, without cargo's closing summaries.
pub fn lints(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| l.contains("warning: ") || l.contains("error: ") || l.contains("error["))
        .filter(|l| !(l.starts_with("warning: `") && l.contains(" generated ")))
        .map(str::to_owned)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Passed, failed and ignored tests in the output of `cargo test`.
pub fn rust_tests(text: &str) -> [usize; 3] {
    let mut sum = [0; 3];
    for line in text.lines().filter(|l| l.starts_with("test result:")) {
        for (total, word) in sum.iter_mut().zip([" passed", " failed", " ignored"]) {
            let before = line.split(word).next().unwrap_or("");
            *total += before.rsplit(' ').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
        }
    }
    sum
}

/// Number of tests in the output of Python's unittest.
pub fn python_tests(text: &str) -> usize {
    let line = text.lines().find_map(|l| l.strip_prefix("Ran "));
    line.and_then(|l| l.split(' ').next()?.parse().ok()).unwrap_or(0)
}

fn python(root: &Path) -> Result<(Vec<String>, usize, bool)> {
    let dir = root.join("crates/sylva-py");
    let target = root.join("target/py");
    let target = target.to_str().context("path is not UTF-8")?;
    let (linted, lint) = output("cargo", &["clippy", "--release", "--all-targets", "-j", "2", "--target-dir", target, "--message-format", "short"], &dir)?;
    let (built, build) = output("cargo", &["build", "--release", "-j", "2", "--target-dir", target, "--message-format", "short"], &dir)?;
    let mut notes = lints(&lint);
    if !linted || !built {
        notes.extend(lints(&build));
        return Ok((notes, 0, false));
    }
    let name = format!("{}sylva_py{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let library = Path::new(target).join("release").join(name);
    let (ok, text) = output("python3", &["tests/test_bindings.py", library.to_str().context("path is not UTF-8")?], &dir)?;
    if !ok {
        notes.push(text.trim().to_owned());
    }
    Ok((notes, python_tests(&text), ok))
}

pub fn run(lim: &TestLimits) -> Result<(Status, String, Vec<String>)> {
    let root = std::env::current_dir()?;
    if !root.join("crates/sylva-py/Cargo.toml").is_file() {
        bail!("run `sylva verify` from the root of the Sylva repository");
    }
    // Three build folders, so that none of these waits for another's lock. Four jobs each suit ten cores.
    let lint_dir = root.join("target/lint");
    let lint_dir = lint_dir.to_str().context("path is not UTF-8")?;
    let lint_args = ["clippy", "--release", "--workspace", "--all-targets", "-j", "4", "--target-dir", lint_dir, "--message-format", "short"];
    let (py, lint, tests) = std::thread::scope(|s| {
        let py = s.spawn(|| python(&root));
        let lint = s.spawn(|| output("cargo", &lint_args, &root));
        let tests = output("cargo", &["test", "--release", "--workspace", "--no-fail-fast", "-j", "4"], &root);
        (py.join().expect("binding checks panicked"), lint.join().expect("lints panicked"), tests)
    });
    let (py_notes, py_count, py_ok) = py?;
    let ((lint_ok, lint), (test_ok, tests)) = (lint?, tests?);
    let warnings = lints(&lint);
    let [passed, failed, ignored] = rust_tests(&tests);
    let mut details: Vec<String> = warnings.iter().chain(&py_notes).cloned().collect();
    details.extend(tests.lines().filter(|l| l.ends_with("FAILED") || l.contains("panicked at")).map(str::to_owned));
    let (warned, count) = (warnings.len() + py_notes.len(), passed + py_count);
    let ok = lint_ok && test_ok && py_ok && failed + ignored == 0 && warned <= lim.warnings_max && count >= lim.count_min;
    let measured = format!("{count} tests passed (at least {} expected), {failed} failed, {ignored} ignored, {warned} warnings", lim.count_min);
    Ok((Status::of(ok), measured, details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tool_output() {
        let lint = "src/a.rs:1:2: warning: unused\nsrc/a.rs:1:2: warning: unused\nwarning: `x` (lib) generated 1 warning\n    Finished";
        assert_eq!(lints(lint).len(), 1);
        assert_eq!(lints("src/a.rs:3:1: error[E0063]: missing field").len(), 1);
        let run = "test result: ok. 7 passed; 0 failed; 1 ignored; 0 measured\ntest result: FAILED. 2 passed; 3 failed; 0 ignored;";
        assert_eq!(rust_tests(run), [9, 3, 1]);
        assert_eq!(python_tests("....\nRan 4 tests in 0.4s\n\nOK"), 4);
        assert_eq!(python_tests("ImportError"), 0);
    }
}

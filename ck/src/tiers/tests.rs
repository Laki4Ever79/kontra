//! Tier `tests`: run the target's tests with runtime contract checks on; map violations.
use crate::workspace::Workspace;
use kontra_core::ir::Span;
use kontra_core::orchestrate::{TierRunner, ToolError};
use kontra_core::report::{Diagnostic, Status, Tier};
use kontra_rt::{REPORT_ENV, Violation};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

pub struct TestsTier;

fn diag(kind: &str, message: String, hint: &str) -> Diagnostic {
    Diagnostic {
        tier: Tier::Tests,
        status: Status::Fail,
        contract_id: None,
        function: None,
        span: None,
        kind: kind.into(),
        message,
        counterexample: None,
        trace: None,
        hint: hint.into(),
        next_step: None,
    }
}

/// Truncate (or create) the violations file so nothing from an earlier run survives.
///
/// # Errors
/// I/O errors.
pub fn reset_violations(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, "")
}

/// Parse the JSON-lines file. An unreadable line is a failure, never silently skipped.
#[must_use]
pub fn parse_violations(text: &str) -> (Vec<Violation>, Vec<Diagnostic>) {
    let mut vs = Vec::new();
    let mut bad = Vec::new();
    for (i, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        match serde_json::from_str::<Violation>(line) {
            Ok(v) => vs.push(v),
            Err(e) => bad.push(diag(
                "violation_record_unreadable",
                format!("line {}: {e}", i + 1),
                "a contract violation was recorded but could not be read; rerun ck",
            )),
        }
    }
    (vs, bad)
}

fn hint_for(kind: &str) -> &'static str {
    match kind {
        "requires" => {
            "a caller broke the precondition: fix the caller, or the precondition if it is too strong"
        }
        "ensures" => "the body does not establish the postcondition for these inputs",
        _ => "this method leaves the type invariant false",
    }
}

/// `test NAME ... FAILED` lines, in order.
fn failed_tests(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
        .map(|n| n.trim_end_matches(" - should panic").to_string())
        .collect()
}

/// The `panicked at FILE:L:C:` line and the line after it, from `---- NAME stdout ----`.
fn panic_of(stdout: &str, name: &str) -> (String, Option<Span>) {
    let header = format!("---- {name} stdout ----");
    let mut lines = stdout.lines().skip_while(|l| *l != header).skip(1);
    let Some(at) = lines.by_ref().find(|l| l.contains("panicked at ")) else {
        return ("test failed (no panic message found)".into(), None);
    };
    let loc = at
        .split("panicked at ")
        .nth(1)
        .unwrap_or("")
        .trim_end_matches(':');
    let mut parts = loc.rsplitn(3, ':');
    let (col, line, file) = (parts.next(), parts.next(), parts.next());
    let span = match (
        file,
        line.and_then(|l| l.parse().ok()),
        col.and_then(|c| c.parse().ok()),
    ) {
        (Some(f), Some(line), Some(col)) => Some(Span {
            file: f.to_string(),
            line,
            col,
        }),
        _ => None,
    };
    let next = lines.next().unwrap_or("").trim();
    (format!("panicked at {loc}: {next}"), span)
}

/// Turn one run's violations and libtest output into diagnostics.
#[must_use]
pub fn diagnose(
    violations: &[Violation],
    libtest_stdout: &str,
    exit_ok: bool,
    stderr_tail: &str,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut groups: BTreeMap<&str, Vec<&Violation>> = BTreeMap::new();
    for v in violations {
        groups.entry(v.contract_id.as_str()).or_default().push(v);
    }
    for (id, vs) in &groups {
        let first = vs[0];
        let inputs: serde_json::Map<String, serde_json::Value> = first
            .inputs
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::from(v.as_str())))
            .collect();
        out.push(Diagnostic {
            tier: Tier::Tests,
            status: Status::Fail,
            contract_id: Some((*id).to_string()),
            function: Some(first.function.clone()),
            span: Some(Span {
                file: first.file.clone(),
                line: first.line,
                col: first.col,
            }),
            kind: format!("{}_violated", first.kind),
            message: first.expr.clone(),
            counterexample: Some(serde_json::json!({
                "inputs": inputs,
                "test": first.test,
                "occurrences": vs.len(),
            })),
            trace: None,
            hint: hint_for(&first.kind).into(),
            next_step: Some(format!("ck context {}", first.function)),
        });
    }
    let explained: Vec<&str> = violations
        .iter()
        .filter_map(|v| v.test.as_deref())
        .collect();
    let failed = failed_tests(libtest_stdout);
    for name in &failed {
        if explained.contains(&name.as_str()) {
            continue;
        }
        let (message, span) = panic_of(libtest_stdout, name);
        let mut d = diag(
            "test_failed",
            message,
            "a test failed without a contract violation: read the panic",
        );
        d.function = Some(name.clone());
        d.span = span;
        out.push(d);
    }
    if !exit_ok && out.is_empty() {
        out.push(diag(
            "test_run_failed",
            stderr_tail.to_string(),
            "the test run failed without a parsable test failure (crash, abort or build error)",
        ));
    }
    out
}

fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

impl TierRunner<Workspace> for TestsTier {
    fn tier(&self) -> Tier {
        Tier::Tests
    }
    fn run(&self, ws: &Workspace) -> Result<Vec<Diagnostic>, ToolError> {
        let err = |m: String| ToolError {
            tier: Some(Tier::Tests),
            message: m,
        };
        let mut all = Vec::new();
        for t in &ws.targets {
            let path = ws.kontra_dir().join(format!("violations-{}.jsonl", t.name));
            reset_violations(&path).map_err(|e| err(format!("{}: {e}", path.display())))?;
            let out = Command::new("cargo")
                .args([
                    "test",
                    "-p",
                    &t.name,
                    "--features",
                    "kontra",
                    "--no-fail-fast",
                ])
                .env(REPORT_ENV, &path)
                .current_dir(&ws.root)
                .output()
                .map_err(|e| err(format!("cannot run cargo: {e}")))?;
            let text = std::fs::read_to_string(&path)
                .map_err(|e| err(format!("{}: {e}", path.display())))?;
            let (vs, bad) = parse_violations(&text);
            all.extend(bad);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            all.extend(diagnose(
                &vs,
                &stdout,
                out.status.success(),
                &tail(&stderr, 20),
            ));
        }
        Ok(all)
    }
}

#[cfg(test)]
mod unit {
    use super::*;
    use kontra_core::report::{Status, Tier};
    use kontra_rt::Violation;
    use std::path::Path;

    fn fx(p: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(p),
        )
        .unwrap()
    }
    fn violations() -> Vec<Violation> {
        fx("violations/mixed.jsonl")
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn groups_violations_by_contract() {
        let mut vs = violations();
        vs.push(vs[1].clone());
        let ds = diagnose(&vs, "", true, "");
        assert_eq!(ds.len(), 2, "{ds:?}");
        let ens = ds
            .iter()
            .find(|d| d.contract_id.as_deref() == Some("lt::double#ensures.0"))
            .unwrap();
        assert_eq!((ens.tier, ens.status), (Tier::Tests, Status::Fail));
        assert_eq!(ens.kind, "ensures_violated");
        assert_eq!(ens.function.as_deref(), Some("lt::double"));
        assert_eq!(ens.message, "ret == x * 2");
        let s = ens.span.as_ref().unwrap();
        assert_eq!((s.file.as_str(), s.line, s.col), ("src/lib.rs", 1, 49));
        let cx = ens.counterexample.as_ref().unwrap();
        assert_eq!(cx["occurrences"], 2);
        assert_eq!(cx["inputs"]["x"], "3");
        assert_eq!(cx["test"], "violates_ensures");
        assert_eq!(ens.next_step.as_deref(), Some("ck context lt::double"));
        let req = ds.iter().find(|d| d.kind == "requires_violated").unwrap();
        assert_eq!(req.counterexample.as_ref().unwrap()["occurrences"], 1);
    }

    #[test]
    fn plain_test_failure_reported() {
        let ds = diagnose(&violations(), &fx("libtest/mixed.txt"), false, "");
        let plain: Vec<_> = ds.iter().filter(|d| d.kind == "test_failed").collect();
        assert_eq!(plain.len(), 1, "{ds:?}");
        assert_eq!(plain[0].function.as_deref(), Some("plain_failure"));
        assert!(
            plain[0].message.contains("math is broken"),
            "{}",
            plain[0].message
        );
        let s = plain[0].span.as_ref().unwrap();
        assert_eq!((s.file.as_str(), s.line, s.col), ("tests/t.rs", 7, 5));
    }

    #[test]
    fn failed_test_explained_by_violation_not_duplicated() {
        let ds = diagnose(&violations(), &fx("libtest/mixed.txt"), false, "");
        assert!(
            !ds.iter()
                .any(|d| d.kind == "test_failed"
                    && d.function.as_deref() == Some("violates_ensures"))
        );
        assert_eq!(ds.len(), 3, "2 violations + 1 plain failure: {ds:?}");
    }

    #[test]
    fn violation_in_passing_test_is_fail() {
        // hidden_violation is `should_panic` and passes in libtest; its violation still fails.
        let ds = diagnose(&violations(), &fx("libtest/mixed.txt"), false, "");
        let req = ds.iter().find(|d| d.kind == "requires_violated").unwrap();
        assert_eq!(req.status, Status::Fail);
        assert_eq!(
            req.counterexample.as_ref().unwrap()["test"],
            "hidden_violation"
        );
    }

    #[test]
    fn nonzero_exit_without_parsed_failures_is_fail() {
        let ds = diagnose(
            &[],
            "running 3 tests\n",
            false,
            "error: test failed, to rerun pass `--lib`\nCaused by: signal: 6, SIGABRT",
        );
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].kind, "test_run_failed");
        assert_eq!(ds[0].status, Status::Fail);
        assert!(ds[0].message.contains("SIGABRT"));
    }

    #[test]
    fn clean_run_is_empty() {
        assert!(diagnose(&[], "test passes ... ok\n", true, "").is_empty());
    }

    #[test]
    fn unreadable_violation_line_is_fail() {
        let (vs, ds) = parse_violations("{\"contract_id\": \"a\"\nnot json\n");
        assert!(vs.is_empty());
        assert_eq!(ds.len(), 2);
        assert!(
            ds.iter()
                .all(|d| d.kind == "violation_record_unreadable" && d.status == Status::Fail)
        );
    }

    #[test]
    fn violations_file_is_reset_before_run() {
        let p = std::env::temp_dir().join(format!("ck-viol-{}/v.jsonl", std::process::id()));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{\"stale\": true}\n").unwrap();
        reset_violations(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "");
        std::fs::remove_file(&p).unwrap();
        reset_violations(&p).unwrap();
        assert!(p.exists(), "created when missing");
    }
}

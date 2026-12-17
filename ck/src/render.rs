//! Human output: one line per non-pass diagnostic, or a one-line pass summary.
use kontra_core::report::{Report, Status};
use std::fmt::Write;
use std::path::Path;

fn duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        #[allow(clippy::cast_precision_loss)]
        let s = ms as f64 / 1000.0;
        format!("{s:.1}s")
    }
}

#[must_use]
pub fn human(report: &Report, report_path: &Path) -> String {
    let mut out = String::new();
    let shown: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.status != Status::Pass)
        .collect();
    if shown.is_empty() && report.status == Status::Pass {
        let tiers: Vec<String> = report
            .tiers
            .iter()
            .filter(|t| t.skipped_reason.is_none())
            .map(|t| format!("{} {}", t.tier.as_str(), duration(t.duration_ms)))
            .collect();
        let _ = writeln!(out, "ck: pass ({})", tiers.join(", "));
        return out;
    }
    for d in shown {
        let who = d
            .contract_id
            .as_deref()
            .or(d.function.as_deref())
            .unwrap_or("-");
        let at = d.span.as_ref().map_or_else(
            || "-".to_string(),
            |s| format!("{}:{}:{}", s.file, s.line, s.col),
        );
        let _ = writeln!(
            out,
            "{} {} {who} {at} {}: {} (hint: {})",
            d.status.as_str(),
            d.tier.as_str(),
            d.kind,
            d.message,
            d.hint
        );
    }
    let _ = writeln!(out, "report: {}", report_path.display());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::ir::Span;
    use kontra_core::report::{Diagnostic, Report, Status, Tier, TierResult};
    use std::path::Path;

    fn d(status: Status, id: Option<&str>) -> Diagnostic {
        Diagnostic {
            tier: Tier::Tests,
            status,
            contract_id: id.map(Into::into),
            function: Some("rb::RingBuf::push".into()),
            span: Some(Span {
                file: "targets/ringbuf/src/lib.rs".into(),
                line: 42,
                col: 5,
            }),
            kind: "ensures_violated".into(),
            message: "self.len() == old(self.len()) + 1".into(),
            counterexample: None,
            trace: None,
            hint: "the body does not establish the postcondition".into(),
            next_step: None,
        }
    }
    fn tier(t: Tier, ms: u64) -> TierResult {
        TierResult {
            tier: t,
            status: Status::Pass,
            duration_ms: ms,
            skipped_reason: None,
        }
    }

    #[test]
    fn render_one_line_per_failure() {
        let r = Report::new(
            vec![],
            vec![
                d(Status::Fail, Some("rb::RingBuf::push#ensures.0")),
                d(Status::Unknown, None),
            ],
        );
        let out = human(&r, Path::new("target/kontra/report.json"));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 3, "{out}");
        assert_eq!(
            lines[0],
            "FAIL tests rb::RingBuf::push#ensures.0 targets/ringbuf/src/lib.rs:42:5 ensures_violated: self.len() == old(self.len()) + 1 (hint: the body does not establish the postcondition)"
        );
        assert!(
            lines[1].starts_with("UNKNOWN tests rb::RingBuf::push "),
            "falls back to function: {}",
            lines[1]
        );
        assert_eq!(lines[2], "report: target/kontra/report.json");
    }

    #[test]
    fn render_pass_summary() {
        let r = Report::new(
            vec![
                tier(Tier::Contracts, 12),
                tier(Tier::Build, 1400),
                tier(Tier::Tests, 3100),
            ],
            vec![],
        );
        assert_eq!(
            human(&r, Path::new("x")),
            "ck: pass (contracts 12ms, build 1.4s, tests 3.1s)\n"
        );
    }

    #[test]
    fn pass_diagnostics_are_not_printed() {
        let r = Report::new(vec![tier(Tier::Tests, 5)], vec![d(Status::Pass, None)]);
        assert!(human(&r, Path::new("x")).starts_with("ck: pass"));
    }
}

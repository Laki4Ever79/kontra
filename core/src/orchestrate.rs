//! Tier orchestration: fastest-first, fail-fast unless `all`.
use crate::report::{Diagnostic, Report, Status, Tier, TierResult};
use std::time::Instant;

/// One checking tier over some front-end context `C`.
pub trait TierRunner<C> {
    fn tier(&self) -> Tier;
    /// # Errors
    /// A `ToolError` when the tier could not run at all (not when the code under test fails).
    fn run(&self, ctx: &C) -> Result<Vec<Diagnostic>, ToolError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolError {
    pub tier: Option<Tier>,
    pub message: String,
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.tier {
            Some(t) => write!(f, "{} tier: {}", t.as_str(), self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ToolError {}

/// Run tiers in order. Stops after a tier that fails or needs review, unless `all`.
/// `unknown` never stops the run.
///
/// # Errors
/// The first `ToolError` a tier returns.
pub fn run_tiers<C>(
    runners: &[&dyn TierRunner<C>],
    ctx: &C,
    all: bool,
) -> Result<Report, ToolError> {
    let mut tiers = Vec::new();
    let mut diagnostics = Vec::new();
    let mut stopped = false;
    for r in runners {
        if stopped {
            tiers.push(TierResult {
                tier: r.tier(),
                status: Status::Pass,
                duration_ms: 0,
                skipped_reason: Some("earlier tier failed".into()),
            });
            continue;
        }
        let start = Instant::now();
        let diags = r.run(ctx)?;
        let status = diags
            .iter()
            .fold(Status::Pass, |acc, d| acc.worst(d.status));
        tiers.push(TierResult {
            tier: r.tier(),
            status,
            duration_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            skipped_reason: None,
        });
        diagnostics.extend(diags);
        if status.is_failing() && !all {
            stopped = true;
        }
    }
    Ok(Report::new(tiers, diagnostics))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{Diagnostic, Status, Tier};
    use std::cell::Cell;

    struct Fake {
        tier: Tier,
        out: Result<Vec<Status>, ()>,
        called: Cell<bool>,
    }
    impl Fake {
        fn new(tier: Tier, out: Result<Vec<Status>, ()>) -> Self {
            Fake {
                tier,
                out,
                called: Cell::new(false),
            }
        }
    }
    impl TierRunner<()> for Fake {
        fn tier(&self) -> Tier {
            self.tier
        }
        fn run(&self, _: &()) -> Result<Vec<Diagnostic>, ToolError> {
            self.called.set(true);
            match &self.out {
                Ok(s) => Ok(s
                    .iter()
                    .map(|s| crate::report::tests::diag(self.tier, *s))
                    .collect()),
                Err(()) => Err(ToolError {
                    tier: Some(self.tier),
                    message: "boom".into(),
                }),
            }
        }
    }

    #[test]
    fn fail_fast_skips_later_tiers() {
        let a = Fake::new(Tier::Build, Ok(vec![Status::Fail]));
        let b = Fake::new(Tier::Tests, Ok(vec![]));
        let r = run_tiers(&[&a, &b], &(), false).unwrap();
        assert!(!b.called.get());
        assert_eq!(r.tiers.len(), 2);
        assert_eq!(r.tiers[0].status, Status::Fail);
        assert_eq!(
            r.tiers[1].skipped_reason.as_deref(),
            Some("earlier tier failed")
        );
        assert_eq!(r.exit_code(), 1);
    }

    #[test]
    fn all_flag_runs_every_tier() {
        let a = Fake::new(Tier::Build, Ok(vec![Status::Fail]));
        let b = Fake::new(Tier::Tests, Ok(vec![]));
        let r = run_tiers(&[&a, &b], &(), true).unwrap();
        assert!(b.called.get());
        assert_eq!(r.tiers[1].status, Status::Pass);
        assert_eq!(r.tiers[1].skipped_reason, None);
    }

    #[test]
    fn unknown_does_not_stop_run() {
        let a = Fake::new(Tier::Contracts, Ok(vec![Status::Unknown]));
        let b = Fake::new(Tier::Tests, Ok(vec![Status::Fail]));
        let r = run_tiers(&[&a, &b], &(), false).unwrap();
        assert!(b.called.get());
        assert_eq!(r.exit_code(), 1);
    }

    #[test]
    fn tool_error_propagates() {
        let a = Fake::new(Tier::Build, Err(()));
        let e = run_tiers(&[&a], &(), false).unwrap_err();
        assert_eq!(e.tier, Some(Tier::Build));
    }
}

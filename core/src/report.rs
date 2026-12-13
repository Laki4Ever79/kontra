//! Diagnostic and report schema, `kontra.report/v0`.
use crate::ir::Span;
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "kontra.report/v0";

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Contracts,
    Build,
    Effects,
    Tests,
    Deep,
    Emulation,
}

impl Tier {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Contracts => "contracts",
            Tier::Build => "build",
            Tier::Effects => "effects",
            Tier::Tests => "tests",
            Tier::Deep => "deep",
            Tier::Emulation => "emulation",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    Unknown,
    NeedsReview,
}

impl Status {
    fn rank(self) -> u8 {
        match self {
            Status::Pass => 0,
            Status::Unknown => 1,
            Status::Fail | Status::NeedsReview => 2,
        }
    }

    /// The worse of two statuses: fail and needs_review beat unknown, which beats pass.
    #[must_use]
    pub fn worst(self, other: Status) -> Status {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }

    #[must_use]
    pub fn is_failing(self) -> bool {
        self.rank() == 2
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Unknown => "UNKNOWN",
            Status::NeedsReview => "NEEDS_REVIEW",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub tier: Tier,
    pub status: Status,
    pub contract_id: Option<String>,
    pub function: Option<String>,
    pub span: Option<Span>,
    pub kind: String,
    pub message: String,
    pub counterexample: Option<serde_json::Value>,
    pub trace: Option<Vec<serde_json::Value>>,
    pub hint: String,
    pub next_step: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TierResult {
    pub tier: Tier,
    pub status: Status,
    pub duration_ms: u64,
    pub skipped_reason: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Report {
    pub schema: String,
    pub status: Status,
    pub tiers: Vec<TierResult>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Report {
    #[must_use]
    pub fn new(tiers: Vec<TierResult>, diagnostics: Vec<Diagnostic>) -> Report {
        let status = diagnostics
            .iter()
            .fold(Status::Pass, |acc, d| acc.worst(d.status));
        Report {
            schema: SCHEMA.to_string(),
            status,
            tiers,
            diagnostics,
        }
    }

    /// 0 pass, 1 fail or needs_review, 2 unknown. (3, tool error, never has a report.)
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self.status {
            Status::Pass => 0,
            Status::Fail | Status::NeedsReview => 1,
            Status::Unknown => 2,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn diag(tier: Tier, status: Status) -> Diagnostic {
        Diagnostic {
            tier,
            status,
            contract_id: None,
            function: None,
            span: None,
            kind: "k".into(),
            message: "m".into(),
            counterexample: None,
            trace: None,
            hint: "h".into(),
            next_step: None,
        }
    }

    fn report(statuses: &[Status]) -> Report {
        Report::new(
            vec![],
            statuses.iter().map(|s| diag(Tier::Tests, *s)).collect(),
        )
    }

    #[test]
    fn fail_beats_unknown() {
        let r = report(&[Status::Fail, Status::Unknown]);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(r.exit_code(), 1);
        assert_eq!(r.schema, SCHEMA);
    }

    #[test]
    fn needs_review_exits_1() {
        assert_eq!(report(&[Status::NeedsReview]).exit_code(), 1);
        assert_eq!(report(&[Status::Unknown]).exit_code(), 2);
        assert_eq!(report(&[]).exit_code(), 0);
        assert_eq!(report(&[Status::Pass]).exit_code(), 0);
    }

    #[test]
    fn status_serializes_snake_case() {
        assert_eq!(
            serde_json::to_string(&Status::NeedsReview).unwrap(),
            "\"needs_review\""
        );
        assert_eq!(
            serde_json::to_string(&Tier::Contracts).unwrap(),
            "\"contracts\""
        );
    }
}

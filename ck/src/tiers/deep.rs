//! Tier `deep` (Miri, big budgets, Kani): arrives in M4. Asking for it now is `unknown`, not `pass`.
use kontra_core::orchestrate::{TierRunner, ToolError};
use kontra_core::report::{Diagnostic, Status, Tier};

pub struct DeepTier;

impl<C> TierRunner<C> for DeepTier {
    fn tier(&self) -> Tier {
        Tier::Deep
    }
    fn run(&self, _: &C) -> Result<Vec<Diagnostic>, ToolError> {
        Ok(vec![Diagnostic {
            tier: Tier::Deep,
            status: Status::Unknown,
            contract_id: None,
            function: None,
            span: None,
            kind: "tier_not_implemented".into(),
            message: "--deep was requested but the deep tier does not exist yet".into(),
            counterexample: None,
            trace: None,
            hint: "deep tier arrives in M4".into(),
            next_step: None,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::orchestrate::TierRunner;
    use kontra_core::report::{Status, Tier};

    #[test]
    fn deep_is_unknown_in_m1() {
        let ds = TierRunner::<()>::run(&DeepTier, &()).unwrap();
        assert_eq!(TierRunner::<()>::tier(&DeepTier), Tier::Deep);
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].status, Status::Unknown);
        assert_eq!(ds[0].kind, "tier_not_implemented");
    }
}

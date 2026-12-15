//! Tier `contracts`: extraction, purity of contract calls, and the weakening guard.
use crate::lock::{guard, read_lock};
use crate::workspace::Workspace;
use kontra_core::ir::{CrateIr, Span};
use kontra_core::orchestrate::{TierRunner, ToolError};
use kontra_core::report::{Diagnostic, Status, Tier};
use kontra_extract::{check_purity, extract_crate};

pub struct ContractsTier;

/// Extract every target. Extraction failures (e.g. contract syntax errors) are diagnostics.
pub fn extract_all(ws: &Workspace) -> (Vec<CrateIr>, Vec<Diagnostic>) {
    let mut irs = Vec::new();
    let mut diags = Vec::new();
    for t in &ws.targets {
        match extract_crate(&t.dir, &ws.root) {
            Ok(ir) => irs.push(ir),
            Err(e) => diags.push(Diagnostic {
                tier: Tier::Contracts,
                status: Status::Fail,
                contract_id: None,
                function: None,
                span: Some(Span {
                    file: e
                        .file
                        .strip_prefix(&ws.root)
                        .unwrap_or(&e.file)
                        .to_string_lossy()
                        .into_owned(),
                    line: 0,
                    col: 0,
                }),
                kind: "extract_failed".into(),
                message: e.message,
                counterexample: None,
                trace: None,
                hint: "fix the contract syntax or module layout so Kontra can read the crate"
                    .into(),
                next_step: None,
            }),
        }
    }
    (irs, diags)
}

impl TierRunner<Workspace> for ContractsTier {
    fn tier(&self) -> Tier {
        Tier::Contracts
    }
    fn run(&self, ws: &Workspace) -> Result<Vec<Diagnostic>, ToolError> {
        if ws.targets.is_empty() {
            return Ok(vec![Diagnostic {
                tier: Tier::Contracts,
                status: kontra_core::report::Status::Unknown,
                contract_id: None,
                function: None,
                span: None,
                kind: "no_targets".into(),
                message: "no packages under targets/: nothing was checked".into(),
                counterexample: None,
                trace: None,
                hint: "add a target crate under targets/ and to the workspace members".into(),
                next_step: None,
            }]);
        }
        let (irs, mut diags) = extract_all(ws);
        if !diags.is_empty() {
            return Ok(diags);
        }
        for ir in &irs {
            diags.extend(check_purity(ir));
        }
        let lock = read_lock(&ws.lock_path()).map_err(|e| ToolError {
            tier: Some(Tier::Contracts),
            message: e.0,
        })?;
        diags.extend(guard(lock.as_ref(), &irs));
        Ok(diags)
    }
}

#[cfg(test)]
mod no_targets_tests {
    use super::*;
    use kontra_core::orchestrate::TierRunner;
    use kontra_core::report::Status;

    #[test]
    fn no_targets_is_unknown() {
        let ws = Workspace {
            root: std::env::temp_dir(),
            targets: vec![],
            config: crate::workspace::Config::default(),
        };
        let ds = ContractsTier.run(&ws).unwrap();
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].status, Status::Unknown);
        assert_eq!(ds[0].kind, "no_targets");
    }
}

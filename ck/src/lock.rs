//! `kontra.lock`: the human-approved contract baseline, and the syntactic weakening guard.
use kontra_core::ir::{ClauseKind, ContractId, CrateIr, Span};
use kontra_core::report::{Diagnostic, Status, Tier};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const LOCK_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LockedClause {
    pub kind: ClauseKind,
    pub expr: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Lock {
    pub version: u32,
    pub clauses: BTreeMap<ContractId, LockedClause>,
    /// `#[pure]` functions: unchecked until M3, so each is a trust assumption.
    pub pure: BTreeSet<String>,
    /// Trust annotations (filled from M3).
    pub trust: BTreeSet<String>,
    /// Approved invariant check points (method -> mode). `None` in locks written before they existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inv_checks: Option<BTreeMap<String, String>>,
}

#[derive(Debug)]
pub struct LockError(pub String);

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn all_clauses(irs: &[CrateIr]) -> impl Iterator<Item = &kontra_core::ir::Clause> {
    irs.iter().flat_map(|ir| {
        ir.functions
            .iter()
            .flat_map(|f| f.clauses.iter())
            .chain(ir.types.iter().flat_map(|t| t.invariants.iter()))
    })
}

#[must_use]
pub fn lock_from_ir(irs: &[CrateIr]) -> Lock {
    Lock {
        version: LOCK_VERSION,
        clauses: all_clauses(irs)
            .map(|c| {
                (
                    c.id.clone(),
                    LockedClause {
                        kind: c.kind,
                        expr: c.expr.to_string(),
                    },
                )
            })
            .collect(),
        pure: irs
            .iter()
            .flat_map(|ir| {
                ir.functions
                    .iter()
                    .filter(|f| f.is_pure)
                    .map(|f| f.path.clone())
            })
            .collect(),
        trust: BTreeSet::new(),
        inv_checks: Some(
            irs.iter()
                .flat_map(|ir| ir.inv_checks.iter().map(|(k, v)| (k.clone(), v.clone())))
                .collect(),
        ),
    }
}

/// `Ok(None)` only when the file does not exist. Anything unparsable is an error, never "empty".
///
/// # Errors
/// I/O errors other than not-found, invalid JSON, or an unsupported version.
pub fn read_lock(path: &Path) -> Result<Option<Lock>, LockError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(LockError(format!("{}: {e}", path.display()))),
    };
    let lock: Lock = serde_json::from_str(&text)
        .map_err(|e| LockError(format!("{} is not a valid lock file: {e}", path.display())))?;
    if lock.version != LOCK_VERSION {
        return Err(LockError(format!(
            "{}: unsupported lock version {}",
            path.display(),
            lock.version
        )));
    }
    Ok(Some(lock))
}

/// # Errors
/// I/O errors.
pub fn write_lock(path: &Path, lock: &Lock) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(lock).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::write(path, text)
}

fn review(kind: &str, id: Option<&str>, span: Option<Span>, message: String) -> Diagnostic {
    Diagnostic {
        tier: Tier::Contracts,
        status: Status::NeedsReview,
        contract_id: id.map(str::to_string),
        function: id.map(|i| i.split_once('#').map_or(i, |(f, _)| f).to_string()),
        span,
        kind: kind.into(),
        message,
        counterexample: None,
        trace: None,
        hint: "a human must review and run `ck approve`".into(),
        next_step: None,
    }
}

/// Contract ids that occur more than once. The lock is keyed by id, so a duplicate would hide a clause.
#[must_use]
pub fn duplicate_ids(irs: &[CrateIr]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut dup = BTreeSet::new();
    for c in all_clauses(irs) {
        if !seen.insert(c.id.as_str()) {
            dup.insert(c.id.clone());
        }
    }
    dup.into_iter().collect()
}

/// Compare the current contracts with the approved baseline. Weakening (removed/changed
/// clause, added precondition, added trust) needs review; added ensures/invariants do not.
#[must_use]
pub fn guard(lock: Option<&Lock>, irs: &[CrateIr]) -> Vec<Diagnostic> {
    let Some(lock) = lock else {
        let current = lock_from_ir(irs);
        if current.clauses.is_empty() && current.pure.is_empty() {
            return vec![];
        }
        return vec![review(
            "no_baseline",
            None,
            None,
            "no kontra.lock: no approved contract baseline yet".into(),
        )];
    };
    let mut out: Vec<Diagnostic> = duplicate_ids(irs)
        .into_iter()
        .map(|id| {
            let mut d = review(
                "duplicate_contract_id",
                Some(&id),
                all_clauses(irs)
                    .find(|c| c.id == id)
                    .map(|c| c.span.clone()),
                format!("two clauses share the id {id}; give each a unique `id = \"...\"`"),
            );
            d.status = Status::Fail;
            d.hint = "contract ids must be unique".into();
            d
        })
        .collect();
    let now: BTreeMap<&str, &kontra_core::ir::Clause> =
        all_clauses(irs).map(|c| (c.id.as_str(), c)).collect();
    for (id, locked) in &lock.clauses {
        match now.get(id.as_str()) {
            None => out.push(review(
                "contract_removed",
                Some(id),
                None,
                format!("removed: {}", locked.expr),
            )),
            Some(c) => {
                let expr = c.expr.to_string();
                if expr != locked.expr || c.kind != locked.kind {
                    out.push(review(
                        "contract_changed",
                        Some(id),
                        Some(c.span.clone()),
                        if c.kind == locked.kind {
                            format!("{:?} -> {:?}", locked.expr, expr)
                        } else {
                            format!(
                                "{:?} {:?} -> {:?} {:?}",
                                locked.kind, locked.expr, c.kind, expr
                            )
                        },
                    ));
                }
            }
        }
    }
    for (id, c) in &now {
        if c.kind == ClauseKind::Requires && !lock.clauses.contains_key(*id) {
            out.push(review(
                "precondition_added",
                Some(id),
                Some(c.span.clone()),
                format!("new precondition: {}", c.expr),
            ));
        }
    }
    let checks_now: BTreeMap<&str, &str> = irs
        .iter()
        .flat_map(|ir| ir.inv_checks.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .collect();
    match &lock.inv_checks {
        None if !checks_now.is_empty() => out.push(review(
            "no_baseline",
            None,
            None,
            "kontra.lock has no approved invariant check points yet".into(),
        )),
        None => {}
        Some(locked) => {
            for (f, mode) in locked {
                let (kind, message) = match checks_now.get(f.as_str()) {
                    None => (
                        "invariant_check_removed",
                        format!("{f}: invariants no longer checked ({mode})"),
                    ),
                    Some(m) if *m != mode => (
                        "invariant_check_changed",
                        format!("{f}: invariant check {mode} -> {m}"),
                    ),
                    Some(_) => continue,
                };
                let mut d = review(kind, None, None, message);
                d.function = Some(f.clone());
                out.push(d);
            }
        }
    }
    for ir in irs {
        for f in ir
            .functions
            .iter()
            .filter(|f| f.is_pure && !lock.pure.contains(&f.path))
        {
            let mut d = review(
                "trust_added",
                None,
                Some(f.span.clone()),
                format!("new #[pure] (unchecked until M3): {}", f.path),
            );
            d.function = Some(f.path.clone());
            out.push(d);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::ir::{Clause, ClauseKind, CrateIr, Expr, FnIr, Span};
    use kontra_core::report::{Status, Tier};

    fn span() -> Span {
        Span {
            file: "t/src/lib.rs".into(),
            line: 1,
            col: 1,
        }
    }
    fn clause(id: &str, kind: ClauseKind, var: &str) -> Clause {
        Clause {
            id: id.into(),
            kind,
            expr: Expr::Var(var.into()),
            span: span(),
            source: None,
        }
    }
    fn ir(clauses: Vec<Clause>, pure: &[&str]) -> CrateIr {
        let mut functions = vec![FnIr {
            path: "t::f".into(),
            span: span(),
            params: vec![],
            ret_ty: None,
            clauses,
            callees: vec![],
            is_pure: false,
        }];
        for p in pure {
            functions.push(FnIr {
                path: (*p).into(),
                span: span(),
                params: vec![],
                ret_ty: None,
                clauses: vec![],
                callees: vec![],
                is_pure: true,
            });
        }
        CrateIr {
            inv_checks: Default::default(),
            crate_name: "t".into(),
            functions,
            types: vec![],
        }
    }
    fn base() -> CrateIr {
        ir(
            vec![
                clause("t::f#requires.0", ClauseKind::Requires, "a"),
                clause("t::f#ensures.0", ClauseKind::Ensures, "b"),
            ],
            &["t::g"],
        )
    }
    fn kinds(lock: Option<&Lock>, now: &CrateIr) -> Vec<String> {
        let ds = guard(lock, std::slice::from_ref(now));
        assert!(
            ds.iter()
                .all(|d| d.status == Status::NeedsReview && d.tier == Tier::Contracts)
        );
        ds.into_iter().map(|d| d.kind).collect()
    }

    #[test]
    fn identical_is_clean() {
        let l = lock_from_ir(&[base()]);
        assert!(kinds(Some(&l), &base()).is_empty());
        assert_eq!(l.version, 1);
        assert!(l.pure.contains("t::g"));
    }

    #[test]
    fn removed_clause_needs_review() {
        let l = lock_from_ir(&[base()]);
        let now = ir(
            vec![clause("t::f#requires.0", ClauseKind::Requires, "a")],
            &["t::g"],
        );
        assert_eq!(kinds(Some(&l), &now), ["contract_removed"]);
    }

    #[test]
    fn changed_expr_needs_review() {
        let l = lock_from_ir(&[base()]);
        let now = ir(
            vec![
                clause("t::f#requires.0", ClauseKind::Requires, "a"),
                clause("t::f#ensures.0", ClauseKind::Ensures, "c"),
            ],
            &["t::g"],
        );
        let ds = guard(Some(&l), &[now]);
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].kind, "contract_changed");
        assert_eq!(ds[0].message, "\"b\" -> \"c\"");
        assert_eq!(ds[0].contract_id.as_deref(), Some("t::f#ensures.0"));
        assert_eq!(ds[0].function.as_deref(), Some("t::f"));
    }

    #[test]
    fn duplicate_ids_fail() {
        let mut now = base();
        now.functions[0]
            .clauses
            .push(clause("t::f#ensures.0", ClauseKind::Ensures, "c"));
        let l = lock_from_ir(&[base()]);
        let ds = guard(Some(&l), &[now.clone()]);
        let d = ds
            .iter()
            .find(|d| d.kind == "duplicate_contract_id")
            .expect("duplicate reported");
        assert_eq!(d.status, Status::Fail);
        assert_eq!(d.contract_id.as_deref(), Some("t::f#ensures.0"));
        assert_eq!(duplicate_ids(&[now]), ["t::f#ensures.0"]);
    }

    #[test]
    fn kind_change_needs_review() {
        let l = lock_from_ir(&[base()]);
        let now = ir(
            vec![
                clause("t::f#requires.0", ClauseKind::Requires, "a"),
                clause("t::f#ensures.0", ClauseKind::Requires, "b"),
            ],
            &["t::g"],
        );
        assert_eq!(kinds(Some(&l), &now), ["contract_changed"]);
    }

    fn with_checks(mut c: CrateIr, checks: &[(&str, &str)]) -> CrateIr {
        c.inv_checks = checks
            .iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect();
        c
    }

    #[test]
    fn lost_or_changed_invariant_check_needs_review() {
        let was = with_checks(base(), &[("t::S::a", "entry_exit"), ("t::S::b", "entry")]);
        let l = lock_from_ir(std::slice::from_ref(&was));
        assert!(kinds(Some(&l), &was).is_empty());
        let now = with_checks(base(), &[("t::S::a", "entry"), ("t::S::c", "entry")]);
        assert_eq!(
            kinds(Some(&l), &now),
            ["invariant_check_changed", "invariant_check_removed"]
        );
    }

    #[test]
    fn lock_without_check_baseline_needs_review() {
        let mut l = lock_from_ir(&[base()]);
        l.inv_checks = None;
        let now = with_checks(base(), &[("t::S::a", "entry")]);
        assert_eq!(kinds(Some(&l), &now), ["no_baseline"]);
    }

    #[test]
    fn added_requires_needs_review() {
        let l = lock_from_ir(&[base()]);
        let mut now = base();
        now.functions[0]
            .clauses
            .push(clause("t::f#requires.1", ClauseKind::Requires, "z"));
        assert_eq!(kinds(Some(&l), &now), ["precondition_added"]);
    }

    #[test]
    fn added_ensures_is_clean() {
        let l = lock_from_ir(&[base()]);
        let mut now = base();
        now.functions[0]
            .clauses
            .push(clause("t::f#ensures.1", ClauseKind::Ensures, "z"));
        assert!(kinds(Some(&l), &now).is_empty());
    }

    #[test]
    fn added_pure_needs_review() {
        let l = lock_from_ir(&[base()]);
        let now = ir(base().functions[0].clauses.clone(), &["t::g", "t::h"]);
        assert_eq!(kinds(Some(&l), &now), ["trust_added"]);
    }

    #[test]
    fn missing_lock_without_contracts_is_clean() {
        let empty = CrateIr {
            inv_checks: Default::default(),
            crate_name: "t".into(),
            functions: vec![],
            types: vec![],
        };
        assert!(guard(None, &[empty]).is_empty());
        assert!(guard(None, &[]).is_empty());
    }

    #[test]
    fn missing_lock_needs_review() {
        assert_eq!(kinds(None, &base()), ["no_baseline"]);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ck-lock-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&d);
        d
    }

    #[test]
    fn malformed_lock_is_error() {
        let p = scratch("bad");
        std::fs::write(&p, "<<<<<<< HEAD\n{}\n=======\n").unwrap();
        assert!(read_lock(&p).is_err());
        assert!(read_lock(&scratch("absent")).unwrap().is_none());
    }

    #[test]
    fn write_then_read_roundtrip() {
        let p = scratch("rt");
        let l = lock_from_ir(&[base()]);
        write_lock(&p, &l).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.ends_with('\n'));
        assert_eq!(read_lock(&p).unwrap(), Some(l));
    }
}

//! Calls inside contract expressions must be known-pure, or the check is `unknown`.
use crate::callees::{lookup, owner};
use kontra_core::ir::{Clause, CrateIr, Expr};
use kontra_core::report::{Diagnostic, Status, Tier};

/// Methods and functions contracts may always call.
pub const BUILTIN_PURE: &[&str] = &[
    "len",
    "is_empty",
    "is_ok",
    "is_err",
    "is_some",
    "is_none",
    "min",
    "max",
    "abs",
    "wrapping_add",
    "wrapping_sub",
    "wrapping_mul",
];

fn calls(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Call { func, args } => {
            out.push(func.rsplit("::").next().unwrap_or(func).to_string());
            args.iter().for_each(|a| calls(a, out));
        }
        Expr::MethodCall { recv, method, args } => {
            out.push(method.clone());
            calls(recv, out);
            args.iter().for_each(|a| calls(a, out));
        }
        Expr::Lit(_) | Expr::Var(_) | Expr::Ret => {}
        Expr::Field { base, .. } | Expr::Old(base) | Expr::Unary { expr: base, .. } => {
            calls(base, out)
        }
        Expr::Index { base, index }
        | Expr::Binary {
            lhs: base,
            rhs: index,
            ..
        } => {
            calls(base, out);
            calls(index, out);
        }
        Expr::Quant { lo, hi, body, .. } => {
            calls(lo, out);
            calls(hi, out);
            calls(body, out);
        }
    }
}

fn check_clause(
    ir: &CrateIr,
    owner_path: &str,
    function: &str,
    c: &Clause,
    out: &mut Vec<Diagnostic>,
) {
    let mut names = Vec::new();
    calls(&c.expr, &mut names);
    names.dedup();
    for n in names {
        // Constructors and enum variants (`Some`, `Ok`, `Full`) have no side effects.
        let constructor = n.starts_with(|c: char| c.is_ascii_uppercase());
        if constructor
            || BUILTIN_PURE.contains(&n.as_str())
            || lookup(ir, owner_path, &n).is_some_and(|f| f.is_pure)
        {
            continue;
        }
        out.push(Diagnostic {
            tier: Tier::Contracts,
            status: Status::Unknown,
            contract_id: Some(c.id.clone()),
            function: Some(function.to_string()),
            span: Some(c.span.clone()),
            kind: "unverified_call_in_contract".into(),
            message: format!("`{n}` is not known to be pure"),
            counterexample: None,
            trace: None,
            hint: "mark the callee #[kontra::pure] (purity is checked from M3) or use a builtin"
                .into(),
            next_step: None,
        });
    }
}

/// One `unknown` diagnostic per contract call that is neither builtin nor `#[pure]`.
#[must_use]
pub fn check_purity(ir: &CrateIr) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for f in &ir.functions {
        for c in &f.clauses {
            check_clause(ir, owner(&f.path), &f.path, c, &mut out);
        }
    }
    for t in &ir.types {
        for c in &t.invariants {
            check_clause(ir, &t.path, &t.path, c, &mut out);
        }
    }
    out
}

//! Contract IR: the single source of truth that front ends produce and back ends consume.
use serde::{Deserialize, Serialize};

/// A source location. 1-based line and column; `file` is relative to the workspace root.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

/// Stable contract id: `{fn path}#{kind}.{n}` or `{type path}#invariant.{n}`, or an override.
pub type ContractId = String;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ClauseKind {
    Requires,
    Ensures,
    Invariant,
}

impl ClauseKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ClauseKind::Requires => "requires",
            ClauseKind::Ensures => "ensures",
            ClauseKind::Invariant => "invariant",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Clause {
    pub id: ContractId,
    pub kind: ClauseKind,
    pub expr: Expr,
    pub span: Span,
    pub source: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Callee {
    pub name: String,
    pub resolved: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FnIr {
    pub path: String,
    pub span: Span,
    pub params: Vec<Param>,
    pub ret_ty: Option<String>,
    pub clauses: Vec<Clause>,
    pub callees: Vec<Callee>,
    pub is_pure: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TypeIr {
    pub path: String,
    pub span: Span,
    pub invariants: Vec<Clause>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CrateIr {
    pub crate_name: String,
    pub functions: Vec<FnIr>,
    pub types: Vec<TypeIr>,
    /// Methods of `#[checked]` impls whose type invariants are checked, with the mode
    /// (`entry`, `entry_exit`, `ret`). Losing one weakens the contract.
    #[serde(default)]
    pub inv_checks: std::collections::BTreeMap<String, String>,
}

/// A pure, side-effect-free contract expression.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Expr {
    Lit(Lit),
    /// A name or `::`-joined path: `self`, `x`, `CAP`, `Self::MAX`.
    Var(String),
    Ret,
    Field {
        base: Box<Expr>,
        name: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    MethodCall {
        recv: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    Call {
        func: String,
        args: Vec<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Old(Box<Expr>),
    /// `forall(var in lo..hi, body)`: half-open range.
    Quant {
        q: Quantifier,
        var: String,
        lo: Box<Expr>,
        hi: Box<Expr>,
        body: Box<Expr>,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Lit {
    Int { value: u128, suffix: Option<String> },
    Bool(bool),
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Implies,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Quantifier {
    Forall,
    Exists,
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn m(recv: Expr, method: &str) -> Expr {
        Expr::MethodCall {
            recv: Box::new(recv),
            method: method.into(),
            args: vec![],
        }
    }
    pub(crate) fn v(name: &str) -> Expr {
        Expr::Var(name.into())
    }

    #[test]
    fn expr_roundtrips_json() {
        let e = Expr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(m(v("self"), "len")),
            rhs: Box::new(Expr::Binary {
                op: BinOp::Add,
                lhs: Box::new(Expr::Old(Box::new(m(v("self"), "len")))),
                rhs: Box::new(Expr::Lit(Lit::Int {
                    value: 1,
                    suffix: None,
                })),
            }),
        };
        let s = serde_json::to_string(&e).unwrap();
        let back: Expr = serde_json::from_str(&s).unwrap();
        assert_eq!(back, e);
    }
}

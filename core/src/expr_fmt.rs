//! Canonical text of an expression. This is the string `kontra.lock` stores, so it must be stable.
use crate::ir::{BinOp, Expr, Lit, Quantifier, UnOp};
use std::fmt::{self, Display, Formatter};

impl BinOp {
    /// Binding power, higher binds tighter.
    #[must_use]
    pub fn precedence(self) -> u8 {
        match self {
            BinOp::Implies => 1,
            BinOp::Or => 2,
            BinOp::And => 3,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 4,
            BinOp::BitOr => 5,
            BinOp::BitXor => 6,
            BinOp::BitAnd => 7,
            BinOp::Shl | BinOp::Shr => 8,
            BinOp::Add | BinOp::Sub => 9,
            BinOp::Mul | BinOp::Div | BinOp::Rem => 10,
        }
    }

    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
            BinOp::Implies => "->",
        }
    }

    #[must_use]
    pub fn is_right_assoc(self) -> bool {
        self == BinOp::Implies
    }
}

const UNARY_PREC: u8 = 11;
const POSTFIX_PREC: u8 = 12;

fn prec(e: &Expr) -> u8 {
    match e {
        Expr::Binary { op, .. } => op.precedence(),
        Expr::Unary { .. } => UNARY_PREC,
        _ => POSTFIX_PREC,
    }
}

fn write_child(f: &mut Formatter<'_>, e: &Expr, needs_parens: bool) -> fmt::Result {
    if needs_parens {
        write!(f, "({e})")
    } else {
        write!(f, "{e}")
    }
}

fn write_args(f: &mut Formatter<'_>, args: &[Expr]) -> fmt::Result {
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{a}")?;
    }
    Ok(())
}

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Lit(Lit::Int { value, suffix }) => {
                write!(f, "{value}{}", suffix.as_deref().unwrap_or(""))
            }
            Expr::Lit(Lit::Bool(b)) => write!(f, "{b}"),
            Expr::Var(name) => f.write_str(name),
            Expr::Ret => f.write_str("ret"),
            Expr::Field { base, name } => {
                write_child(f, base, prec(base) < POSTFIX_PREC)?;
                write!(f, ".{name}")
            }
            Expr::Index { base, index } => {
                write_child(f, base, prec(base) < POSTFIX_PREC)?;
                write!(f, "[{index}]")
            }
            Expr::MethodCall { recv, method, args } => {
                write_child(f, recv, prec(recv) < POSTFIX_PREC)?;
                write!(f, ".{method}(")?;
                write_args(f, args)?;
                f.write_str(")")
            }
            Expr::Call { func, args } => {
                write!(f, "{func}(")?;
                write_args(f, args)?;
                f.write_str(")")
            }
            Expr::Unary { op, expr } => {
                f.write_str(match op {
                    UnOp::Not => "!",
                    UnOp::Neg => "-",
                })?;
                write_child(f, expr, prec(expr) < UNARY_PREC)
            }
            Expr::Binary { op, lhs, rhs } => {
                let p = op.precedence();
                let comparison = p == BinOp::Eq.precedence();
                let (lp, rp) = (prec(lhs), prec(rhs));
                // Left child: parenthesize if looser, or equal and (right-assoc or non-assoc comparison).
                let l_paren = lp < p || (lp == p && (op.is_right_assoc() || comparison));
                // Right child: parenthesize if looser, or equal and left-assoc.
                let r_paren = rp < p || (rp == p && !op.is_right_assoc());
                write_child(f, lhs, l_paren)?;
                write!(f, " {} ", op.symbol())?;
                write_child(f, rhs, r_paren)
            }
            Expr::Old(e) => write!(f, "old({e})"),
            Expr::Quant {
                q,
                var,
                lo,
                hi,
                body,
            } => {
                let name = match q {
                    Quantifier::Forall => "forall",
                    Quantifier::Exists => "exists",
                };
                write!(f, "{name}({var} in {lo}..{hi}, {body})")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ir::*;

    fn v(n: &str) -> Expr {
        Expr::Var(n.into())
    }
    fn b(op: BinOp, l: Expr, r: Expr) -> Expr {
        Expr::Binary {
            op,
            lhs: Box::new(l),
            rhs: Box::new(r),
        }
    }
    fn m(recv: Expr, method: &str) -> Expr {
        Expr::MethodCall {
            recv: Box::new(recv),
            method: method.into(),
            args: vec![],
        }
    }
    fn int(n: u128) -> Expr {
        Expr::Lit(Lit::Int {
            value: n,
            suffix: None,
        })
    }

    #[test]
    fn display_minimal_parens() {
        assert_eq!(
            b(BinOp::Mul, b(BinOp::Add, v("a"), v("b")), v("c")).to_string(),
            "(a + b) * c"
        );
        assert_eq!(
            b(BinOp::Add, v("a"), b(BinOp::Mul, v("b"), v("c"))).to_string(),
            "a + b * c"
        );
        assert_eq!(
            b(BinOp::Sub, v("a"), b(BinOp::Sub, v("b"), v("c"))).to_string(),
            "a - (b - c)"
        );
        assert_eq!(
            b(BinOp::Sub, b(BinOp::Sub, v("a"), v("b")), v("c")).to_string(),
            "a - b - c"
        );
        assert_eq!(
            Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(b(BinOp::And, v("a"), v("b")))
            }
            .to_string(),
            "!(a && b)"
        );
        assert_eq!(
            b(BinOp::Lt, b(BinOp::Add, v("a"), int(1)), v("b")).to_string(),
            "a + 1 < b"
        );
    }

    #[test]
    fn implies_is_right_assoc() {
        assert_eq!(
            b(BinOp::Implies, v("a"), b(BinOp::Implies, v("b"), v("c"))).to_string(),
            "a -> b -> c"
        );
        assert_eq!(
            b(BinOp::Implies, b(BinOp::Implies, v("a"), v("b")), v("c")).to_string(),
            "(a -> b) -> c"
        );
    }

    #[test]
    fn display_old_ret_forall() {
        assert_eq!(
            Expr::Old(Box::new(m(v("self"), "len"))).to_string(),
            "old(self.len())"
        );
        assert_eq!(m(Expr::Ret, "is_ok").to_string(), "ret.is_ok()");
        let body = b(
            BinOp::Lt,
            Expr::Index {
                base: Box::new(v("a")),
                index: Box::new(v("i")),
            },
            int(10),
        );
        let q = Expr::Quant {
            q: Quantifier::Forall,
            var: "i".into(),
            lo: Box::new(int(0)),
            hi: Box::new(v("n")),
            body: Box::new(body),
        };
        assert_eq!(q.to_string(), "forall(i in 0..n, a[i] < 10)");
        assert_eq!(
            Expr::Lit(Lit::Int {
                value: 5,
                suffix: Some("u8".into())
            })
            .to_string(),
            "5u8"
        );
        let call = Expr::Call {
            func: "min".into(),
            args: vec![
                v("a"),
                Expr::Field {
                    base: Box::new(v("self")),
                    name: "len".into(),
                },
            ],
        };
        assert_eq!(call.to_string(), "min(a, self.len)");
    }
}

//! Lower IR expressions back to Rust tokens. Used by the proc macros at expansion time.
use kontra_core::ir::{BinOp, Expr, Lit, Quantifier, UnOp};
use proc_macro2::{Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};
use quote::{ToTokens, quote_spanned};

pub struct LowerCtx {
    /// `old(e)` arguments and the variable each was snapshotted into at function entry.
    pub old_bindings: Vec<(Expr, Ident)>,
    pub ret_ident: Ident,
    pub span: Span,
}

/// Distinct `old(...)` arguments in source order, compared by canonical text.
#[must_use]
pub fn collect_olds(e: &Expr) -> Vec<Expr> {
    fn walk(e: &Expr, out: &mut Vec<Expr>) {
        match e {
            Expr::Old(inner) => {
                if !out.iter().any(|o| o.to_string() == inner.to_string()) {
                    out.push((**inner).clone());
                }
            }
            Expr::Lit(_) | Expr::Var(_) | Expr::Ret => {}
            Expr::Field { base, .. } => walk(base, out),
            Expr::Index { base, index } => {
                walk(base, out);
                walk(index, out);
            }
            Expr::MethodCall { recv, args, .. } => {
                walk(recv, out);
                args.iter().for_each(|a| walk(a, out));
            }
            Expr::Call { args, .. } => args.iter().for_each(|a| walk(a, out)),
            Expr::Unary { expr, .. } => walk(expr, out),
            Expr::Binary { lhs, rhs, .. } => {
                walk(lhs, out);
                walk(rhs, out);
            }
            Expr::Quant { lo, hi, body, .. } => {
                walk(lo, out);
                walk(hi, out);
                walk(body, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(e, &mut out);
    out
}

fn path(p: &str, span: Span) -> TokenStream {
    let mut ts = TokenStream::new();
    for (i, seg) in p.split("::").enumerate() {
        if i > 0 {
            let mut c1 = Punct::new(':', Spacing::Joint);
            c1.set_span(span);
            let mut c2 = Punct::new(':', Spacing::Alone);
            c2.set_span(span);
            ts.extend([TokenTree::Punct(c1), TokenTree::Punct(c2)]);
        }
        ts.extend([TokenTree::Ident(Ident::new(seg, span))]);
    }
    ts
}

fn op_tokens(op: BinOp, span: Span) -> TokenStream {
    let sym = op.symbol();
    let chars: Vec<char> = sym.chars().collect();
    let mut ts = TokenStream::new();
    for (i, c) in chars.iter().enumerate() {
        let mut p = Punct::new(
            *c,
            if i + 1 < chars.len() {
                Spacing::Joint
            } else {
                Spacing::Alone
            },
        );
        p.set_span(span);
        ts.extend([TokenTree::Punct(p)]);
    }
    ts
}

/// Lower one expression to a fully parenthesized Rust expression. All tokens carry `cx.span`.
#[must_use]
pub fn lower(e: &Expr, cx: &LowerCtx) -> TokenStream {
    let s = cx.span;
    let args = |a: &[Expr]| {
        let items: Vec<TokenStream> = a.iter().map(|x| lower(x, cx)).collect();
        quote_spanned!(s=> #(#items),*)
    };
    match e {
        Expr::Lit(Lit::Bool(b)) => {
            let id = Ident::new(if *b { "true" } else { "false" }, s);
            id.to_token_stream()
        }
        Expr::Lit(Lit::Int { value, suffix }) => {
            let mut lit: Literal = format!("{value}{}", suffix.as_deref().unwrap_or(""))
                .parse()
                .unwrap_or_else(|_| Literal::u128_unsuffixed(*value));
            lit.set_span(s);
            TokenTree::Literal(lit).into()
        }
        Expr::Var(p) => path(p, s),
        Expr::Ret => cx.ret_ident.to_token_stream(),
        Expr::Field { base, name } => {
            let b = lower(base, cx);
            let field: TokenStream = if name.chars().all(|c| c.is_ascii_digit()) {
                let mut l = Literal::usize_unsuffixed(name.parse().unwrap_or(0));
                l.set_span(s);
                TokenTree::Literal(l).into()
            } else {
                Ident::new(name, s).to_token_stream()
            };
            quote_spanned!(s=> (#b).#field)
        }
        Expr::Index { base, index } => {
            let (b, i) = (lower(base, cx), lower(index, cx));
            quote_spanned!(s=> (#b)[#i])
        }
        Expr::MethodCall {
            recv,
            method,
            args: a,
        } => {
            let r = lower(recv, cx);
            let m = Ident::new(method, s);
            let a = args(a);
            quote_spanned!(s=> (#r).#m(#a))
        }
        Expr::Call { func, args: a } => {
            let f = path(func, s);
            let a = args(a);
            quote_spanned!(s=> #f(#a))
        }
        Expr::Unary { op, expr } => {
            let x = lower(expr, cx);
            match op {
                UnOp::Not => quote_spanned!(s=> !(#x)),
                UnOp::Neg => quote_spanned!(s=> -(#x)),
            }
        }
        Expr::Binary {
            op: BinOp::Implies,
            lhs,
            rhs,
        } => {
            let (l, r) = (lower(lhs, cx), lower(rhs, cx));
            quote_spanned!(s=> (!(#l) || (#r)))
        }
        Expr::Binary { op, lhs, rhs } => {
            let (l, r) = (lower(lhs, cx), lower(rhs, cx));
            let o = op_tokens(*op, s);
            quote_spanned!(s=> ((#l) #o (#r)))
        }
        Expr::Old(inner) => {
            let key = inner.to_string();
            match cx.old_bindings.iter().find(|(o, _)| o.to_string() == key) {
                Some((_, id)) => id.to_token_stream(),
                None => {
                    let msg = format!("kontra: no snapshot for old({key})");
                    quote_spanned!(s=> ::core::compile_error!(#msg))
                }
            }
        }
        Expr::Quant {
            q,
            var,
            lo,
            hi,
            body,
        } => {
            let (l, h, b) = (lower(lo, cx), lower(hi, cx), lower(body, cx));
            let v = Ident::new(var, s);
            match q {
                Quantifier::Forall => quote_spanned!(s=> ((#l)..(#h)).all(|#v| #b)),
                Quantifier::Exists => quote_spanned!(s=> ((#l)..(#h)).any(|#v| #b)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_expr;
    use proc_macro2::{Ident, Span, TokenStream};
    use quote::{ToTokens, quote};

    fn cx(olds: &[(TokenStream, &str)]) -> LowerCtx {
        LowerCtx {
            old_bindings: olds
                .iter()
                .map(|(ts, id)| {
                    (
                        parse_expr(ts.clone()).unwrap(),
                        Ident::new(id, Span::call_site()),
                    )
                })
                .collect(),
            ret_ident: Ident::new("ret", Span::call_site()),
            span: Span::call_site(),
        }
    }

    fn norm(s: &str) -> String {
        syn::parse_str::<syn::Expr>(s)
            .unwrap()
            .to_token_stream()
            .to_string()
    }

    fn low(ts: TokenStream, olds: &[(TokenStream, &str)]) -> String {
        let out = lower(&parse_expr(ts).unwrap(), &cx(olds));
        syn::parse2::<syn::Expr>(out)
            .expect("lowered output is a Rust expression")
            .to_token_stream()
            .to_string()
    }

    #[test]
    fn lowers_implies() {
        assert_eq!(low(quote!(a -> b), &[]), norm("(!(a) || (b))"));
    }

    #[test]
    fn lowers_old_to_binding() {
        assert_eq!(
            low(
                quote!(old(self.len())),
                &[(quote!(self.len()), "__kontra_old_0")]
            ),
            norm("__kontra_old_0")
        );
    }

    #[test]
    fn lowers_forall() {
        assert_eq!(
            low(quote!(forall(i in 0..n, a[i] < 10)), &[]),
            norm("((0)..(n)).all(|i| (((a)[i]) < (10)))")
        );
    }

    #[test]
    fn lowers_ret_and_literal_suffix() {
        let s = low(quote!(ret == 5u8), &[]);
        assert!(s.contains("ret") && s.contains("5u8"), "{s}");
    }

    #[test]
    fn collect_olds_dedups() {
        let e = parse_expr(quote!(old(a) + old(a) + old(b.len()))).unwrap();
        let got: Vec<String> = collect_olds(&e).iter().map(ToString::to_string).collect();
        assert_eq!(got, vec!["a", "b.len()"]);
    }

    #[test]
    fn lowered_is_valid_rust() {
        let inputs: Vec<TokenStream> = vec![
            quote!(a + b * c),
            quote!((a + b) * c),
            quote!(a - (b - c)),
            quote!(!(a && b)),
            quote!(a < b && c >= d),
            quote!(x & 0xFF == 0),
            quote!(-x + 1u8),
            quote!(self.buf[i % CAP].0),
            quote!(a -> b && c),
            quote!(Self::MAX - min(a, b)),
            quote!(exists(j in 1..n, a[j] == 0)),
            quote!(ret.is_ok() -> self.len() == old(self.len()) + 1),
        ];
        for ts in inputs {
            let e = parse_expr(ts.clone()).unwrap();
            let olds: Vec<(Expr, Ident)> = collect_olds(&e)
                .into_iter()
                .enumerate()
                .map(|(i, o)| {
                    (
                        o,
                        Ident::new(&format!("__kontra_old_{i}"), Span::call_site()),
                    )
                })
                .collect();
            let c = LowerCtx {
                old_bindings: olds,
                ret_ident: Ident::new("ret", Span::call_site()),
                span: Span::call_site(),
            };
            assert!(syn::parse2::<syn::Expr>(lower(&e, &c)).is_ok(), "{ts}");
        }
    }
}

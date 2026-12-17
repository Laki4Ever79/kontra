//! Pratt parser for the contract expression language over proc-macro2 token trees.
//! Rust's own expression grammar can't be reused: `->` (implies) is not a Rust operator.
use kontra_core::ir::{BinOp, ClauseKind, Expr, Lit, Quantifier, UnOp};
use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};

#[derive(Debug, Clone)]
pub struct SpecError {
    pub span: Span,
    pub message: String,
}

impl SpecError {
    fn new(span: Span, message: impl Into<String>) -> SpecError {
        SpecError {
            span,
            message: message.into(),
        }
    }
}

/// One clause as written in an attribute, before ids are assigned.
#[derive(Debug, Clone)]
pub struct RawClause {
    pub kind: ClauseKind,
    pub expr: Expr,
    /// Span of the first token of the clause expression.
    pub expr_span: Span,
    pub id: Option<String>,
    pub source: Option<String>,
}

/// Everything inside `#[contract(...)]`, including the hidden arguments `#[checked]` injects.
#[derive(Debug, Clone, Default)]
pub struct ContractArgs {
    pub clauses: Vec<RawClause>,
    pub self_ty: Option<String>,
    pub inv: Option<String>,
}

#[derive(Debug, Clone)]
enum Tok {
    Ident(String, Span),
    Lit(proc_macro2::Literal),
    Punct(String, Span),
    Group(Delimiter, TokenStream, Span),
}

impl Tok {
    fn span(&self) -> Span {
        match self {
            Tok::Ident(_, s) | Tok::Punct(_, s) | Tok::Group(_, _, s) => *s,
            Tok::Lit(l) => l.span(),
        }
    }
    fn is_punct(&self, p: &str) -> bool {
        matches!(self, Tok::Punct(q, _) if q == p)
    }
    fn is_ident(&self, i: &str) -> bool {
        matches!(self, Tok::Ident(q, _) if q == i)
    }
}

const MULTI: &[&str] = &[
    "..=", "<<=", ">>=", "==", "!=", "<=", ">=", "&&", "||", "->", "<<", ">>", "::", "..", "+=",
    "-=", "*=", "/=", "%=", "&=", "|=", "^=", "=>",
];

fn lex(ts: TokenStream) -> Vec<Tok> {
    let trees: Vec<TokenTree> = ts.into_iter().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < trees.len() {
        match &trees[i] {
            TokenTree::Ident(id) => out.push(Tok::Ident(id.to_string(), id.span())),
            TokenTree::Literal(l) => out.push(Tok::Lit(l.clone())),
            TokenTree::Group(g) => out.push(Tok::Group(g.delimiter(), g.stream(), g.span())),
            TokenTree::Punct(p) => {
                // Greedily join Joint puncts into a known multi-char operator.
                let mut run = String::from(p.as_char());
                let mut j = i;
                while let TokenTree::Punct(pj) = &trees[j] {
                    if pj.spacing() != proc_macro2::Spacing::Joint {
                        break;
                    }
                    match trees.get(j + 1) {
                        Some(TokenTree::Punct(next)) => {
                            run.push(next.as_char());
                            j += 1;
                        }
                        _ => break,
                    }
                }
                let mut taken = 1;
                for len in (2..=run.chars().count().min(3)).rev() {
                    let cand: String = run.chars().take(len).collect();
                    if MULTI.contains(&cand.as_str()) {
                        taken = len;
                        break;
                    }
                }
                let op: String = run.chars().take(taken).collect();
                out.push(Tok::Punct(op, p.span()));
                i += taken;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn binop(s: &str) -> Option<BinOp> {
    Some(match s {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "%" => BinOp::Rem,
        "&" => BinOp::BitAnd,
        "|" => BinOp::BitOr,
        "^" => BinOp::BitXor,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        "==" => BinOp::Eq,
        "!=" => BinOp::Ne,
        "<" => BinOp::Lt,
        "<=" => BinOp::Le,
        ">" => BinOp::Gt,
        ">=" => BinOp::Ge,
        "&&" => BinOp::And,
        "||" => BinOp::Or,
        "->" => BinOp::Implies,
        _ => return None,
    })
}

fn is_comparison(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
    )
}

#[derive(Clone, Copy)]
struct Ctx {
    allow_old: bool,
    allow_ret: bool,
    in_old: bool,
}

const ALL: Ctx = Ctx {
    allow_old: true,
    allow_ret: true,
    in_old: false,
};

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    end_span: Span,
    cx: Ctx,
}

const INT_SUFFIXES: &[&str] = &[
    "u128", "usize", "u64", "u32", "u16", "u8", "i128", "isize", "i64", "i32", "i16", "i8",
];

impl Parser {
    fn new(ts: TokenStream, end_span: Span, cx: Ctx) -> Parser {
        Parser {
            toks: lex(ts),
            pos: 0,
            end_span,
            cx,
        }
    }
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn peek_at(&self, n: usize) -> Option<&Tok> {
        self.toks.get(self.pos + n)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }
    fn here(&self) -> Span {
        self.peek().map_or(self.end_span, Tok::span)
    }

    fn parse_all(mut self) -> Result<Expr, SpecError> {
        let e = self.expr(0)?;
        if let Some(t) = self.peek() {
            return Err(SpecError::new(
                t.span(),
                "unexpected token after expression",
            ));
        }
        Ok(e)
    }

    fn expr(&mut self, min_bp: u8) -> Result<Expr, SpecError> {
        let mut lhs = self.prefix()?;
        let mut lhs_is_cmp = false;
        loop {
            let Some(Tok::Punct(op, span)) = self.peek().cloned() else {
                break;
            };
            if op == "="
                || (op.len() == 2
                    && op.ends_with('=')
                    && !["==", "!=", "<=", ">="].contains(&op.as_str()))
                || op == "<<="
                || op == ">>="
            {
                return Err(SpecError::new(
                    span,
                    "assignment is not allowed in a contract",
                ));
            }
            if op == "?" {
                return Err(SpecError::new(span, "`?` is not allowed in a contract"));
            }
            let Some(bop) = binop(&op) else { break };
            let p = bop.precedence() * 2;
            let (l_bp, r_bp) = if bop.is_right_assoc() {
                (p + 1, p)
            } else {
                (p, p + 1)
            };
            if l_bp < min_bp {
                break;
            }
            if is_comparison(bop) && lhs_is_cmp {
                return Err(SpecError::new(span, "chained comparison: add parentheses"));
            }
            self.pos += 1;
            let rhs = self.expr(r_bp)?;
            lhs = Expr::Binary {
                op: bop,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            lhs_is_cmp = is_comparison(bop);
        }
        Ok(lhs)
    }

    fn prefix(&mut self) -> Result<Expr, SpecError> {
        let here = self.here();
        let Some(t) = self.next() else {
            return Err(SpecError::new(here, "expected an expression"));
        };
        let atom = match t {
            Tok::Punct(ref p, span) => match p.as_str() {
                "!" => Expr::Unary {
                    op: UnOp::Not,
                    expr: Box::new(self.expr(UNARY_BP)?),
                },
                "-" => Expr::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(self.expr(UNARY_BP)?),
                },
                "&" | "&&" => {
                    return Err(SpecError::new(
                        span,
                        "references (`&`, `&mut`) are not allowed in a contract",
                    ));
                }
                "|" | "||" => {
                    return Err(SpecError::new(
                        span,
                        "closures are not allowed in a contract",
                    ));
                }
                _ => return Err(SpecError::new(span, format!("unexpected `{p}`"))),
            },
            Tok::Lit(l) => Expr::Lit(parse_lit(&l)?),
            Tok::Group(Delimiter::Parenthesis, ts, span) => {
                let mut inner = Parser::new(ts, span, self.cx);
                let e = inner.expr(0)?;
                if let Some(t) = inner.peek() {
                    let msg = if t.is_punct(",") {
                        "tuples are not allowed in a contract"
                    } else {
                        "unexpected token"
                    };
                    return Err(SpecError::new(t.span(), msg));
                }
                e
            }
            Tok::Group(Delimiter::Brace, _, span) => {
                return Err(SpecError::new(span, "blocks are not allowed in a contract"));
            }
            Tok::Group(_, _, span) => {
                return Err(SpecError::new(
                    span,
                    "array literals are not allowed in a contract",
                ));
            }
            Tok::Ident(name, span) => self.ident(name, span)?,
        };
        self.postfix(atom)
    }

    fn ident(&mut self, name: String, span: Span) -> Result<Expr, SpecError> {
        match name.as_str() {
            "true" => return Ok(Expr::Lit(Lit::Bool(true))),
            "false" => return Ok(Expr::Lit(Lit::Bool(false))),
            "let" | "if" | "match" | "loop" | "while" | "for" | "return" | "unsafe" => {
                return Err(SpecError::new(
                    span,
                    format!("`{name}` is not allowed in a contract (no let/control flow)"),
                ));
            }
            "move" => {
                return Err(SpecError::new(
                    span,
                    "closures are not allowed in a contract",
                ));
            }
            "ret" => {
                if !self.cx.allow_ret {
                    return Err(SpecError::new(span, "`ret` is only allowed in `ensures`"));
                }
                return Ok(Expr::Ret);
            }
            _ => {}
        }
        if name == "old" && matches!(self.peek(), Some(Tok::Group(Delimiter::Parenthesis, ..))) {
            if !self.cx.allow_old {
                return Err(SpecError::new(span, "`old` is only allowed in `ensures`"));
            }
            if self.cx.in_old {
                return Err(SpecError::new(span, "`old` cannot be nested inside `old`"));
            }
            let Some(Tok::Group(_, ts, gspan)) = self.next() else {
                unreachable!()
            };
            let inner = Parser::new(
                ts,
                gspan,
                Ctx {
                    in_old: true,
                    ..self.cx
                },
            );
            return Ok(Expr::Old(Box::new(inner.parse_all()?)));
        }
        if (name == "forall" || name == "exists")
            && matches!(self.peek(), Some(Tok::Group(Delimiter::Parenthesis, ..)))
        {
            let Some(Tok::Group(_, ts, gspan)) = self.next() else {
                unreachable!()
            };
            return self.quant(
                if name == "forall" {
                    Quantifier::Forall
                } else {
                    Quantifier::Exists
                },
                ts,
                gspan,
            );
        }
        // Path: ident (:: ident)*
        let mut path = name;
        while self.peek().is_some_and(|t| t.is_punct("::")) {
            self.pos += 1;
            match self.next() {
                Some(Tok::Ident(seg, _)) => {
                    path.push_str("::");
                    path.push_str(&seg);
                }
                other => {
                    let s = other.map_or(self.end_span, |t| t.span());
                    return Err(SpecError::new(
                        s,
                        "expected a name after `::` (generic arguments are not supported)",
                    ));
                }
            }
        }
        if self.peek().is_some_and(|t| t.is_punct("!"))
            && matches!(self.peek_at(1), Some(Tok::Group(..)))
        {
            return Err(SpecError::new(
                span,
                "macro calls are not allowed in a contract",
            ));
        }
        if let Some(Tok::Group(Delimiter::Parenthesis, ts, gspan)) = self.peek().cloned() {
            self.pos += 1;
            return Ok(Expr::Call {
                func: path,
                args: self.args(ts, gspan)?,
            });
        }
        Ok(Expr::Var(path))
    }

    fn quant(&mut self, q: Quantifier, ts: TokenStream, gspan: Span) -> Result<Expr, SpecError> {
        let mut inner = Parser::new(ts, gspan, self.cx);
        let var = match inner.next() {
            Some(Tok::Ident(v, _)) => v,
            other => {
                return Err(SpecError::new(
                    other.map_or(gspan, |t| t.span()),
                    "expected `forall(i in lo..hi, body)`",
                ));
            }
        };
        if !inner.next().is_some_and(|t| t.is_ident("in")) {
            return Err(SpecError::new(
                gspan,
                "expected `in` after the bound variable",
            ));
        }
        let lo = inner.expr(0)?;
        if !inner.next().is_some_and(|t| t.is_punct("..")) {
            return Err(SpecError::new(gspan, "expected a half-open range `lo..hi`"));
        }
        let hi = inner.expr(0)?;
        if !inner.next().is_some_and(|t| t.is_punct(",")) {
            return Err(SpecError::new(
                gspan,
                "expected `,` before the quantifier body",
            ));
        }
        let body = inner.parse_all()?;
        Ok(Expr::Quant {
            q,
            var,
            lo: Box::new(lo),
            hi: Box::new(hi),
            body: Box::new(body),
        })
    }

    fn args(&self, ts: TokenStream, gspan: Span) -> Result<Vec<Expr>, SpecError> {
        let mut out = Vec::new();
        for seg in split_commas(ts) {
            if seg.is_empty() {
                continue;
            }
            out.push(Parser::new(seg.into_iter().collect(), gspan, self.cx).parse_all()?);
        }
        Ok(out)
    }

    fn postfix(&mut self, mut e: Expr) -> Result<Expr, SpecError> {
        loop {
            match self.peek().cloned() {
                Some(Tok::Punct(p, _)) if p == "." => {
                    self.pos += 1;
                    match self.next() {
                        Some(Tok::Ident(name, _)) => {
                            if let Some(Tok::Group(Delimiter::Parenthesis, ts, gspan)) =
                                self.peek().cloned()
                            {
                                self.pos += 1;
                                e = Expr::MethodCall {
                                    recv: Box::new(e),
                                    method: name,
                                    args: self.args(ts, gspan)?,
                                };
                            } else {
                                e = Expr::Field {
                                    base: Box::new(e),
                                    name,
                                };
                            }
                        }
                        Some(Tok::Lit(l)) => {
                            // `.0` or `.0.1` (lexed as one float literal).
                            let text = l.to_string();
                            if !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
                                return Err(SpecError::new(
                                    l.span(),
                                    "expected a field name after `.`",
                                ));
                            }
                            for part in text.split('.') {
                                e = Expr::Field {
                                    base: Box::new(e),
                                    name: part.to_string(),
                                };
                            }
                        }
                        other => {
                            return Err(SpecError::new(
                                other.map_or(self.end_span, |t| t.span()),
                                "expected a field or method after `.`",
                            ));
                        }
                    }
                }
                Some(Tok::Group(Delimiter::Bracket, ts, gspan)) => {
                    self.pos += 1;
                    let index = Parser::new(ts, gspan, self.cx).parse_all()?;
                    e = Expr::Index {
                        base: Box::new(e),
                        index: Box::new(index),
                    };
                }
                Some(Tok::Ident(kw, span)) if kw == "as" => {
                    return Err(SpecError::new(
                        span,
                        "`as` casts are not supported in contracts (v0)",
                    ));
                }
                _ => return Ok(e),
            }
        }
    }
}

const UNARY_BP: u8 = 22;

fn parse_lit(l: &proc_macro2::Literal) -> Result<Lit, SpecError> {
    let text = l.to_string().replace('_', "");
    // `u`/`i` are never hex or binary digits, so a plain suffix match is unambiguous.
    let (digits, suffix) = INT_SUFFIXES
        .iter()
        .find(|s| text.len() > s.len() && text.ends_with(*s))
        .map_or((text.as_str(), None), |s| {
            (&text[..text.len() - s.len()], Some((*s).to_string()))
        });
    let parsed = if let Some(hex) = digits.strip_prefix("0x") {
        u128::from_str_radix(hex, 16)
    } else if let Some(bin) = digits.strip_prefix("0b") {
        u128::from_str_radix(bin, 2)
    } else {
        digits.parse::<u128>()
    };
    parsed.map(|value| Lit::Int { value, suffix }).map_err(|_| {
        SpecError::new(
            l.span(),
            format!("unsupported literal `{l}` (integers and booleans only)"),
        )
    })
}

fn split_commas(ts: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut out = vec![Vec::new()];
    for tt in ts {
        if matches!(&tt, TokenTree::Punct(p) if p.as_char() == ',') {
            out.push(Vec::new());
        } else if let Some(last) = out.last_mut() {
            last.push(tt);
        }
    }
    out
}

/// Parse one contract expression with every construct allowed (`old`, `ret`).
///
/// # Errors
/// A `SpecError` pointing at the offending token.
pub fn parse_expr(ts: TokenStream) -> Result<Expr, SpecError> {
    Parser::new(ts, Span::call_site(), ALL).parse_all()
}

fn str_lit(tokens: &[TokenTree], key_span: Span) -> Result<String, SpecError> {
    let ts: TokenStream = tokens.iter().cloned().collect();
    syn::parse2::<syn::LitStr>(ts)
        .map(|s| s.value())
        .map_err(|_| SpecError::new(key_span, "expected a string literal"))
}

fn ident_value(tokens: &[TokenTree], key_span: Span) -> Result<String, SpecError> {
    match tokens {
        [TokenTree::Ident(i)] => Ok(i.to_string()),
        _ => Err(SpecError::new(key_span, "expected a single name")),
    }
}

fn parse_segments(ts: TokenStream, invariant: bool) -> Result<ContractArgs, SpecError> {
    let mut args = ContractArgs::default();
    for seg in split_commas(ts) {
        if seg.is_empty() {
            continue;
        }
        let first_span = seg[0].span();
        let keyed = matches!((&seg[0], seg.get(1)), (TokenTree::Ident(_), Some(TokenTree::Punct(p))) if p.as_char() == '=' && p.spacing() == proc_macro2::Spacing::Alone);
        let key = if keyed {
            seg[0].to_string()
        } else {
            String::new()
        };
        let rest: &[TokenTree] = if keyed { &seg[2..] } else { &seg };
        let kind = match key.as_str() {
            "" if invariant => Some(ClauseKind::Invariant),
            "requires" if !invariant => Some(ClauseKind::Requires),
            "ensures" if !invariant => Some(ClauseKind::Ensures),
            "id" | "source" => {
                let value = str_lit(rest, first_span)?;
                let Some(last) = args.clauses.last_mut() else {
                    return Err(SpecError::new(
                        first_span,
                        format!("`{key}` must follow the clause it names"),
                    ));
                };
                if key == "id" {
                    last.id = Some(value)
                } else {
                    last.source = Some(value)
                }
                None
            }
            "__self_ty" if !invariant => {
                if args.self_ty.is_some() {
                    return Err(SpecError::new(
                        first_span,
                        "`__self_ty` is set by #[checked] only",
                    ));
                }
                args.self_ty = Some(ident_value(rest, first_span)?);
                None
            }
            "__inv" if !invariant => {
                if args.inv.is_some() {
                    return Err(SpecError::new(
                        first_span,
                        "`__inv` is set by #[checked] only",
                    ));
                }
                args.inv = Some(ident_value(rest, first_span)?);
                None
            }
            "" => {
                return Err(SpecError::new(
                    first_span,
                    "expected `requires = ...` or `ensures = ...`",
                ));
            }
            other => return Err(SpecError::new(first_span, format!("unknown key `{other}`"))),
        };
        if let Some(kind) = kind {
            let Some(expr_first) = rest.first() else {
                return Err(SpecError::new(first_span, "expected an expression"));
            };
            let expr_span = expr_first.span();
            let ensures = kind == ClauseKind::Ensures;
            let cx = Ctx {
                allow_old: ensures,
                allow_ret: ensures,
                in_old: false,
            };
            let expr = Parser::new(rest.iter().cloned().collect(), expr_span, cx).parse_all()?;
            args.clauses.push(RawClause {
                kind,
                expr,
                expr_span,
                id: None,
                source: None,
            });
        }
    }
    Ok(args)
}

/// Parse the body of `#[contract(...)]`, hidden arguments included.
///
/// # Errors
/// A `SpecError` pointing at the offending token.
pub fn parse_contract_args(ts: TokenStream) -> Result<ContractArgs, SpecError> {
    let args = parse_segments(ts, false)?;
    if args.inv.is_some() && args.self_ty.is_none() {
        return Err(SpecError::new(
            Span::call_site(),
            "`__inv` is set by #[checked] only",
        ));
    }
    Ok(args)
}

/// Parse `requires = e, ensures = e, id = "x", source = "y", ...`.
///
/// # Errors
/// A `SpecError` pointing at the offending token.
pub fn parse_clauses(ts: TokenStream) -> Result<Vec<RawClause>, SpecError> {
    parse_contract_args(ts).map(|a| a.clauses)
}

/// Parse the body of `#[invariant(e1, id = "x", e2, ...)]`.
///
/// # Errors
/// A `SpecError` pointing at the offending token.
pub fn parse_invariant_body(ts: TokenStream) -> Result<Vec<RawClause>, SpecError> {
    parse_segments(ts, true).map(|a| a.clauses)
}

#[must_use]
/// Id suffix of each clause: `kind.n` or the `id = "..."` override. `n` counts per kind
/// in source order. Shared by the macros and the extractor so their ids always agree.
/// Assign `kind.n` (or the override) to each clause; `n` counts per kind in source order.
pub fn clause_suffixes(clauses: &[RawClause]) -> Vec<String> {
    let mut counts = std::collections::HashMap::new();
    clauses
        .iter()
        .map(|c| {
            let n = counts.entry(c.kind).or_insert(0usize);
            let s =
                c.id.clone()
                    .unwrap_or_else(|| format!("{}.{n}", c.kind.as_str()));
            *n += 1;
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::ir::{BinOp, ClauseKind, Expr, Quantifier};
    use quote::quote;

    fn p(ts: proc_macro2::TokenStream) -> Expr {
        parse_expr(ts).unwrap_or_else(|e| panic!("{}", e.message))
    }

    #[test]
    fn parses_spec_example() {
        let e = p(quote!(data.len() <= self.free()));
        let Expr::Binary {
            op: BinOp::Le,
            lhs,
            rhs,
        } = e
        else {
            panic!("not Le: {e:?}")
        };
        assert!(matches!(*lhs, Expr::MethodCall { ref method, .. } if method == "len"));
        assert!(matches!(*rhs, Expr::MethodCall { ref method, .. } if method == "free"));
    }

    #[test]
    fn parses_old_and_ret() {
        assert_eq!(
            p(quote!(self.len() == old(self.len()) + data.len())).to_string(),
            "self.len() == old(self.len()) + data.len()"
        );
        assert_eq!(
            p(quote!(ret.is_ok())),
            Expr::MethodCall {
                recv: Box::new(Expr::Ret),
                method: "is_ok".into(),
                args: vec![]
            }
        );
    }

    #[test]
    fn precedence_matches_display() {
        let table: Vec<(proc_macro2::TokenStream, &str)> = vec![
            (quote!(a + b * c), "a + b * c"),
            (quote!((a + b) * c), "(a + b) * c"),
            (quote!(a - b - c), "a - b - c"),
            (quote!(a - (b - c)), "a - (b - c)"),
            (quote!(a && b || c), "a && b || c"),
            (quote!(a && (b || c)), "a && (b || c)"),
            (quote!(!a && b), "!a && b"),
            (quote!(!(a && b)), "!(a && b)"),
            (quote!(a < b && c >= d), "a < b && c >= d"),
            (quote!(x & 0xFF == 0), "x & 255 == 0"),
            (quote!(-x + 1u8), "-x + 1u8"),
            (quote!(self.buf[i % CAP].0), "self.buf[i % CAP].0"),
            (quote!(a -> b && c), "a -> b && c"),
            (quote!(Self::MAX - min(a, b)), "Self::MAX - min(a, b)"),
            (quote!(1_000 << 2 >> 1), "1000 << 2 >> 1"),
        ];
        for (ts, want) in table {
            assert_eq!(p(ts).to_string(), want);
        }
    }

    #[test]
    fn implies_right_assoc() {
        let e = p(quote!(a -> b -> c));
        let Expr::Binary {
            op: BinOp::Implies,
            lhs,
            rhs,
        } = e
        else {
            panic!()
        };
        assert_eq!(*lhs, Expr::Var("a".into()));
        assert!(matches!(
            *rhs,
            Expr::Binary {
                op: BinOp::Implies,
                ..
            }
        ));
    }

    #[test]
    fn forall_bounded() {
        let e = p(quote!(forall(i in 0..self.len, self.buf[i] < 10)));
        let Expr::Quant {
            q: Quantifier::Forall,
            ref var,
            ..
        } = e
        else {
            panic!("{e:?}")
        };
        assert_eq!(var, "i");
        assert_eq!(e.to_string(), "forall(i in 0..self.len, self.buf[i] < 10)");
        assert_eq!(
            p(quote!(exists(j in 1..n, a[j] == 0))).to_string(),
            "exists(j in 1..n, a[j] == 0)"
        );
    }

    #[test]
    fn rejects_side_effects() {
        let cases: Vec<(proc_macro2::TokenStream, &str)> = vec![
            (quote!(x = 1), "assignment"),
            (quote!(x += 1), "assignment"),
            (quote!(foo!(x)), "macro"),
            (quote!(|x| x), "closure"),
            (quote!({ a }), "block"),
            (quote!(&mut x), "reference"),
            (quote!(x as u8), "cast"),
            (quote!(let y = 1), "let"),
        ];
        for (ts, word) in cases {
            let err = parse_expr(ts.clone()).expect_err(&ts.to_string());
            assert!(
                err.message.contains(word),
                "{ts}: message {:?} lacks {word:?}",
                err.message
            );
        }
    }

    #[test]
    fn rejects_old_in_requires() {
        assert!(parse_clauses(quote!(requires = old(x) > 0)).is_err());
        assert!(parse_clauses(quote!(requires = ret > 0)).is_err());
        assert!(parse_clauses(quote!(ensures = old(old(x)) > 0)).is_err());
        assert!(parse_invariant_body(quote!(old(self.n) > 0)).is_err());
    }

    #[test]
    fn rejects_chained_comparison() {
        let err = parse_expr(quote!(a < b < c)).unwrap_err();
        assert!(
            err.message.contains("chained comparison"),
            "{}",
            err.message
        );
        assert!(parse_expr(quote!(a == b == c)).is_err());
        assert!(parse_expr(quote!((a < b) == c)).is_ok());
    }

    #[test]
    fn literals() {
        assert_eq!(p(quote!(0xFFu8)).to_string(), "255u8");
        assert_eq!(p(quote!(0b101)).to_string(), "5");
        assert_eq!(p(quote!(8_300usize)).to_string(), "8300usize");
        assert!(parse_expr(quote!(1.5)).is_err());
        assert!(parse_expr(quote!("s")).is_err());
    }

    #[test]
    fn rejects_trailing_garbage() {
        assert!(parse_expr(quote!(a b)).is_err());
        assert!(parse_expr(quote!()).is_err());
    }

    #[test]
    fn clauses_with_id_and_source() {
        let cs = parse_clauses(quote!(
            requires = a > 0,
            id = "pos",
            ensures = ret > a,
            source = "DS §4.5"
        ))
        .unwrap();
        assert_eq!(cs.len(), 2);
        assert_eq!(cs[0].kind, ClauseKind::Requires);
        assert_eq!(cs[0].id.as_deref(), Some("pos"));
        assert_eq!(cs[0].source, None);
        assert_eq!(cs[1].kind, ClauseKind::Ensures);
        assert_eq!(cs[1].id, None);
        assert_eq!(cs[1].source.as_deref(), Some("DS §4.5"));
    }

    #[test]
    fn invariant_body_and_hidden_args() {
        let cs =
            parse_invariant_body(quote!(self.head < CAP, id = "head", self.len <= CAP)).unwrap();
        assert_eq!(cs.len(), 2);
        assert!(cs.iter().all(|c| c.kind == ClauseKind::Invariant));
        assert_eq!(cs[0].id.as_deref(), Some("head"));
        let a = parse_contract_args(quote!(
            __self_ty = RingBuf,
            __inv = entry_exit,
            requires = x > 0
        ))
        .unwrap();
        assert_eq!(a.self_ty.as_deref(), Some("RingBuf"));
        assert_eq!(a.inv.as_deref(), Some("entry_exit"));
        assert_eq!(a.clauses.len(), 1);
        assert!(
            parse_clauses(quote!(id = "x")).is_err(),
            "id with no preceding clause"
        );
        assert!(parse_clauses(quote!(wibble = x)).is_err(), "unknown key");
    }

    #[test]
    fn hidden_args_cannot_be_overridden() {
        assert!(
            parse_contract_args(quote!(
                __self_ty = T,
                __inv = entry,
                __inv = none,
                ensures = true
            ))
            .is_err(),
            "second __inv"
        );
        assert!(
            parse_contract_args(quote!(__self_ty = T, __inv = entry, __self_ty = U)).is_err(),
            "second __self_ty"
        );
        assert!(
            parse_contract_args(quote!(__inv = none, ensures = true)).is_err(),
            "__inv without __self_ty"
        );
    }
}

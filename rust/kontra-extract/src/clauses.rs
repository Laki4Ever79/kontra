//! Contract and invariant attributes -> IR clauses with ids and spans.
use crate::ExtractError;
use crate::modules::Walker;
use kontra_core::ir::Clause;
use kontra_spec::{RawClause, clause_suffixes, parse_contract_args, parse_invariant_body};
use proc_macro2::TokenStream;
use std::path::Path;

fn tokens(a: &syn::Attribute) -> TokenStream {
    match &a.meta {
        syn::Meta::List(l) => l.tokens.clone(),
        _ => TokenStream::new(),
    }
}

fn to_ir(w: &Walker<'_>, file: &Path, base: &str, raw: Vec<RawClause>) -> Vec<Clause> {
    let suffixes = clause_suffixes(&raw);
    raw.into_iter()
        .zip(suffixes)
        .map(|(c, s)| Clause {
            id: format!("{base}#{s}"),
            kind: c.kind,
            span: w.span(file, c.expr_span),
            expr: c.expr,
            source: c.source,
        })
        .collect()
}

fn spec_err(w: &Walker<'_>, file: &Path, e: &kontra_spec::SpecError) -> ExtractError {
    let s = w.span(file, e.span);
    ExtractError {
        file: file.into(),
        message: format!("{}:{}: {}", s.line, s.col, e.message),
    }
}

pub(crate) fn contract_clauses(
    w: &Walker<'_>,
    file: &Path,
    fn_path: &str,
    a: &syn::Attribute,
) -> Result<Vec<Clause>, ExtractError> {
    let args = parse_contract_args(tokens(a)).map_err(|e| spec_err(w, file, &e))?;
    Ok(to_ir(w, file, fn_path, args.clauses))
}

pub(crate) fn invariant_clauses(
    w: &Walker<'_>,
    file: &Path,
    ty_path: &str,
    a: &syn::Attribute,
) -> Result<Vec<Clause>, ExtractError> {
    let raw = parse_invariant_body(tokens(a)).map_err(|e| spec_err(w, file, &e))?;
    Ok(to_ir(w, file, ty_path, raw))
}

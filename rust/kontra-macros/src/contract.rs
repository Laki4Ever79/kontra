//! `#[contract]`: lowers clauses to runtime checks behind the using crate's `kontra` feature.
use kontra_core::ir::ClauseKind;
use kontra_spec::{ContractArgs, LowerCtx, RawClause, collect_olds, lower, parse_contract_args};
use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

/// Lints our generated statements must never trigger in the user's strict clippy profile.
pub(crate) fn allow_all() -> TokenStream {
    quote!(#[allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::restriction, unused)])
}

/// `concat!(module_path!(), "::Type::f")` (or `"::f"` for a free function).
pub(crate) fn fn_path(self_ty: Option<&str>, name: &str) -> TokenStream {
    let suffix = match self_ty {
        Some(t) => format!("::{t}::{name}"),
        None => format!("::{name}"),
    };
    quote!(::core::concat!(::core::module_path!(), #suffix))
}

/// Assign `kind.n` (or the override) to each clause; `n` counts per kind in source order.
pub(crate) fn clause_suffixes(clauses: &[RawClause]) -> Vec<String> {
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

/// One check: `let ok = <expr>; if !ok { violation(...) }`.
pub(crate) fn check(
    clause: &RawClause,
    id: TokenStream,
    function: &TokenStream,
    cx: &LowerCtx,
    inputs: &TokenStream,
) -> TokenStream {
    let s = clause.expr_span;
    let cond = lower(
        &clause.expr,
        &LowerCtx {
            old_bindings: cx.old_bindings.clone(),
            ret_ident: cx.ret_ident.clone(),
            span: s,
        },
    );
    let kind = clause.kind.as_str();
    let text = clause.expr.to_string();
    let allow = allow_all();
    let (line, col, file) = (
        quote_spanned!(s=> ::core::line!()),
        quote_spanned!(s=> ::core::column!()),
        quote_spanned!(s=> ::core::file!()),
    );
    quote! {
        #allow
        let __kontra_ok: bool = #cond;
        if !__kontra_ok {
            ::kontra::rt::violation(::kontra::rt::Violation {
                contract_id: ::std::string::String::from(#id),
                kind: ::std::string::String::from(#kind),
                function: ::std::string::String::from(#function),
                file: ::std::string::String::from(#file),
                line: #line,
                col: #col,
                expr: ::std::string::String::from(#text),
                inputs: #inputs,
                test: ::core::option::Option::None,
            });
        }
    }
}

fn error(span: Span, msg: &str, item: &TokenStream) -> TokenStream {
    let e = syn::Error::new(span, msg).to_compile_error();
    quote!(#e #item)
}

pub fn expand(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args: ContractArgs = match parse_contract_args(attr) {
        Ok(a) => a,
        Err(e) => return error(e.span, &e.message, &item),
    };
    let func: syn::ItemFn = match syn::parse2(item.clone()) {
        Ok(f) => f,
        Err(e) => {
            let e = e.to_compile_error();
            return quote!(#e #item);
        }
    };
    let has_receiver = matches!(func.sig.inputs.first(), Some(syn::FnArg::Receiver(_)));
    if has_receiver && args.self_ty.is_none() {
        return error(
            func.sig.ident.span(),
            "method contracts need #[kontra::checked] on the impl block",
            &item,
        );
    }
    if func.sig.asyncness.is_some() {
        return error(
            func.sig.ident.span(),
            "kontra: async fns are not supported",
            &item,
        );
    }
    let name = func.sig.ident.to_string();
    let function = fn_path(args.self_ty.as_deref(), &name);
    let suffixes = clause_suffixes(&args.clauses);
    let id_of = |i: usize| {
        let suffix = format!("#{}", suffixes[i]);
        quote!(::core::concat!(#function, #suffix))
    };

    // Inputs, captured at entry: every plain-identifier parameter plus `self`.
    let mut input_items = Vec::new();
    for arg in &func.sig.inputs {
        match arg {
            syn::FnArg::Receiver(_) => input_items.push(quote!((
                ::std::string::String::from("self"),
                ::kontra::rt::dbg_any!(self)
            ))),
            syn::FnArg::Typed(pt) => {
                if let syn::Pat::Ident(pi) = &*pt.pat {
                    let id = &pi.ident;
                    let n = id.to_string();
                    input_items.push(
                        quote!((::std::string::String::from(#n), ::kontra::rt::dbg_any!(#id))),
                    );
                }
            }
        }
    }
    let allow = allow_all();
    let inputs_ident = format_ident!("__kontra_inputs");
    let inputs_clone = quote!(::std::clone::Clone::clone(&#inputs_ident));

    let ret_ident = Ident::new("ret", Span::call_site());
    let olds: Vec<(kontra_core::ir::Expr, Ident)> = args
        .clauses
        .iter()
        .filter(|c| c.kind == ClauseKind::Ensures)
        .flat_map(|c| collect_olds(&c.expr))
        .fold(Vec::new(), |mut acc: Vec<kontra_core::ir::Expr>, e| {
            if !acc.iter().any(|a| a.to_string() == e.to_string()) {
                acc.push(e);
            }
            acc
        })
        .into_iter()
        .enumerate()
        .map(|(i, e)| (e, format_ident!("__kontra_old_{}", i)))
        .collect();
    let cx = LowerCtx {
        old_bindings: olds.clone(),
        ret_ident: ret_ident.clone(),
        span: Span::call_site(),
    };
    let plain_cx = LowerCtx {
        old_bindings: vec![],
        ret_ident: ret_ident.clone(),
        span: Span::call_site(),
    };

    let mut pre = Vec::new();
    let mut post = Vec::new();
    for (i, c) in args.clauses.iter().enumerate() {
        match c.kind {
            ClauseKind::Requires => {
                pre.push(check(c, id_of(i), &function, &plain_cx, &inputs_clone))
            }
            ClauseKind::Ensures => post.push(check(c, id_of(i), &function, &cx, &inputs_clone)),
            ClauseKind::Invariant => {}
        }
    }
    let snapshots = olds.iter().map(|(e, id)| {
        let v = lower(e, &plain_cx);
        quote!(#allow let #id = ::core::clone::Clone::clone(&(#v));)
    });

    let inv = crate::contract_inv::hooks(args.inv.as_deref(), &function, &ret_ident);
    let (inv_entry, inv_exit) = match inv {
        Ok(h) => h,
        Err(msg) => return error(func.sig.ident.span(), &msg, &item),
    };

    let syn::ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = &func;
    let mut checked_sig = sig.clone();
    checked_sig.constness = None; // closures are not allowed in const fn
    let body_stmts = &block.stmts;
    let ret_ty = match &sig.output {
        syn::ReturnType::Default => Some(quote!(())),
        syn::ReturnType::Type(_, ty) => {
            if quote!(#ty).to_string().contains("impl ") {
                None
            } else {
                Some(quote!(#ty))
            }
        }
    };
    let call = match &ret_ty {
        Some(t) => quote!(#allow let #ret_ident: #t = (|| -> #t { #(#body_stmts)* })();),
        None => quote!(#allow let #ret_ident = (|| { #(#body_stmts)* })();),
    };
    // A non-`move` closure captures each variable in the weakest mode the body needs, so
    // `&mut` params are reborrowed (usable again in `ensures`) and by-value params the body
    // consumes are moved.
    quote! {
        #[cfg(not(feature = "kontra"))]
        #item

        #[cfg(feature = "kontra")]
        #(#attrs)*
        #vis #checked_sig {
            #allow
            let #inputs_ident: ::std::vec::Vec<(::std::string::String, ::std::string::String)> =
                ::std::vec![#(#input_items),*];
            #inv_entry
            #(#pre)*
            #(#snapshots)*
            #call
            #inv_exit
            #(#post)*
            #ret_ident
        }
    }
}

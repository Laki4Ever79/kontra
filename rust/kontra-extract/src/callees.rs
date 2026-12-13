//! Call sites in a function body, resolved by name against the crate's own functions.
use kontra_core::ir::{Callee, CrateIr};
use syn::visit::Visit;

struct Calls(Vec<String>);

impl Calls {
    fn add(&mut self, name: String) {
        // Constructors and variants (`Some`, `Ok`, `Counter`) are not calls we track.
        if name.starts_with(|c: char| c.is_ascii_uppercase()) || self.0.contains(&name) {
            return;
        }
        self.0.push(name);
    }
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*c.func
            && let Some(seg) = p.path.segments.last()
        {
            self.add(seg.ident.to_string());
        }
        syn::visit::visit_expr_call(self, c);
    }
    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        self.add(m.method.to_string());
        syn::visit::visit_expr_method_call(self, m);
    }
}

pub(crate) fn collect(block: &syn::Block) -> Vec<Callee> {
    let mut v = Calls(Vec::new());
    v.visit_block(block);
    v.0.into_iter()
        .map(|name| Callee {
            name,
            resolved: None,
        })
        .collect()
}

/// `a::b::T::f` -> `a::b::T` (the impl type or module the function lives in).
pub(crate) fn owner(path: &str) -> &str {
    path.rsplit_once("::").map_or("", |(o, _)| o)
}

/// The unique crate function named `name`, preferring one with the same owner as `from`.
pub(crate) fn lookup<'a>(
    ir: &'a CrateIr,
    from_owner: &str,
    name: &str,
) -> Option<&'a kontra_core::ir::FnIr> {
    let all: Vec<_> = ir
        .functions
        .iter()
        .filter(|f| f.path.rsplit("::").next() == Some(name))
        .collect();
    let same: Vec<_> = all
        .iter()
        .copied()
        .filter(|f| owner(&f.path) == from_owner)
        .collect();
    match (same.as_slice(), all.as_slice()) {
        ([one], _) | ([], [one]) => Some(one),
        _ => None,
    }
}

pub(crate) fn resolve(ir: &mut CrateIr) {
    let resolved: Vec<Vec<Option<String>>> = ir
        .functions
        .iter()
        .map(|f| {
            f.callees
                .iter()
                .map(|c| lookup(ir, owner(&f.path), &c.name).map(|t| t.path.clone()))
                .collect()
        })
        .collect();
    for (f, rs) in ir.functions.iter_mut().zip(resolved) {
        for (c, r) in f.callees.iter_mut().zip(rs) {
            c.resolved = r;
        }
    }
}

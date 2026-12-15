//! When `#[checked]` checks a type's invariants around a method. Shared by the macro and the extractor.
use syn::{FnArg, ImplItemFn, ReturnType, Type, Visibility};

fn returns_self(f: &ImplItemFn, ty_name: &str) -> bool {
    match &f.sig.output {
        ReturnType::Type(_, ty) => match &**ty {
            Type::Path(p) => p
                .path
                .segments
                .last()
                .is_some_and(|s| s.ident == "Self" || s.ident == ty_name),
            _ => false,
        },
        ReturnType::Default => false,
    }
}

/// `entry` for `&self` / `self`, `entry_exit` for `&mut self`, `ret` for constructors, `none` otherwise.
/// Methods of trait impls count as public.
#[must_use]
pub fn inv_mode(f: &ImplItemFn, trait_impl: bool, ty_name: &str) -> &'static str {
    if !trait_impl && !matches!(f.vis, Visibility::Public(_)) {
        return "none";
    }
    match f.sig.inputs.first() {
        Some(FnArg::Receiver(r)) => {
            if r.reference.is_some() && r.mutability.is_some() {
                "entry_exit"
            } else {
                "entry"
            }
        }
        _ if returns_self(f, ty_name) => "ret",
        _ => "none",
    }
}

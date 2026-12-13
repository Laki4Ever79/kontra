//! `#[checked]` on an impl block: tells each method's `#[contract]` its type and invariant mode.
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{FnArg, ImplItem, ImplItemFn, ReturnType, Type, Visibility};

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
fn mode(f: &ImplItemFn, is_pub: bool, ty_name: &str) -> &'static str {
    if !is_pub {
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

fn is_contract_attr(a: &syn::Attribute) -> bool {
    a.path()
        .segments
        .last()
        .is_some_and(|s| s.ident == "contract")
}

pub fn expand(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut imp: syn::ItemImpl = match syn::parse2(item.clone()) {
        Ok(i) => i,
        Err(_) => {
            let err = syn::Error::new(
                Span::call_site(),
                "#[kontra::checked] goes on an impl block",
            )
            .to_compile_error();
            return quote!(#err #item);
        }
    };
    let ty_name = match &*imp.self_ty {
        Type::Path(p) => match p.path.segments.last() {
            Some(s) => s.ident.to_string(),
            None => String::new(),
        },
        _ => String::new(),
    };
    if ty_name.is_empty() {
        let err = syn::Error::new(Span::call_site(), "#[kontra::checked] needs a named type")
            .to_compile_error();
        return quote!(#err #item);
    }
    let trait_impl = imp.trait_.is_some();
    let ty_ident = syn::Ident::new(&ty_name, Span::call_site());
    for it in &mut imp.items {
        let ImplItem::Fn(f) = it else { continue };
        let is_pub = trait_impl || matches!(f.vis, Visibility::Public(_));
        let m = mode(f, is_pub, &ty_name);
        let m_ident = syn::Ident::new(m, Span::call_site());
        let hidden = quote!(__self_ty = #ty_ident, __inv = #m_ident);
        if let Some(a) = f.attrs.iter_mut().find(|a| is_contract_attr(a)) {
            let path = a.path().clone();
            let rest = match &a.meta {
                syn::Meta::List(l) => l.tokens.clone(),
                _ => TokenStream::new(),
            };
            *a = syn::parse_quote!(#[#path(#hidden, #rest)]);
        } else if m != "none" {
            f.attrs
                .push(syn::parse_quote!(#[::kontra::contract(#hidden)]));
        }
    }
    let self_ty = &imp.self_ty;
    let (impl_g, _, where_c) = imp.generics.split_for_impl();
    quote! {
        #imp

        const _: () = {
            #[allow(dead_code)]
            fn __kontra_assert_invariants #impl_g () #where_c {
                fn has<X: ?::core::marker::Sized + ::kontra::HasInvariants>() {}
                has::<#self_ty>();
            }
        };
    }
}

//! `#[invariant]` on a struct: generates `__kontra_check_invariants` under feature `kontra`.
use crate::contract::{allow_all, check};
use kontra_spec::{LowerCtx, clause_suffixes, parse_invariant_body};
use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

pub fn expand(attr: TokenStream, item: TokenStream) -> TokenStream {
    let clauses = match parse_invariant_body(attr) {
        Ok(c) => c,
        Err(e) => {
            let err = syn::Error::new(e.span, e.message).to_compile_error();
            return quote!(#err #item);
        }
    };
    let st: syn::ItemStruct = match syn::parse2(item.clone()) {
        Ok(s) => s,
        Err(_) => {
            let err = syn::Error::new(Span::call_site(), "#[kontra::invariant] goes on a struct")
                .to_compile_error();
            return quote!(#err #item);
        }
    };
    let name = &st.ident;
    let (impl_g, ty_g, where_c) = st.generics.split_for_impl();
    let suffixes = clause_suffixes(&clauses);
    let function = quote!(__kontra_function);
    let cx = LowerCtx {
        old_bindings: vec![],
        ret_ident: Ident::new("ret", Span::call_site()),
        span: Span::call_site(),
    };
    let inputs = quote!(::std::vec![(
        ::std::string::String::from("self"),
        ::kontra::rt::dbg_any!(self)
    )]);
    let checks = clauses.iter().zip(&suffixes).map(|(c, s)| {
        let suffix = format!("::{name}#{s}");
        let id = quote!(::core::concat!(::core::module_path!(), #suffix));
        check(c, id, &function, &cx, &inputs)
    });
    let allow = allow_all();
    quote! {
        #item

        impl #impl_g ::kontra::HasInvariants for #name #ty_g #where_c {}

        #[cfg(feature = "kontra")]
        impl #impl_g #name #ty_g #where_c {
            #[doc(hidden)]
            #allow
            pub fn __kontra_check_invariants(&self, __kontra_function: &'static str) {
                #(#checks)*
            }
        }
    }
}

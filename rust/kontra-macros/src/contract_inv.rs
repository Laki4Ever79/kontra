//! Invariant hooks a `#[checked]` impl asks `#[contract]` to insert (`__inv = MODE`).
use proc_macro2::{Ident, TokenStream};
use quote::quote;

/// Returns (entry hook, exit hook) for an invariant mode.
pub(crate) fn hooks(
    mode: Option<&str>,
    function: &TokenStream,
    ret: &Ident,
) -> Result<(TokenStream, TokenStream), String> {
    let on_self = quote!(self.__kontra_check_invariants(#function););
    match mode {
        None | Some("none") => Ok((TokenStream::new(), TokenStream::new())),
        Some("entry") => Ok((on_self, TokenStream::new())),
        Some("entry_exit") => Ok((on_self.clone(), on_self)),
        Some("ret") => Ok((
            TokenStream::new(),
            quote!(#ret.__kontra_check_invariants(#function);),
        )),
        Some(other) => Err(format!("kontra: unsupported invariant mode `{other}`")),
    }
}

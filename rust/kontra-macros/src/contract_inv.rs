//! Invariant hooks a `#[checked]` impl asks `#[contract]` to insert (`__inv = MODE`).
use proc_macro2::{Ident, TokenStream};

/// Returns (entry hook, exit hook) for an invariant mode. Implemented in Task 8.
pub(crate) fn hooks(
    mode: Option<&str>,
    _function: &TokenStream,
    _ret: &Ident,
) -> Result<(TokenStream, TokenStream), String> {
    match mode {
        None | Some("none") => Ok((TokenStream::new(), TokenStream::new())),
        Some(other) => Err(format!("kontra: unsupported invariant mode `{other}`")),
    }
}

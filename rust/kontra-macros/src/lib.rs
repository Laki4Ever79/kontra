//! Kontra attribute macros. Use them through the `kontra` facade crate.
use proc_macro::TokenStream;

mod contract;
mod contract_inv;

/// Pre/postconditions on a function: `#[contract(requires = e, ensures = e, id = "x", source = "y")]`.
#[proc_macro_attribute]
pub fn contract(attr: TokenStream, item: TokenStream) -> TokenStream {
    contract::expand(attr.into(), item.into()).into()
}

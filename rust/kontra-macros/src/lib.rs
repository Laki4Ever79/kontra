//! Kontra attribute macros. Use them through the `kontra` facade crate.
use proc_macro::TokenStream;

mod contract;
mod contract_inv;

/// Pre/postconditions on a function: `#[contract(requires = e, ensures = e, id = "x", source = "y")]`.
#[proc_macro_attribute]
pub fn contract(attr: TokenStream, item: TokenStream) -> TokenStream {
    contract::expand(attr.into(), item.into()).into()
}

mod checked;
mod invariant;

/// Type invariants: `#[invariant(e1, e2, id = "x", ...)]` on a struct. Zero clauses is allowed
/// and is how a type opts into `#[checked]`.
#[proc_macro_attribute]
pub fn invariant(attr: TokenStream, item: TokenStream) -> TokenStream {
    invariant::expand(attr.into(), item.into()).into()
}

/// On an `impl` block: checks the type's invariants at public method boundaries and gives
/// method contracts their type-qualified ids.
#[proc_macro_attribute]
pub fn checked(attr: TokenStream, item: TokenStream) -> TokenStream {
    checked::expand(attr.into(), item.into()).into()
}

/// Marks a function as pure so contracts may call it. Not verified until the effects tier
/// (M3); recorded in `kontra.lock` as a trust assumption.
#[proc_macro_attribute]
pub fn pure(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

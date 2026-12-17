//! Kontra: contracts for low-level Rust. Re-exports the attribute macros; generated checks
//! exist only when the using crate's `kontra` feature is on (which must enable `kontra/enabled`).
#![cfg_attr(not(feature = "enabled"), no_std)]

pub use kontra_macros::{checked, contract, invariant, pure};

/// Implemented by `#[invariant]`; `#[checked]` requires it.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no #[kontra::invariant]; add one (zero clauses is fine) to use #[kontra::checked]"
)]
pub trait HasInvariants {}

#[cfg(feature = "enabled")]
#[doc(hidden)]
pub use kontra_rt as rt;

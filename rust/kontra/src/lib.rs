//! Kontra: contracts for low-level Rust. Re-exports the attribute macros; generated checks
//! exist only when the using crate's `kontra` feature is on (which must enable `kontra/enabled`).
#![cfg_attr(not(feature = "enabled"), no_std)]

pub use kontra_macros::contract;

#[cfg(feature = "enabled")]
#[doc(hidden)]
pub use kontra_rt as rt;

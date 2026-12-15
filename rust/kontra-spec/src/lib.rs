//! The contract expression language: parse tokens into core IR, and lower IR back to Rust.
pub mod inv_mode;
pub mod lower;
mod parse;

pub use inv_mode::inv_mode;
pub use lower::{LowerCtx, collect_olds, lower};
pub use parse::{
    ContractArgs, RawClause, SpecError, clause_suffixes, parse_clauses, parse_contract_args,
    parse_expr, parse_invariant_body,
};

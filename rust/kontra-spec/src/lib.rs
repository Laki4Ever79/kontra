//! The contract expression language: parse tokens into core IR, and lower IR back to Rust.
mod parse;

pub use parse::{
    ContractArgs, RawClause, SpecError, parse_clauses, parse_contract_args, parse_expr,
    parse_invariant_body,
};

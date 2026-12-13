//! Command line.
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "ck", about = "Run Kontra's checking tiers fastest-first")]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
    /// Print only the JSON report.
    #[arg(long, global = true)]
    pub json: bool,
    /// Keep running tiers after a failing one.
    #[arg(long)]
    pub all: bool,
    /// Include the expensive tiers.
    #[arg(long)]
    pub deep: bool,
    /// Directory inside the workspace to check.
    #[arg(long, global = true, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Write the current contracts to kontra.lock (human only).
    Approve,
    /// Show the contract slice for one function: its contracts and its callees' contracts.
    Context {
        /// Function path or `::`-suffix, e.g. `RingBuf::push`.
        query: String,
    },
}

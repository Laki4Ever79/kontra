//! Rust front end: source files -> contract IR (`kontra_core::ir::CrateIr`).
//!
//! Ids and spans follow exactly the scheme the macros use (`module_path!()`-based paths,
//! `kontra_spec::clause_suffixes`, span of the clause's first expression token), so a
//! runtime violation and the extracted clause always name the same contract.
mod callees;
mod clauses;
mod modules;
mod purity;

use kontra_core::ir::CrateIr;
use std::path::{Path, PathBuf};

pub use purity::{BUILTIN_PURE, check_purity};

#[derive(Debug, Clone)]
pub struct ExtractError {
    pub file: PathBuf,
    pub message: String,
}

impl std::fmt::Display for ExtractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file.display(), self.message)
    }
}

impl std::error::Error for ExtractError {}

/// Extract the library crate at `manifest_dir`. Span files are relative to `workspace_root`.
///
/// # Errors
/// Unreadable/unparsable files, contract syntax errors, unsupported module layouts.
pub fn extract_crate(manifest_dir: &Path, workspace_root: &Path) -> Result<CrateIr, ExtractError> {
    let (crate_name, lib_path) = modules::read_manifest(manifest_dir)?;
    let mut ir = CrateIr {
        crate_name: crate_name.clone(),
        functions: vec![],
        types: vec![],
    };
    let mut cx = modules::Walker {
        workspace_root,
        ir: &mut ir,
    };
    cx.walk_file(&manifest_dir.join(lib_path), &crate_name, true)?;
    callees::resolve(&mut ir);
    Ok(ir)
}

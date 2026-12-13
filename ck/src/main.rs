//! `ck`: run Kontra's checking tiers fastest-first and report.
mod cli;
mod lock;
mod render;
mod tiers;
mod workspace;

use clap::Parser;
use kontra_core::orchestrate::{TierRunner, ToolError, run_tiers};
use std::collections::BTreeSet;
use std::process::ExitCode;
use workspace::Workspace;

fn check(ws: &Workspace, cli: &cli::Cli) -> Result<i32, ToolError> {
    let mut runners: Vec<&dyn TierRunner<Workspace>> = vec![
        &tiers::contracts::ContractsTier,
        &tiers::build::BuildTier,
        &tiers::tests::TestsTier,
    ];
    if cli.deep {
        runners.push(&tiers::deep::DeepTier);
    }
    let report = run_tiers(&runners, ws, cli.all)?;
    let dir = ws.kontra_dir();
    let path = dir.join("report.json");
    let json = serde_json::to_string_pretty(&report).map_err(|e| ToolError {
        tier: None,
        message: e.to_string(),
    })?;
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, format!("{json}\n")))
        .map_err(|e| ToolError {
            tier: None,
            message: format!("writing {}: {e}", path.display()),
        })?;
    if cli.json {
        println!("{json}");
    } else {
        print!("{}", render::human(&report, &path));
    }
    Ok(report.exit_code())
}

fn approve(ws: &Workspace) -> Result<i32, ToolError> {
    let (irs, errors) = tiers::contracts::extract_all(ws);
    if let Some(e) = errors.first() {
        return Err(ToolError {
            tier: None,
            message: format!("cannot approve: {}", e.message),
        });
    }
    let path = ws.lock_path();
    let old = lock::read_lock(&path).map_err(|e| ToolError {
        tier: None,
        message: e.0,
    })?;
    let new = lock::lock_from_ir(&irs);
    let old_ids: BTreeSet<&String> = old
        .as_ref()
        .map(|l| l.clauses.keys().collect())
        .unwrap_or_default();
    let new_ids: BTreeSet<&String> = new.clauses.keys().collect();
    for id in new_ids.difference(&old_ids) {
        println!("+ {id}");
    }
    for id in old_ids.difference(&new_ids) {
        println!("- {id}");
    }
    if let Some(o) = &old {
        for (id, c) in &new.clauses {
            if o.clauses.get(id).is_some_and(|oc| oc.expr != c.expr) {
                println!("~ {id}");
            }
        }
    }
    lock::write_lock(&path, &new).map_err(|e| ToolError {
        tier: None,
        message: e.to_string(),
    })?;
    println!(
        "approved {} contracts into {}",
        new.clauses.len(),
        path.display()
    );
    Ok(0)
}

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let result = workspace::discover(&cli.path).and_then(|ws| match &cli.cmd {
        None => check(&ws, &cli),
        Some(cli::Cmd::Approve) => approve(&ws),
        Some(cli::Cmd::Context { .. }) => Err(ToolError {
            tier: None,
            message: "ck context arrives in Task 14".into(),
        }),
    });
    match result {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(3)),
        Err(e) => {
            eprintln!("ck: tool error: {e}");
            ExitCode::from(3)
        }
    }
}

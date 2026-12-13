//! Tier `build`: `cargo check` (all targets), strict clippy on the library, unsafe allow-list.
use crate::workspace::Workspace;
use kontra_core::ir::Span;
use kontra_core::orchestrate::{TierRunner, ToolError};
use kontra_core::report::{Diagnostic, Status, Tier};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

pub const CLIPPY_ARGS: &[&str] = &[
    "-D",
    "warnings",
    "-W",
    "clippy::pedantic",
    "-D",
    "clippy::unwrap_used",
    "-D",
    "clippy::expect_used",
    "-D",
    "clippy::panic",
    "-D",
    "clippy::indexing_slicing",
    "-D",
    "clippy::todo",
    "-D",
    "clippy::unimplemented",
    "-D",
    "clippy::dbg_macro",
];

pub struct BuildTier;

/// Strict clippy on the target's library only: `--no-deps` keeps workspace path
/// dependencies (Kontra's own crates) out of the target's lint profile.
#[must_use]
pub fn clippy_args(package: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "clippy",
        "-p",
        package,
        "--lib",
        "--no-deps",
        "--features",
        "kontra",
        "--message-format=json",
        "--",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    args.extend(CLIPPY_ARGS.iter().map(|s| (*s).to_string()));
    args
}

fn in_workspace(file: &str, root: &Path) -> bool {
    !file.starts_with('/') && !file.starts_with('<') || Path::new(file).starts_with(root)
}

fn rel(file: &str, root: &Path) -> String {
    Path::new(file)
        .strip_prefix(root)
        .map_or_else(|_| file.to_string(), |p| p.to_string_lossy().into_owned())
}

fn to_span(s: &Value, root: &Path) -> Span {
    let n = |k: &str| u32::try_from(s[k].as_u64().unwrap_or(0)).unwrap_or(0);
    Span {
        file: rel(s["file_name"].as_str().unwrap_or(""), root),
        line: n("line_start"),
        col: n("column_start"),
    }
}

/// The primary span, followed outward through macro expansions until it lands in the workspace.
fn user_span(msg: &Value, root: &Path) -> Option<Span> {
    let spans = msg["spans"].as_array()?;
    let mut s = spans
        .iter()
        .find(|s| s["is_primary"].as_bool() == Some(true))
        .or_else(|| spans.first())?;
    let mut outermost_local = None;
    loop {
        let file = s["file_name"].as_str().unwrap_or("");
        if in_workspace(file, root) {
            outermost_local = Some(s);
            break;
        }
        match s.get("expansion").and_then(|e| e.get("span")) {
            Some(next) if !next.is_null() => s = next,
            _ => break,
        }
    }
    Some(to_span(outermost_local.unwrap_or(s), root))
}

/// Map one `cargo --message-format=json` line to a diagnostic. Only errors count (clippy's
/// denied lints arrive as errors); warnings, notes and the "aborting" summary are dropped.
#[must_use]
pub fn map_compiler_message(line: &Value, root: &Path) -> Option<Diagnostic> {
    if line["reason"] != "compiler-message" {
        return None;
    }
    let msg = &line["message"];
    if msg["level"] != "error" {
        return None;
    }
    let text = msg["message"].as_str().unwrap_or("").to_string();
    if text.starts_with("aborting due to") {
        return None;
    }
    let code = msg["code"]["code"].as_str();
    let kind = match code {
        Some(c) if c.starts_with("clippy::") => format!("lint:{c}"),
        Some(c) if !c.starts_with('E') => format!("lint:{c}"),
        Some(c) => format!("compile_error:{c}"),
        None => "compile_error".to_string(),
    };
    let help = msg["children"]
        .as_array()
        .and_then(|cs| {
            cs.iter().find(|c| {
                c["level"] == "help"
                    && !c["message"]
                        .as_str()
                        .unwrap_or("")
                        .starts_with("for further information")
            })
        })
        .and_then(|c| c["message"].as_str())
        .map(str::to_string);
    let hint = help.unwrap_or_else(|| {
        if kind.starts_with("lint:") {
            "change the code so the lint no longer fires".to_string()
        } else {
            "fix the compile error (it may come from a contract expression)".to_string()
        }
    });
    Some(Diagnostic {
        tier: Tier::Build,
        status: Status::Fail,
        contract_id: None,
        function: None,
        span: user_span(msg, root),
        kind,
        message: text,
        counterexample: None,
        trace: None,
        hint,
        next_step: None,
    })
}

fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// Files under `target_dir/src` that allow `unsafe_code` without being in the allow-list.
#[must_use]
pub fn scan_unsafe(root: &Path, target_dir: &Path, allow: &[String]) -> Vec<Diagnostic> {
    let mut files = Vec::new();
    rs_files(&target_dir.join("src"), &mut files);
    let mut out = Vec::new();
    for f in files {
        let relp = f
            .strip_prefix(root)
            .unwrap_or(&f)
            .to_string_lossy()
            .into_owned();
        if allow.contains(&relp) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.contains("allow(unsafe_code)") || compact.contains("expect(unsafe_code)") {
                out.push(Diagnostic {
                    tier: Tier::Build,
                    status: Status::Fail,
                    contract_id: None,
                    function: None,
                    span: Some(Span { file: relp.clone(), line: u32::try_from(i + 1).unwrap_or(0), col: 1 }),
                    kind: "unsafe_not_allowlisted".into(),
                    message: "unsafe code is allowed here but this file is not in kontra.toml unsafe_allow".into(),
                    counterexample: None,
                    trace: None,
                    hint: "remove the unsafe code, or ask a human to add this file to unsafe_allow".into(),
                    next_step: None,
                });
                break;
            }
        }
    }
    out
}

/// Run one cargo command; map its JSON errors, or report a failure we could not map.
fn cargo(ws: &Workspace, args: &[&str]) -> Result<Vec<Diagnostic>, ToolError> {
    let out = Command::new("cargo")
        .args(args)
        .current_dir(&ws.root)
        .output()
        .map_err(|e| ToolError {
            tier: Some(Tier::Build),
            message: format!("cannot run cargo: {e}"),
        })?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut diags: Vec<Diagnostic> = stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| map_compiler_message(&v, &ws.root))
        .collect();
    if !out.status.success() && diags.is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = stderr
            .lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        diags.push(Diagnostic {
            tier: Tier::Build,
            status: Status::Fail,
            contract_id: None,
            function: None,
            span: None,
            kind: "build_failed".into(),
            message: tail.join("\n"),
            counterexample: None,
            trace: None,
            hint: format!("`cargo {}` failed without a compiler error", args.join(" ")),
            next_step: None,
        });
    }
    Ok(diags)
}

impl TierRunner<Workspace> for BuildTier {
    fn tier(&self) -> Tier {
        Tier::Build
    }
    fn run(&self, ws: &Workspace) -> Result<Vec<Diagnostic>, ToolError> {
        let mut all = Vec::new();
        for t in &ws.targets {
            let fmt = "--message-format=json";
            let check = cargo(
                ws,
                &[
                    "check",
                    "-p",
                    &t.name,
                    "--all-targets",
                    "--features",
                    "kontra",
                    fmt,
                ],
            )?;
            if check.is_empty() {
                let args = clippy_args(&t.name);
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                all.extend(cargo(ws, &args)?);
            } else {
                all.extend(check);
            }
            all.extend(scan_unsafe(&ws.root, &t.dir, &ws.config.unsafe_allow));
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::report::{Status, Tier};
    use serde_json::Value;
    use std::path::Path;

    fn fixture(name: &str) -> Vec<Value> {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rustc")
            .join(name);
        std::fs::read_to_string(p)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
    fn root() -> &'static Path {
        Path::new("/ws")
    }
    fn mapped(name: &str) -> Vec<kontra_core::report::Diagnostic> {
        fixture(name)
            .iter()
            .filter_map(|v| map_compiler_message(v, root()))
            .collect()
    }

    #[test]
    fn maps_type_error() {
        let ds = mapped("check.jsonl");
        assert_eq!(ds.len(), 2, "{ds:?}");
        let d = &ds[0];
        assert_eq!((d.tier, d.status), (Tier::Build, Status::Fail));
        assert_eq!(d.kind, "compile_error:E0308");
        assert_eq!(d.message, "mismatched types");
        let s = d.span.as_ref().unwrap();
        assert_eq!((s.file.as_str(), s.line, s.col), ("src/lib.rs", 4, 5));
        assert!(!d.hint.is_empty());
    }

    #[test]
    fn contract_typo_points_at_clause() {
        let d = &mapped("check.jsonl")[1];
        assert_eq!(d.kind, "compile_error:E0609");
        let s = d.span.as_ref().unwrap();
        assert_eq!((s.line, s.col), (18, 26));
        assert_eq!(d.hint, "a field with a similar name exists");
    }

    #[test]
    fn maps_clippy_lint_kind() {
        let ds = mapped("clippy.jsonl");
        assert!(
            ds.iter().any(|d| d.kind == "lint:clippy::unwrap_used"),
            "{ds:?}"
        );
        assert!(ds.iter().all(|d| d.status == Status::Fail));
    }

    #[test]
    fn maps_macro_expansion_span_to_call_site() {
        let mut v = fixture("exp.jsonl").remove(0);
        // Make the primary span lie outside the workspace, as for a token the macro made itself.
        v["message"]["spans"][0]["file_name"] = Value::from("/outside/kontra-macros/src/lib.rs");
        v["message"]["spans"][0]["line_start"] = Value::from(99);
        let d = map_compiler_message(&v, root()).unwrap();
        let s = d.span.unwrap();
        assert_eq!((s.file.as_str(), s.line, s.col), ("src/lib.rs", 3, 1));
    }

    #[test]
    fn ignores_warnings_and_artifacts() {
        let exp = fixture("exp.jsonl");
        assert!(
            map_compiler_message(&exp[1], root()).is_none(),
            "failure-note"
        );
        let artifact = serde_json::json!({"reason": "compiler-artifact"});
        assert!(map_compiler_message(&artifact, root()).is_none());
        let mut warning = exp[0].clone();
        warning["message"]["level"] = Value::from("warning");
        assert!(map_compiler_message(&warning, root()).is_none());
        let aborting = serde_json::json!({"reason": "compiler-message", "message": {"level": "error", "message": "aborting due to 2 previous errors", "spans": [], "children": [], "code": null}});
        assert!(map_compiler_message(&aborting, root()).is_none());
    }

    #[test]
    fn clippy_lints_only_the_target() {
        let args = clippy_args("ringbuf");
        assert!(args.contains(&"--no-deps".to_string()), "{args:?}");
        let sep = args.iter().position(|a| a == "--").unwrap();
        assert!(args[..sep].contains(&"ringbuf".to_string()));
        assert!(args[sep..].contains(&"clippy::unwrap_used".to_string()));
    }

    #[test]
    fn clippy_link_is_not_a_hint() {
        let mut v = fixture("clippy.jsonl")
            .into_iter()
            .find(|v| v["message"]["code"]["code"] == "clippy::unwrap_used")
            .unwrap();
        v["message"]["children"] = serde_json::json!([{"level": "help", "message": "for further information visit https://example"}]);
        let d = map_compiler_message(&v, root()).unwrap();
        assert!(!d.hint.starts_with("for further information"), "{}", d.hint);
    }

    #[test]
    fn spanless_error_is_kept() {
        let e = serde_json::json!({"reason": "compiler-message", "message": {"level": "error", "message": "linking with `cc` failed", "spans": [], "children": [], "code": null}});
        let d = map_compiler_message(&e, root()).unwrap();
        assert!(d.span.is_none());
        assert_eq!(d.kind, "compile_error");
    }

    #[test]
    fn unsafe_outside_allowlist_fails() {
        let dir = std::env::temp_dir().join(format!("ck-unsafe-{}", std::process::id()));
        let src = dir.join("targets/t/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("a.rs"), "// x\n#![allow(unsafe_code)]\n").unwrap();
        std::fs::write(src.join("b.rs"), "#[expect(unsafe_code)]\nfn f() {}\n").unwrap();
        std::fs::write(src.join("c.rs"), "fn safe() {}\n").unwrap();
        let ds = scan_unsafe(
            &dir,
            &dir.join("targets/t"),
            &["targets/t/src/b.rs".to_string()],
        );
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].kind, "unsafe_not_allowlisted");
        let s = ds[0].span.as_ref().unwrap();
        assert_eq!((s.file.as_str(), s.line), ("targets/t/src/a.rs", 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

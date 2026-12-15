//! `ck context <fn>`: the slice an editor of one function needs — its contracts, its type's
//! invariants, its callees' contracts (never their bodies), and bug classes seen in its crate.
use kontra_core::ir::{Callee, Clause, CrateIr, FnIr};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::Path;

#[derive(Deserialize, Debug, Clone)]
pub struct BugEntry {
    pub target: String,
    pub class: String,
}

#[derive(Serialize, Debug)]
pub struct ContextView {
    pub function: FnIr,
    pub type_invariants: Vec<Clause>,
    pub callees: Vec<(Callee, Option<FnIr>)>,
    pub bug_classes: Vec<String>,
}

#[derive(Deserialize)]
struct BugFile {
    #[serde(default)]
    bug: Vec<BugEntry>,
}

/// Read `bugs/list/*.toml`. A missing directory is an empty list.
///
/// # Errors
/// An unreadable or invalid list file.
pub fn read_bug_lists(root: &Path) -> Result<Vec<BugEntry>, String> {
    let Ok(entries) = std::fs::read_dir(root.join("bugs/list")) else {
        return Ok(vec![]);
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let f: BugFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        out.extend(f.bug);
    }
    Ok(out)
}

fn segments_end_with(path: &str, query: &str) -> bool {
    let p: Vec<&str> = path.split("::").collect();
    let q: Vec<&str> = query.split("::").collect();
    q.len() <= p.len() && p[p.len() - q.len()..] == q[..]
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != *cb);
            cur.push(sub.min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// # Errors
/// No function matches (lists the closest five), or several do (lists them).
pub fn context(
    irs: &[CrateIr],
    bug_lists: &[BugEntry],
    query: &str,
) -> Result<ContextView, String> {
    let all: Vec<&FnIr> = irs.iter().flat_map(|ir| &ir.functions).collect();
    let matches: Vec<&FnIr> = all
        .iter()
        .copied()
        .filter(|f| segments_end_with(&f.path, query))
        .collect();
    let function = match matches.as_slice() {
        [one] => (*one).clone(),
        [] => {
            let mut near: Vec<(usize, &str)> = all
                .iter()
                .map(|f| {
                    let tail_len = query.split("::").count();
                    let segs: Vec<&str> = f.path.split("::").collect();
                    let tail = segs[segs.len().saturating_sub(tail_len)..].join("::");
                    (levenshtein(&tail, query), f.path.as_str())
                })
                .collect();
            near.sort();
            let names: Vec<&str> = near.iter().take(5).map(|(_, p)| *p).collect();
            return Err(format!(
                "no function matches `{query}`; closest: {}",
                names.join(", ")
            ));
        }
        many => {
            let names: Vec<&str> = many.iter().map(|f| f.path.as_str()).collect();
            return Err(format!("`{query}` is ambiguous: {}", names.join(", ")));
        }
    };
    let owner = function.path.rsplit_once("::").map_or("", |(o, _)| o);
    let type_invariants = irs
        .iter()
        .flat_map(|ir| &ir.types)
        .filter(|t| t.path == owner)
        .flat_map(|t| t.invariants.clone())
        .collect();
    let callees = function
        .callees
        .iter()
        .map(|c| {
            (
                c.clone(),
                c.resolved
                    .as_ref()
                    .and_then(|r| all.iter().find(|f| &f.path == r).map(|f| (*f).clone())),
            )
        })
        .collect();
    let krate = function.path.split("::").next().unwrap_or("");
    let mut bug_classes: Vec<String> = bug_lists
        .iter()
        .filter(|b| b.target == krate || b.target.starts_with(&format!("{krate}-")))
        .map(|b| b.class.clone())
        .collect();
    bug_classes.sort();
    bug_classes.dedup();
    Ok(ContextView {
        function,
        type_invariants,
        callees,
        bug_classes,
    })
}

fn clause_line(out: &mut String, indent: &str, c: &Clause) {
    let label = c.id.split_once('#').map_or(c.id.as_str(), |(_, l)| l);
    let source = c
        .source
        .as_ref()
        .map(|s| format!("  [source: {s}]"))
        .unwrap_or_default();
    let _ = writeln!(out, "{indent}{label}  {}{source}", c.expr);
}

#[must_use]
pub fn render_text(v: &ContextView) -> String {
    let mut out = String::new();
    let f = &v.function;
    let _ = writeln!(out, "fn {}  {}:{}", f.path, f.span.file, f.span.line);
    if f.clauses.is_empty() {
        let _ = writeln!(out, "  (no contracts)");
    }
    for c in &f.clauses {
        clause_line(&mut out, "  ", c);
    }
    if !v.type_invariants.is_empty() {
        let owner = f.path.rsplit_once("::").map_or("", |(o, _)| o);
        let _ = writeln!(out, "invariants of {owner}:");
        for c in &v.type_invariants {
            clause_line(&mut out, "  ", c);
        }
    }
    if !v.callees.is_empty() {
        let _ = writeln!(out, "callees:");
        for (c, target) in &v.callees {
            match target {
                Some(t) if t.clauses.is_empty() => {
                    let _ = writeln!(out, "  {} (no contracts)", t.path);
                }
                Some(t) => {
                    let _ = writeln!(out, "  {}", t.path);
                    for cl in &t.clauses {
                        clause_line(&mut out, "    ", cl);
                    }
                }
                None => {
                    let _ = writeln!(out, "  unresolved: {}", c.name);
                }
            }
        }
    }
    if !v.bug_classes.is_empty() {
        let krate = f.path.split("::").next().unwrap_or("");
        let _ = writeln!(
            out,
            "bug classes seen in {krate}: {}",
            v.bug_classes.join(", ")
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kontra_core::ir::{Callee, Clause, ClauseKind, CrateIr, Expr, FnIr, Span, TypeIr};

    fn span() -> Span {
        Span {
            file: "targets/rb/src/lib.rs".into(),
            line: 40,
            col: 5,
        }
    }
    fn clause(id: &str, kind: ClauseKind, e: &str, source: Option<&str>) -> Clause {
        Clause {
            id: id.into(),
            kind,
            expr: Expr::Var(e.into()),
            span: span(),
            source: source.map(Into::into),
        }
    }
    fn f(path: &str, clauses: Vec<Clause>, callees: Vec<Callee>) -> FnIr {
        FnIr {
            path: path.into(),
            span: span(),
            params: vec![],
            ret_ty: None,
            clauses,
            callees,
            is_pure: false,
        }
    }
    fn irs() -> Vec<CrateIr> {
        vec![CrateIr {
            inv_checks: Default::default(),
            crate_name: "rb".into(),
            functions: vec![
                f(
                    "rb::RingBuf::push",
                    vec![clause(
                        "rb::RingBuf::push#requires.0",
                        ClauseKind::Requires,
                        "not_full",
                        Some("DS §4"),
                    )],
                    vec![
                        Callee {
                            name: "free".into(),
                            resolved: Some("rb::RingBuf::free".into()),
                        },
                        Callee {
                            name: "mystery".into(),
                            resolved: None,
                        },
                    ],
                ),
                f(
                    "rb::RingBuf::free",
                    vec![clause(
                        "rb::RingBuf::free#ensures.0",
                        ClauseKind::Ensures,
                        "free_ok",
                        None,
                    )],
                    vec![],
                ),
                f("rb::RingBuf::pop", vec![], vec![]),
                f("rb::other::pop", vec![], vec![]),
            ],
            types: vec![TypeIr {
                path: "rb::RingBuf".into(),
                span: span(),
                invariants: vec![clause(
                    "rb::RingBuf#invariant.0",
                    ClauseKind::Invariant,
                    "head_lt_cap",
                    None,
                )],
            }],
        }]
    }
    fn bugs() -> Vec<BugEntry> {
        vec![
            BugEntry {
                target: "rb".into(),
                class: "wrong_wrap".into(),
            },
            BugEntry {
                target: "rb-spsc".into(),
                class: "torn_update".into(),
            },
            BugEntry {
                target: "rb".into(),
                class: "wrong_wrap".into(),
            },
            BugEntry {
                target: "sht40".into(),
                class: "early_read".into(),
            },
        ]
    }

    #[test]
    fn suffix_match_unique() {
        let v = context(&irs(), &bugs(), "RingBuf::push").unwrap();
        assert_eq!(v.function.path, "rb::RingBuf::push");
        assert_eq!(
            context(&irs(), &bugs(), "push").unwrap().function.path,
            "rb::RingBuf::push"
        );
        assert!(
            context(&irs(), &bugs(), "sh").is_err(),
            "segments, not substrings"
        );
    }

    #[test]
    fn ambiguous_lists_candidates() {
        let e = context(&irs(), &bugs(), "pop").unwrap_err();
        assert!(
            e.contains("rb::RingBuf::pop") && e.contains("rb::other::pop"),
            "{e}"
        );
    }

    #[test]
    fn unknown_suggests_closest() {
        let e = context(&irs(), &bugs(), "RingBuf::psh").unwrap_err();
        assert!(e.contains("rb::RingBuf::push"), "{e}");
    }

    #[test]
    fn shows_callee_contracts_not_bodies() {
        let v = context(&irs(), &bugs(), "push").unwrap();
        assert_eq!(v.type_invariants.len(), 1);
        assert_eq!(v.callees.len(), 2);
        assert_eq!(v.callees[0].1.as_ref().unwrap().path, "rb::RingBuf::free");
        assert!(v.callees[1].1.is_none());
        let text = render_text(&v);
        assert!(text.contains("ensures.0  free_ok"), "{text}");
        assert!(text.contains("unresolved: mystery"), "{text}");
        assert!(text.contains("invariant.0  head_lt_cap"), "{text}");
    }

    #[test]
    fn shows_sources_and_bug_classes() {
        let v = context(&irs(), &bugs(), "push").unwrap();
        assert_eq!(v.bug_classes, ["torn_update", "wrong_wrap"]);
        let text = render_text(&v);
        assert!(
            text.starts_with("fn rb::RingBuf::push  targets/rb/src/lib.rs:40\n"),
            "{text}"
        );
        assert!(
            text.contains("requires.0  not_full  [source: DS §4]"),
            "{text}"
        );
        assert!(
            text.contains("bug classes seen in rb: torn_update, wrong_wrap"),
            "{text}"
        );
    }
}

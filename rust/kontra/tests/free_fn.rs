#![cfg(feature = "kontra")]
use kontra::contract;
use kontra::rt::{Violation, capture};

#[contract(requires = x < 100, ensures = ret == x + 1)]
fn inc(x: u32) -> u32 {
    x + 1
}

#[contract(ensures = ret == x + 1)]
fn inc_bad(x: u32) -> u32 {
    x + 2
}

#[contract(requires = v.len() > 0, ensures = v.len() == old(v.len()) + 1, id = "grows")]
fn push_one(v: &mut Vec<u8>) {
    v.push(0)
}

#[contract(ensures = ret.is_err() -> x == 0)]
fn early_return(x: u32) -> Result<u32, ()> {
    if x == 0 {
        return Err(());
    }
    Ok(x)
}

fn only(vs: Vec<Violation>) -> Violation {
    assert_eq!(vs.len(), 1, "{vs:?}");
    vs.into_iter().next().unwrap()
}

#[test]
fn passing_contract_is_silent() {
    let (vs, panicked) = capture(|| assert_eq!(inc(1), 2));
    assert!(vs.is_empty() && !panicked);
    let (vs, _) = capture(|| early_return(0));
    assert!(vs.is_empty());
}

#[test]
fn requires_violation_recorded() {
    let v = only(capture(|| inc(100)).0);
    assert_eq!(v.contract_id, "free_fn::inc#requires.0");
    assert_eq!(v.kind, "requires");
    assert_eq!(v.function, "free_fn::inc");
    assert_eq!(v.expr, "x < 100");
    assert_eq!(v.inputs, vec![("x".to_string(), "100".to_string())]);
    assert_eq!(v.test.as_deref(), Some("requires_violation_recorded"));
}

#[test]
fn ensures_violation_recorded() {
    let v = only(capture(|| inc_bad(1)).0);
    assert_eq!(v.contract_id, "free_fn::inc_bad#ensures.0");
    assert_eq!(v.kind, "ensures");
    assert_eq!(v.expr, "ret == x + 1");
}

#[test]
fn old_snapshot_and_id_override() {
    let mut v = vec![1u8];
    let (vs, _) = capture(|| push_one(&mut v));
    assert!(vs.is_empty(), "{vs:?}");
    let mut empty = Vec::new();
    let w = only(capture(|| push_one(&mut empty)).0);
    assert_eq!(w.contract_id, "free_fn::push_one#requires.0");
}

#[test]
fn line_points_at_clause() {
    let v = only(capture(|| inc(100)).0);
    let src = include_str!("free_fn.rs");
    let (idx, line) = src
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("requires = x < 100"))
        .unwrap();
    assert_eq!(v.line as usize, idx + 1);
    assert_eq!(v.col as usize, line.find("x < 100").unwrap() + 1);
    assert!(v.file.ends_with("tests/free_fn.rs"), "{}", v.file);
}

#[test]
fn ui() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}

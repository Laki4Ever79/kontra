use kontra_core::ir::{ClauseKind, CrateIr, FnIr};
use kontra_core::report::{Status, Tier};
use kontra_extract::{check_purity, extract_crate};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn ir() -> CrateIr {
    extract_crate(&root().join("fixture"), &root()).expect("extract fixture")
}

fn func<'a>(ir: &'a CrateIr, path: &str) -> &'a FnIr {
    ir.functions
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| {
            panic!(
                "{path} not in {:?}",
                ir.functions.iter().map(|f| &f.path).collect::<Vec<_>>()
            )
        })
}

/// 1-based (line, col) of the first occurrence of `needle` in a fixture file.
fn locate(file: &str, needle: &str) -> (u32, u32) {
    let src = std::fs::read_to_string(root().join("fixture").join(file)).unwrap();
    let (i, l) = src
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains(needle))
        .unwrap();
    ((i + 1) as u32, (l.find(needle).unwrap() + 1) as u32)
}

#[test]
fn module_paths_match_module_path_macro() {
    let ir = ir();
    assert_eq!(ir.crate_name, "fixture");
    func(&ir, "fixture::f");
    func(&ir, "fixture::inline_mod::k");
    func(&ir, "fixture::deep::h");
    func(&ir, "fixture::inner::Counter::inc");
    assert!(
        ir.functions.iter().all(|f| f.path != "fixture::tests::get"),
        "cfg(test) modules are skipped"
    );
}

#[test]
fn ids_match_macro_scheme() {
    let ir = ir();
    let inc = func(&ir, "fixture::inner::Counter::inc");
    let ids: Vec<&str> = inc.clauses.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "fixture::inner::Counter::inc#requires.0",
            "fixture::inner::Counter::inc#ensures.0"
        ]
    );
    assert_eq!(inc.clauses[1].kind, ClauseKind::Ensures);
    assert_eq!(
        inc.clauses[1].expr.to_string(),
        "self.get() == old(self.get()) + 1"
    );
    assert_eq!(
        func(&ir, "fixture::inner::Counter::touch").clauses[0].id,
        "fixture::inner::Counter::touch#bounded"
    );
    let ty = ir
        .types
        .iter()
        .find(|t| t.path == "fixture::inner::Counter")
        .unwrap();
    assert_eq!(ty.invariants[0].id, "fixture::inner::Counter#invariant.0");
    assert!(func(&ir, "fixture::inner::Counter::get").is_pure);
    assert!(!func(&ir, "fixture::inner::Counter::mutate_stuff").is_pure);
}

#[test]
fn spans_point_at_clause() {
    let ir = ir();
    let c = &func(&ir, "fixture::f").clauses[0];
    let (line, col) = locate("src/lib.rs", "x < 100");
    assert_eq!((c.span.line, c.span.col), (line, col));
    assert_eq!(c.span.file, "fixture/src/lib.rs");
    let h = &func(&ir, "fixture::deep::h").clauses[0];
    assert_eq!(h.span.file, "fixture/src/deep/mod.rs");
}

#[test]
fn params_and_return_type() {
    let ir = ir();
    let f = func(&ir, "fixture::f");
    assert_eq!(f.params[0].name, "x");
    assert_eq!(f.params[0].ty, "u32");
    assert_eq!(f.ret_ty.as_deref(), Some("u32"));
    assert_eq!(
        func(&ir, "fixture::inner::Counter::inc").params[0].name,
        "self"
    );
}

#[test]
fn callees_resolved_and_unresolved() {
    let ir = ir();
    let inc = func(&ir, "fixture::inner::Counter::inc");
    let get = inc.callees.iter().find(|c| c.name == "get").unwrap();
    assert_eq!(
        get.resolved.as_deref(),
        Some("fixture::inner::Counter::get")
    );
    let bb = inc.callees.iter().find(|c| c.name == "black_box").unwrap();
    assert_eq!(bb.resolved, None);
}

#[test]
fn impure_call_is_unknown() {
    let diags = check_purity(&ir());
    assert_eq!(diags.len(), 1, "{diags:?}");
    let d = &diags[0];
    assert_eq!(d.tier, Tier::Contracts);
    assert_eq!(d.status, Status::Unknown);
    assert_eq!(d.kind, "unverified_call_in_contract");
    assert_eq!(
        d.contract_id.as_deref(),
        Some("fixture::inner::Counter::touch#bounded")
    );
    assert!(d.message.contains("mutate_stuff"));
}

#[test]
fn path_attribute_is_error() {
    let err = extract_crate(&root().join("badpath"), &root()).unwrap_err();
    assert!(err.message.contains("#[path]"), "{}", err.message);
}

#[test]
fn contract_in_impl_without_checked_is_an_error() {
    let err = extract_crate(&root().join("unchecked_impl"), &root()).unwrap_err();
    assert!(err.message.contains("#[checked]"), "{}", err.message);
    assert!(err.message.contains("P::make"), "{}", err.message);
}

#[test]
fn invariant_check_points_are_recorded() {
    let ir = ir();
    let get = |p: &str| ir.inv_checks.get(p).map(String::as_str);
    assert_eq!(get("fixture::inner::Counter::at"), Some("ret"));
    assert_eq!(get("fixture::inner::Counter::get"), Some("entry"));
    assert_eq!(get("fixture::inner::Counter::inc"), Some("entry_exit"));
}

#[test]
fn unchecked_impl_of_invariant_type_is_an_error() {
    let err = extract_crate(&root().join("unchecked_inv"), &root()).unwrap_err();
    assert!(err.message.contains("Q"), "{}", err.message);
    assert!(err.message.contains("#[checked]"), "{}", err.message);
}

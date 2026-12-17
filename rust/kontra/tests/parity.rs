//! The macro (runtime) and the extractor (static) must name the same contract at the same place.
#![cfg(feature = "kontra")]
use kontra::rt::capture;
use std::path::Path;

mod inner {
    include!("../../kontra-extract/tests/fixture/src/inner.rs");
}

#[test]
fn runtime_and_extracted_clause_agree() {
    let mut c = inner::Counter::at(10);
    let (vs, _) = capture(|| c.inc());
    assert_eq!(vs.len(), 1, "{vs:?}");
    let v = &vs[0];

    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kontra-extract/tests");
    let ir = kontra_extract::extract_crate(&tests.join("fixture"), &tests).unwrap();
    let clause = ir
        .functions
        .iter()
        .flat_map(|f| &f.clauses)
        .find(|c| c.id == "fixture::inner::Counter::inc#requires.0")
        .unwrap();

    assert_eq!(v.contract_id, "parity::inner::Counter::inc#requires.0");
    let tail = |id: &str| id.split_once("inner::").unwrap().1.to_string();
    assert_eq!(tail(&v.contract_id), tail(&clause.id));
    assert_eq!((v.line, v.col), (clause.span.line, clause.span.col));
    assert!(v.file.ends_with("fixture/src/inner.rs"), "{}", v.file);
    assert_eq!(v.expr, clause.expr.to_string());
}

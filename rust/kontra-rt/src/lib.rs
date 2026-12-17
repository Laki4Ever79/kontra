//! Runtime support for generated contract checks (host only, behind a target's `kontra` feature).
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Environment variable naming the JSON-lines file violations are appended to.
pub const REPORT_ENV: &str = "KONTRA_REPORT";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Violation {
    pub contract_id: String,
    /// `requires`, `ensures` or `invariant`.
    pub kind: String,
    pub function: String,
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub expr: String,
    pub inputs: Vec<(String, String)>,
    /// The libtest test that hit it (libtest names each test's thread after the test).
    pub test: Option<String>,
}

/// Append one violation as a JSON line to `path`.
///
/// # Errors
/// Any I/O error opening or writing the file.
pub fn record_to(path: &Path, v: &Violation) -> std::io::Result<()> {
    let mut line = serde_json::to_string(v).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(line.as_bytes())?;
    f.flush()
}

thread_local! {
    static CAPTURE: std::cell::RefCell<Option<Vec<Violation>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f`, collecting every violation raised on this thread instead of only panicking out.
/// Returns the violations and whether `f` panicked (a violation always panics).
pub fn capture<R>(f: impl FnOnce() -> R) -> (Vec<Violation>, bool) {
    let saved = CAPTURE.with(|c| c.replace(Some(Vec::new())));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    let got = CAPTURE.with(|c| c.replace(saved)).unwrap_or_default();
    (got, result.is_err())
}

/// Record a violation (to `path` if given, and to an active `capture`) and panic.
pub fn violation_at(path: Option<&Path>, mut v: Violation) -> ! {
    v.test = std::thread::current()
        .name()
        .filter(|n| *n != "main")
        .map(str::to_string);
    CAPTURE.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut() {
            list.push(v.clone());
        }
    });
    if let Some(p) = path
        && let Err(e) = record_to(p, &v)
    {
        eprintln!("kontra: could not write violation to {}: {e}", p.display());
    }
    panic!("kontra violation: {}: {}", v.contract_id, v.expr);
}

/// Record a violation to `$KONTRA_REPORT` (if set) and panic. Called by generated code.
pub fn violation(v: Violation) -> ! {
    let path = std::env::var_os(REPORT_ENV).map(PathBuf::from);
    violation_at(path.as_deref(), v)
}

#[doc(hidden)]
pub struct DbgWrap<'a, T: ?Sized>(pub &'a T);

#[doc(hidden)]
pub trait ViaDebug {
    fn kontra_dbg(&self) -> String;
}
impl<T: Debug + ?Sized> ViaDebug for DbgWrap<'_, T> {
    fn kontra_dbg(&self) -> String {
        format!("{:?}", self.0)
    }
}

#[doc(hidden)]
pub trait ViaOpaque {
    fn kontra_dbg(&self) -> String;
}
impl<T: ?Sized> ViaOpaque for &DbgWrap<'_, T> {
    fn kontra_dbg(&self) -> String {
        format!("<opaque: {}>", std::any::type_name::<T>())
    }
}

/// `{:?}` of the value when its type is `Debug`, else `<opaque: TYPE>` (autoref specialization).
#[macro_export]
macro_rules! dbg_any {
    ($e:expr) => {{
        #[allow(unused_imports)]
        use $crate::{ViaDebug as _, ViaOpaque as _};
        (&$crate::DbgWrap(&$e)).kontra_dbg()
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::catch_unwind;

    fn sample(id: &str) -> Violation {
        Violation {
            contract_id: id.into(),
            kind: "requires".into(),
            function: "m::f".into(),
            file: "src/lib.rs".into(),
            line: 3,
            col: 5,
            expr: "x < 100".into(),
            inputs: vec![("x".into(), "100".into())],
            test: None,
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("kontra-rt-{}-{name}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn violation_appends_jsonl() {
        let p = scratch("one");
        let p2 = p.clone();
        let r = catch_unwind(move || violation_at(Some(&p2), sample("m::f#requires.0")));
        let msg = r.unwrap_err().downcast::<String>().unwrap();
        assert_eq!(*msg, "kontra violation: m::f#requires.0: x < 100");
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1);
        let v: Violation = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v.contract_id, "m::f#requires.0");
        assert_eq!(v.test.as_deref(), Some("tests::violation_appends_jsonl"));
    }

    #[test]
    fn two_violations_two_lines() {
        let p = scratch("two");
        for id in ["a#requires.0", "b#ensures.0"] {
            let p2 = p.clone();
            let _ = catch_unwind(move || violation_at(Some(&p2), sample(id)));
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 2);
    }

    #[test]
    fn no_report_path_still_panics() {
        assert!(catch_unwind(|| violation_at(None, sample("x#requires.0"))).is_err());
    }

    #[test]
    fn capture_collects_violations() {
        let (vs, panicked) = capture(|| violation_at(None, sample("c#ensures.0")));
        assert!(panicked);
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].contract_id, "c#ensures.0");
        let (vs, panicked) = capture(|| 1 + 1);
        assert!(!panicked && vs.is_empty());
        // Nested captures do not leak into the outer one.
        let (outer, _) = capture(|| {
            let (inner, _) = capture(|| violation_at(None, sample("in#requires.0")));
            assert_eq!(inner.len(), 1);
        });
        assert!(outer.is_empty());
    }

    #[test]
    fn dbg_any_debug_and_opaque() {
        struct NoDebug;
        assert_eq!(dbg_any!(3u8), "3");
        assert_eq!(dbg_any!([1u8, 2]), "[1, 2]");
        let s = dbg_any!(NoDebug);
        assert!(s.starts_with("<opaque: ") && s.contains("NoDebug"), "{s}");
    }
}

#![cfg(feature = "kontra")]
use kontra::rt::{Violation, capture};
use kontra::{checked, contract, invariant, pure};

#[invariant(self.n <= 10)]
struct Counter {
    n: u32,
}

#[checked]
impl Counter {
    pub fn new() -> Self {
        Counter { n: 0 }
    }
    #[pure]
    pub fn get(&self) -> u32 {
        self.n
    }
    #[contract(requires = self.get() < 10, ensures = self.get() == old(self.get()) + 1)]
    pub fn inc(&mut self) {
        self.n += 1
    }
    pub fn break_it(&mut self) {
        self.n = 11
    }
    fn break_privately(&mut self) {
        self.n = 99
    }
    pub fn break_and_restore(&mut self) {
        self.break_privately();
        self.n = 0
    }
}

#[invariant(self.n > 0, id = "positive")]
struct Bad {
    n: u32,
}

#[checked]
impl Bad {
    pub fn new() -> Self {
        Bad { n: 0 }
    }
}

#[invariant(self.0 < CAP)]
struct Gen<const CAP: usize>(usize);

#[checked]
impl<const CAP: usize> Gen<CAP> {
    pub fn set(&mut self, v: usize) {
        self.0 = v
    }
}

fn only(vs: Vec<Violation>) -> Violation {
    assert_eq!(vs.len(), 1, "{vs:?}");
    vs.into_iter().next().unwrap()
}

#[test]
fn passing_methods_are_silent() {
    let (vs, _) = capture(|| {
        let mut c = Counter::new();
        c.inc();
        c.inc();
        assert_eq!(c.get(), 2);
    });
    assert!(vs.is_empty(), "{vs:?}");
}

#[test]
fn method_ids_include_type() {
    let mut c = Counter { n: 10 };
    let v = only(capture(|| c.inc()).0);
    assert_eq!(v.contract_id, "methods::Counter::inc#requires.0");
    assert_eq!(v.function, "methods::Counter::inc");
}

#[test]
fn invariant_checked_on_exit() {
    let mut c = Counter::new();
    let v = only(capture(|| c.break_it()).0);
    assert_eq!(v.contract_id, "methods::Counter#invariant.0");
    assert_eq!(v.kind, "invariant");
    assert_eq!(v.function, "methods::Counter::break_it");
    assert_eq!(v.expr, "self.n <= 10");
}

#[test]
fn invariant_checked_on_entry() {
    let c = Counter { n: 50 };
    let v = only(capture(|| c.get()).0);
    assert_eq!(v.contract_id, "methods::Counter#invariant.0");
    assert_eq!(v.function, "methods::Counter::get");
}

#[test]
fn private_methods_not_checked() {
    let mut c = Counter::new();
    let (vs, _) = capture(|| c.break_and_restore());
    assert!(vs.is_empty(), "{vs:?}");
}

#[test]
fn constructor_checked_on_ret() {
    let v = only(capture(Bad::new).0);
    assert_eq!(v.contract_id, "methods::Bad#positive");
    assert_eq!(v.function, "methods::Bad::new");
}

#[test]
fn generic_type_invariant() {
    let mut g: Gen<4> = Gen(0);
    let v = only(capture(|| g.set(4)).0);
    assert_eq!(v.contract_id, "methods::Gen#invariant.0");
}

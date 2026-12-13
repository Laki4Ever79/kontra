use kontra::{checked, contract, invariant, pure};

#[invariant(self.n <= 10)]
pub struct Counter {
    n: u32,
}

#[checked]
impl Counter {
    pub fn at(n: u32) -> Self {
        Counter { n }
    }
    #[pure]
    pub fn get(&self) -> u32 {
        self.n
    }
    pub fn mutate_stuff(&self) -> u32 {
        self.n
    }
    #[contract(requires = self.get() < 10, ensures = self.get() == old(self.get()) + 1)]
    pub fn inc(&mut self) {
        let _ = self.get();
        core::hint::black_box(());
        self.n += 1
    }
    #[contract(ensures = self.mutate_stuff() <= 10, id = "bounded")]
    pub fn touch(&self) {}
}

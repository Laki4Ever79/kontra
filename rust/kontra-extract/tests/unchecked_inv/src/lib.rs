#[kontra::invariant(self.v < 10)]
pub struct Q {
    v: u8,
}

impl Q {
    pub fn bump(&mut self) {
        self.v += 1;
    }
}

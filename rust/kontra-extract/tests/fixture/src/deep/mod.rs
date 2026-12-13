#[kontra::contract(requires = n > 0, ensures = Some(n) != None)]
pub fn h(n: u8) {}

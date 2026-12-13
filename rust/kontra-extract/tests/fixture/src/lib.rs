mod deep;
mod inner;

pub mod inline_mod {
    pub fn k() {}
}

#[kontra::contract(requires = x < 100, ensures = ret == x + 1)]
pub fn f(x: u32) -> u32 {
    x + 1
}

#[cfg(test)]
mod tests {
    pub fn get() {}
}

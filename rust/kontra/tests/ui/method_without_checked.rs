struct S;
impl S {
    #[kontra::contract(requires = true)]
    fn f(&self) {}
}
fn main() {}

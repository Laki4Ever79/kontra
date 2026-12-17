pub struct P;

impl P {
    #[kontra::contract(requires = x > 0)]
    pub fn make(x: u8) -> P {
        let _ = x;
        P
    }
}

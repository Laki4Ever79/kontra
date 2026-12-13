//! Random operation sequences with no oracle of their own: the contracts are the oracle.
//! This is M1's stand-in for M2's contract-driven generator; it deliberately has no model
//! of a ring buffer, so M5 can measure what contracts add over plain tests.
use proptest::prelude::*;
use ringbuf::RingBuf;

#[derive(Debug, Clone)]
enum Op {
    Push(u8),
    Pop,
    PushSlice(Vec<u8>),
    PopInto(usize),
    Peek,
    Clear,
}

fn op(cap: usize) -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => any::<u8>().prop_map(Op::Push),
        3 => Just(Op::Pop),
        2 => proptest::collection::vec(any::<u8>(), 0..=2 * cap).prop_map(Op::PushSlice),
        2 => (0..=2 * cap).prop_map(Op::PopInto),
        1 => Just(Op::Peek),
        1 => Just(Op::Clear),
    ]
}

fn run<const CAP: usize>(ops: &[Op]) {
    let mut rb: RingBuf<CAP> = RingBuf::new();
    for o in ops {
        match o {
            Op::Push(b) => {
                let _ = rb.push(*b);
            }
            Op::Pop => {
                let _ = rb.pop();
            }
            Op::PushSlice(d) => {
                let _ = rb.push_slice(d);
            }
            Op::PopInto(n) => {
                let mut out = vec![0u8; *n];
                let _ = rb.pop_into(&mut out);
            }
            Op::Peek => {
                let _ = rb.peek();
            }
            Op::Clear => rb.clear(),
        }
        let _ = (
            rb.len(),
            rb.free(),
            rb.is_empty(),
            rb.is_full(),
            rb.capacity(),
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn sequences_cap_1(ops in proptest::collection::vec(op(1), 0..64)) { run::<1>(&ops); }

    #[test]
    fn sequences_cap_3(ops in proptest::collection::vec(op(3), 0..64)) { run::<3>(&ops); }

    #[test]
    fn sequences_cap_8(ops in proptest::collection::vec(op(8), 0..64)) { run::<8>(&ops); }
}

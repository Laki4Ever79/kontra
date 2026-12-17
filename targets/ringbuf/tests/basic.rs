//! Example calls for every method. Under `--features kontra` the contracts check each call.
use ringbuf::{Full, RingBuf};

#[test]
fn push_pop_wraps_around() {
    let mut rb: RingBuf<3> = RingBuf::new();
    for round in 0..5u8 {
        assert_eq!(rb.push(round), Ok(()));
        assert_eq!(rb.push(round + 100), Ok(()));
        assert_eq!(rb.pop(), Some(round));
        assert_eq!(rb.pop(), Some(round + 100));
    }
    assert!(rb.is_empty());
}

#[test]
fn full_buffer_rejects() {
    let mut rb: RingBuf<2> = RingBuf::new();
    rb.push(1).unwrap();
    rb.push(2).unwrap();
    assert!(rb.is_full());
    assert_eq!(rb.push(3), Err(Full));
    assert_eq!(rb.free(), 0);
    assert_eq!(rb.peek(), Some(1));
}

#[test]
fn slices_all_or_nothing_across_the_end() {
    let mut rb: RingBuf<4> = RingBuf::new();
    rb.push_slice(&[1, 2, 3]).unwrap();
    let mut out = [0u8; 2];
    assert_eq!(rb.pop_into(&mut out), 2);
    assert_eq!(out, [1, 2]);
    assert_eq!(rb.push_slice(&[4, 5, 6]), Ok(()));
    assert_eq!(rb.push_slice(&[7]), Err(Full));
    let mut all = [0u8; 8];
    assert_eq!(rb.pop_into(&mut all), 4);
    assert_eq!(all[..4], [3, 4, 5, 6]);
}

#[test]
fn clear_and_capacity_one() {
    let mut rb: RingBuf<1> = RingBuf::new();
    assert_eq!(rb.capacity(), 1);
    rb.push(9).unwrap();
    assert!(rb.is_full() && !rb.is_empty());
    rb.clear();
    assert!(rb.is_empty() && !rb.is_full());
    assert_eq!(rb.len(), 0);
    assert_eq!(rb.pop_into(&mut []), 0);
}

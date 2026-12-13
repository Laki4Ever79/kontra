//! A fixed-capacity byte ring buffer with a single owner (M1). The ISR/task split comes in M1b.
#![cfg_attr(not(any(test, feature = "kontra")), no_std)]
#![allow(clippy::unimplemented)]

use kontra::{checked, contract, invariant, pure};

/// The buffer had no room; nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

/// Bytes live in `buf[head]`, `buf[(head + 1) % CAP]`, ... for `len` bytes, oldest first.
#[invariant(self.head < CAP, self.len <= CAP)]
pub struct RingBuf<const CAP: usize> {
    buf: [u8; CAP],
    head: usize,
    len: usize,
}

#[checked]
impl<const CAP: usize> RingBuf<CAP> {
    #[contract(requires = CAP > 0, ensures = ret.is_empty(), ensures = ret.capacity() == CAP)]
    pub fn new() -> Self {
        unimplemented!()
    }

    #[pure]
    #[contract(ensures = ret == CAP)]
    pub fn capacity(&self) -> usize {
        unimplemented!()
    }

    #[pure]
    #[contract(ensures = ret <= self.capacity())]
    pub fn len(&self) -> usize {
        unimplemented!()
    }

    #[pure]
    #[contract(ensures = ret == (self.len() == 0))]
    pub fn is_empty(&self) -> bool {
        unimplemented!()
    }

    #[pure]
    #[contract(ensures = ret == (self.len() == self.capacity()))]
    pub fn is_full(&self) -> bool {
        unimplemented!()
    }

    #[pure]
    #[contract(ensures = ret == self.capacity() - self.len())]
    pub fn free(&self) -> usize {
        unimplemented!()
    }

    /// The oldest byte, without removing it.
    #[pure]
    #[contract(ensures = ret.is_some() == !self.is_empty())]
    pub fn peek(&self) -> Option<u8> {
        unimplemented!()
    }

    /// Append one byte, or return `Full` and change nothing.
    #[contract(
        ensures = ret.is_err() == old(self.is_full()),
        ensures = ret.is_ok() -> self.len() == old(self.len()) + 1,
        ensures = ret.is_err() -> self.len() == old(self.len()),
        ensures = ret.is_ok() && old(self.is_empty()) -> self.peek() == Some(b),
        ensures = !old(self.is_empty()) -> self.peek() == old(self.peek()),
    )]
    pub fn push(&mut self, b: u8) -> Result<(), Full> {
        unimplemented!()
    }

    /// Remove and return the oldest byte.
    #[contract(
        ensures = ret.is_some() == !old(self.is_empty()),
        ensures = ret == old(self.peek()),
        ensures = ret.is_some() -> self.len() == old(self.len()) - 1,
        ensures = ret.is_none() -> self.len() == old(self.len()),
    )]
    pub fn pop(&mut self) -> Option<u8> {
        unimplemented!()
    }

    /// Append all of `data`, or return `Full` and change nothing (all-or-nothing).
    #[contract(
        ensures = ret.is_ok() == (data.len() <= old(self.free())),
        ensures = ret.is_ok() -> self.len() == old(self.len()) + data.len(),
        ensures = ret.is_err() -> self.len() == old(self.len()),
        ensures = ret.is_ok() && old(self.is_empty()) && !data.is_empty() -> self.peek() == Some(data[0]),
        ensures = !old(self.is_empty()) -> self.peek() == old(self.peek()),
    )]
    pub fn push_slice(&mut self, data: &[u8]) -> Result<(), Full> {
        unimplemented!()
    }

    /// Move up to `out.len()` oldest bytes into `out`, returning how many were moved.
    #[contract(
        ensures = ret == out.len().min(old(self.len())),
        ensures = self.len() == old(self.len()) - ret,
        ensures = ret > 0 -> Some(out[0]) == old(self.peek()),
    )]
    pub fn pop_into(&mut self, out: &mut [u8]) -> usize {
        unimplemented!()
    }

    #[contract(ensures = self.is_empty())]
    pub fn clear(&mut self) {
        unimplemented!()
    }
}

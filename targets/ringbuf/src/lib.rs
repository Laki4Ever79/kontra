//! A fixed-capacity byte ring buffer with a single owner (M1). The ISR/task split comes in M1b.
#![cfg_attr(not(any(test, feature = "kontra")), no_std)]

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
        RingBuf {
            buf: [0; CAP],
            head: 0,
            len: 0,
        }
    }

    #[pure]
    #[contract(ensures = ret == CAP)]
    pub fn capacity(&self) -> usize {
        CAP
    }

    #[pure]
    #[contract(ensures = ret <= self.capacity())]
    pub fn len(&self) -> usize {
        self.len
    }

    #[pure]
    #[contract(ensures = ret == (self.len() == 0))]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[pure]
    #[contract(ensures = ret == (self.len() == self.capacity()))]
    pub fn is_full(&self) -> bool {
        self.len == CAP
    }

    #[pure]
    #[contract(ensures = ret == self.capacity() - self.len())]
    pub fn free(&self) -> usize {
        CAP - self.len
    }

    /// The oldest byte, without removing it.
    #[pure]
    #[contract(ensures = ret.is_some() == !self.is_empty())]
    pub fn peek(&self) -> Option<u8> {
        if self.len == 0 {
            None
        } else {
            self.buf.get(self.head).copied()
        }
    }

    /// The `i`-th oldest byte (`get(0)` is the front), without removing it.
    #[pure]
    #[contract(
        ensures = ret.is_some() == (i < self.len()),
        ensures = i == 0 -> ret == self.peek(),
    )]
    pub fn get(&self, i: usize) -> Option<u8> {
        if i < self.len {
            self.buf.get((self.head + i) % CAP).copied()
        } else {
            None
        }
    }

    /// Append one byte, or return `Full` and change nothing.
    #[contract(
        ensures = ret.is_err() == old(self.is_full()),
        ensures = ret.is_ok() -> self.len() == old(self.len()) + 1,
        ensures = ret.is_err() -> self.len() == old(self.len()),
        ensures = ret.is_ok() && old(self.is_empty()) -> self.peek() == Some(b),
        ensures = !old(self.is_empty()) -> self.peek() == old(self.peek()),
        ensures = ret.is_ok() -> self.get(self.len() - 1) == Some(b),
    )]
    pub fn push(&mut self, b: u8) -> Result<(), Full> {
        if self.len == CAP {
            return Err(Full);
        }
        let tail = (self.head + self.len) % CAP;
        if let Some(slot) = self.buf.get_mut(tail) {
            *slot = b;
        }
        self.len += 1;
        Ok(())
    }

    /// Remove and return the oldest byte.
    #[contract(
        ensures = ret.is_some() == !old(self.is_empty()),
        ensures = ret == old(self.peek()),
        ensures = ret.is_some() -> self.len() == old(self.len()) - 1,
        ensures = ret.is_none() -> self.len() == old(self.len()),
    )]
    pub fn pop(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.head = (self.head + 1) % CAP;
        self.len -= 1;
        Some(b)
    }

    /// Append all of `data`, or return `Full` and change nothing (all-or-nothing).
    #[contract(
        ensures = ret.is_ok() == (data.len() <= old(self.free())),
        ensures = ret.is_ok() -> self.len() == old(self.len()) + data.len(),
        ensures = ret.is_err() -> self.len() == old(self.len()),
        ensures = ret.is_ok() && old(self.is_empty()) && !data.is_empty() -> self.peek() == Some(data[0]),
        ensures = !old(self.is_empty()) -> self.peek() == old(self.peek()),
        ensures = ret.is_ok() && !data.is_empty() -> self.get(self.len() - 1) == Some(data[data.len() - 1]),
    )]
    pub fn push_slice(&mut self, data: &[u8]) -> Result<(), Full> {
        if data.len() > CAP - self.len {
            return Err(Full);
        }
        for &b in data {
            self.push(b)?;
        }
        Ok(())
    }

    /// Move up to `out.len()` oldest bytes into `out`, returning how many were moved.
    #[contract(
        ensures = ret == out.len().min(old(self.len())),
        ensures = self.len() == old(self.len()) - ret,
        ensures = ret > 0 -> Some(out[0]) == old(self.peek()),
    )]
    pub fn pop_into(&mut self, out: &mut [u8]) -> usize {
        let n = out.len().min(self.len);
        for slot in out.iter_mut().take(n) {
            if let Some(b) = self.pop() {
                *slot = b;
            }
        }
        n
    }

    #[contract(ensures = self.is_empty())]
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

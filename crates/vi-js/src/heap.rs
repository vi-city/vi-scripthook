//! The allocator a script's engine is given: Rust's own, counting the bytes it has handed out, so that what an
//! engine holds is known at any time without walking everything it holds.
//!
//! `unsafe`: an allocator is implemented, over the one of `rquickjs`.
#![allow(unsafe_code)]

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use rquickjs::allocator::{Allocator, RustAllocator};

/// The bytes an engine holds. Read from any thread.
#[derive(Clone, Default)]
pub struct Held(Arc<AtomicUsize>);

impl Held {
  pub fn bytes(&self) -> u64 {
    self.0.load(Ordering::Relaxed) as u64
  }
}

pub struct Counting(Held);

impl Counting {
  pub fn new(held: Held) -> Self {
    Self(held)
  }

  fn took(&self, block: *mut u8) {
    if !block.is_null() {
      // SAFETY: the block is not null and has just come from `RustAllocator`.
      let size = unsafe { RustAllocator::usable_size(block) };
      self.0.0.fetch_add(size, Ordering::Relaxed);
    }
  }
}

// SAFETY: every block is `RustAllocator`'s, handed on as it is, so what that one guarantees of a block this one does.
unsafe impl Allocator for Counting {
  fn alloc(&mut self, size: usize) -> *mut u8 {
    let block = RustAllocator.alloc(size);
    self.took(block);
    block
  }

  fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
    let block = RustAllocator.calloc(count, size);
    self.took(block);
    block
  }

  unsafe fn dealloc(&mut self, ptr: *mut u8) {
    // SAFETY: the caller gives a block of this allocator, which is one of `RustAllocator`.
    unsafe {
      self.0.0.fetch_sub(RustAllocator::usable_size(ptr), Ordering::Relaxed);
      RustAllocator.dealloc(ptr);
    }
  }

  unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
    // SAFETY: the caller gives a block of this allocator, which is one of `RustAllocator`.
    let (before, block) = unsafe { (RustAllocator::usable_size(ptr), RustAllocator.realloc(ptr, new_size)) };
    // Refused, the block is as it was.
    if !block.is_null() {
      self.0.0.fetch_sub(before, Ordering::Relaxed);
      self.took(block);
    }
    block
  }

  unsafe fn usable_size(ptr: *mut u8) -> usize {
    // SAFETY: the caller gives a block of this allocator, which is one of `RustAllocator`.
    unsafe { RustAllocator::usable_size(ptr) }
  }
}

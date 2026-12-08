//! The module's heap: a fixed arena inside the fixed linear memory (RFM1-FORMAT.md 6: no `memory.grow`).
//!
//! Everything is allocated at `rfm1_init` (the CA-72's voice allocates nothing once made), so a bump allocator
//! that also reclaims the most recent block is enough. `peak()` reports the high-water mark for `ui_info`.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;

pub const ARENA: usize = 4 << 20;

#[repr(C, align(16))]
struct Arena(UnsafeCell<[u8; ARENA]>);

pub struct Bump {
    arena: Arena,
    at: UnsafeCell<usize>,
    peak: UnsafeCell<usize>,
}

// SAFETY: an .rfm1 runs on one thread (RFM1-FORMAT.md 3: no threads); the host calls one export at a time.
unsafe impl Sync for Bump {}

impl Bump {
    pub const fn new() -> Bump {
        Bump { arena: Arena(UnsafeCell::new([0; ARENA])), at: UnsafeCell::new(0), peak: UnsafeCell::new(0) }
    }

    pub fn peak(&self) -> usize {
        // SAFETY: single-threaded (above).
        unsafe { *self.peak.get() }
    }
}

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: single-threaded (above); the arena outlives every allocation.
        unsafe {
            let base = self.arena.0.get() as *mut u8;
            let at = &mut *self.at.get();
            let start = (base as usize + *at).next_multiple_of(layout.align()) - base as usize;
            let end = start + layout.size();
            if end > ARENA {
                return core::ptr::null_mut();
            }
            *at = end;
            let peak = &mut *self.peak.get();
            if end > *peak {
                *peak = end;
            }
            base.add(start)
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: single-threaded (above). Only the newest block is given back (a stack's discipline).
        unsafe {
            let base = self.arena.0.get() as *mut u8;
            let at = &mut *self.at.get();
            if ptr as usize - base as usize + layout.size() == *at {
                *at = ptr as usize - base as usize;
            }
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: single-threaded (above). The newest block grows in place.
        unsafe {
            let base = self.arena.0.get() as *mut u8;
            let at = &mut *self.at.get();
            let off = ptr as usize - base as usize;
            if off + layout.size() == *at && off + new_size <= ARENA {
                *at = off + new_size;
                let peak = &mut *self.peak.get();
                if *at > *peak {
                    *peak = *at;
                }
                return ptr;
            }
            let new = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
            if !new.is_null() {
                core::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
            }
            new
        }
    }
}

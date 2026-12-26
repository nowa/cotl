//! How much memory each thread asked for: a count of the work of a function that needs no
//! clock.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// The allocator of the system, and a count beside it.
struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

thread_local! {
    static ASKED: Cell<u64> = const { Cell::new(0) };
}

/// The bytes that this thread has asked for since it began, those among them that it gave
/// back.
pub(crate) fn of_this_thread() -> u64 {
    ASKED.with(Cell::get)
}

fn count(bytes: usize) {
    // A thread that ends may ask for memory when its counts are gone.
    let _ = ASKED.try_with(|asked| asked.set(asked.get() + bytes as u64));
}

// SAFETY: each call goes to the allocator of the system with the arguments that it came
// with, and what that one gives is given back. The count asks for no memory: it is a number
// that stands ready when a thread begins and has nothing to be dropped.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller holds to what `alloc` asks for.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller holds to what `alloc_zeroed` asks for.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        // SAFETY: the caller holds to what `realloc` asks for.
        unsafe { System.realloc(at, layout, size) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller holds to what `dealloc` asks for.
        unsafe { System.dealloc(at, layout) }
    }
}

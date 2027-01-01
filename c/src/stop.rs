//! A word that stops what computes, from another thread.

use std::ffi::c_int;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::Value;

use crate::entry::{at, entry, hand, is, place};

/// A handle of the word. What it is given to has its own.
#[derive(Debug)]
pub struct cotl_stop(pub(crate) Arc<AtomicBool>);

/// The word of a handle, where there is one.
///
/// # Safety
///
/// `stop` is NULL or a handle that was not freed.
pub(crate) unsafe fn word(stop: *const cotl_stop) -> Option<Arc<AtomicBool>> {
    // SAFETY: the caller says so.
    unsafe { stop.as_ref() }.map(|stop| stop.0.clone())
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_stop_new(stop: *mut *mut cotl_stop) -> c_int {
    // SAFETY: C gives a place for the handle.
    let work = || unsafe {
        place(stop, "the word")?;
        hand(stop, cotl_stop(Arc::default()));
        Ok((is::DONE, Value::None))
    };
    // SAFETY: nothing is written.
    unsafe { entry(std::ptr::null_mut(), work) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_stop_share(
    stop: *const cotl_stop,
    other: *mut *mut cotl_stop,
) -> c_int {
    // SAFETY: C gives a handle and a place for another one.
    let work = || unsafe {
        place(other, "the word")?;
        hand(other, cotl_stop(at(stop, "the word")?.0.clone()));
        Ok((is::DONE, Value::None))
    };
    // SAFETY: nothing is written.
    unsafe { entry(std::ptr::null_mut(), work) }
}

/// # Safety
///
/// As `cotl.h` says. It allocates nothing and takes no lock, so a signal handler may call it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_stop_set(stop: *const cotl_stop) -> c_int {
    // SAFETY: C gives a handle that was not freed.
    match unsafe { stop.as_ref() } {
        Some(stop) => {
            stop.0.store(true, Ordering::Relaxed);
            is::DONE
        }
        None => is::MISUSE,
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_stop_free(stop: *mut cotl_stop) -> c_int {
    if !stop.is_null() {
        // SAFETY: C gives back what `cotl_stop_new` or `cotl_stop_share` made, once.
        drop(unsafe { Box::from_raw(stop) });
    }
    is::DONE
}

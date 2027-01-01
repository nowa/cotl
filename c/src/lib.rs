//! The C interface of cotl (RFC 0017, "The C interface").
//!
//! It converts what `cotl-core` and `cotl-rules` take and give, and does nothing else: what a
//! file means, what the checker finds, the units and the limits are theirs. `include/cotl.h` is
//! what a program reads, and what each function does stands there.
//!
//! Three rules hold for the code of this crate:
//!
//! - Each function that C calls goes through [`entry::entry`] or [`entry::looked_up`]. A panic
//!   ends there, and never goes on into the program.
//! - A pointer that C gave is read by the functions of [`entry`] and [`value`] alone, and each is
//!   held against NULL first.
//! - No reference to an object is held while a function of the host runs, but the one that
//!   [`entry::Owned`] guards: that function may call anything of this interface.

#![allow(non_camel_case_types, reason = "the names are those of C")]

mod entry;
pub mod file;
pub mod host;
pub mod json;
pub mod rules;
pub mod run;
pub mod stop;
pub mod value;

#[cfg(test)]
mod tests;

/// The version, with a zero behind it.
#[unsafe(no_mangle)]
pub extern "C" fn cotl_version() -> *const std::ffi::c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

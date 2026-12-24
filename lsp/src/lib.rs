//! `cotl lsp`: the language as a server for an editor, by the Language Server Protocol
//! (RFC 0020).
//!
//! [`Server`] is the server without its pipes: it takes the body of a message and
//! gives the messages that it says in return. [`framed`] reads a message from a
//! stream and [`frame`] writes one. How a document is read, at which place and with
//! which files, is the [`Tool`]'s: the tool `cotl` reads as `cotl check` does, and a
//! test hands over texts that it holds.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod answers;
mod json;
mod lines;
mod names;
mod server;
mod tables;
mod tokens;
mod wire;

pub use server::{Server, Tool};
pub use tokens::{MODIFIERS, TYPES};
pub use wire::{Frame, MOST, frame, framed};

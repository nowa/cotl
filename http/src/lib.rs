#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod answer;
mod joined;
mod request;
pub mod server;

pub use answer::{Answer, Asked, HEADS, Header, Part, Reader, Wrong};
pub use joined::joined;
pub use request::{Request, Unfit, is_name, is_value};

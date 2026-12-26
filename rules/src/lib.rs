#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod asked;
mod clock;
mod files;
mod rules;
mod state;

pub use files::{NotRead, Source};
pub use rules::{
    Asker, End, Ended, NoEvent, Now, Occurrence, Output, Rule, RuleFacts, Rules, Setup,
};
pub use state::{State, Unread};

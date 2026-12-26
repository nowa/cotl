#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod asked;
mod clock;
mod files;
mod rules;
mod state;

use cotl_core::Pack;

pub use files::{NotRead, Source};
pub use rules::{
    Asker, End, Ended, NoEvent, Now, Occurrence, Output, Rule, RuleFacts, Rules, Setup, Stored,
};
pub use state::{State, Unread};

/// A pack `clock` with the two events that this crate sets off itself, `clock.at` and
/// `clock.tick`: a host that mounts it has them and gives nothing for them. The one of the
/// crate `cotl-std` has the fact `clock.now` beside them. Its host has to give that, and
/// where it does not, a rule that reads it passes the check and fails as it runs.
pub fn clock() -> Pack {
    Pack::from_json(include_str!("../packs/clock.json")).expect("the pack of this crate")
}

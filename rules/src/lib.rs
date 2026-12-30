#![doc = include_str!("../README.md")]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod asked;
mod clock;
mod files;
mod joining;
mod rules;
mod state;

use cotl_core::Pack;

pub use asked::Missed;
pub use files::{NotRead, Source};
pub use rules::{
    Asker, Awaited, End, Ended, NoEvent, NotStarted, Now, Occurrence, Output, Rule, RuleFacts,
    Rules, Setup, Start, Stored, WhyNot,
};
pub use state::{State, Unread};

/// The pack `clock` of this crate as JSON: what [`clock`] is read from. A host writes it into
/// a file for those who write its rules, beside its place and its own packs, and `cotl check
/// --pack` takes the file. What `cotl describe pack clock` prints is the pack of the tool,
/// which has the fact `clock.now` as well.
pub const CLOCK: &str = include_str!("../packs/clock.json");

/// A pack `clock` with the two events that this crate sets off itself, `clock.at` and
/// `clock.tick`: a host that mounts it has them and gives nothing for them. The one of the
/// crate `cotl-std` has the fact `clock.now` beside them. Its host has to give that, and
/// where it does not, a rule that reads it passes the check and fails as it runs.
pub fn clock() -> Pack {
    Pack::from_json(CLOCK).expect("the pack of this crate")
}

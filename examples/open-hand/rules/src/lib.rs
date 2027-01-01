//! The rules of Open Hand, a card puzzle. Its cards are files of the language cotl, and what such a
//! file may use stands in `pack.json` and `place.json` beside this one.
//!
//! The crate opens no file, reads no clock and speaks to no network: a [`Level`] is made from texts,
//! and a [`Game`] from a level.

mod card;
mod data;
mod game;
mod level;
mod random;
mod solve;
mod table;
mod talk;

pub use card::{Card, Mistake, QUESTIONS, Reach, Waiting, host};
pub use game::{Changes, End, Game, Move, Refused, Step, Way};
pub use level::{Level, STACKS};
pub use solve::{Solved, solve};
pub use table::{Event, HIGHEST, Name, Stack, Table};
pub use talk::Talk;

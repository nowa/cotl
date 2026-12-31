//! The engine: the files that were loaded together as rows of instructions, and the
//! loop that does them.
//!
//! A row is made for each `let` of a file, for the value after `=` of each parameter,
//! for each function, and for what the steps of an action compute: each of its steps
//! that is done as a whole, and each value of a step that waits. What waits is not
//! made into instructions. The steps of a run are done by what the reference does them
//! with as well, which asks for a row where a value is computed or a step is done as a
//! whole.
//!
//! The engine gives what the reference gives: the same value or the same failure, the
//! same facts asked in the same order, and the same units. Where a build checks itself,
//! everything that is computed is computed by both, and the two are held against each
//! other.

pub(crate) mod code;
mod make;
mod run;

pub(crate) use code::{Flow, Program};
pub(crate) use make::{WHATS, make};
pub(crate) use run::{Engine, Files, Gave, actions_too_deep};

use code::{Place, RowAt};

use crate::failure::Fallible;
use crate::kinds::Known;
use crate::value::{self, Truth, Value};

impl Engine<'_> {
    /// Computes a unit that takes nothing, a `let` of a file or the value after `=` of
    /// a parameter, where the functions and the `let`s of the file stand `depth` deep
    /// around it.
    pub(crate) fn unit(&mut self, files: &mut Files, unit: u32, depth: u32) -> Fallible<Value> {
        let deepest = self.work.limits().depth;
        if depth >= deepest {
            return Err(run::too_deep(deepest));
        }
        let of = &self.program.units[unit as usize];
        let (entry, gives) = (of.entry, of.gives);
        let gave = self.run(files, entry, unit, depth + 1, false);
        files.held_empty();
        match gave? {
            Gave::Val(value) | Gave::Step(_, value) => Ok(value),
            Gave::Plain(plain) if gives == Known::Bool => Ok(Value::bool(plain != 0)),
            Gave::Plain(plain) => Ok(Value::Int(plain)),
        }
    }

    /// Does a row of an action among the names of a use of it, where the unit of the
    /// row stands `depth` deep. The names lie in `slots`, where the steps of a run
    /// hold them: they are put into their places for the row, and taken back when it
    /// has ended, however it ended. So a value has as many holders in a row as it has
    /// between two rows, and a row changes in place what the steps would.
    pub(crate) fn row(
        &mut self,
        files: &mut Files,
        row: RowAt,
        slots: &mut [Value],
        depth: u32,
    ) -> Fallible<Gave> {
        let program = self.program;
        let of = &program.units[row.unit as usize];
        files.room(of.ints, of.vals);
        for (slot, place) in slots.iter_mut().zip(&of.places) {
            match *place {
                Place::Val(at) => value::put(&mut files.vals[at as usize], std::mem::take(slot)),
                // A name that has no value yet has a place that nothing reads.
                Place::Int(at) => {
                    files.ints[at as usize] = match slot {
                        Value::Int(int) => *int,
                        Value::Bool(truth) => i64::from(*truth == Truth::Yes),
                        _ => 0,
                    };
                }
            }
        }
        let gave = self.run(files, row.entry, row.unit, depth, true);
        for ((slot, place), known) in slots.iter_mut().zip(&of.places).zip(&of.kinds) {
            match *place {
                Place::Val(at) => value::put(slot, std::mem::take(&mut files.vals[at as usize])),
                Place::Int(at) => {
                    // A name that has no value yet gets one that nothing reads.
                    let plain = files.ints[at as usize];
                    let known = match known {
                        Known::Bool => Value::bool(plain != 0),
                        _ => Value::Int(plain),
                    };
                    value::put(slot, known);
                }
            }
        }
        files.held_empty();
        gave
    }
}

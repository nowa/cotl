//! The engine: the files that were loaded together as rows of instructions, and the
//! loop that does them.
//!
//! A row is made for each `let` of a file, for the value after `=` of each parameter,
//! for each function, and for what the steps of an action compute: each of its steps
//! that is done as a whole, and each value of a step that waits. The steps of a run are
//! done by what the reference does them with as well, which asks for a row where a value
//! is computed or a step is done as a whole.
//!
//! A loop that waits for nothing but plain uses of the host's actions is one row too. The
//! row stops at such a use, with everything in its places, and goes on there with the
//! answer. All else that waits is not made into instructions.
//!
//! The engine gives what the reference gives: the same value or the same failure, the
//! same facts asked in the same order, and the same units. Where a build checks itself,
//! everything that is computed is computed by both, and the two are held against each
//! other.

pub(crate) mod code;
mod make;
mod run;

pub(crate) use code::{Ask, Flow, NOTHING, Pass, Passing, Program, RowAt};
pub(crate) use make::{WHATS, make};
pub(crate) use run::{Engine, Files, Gave, actions_too_deep};

use code::{Place, Unit};

use crate::failure::Fallible;
use crate::kinds::Known;
use crate::value::{self, Record, Truth, Value};

impl Engine<'_> {
    /// Computes a unit that takes nothing, a `let` of a file or the value after `=` of
    /// a parameter, where the functions and the `let`s of the file stand `depth` deep
    /// around it.
    #[inline]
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
            // A unit that takes nothing has no steps.
            Gave::Asks(_) => Ok(Value::None),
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
        let of = &self.program.units[row.unit as usize];
        files.names_in(of, slots);
        let gave = self.run(files, row.entry, row.unit, depth, true);
        files.names_out(of, slots);
        gave
    }
}

impl Files {
    /// Puts the names of a use of an action into their places.
    #[inline(always)]
    fn names_in(&mut self, of: &Unit, slots: &mut [Value]) {
        self.room(of.ints, of.vals);
        for (slot, place) in slots.iter_mut().zip(&of.places) {
            match *place {
                Place::Val(at) => value::put(&mut self.vals[at as usize], std::mem::take(slot)),
                // A name that has no value yet has a place that nothing reads.
                Place::Int(at) => {
                    self.ints[at as usize] = match slot {
                        Value::Int(int) => *int,
                        Value::Bool(truth) => i64::from(*truth == Truth::Yes),
                        _ => 0,
                    };
                }
            }
        }
    }

    /// Takes them back out of their places, which hold nothing else by then.
    #[inline(always)]
    fn names_out(&mut self, of: &Unit, slots: &mut [Value]) {
        for ((slot, place), known) in slots.iter_mut().zip(&of.places).zip(&of.kinds) {
            match *place {
                Place::Val(at) => value::put(slot, std::mem::take(&mut self.vals[at as usize])),
                Place::Int(at) => value::put(slot, plain_name(self.ints[at as usize], *known)),
            }
        }
        self.held_empty();
    }

    /// A row that stops for its host begins, among the names of a use.
    pub(crate) fn row_begins(&mut self, program: &Program, unit: u32, slots: &mut [Value]) {
        self.names_in(&program.units[unit as usize], slots);
    }

    /// The arguments of the use that a row stopped at, taken out of their places.
    pub(crate) fn args_of(&mut self, ask: &Ask) -> Record {
        let from = ask.args as usize;
        let places = &mut self.vals[from..from + ask.count as usize];
        let values = places.iter_mut().map(std::mem::take).collect();
        Record::of_names(ask.names.clone(), values)
    }

    /// The answer to the use that a row stopped at: the name after `as` has it.
    #[inline(always)]
    pub(crate) fn answered(&mut self, ask: &Ask, value: Value) {
        if ask.gives != NOTHING {
            value::put(&mut self.vals[ask.gives as usize], value);
        }
    }

    /// Such a row has ended, or is given up where it stopped: what it was in the middle of
    /// is let go of, and the use has its names again.
    pub(crate) fn row_ends(&mut self, program: &Program, unit: u32, slots: &mut [Value]) {
        let of = &program.units[unit as usize];
        for value in &mut self.vals[of.named as usize..of.vals as usize] {
            value::put(value, Value::None);
        }
        self.names_out(of, slots);
    }
}

/// A name whose value lies in the file of plain numbers. One that has no value yet gets one
/// that nothing reads.
#[inline(always)]
fn plain_name(plain: i64, known: Known) -> Value {
    match known {
        Known::Bool => Value::bool(plain != 0),
        _ => Value::Int(plain),
    }
}

/// What a run that has stopped in the middle of a row is looked at with: its program and its
/// places.
#[derive(Clone, Copy)]
pub(crate) struct Places<'a> {
    pub(crate) program: &'a Program,
    pub(crate) files: &'a Files,
}

impl<'a> Places<'a> {
    /// A name of the use whose value lies in the file of values.
    pub(crate) fn held(self, unit: u32, slot: usize) -> Option<&'a Value> {
        match *self.program.units.get(unit as usize)?.places.get(slot)? {
            Place::Val(at) => self.files.vals.get(at as usize),
            Place::Int(_) => None,
        }
    }

    /// The value of a name of the use that the row is of, by its slot, as the steps have it
    /// between two rows.
    pub(crate) fn name(&self, unit: u32, slot: usize) -> Option<Value> {
        let of = self.program.units.get(unit as usize)?;
        Some(match *of.places.get(slot)? {
            Place::Val(at) => self.files.vals.get(at as usize)?.clone(),
            Place::Int(at) => plain_name(self.int(at)?, *of.kinds.get(slot)?),
        })
    }

    /// The use of an action of a pack that the row stopped at.
    pub(crate) fn ask(&self, ask: u32) -> Option<&Ask> {
        self.program.ask(ask)
    }

    /// The `for`s of the row that such a use stands in, the outermost first.
    pub(crate) fn passes(&self, ask: &Ask) -> Vec<&Pass> {
        let mut passes = Vec::new();
        let mut within = ask.within;
        let all = self.program.stops.as_ref().map_or(&[][..], |of| &of.passes);
        while let Some(pass) = all.get(within as usize) {
            passes.push(pass);
            within = pass.within;
        }
        passes.reverse();
        passes
    }

    /// A plain number of the row, by its place.
    pub(crate) fn int(&self, at: u32) -> Option<i64> {
        self.files.ints.get(at as usize).copied()
    }

    /// A value of the row, by its place.
    pub(crate) fn value(&self, at: u32) -> Option<&Value> {
        self.files.vals.get(at as usize)
    }
}

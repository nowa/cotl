//! The instructions of the engine, and the rows that the files are made into.
//!
//! An instruction is a number that says what it does, and four parts. A part names a
//! place of the file of plain numbers, a place of the file of values, a constant, a
//! written number, another instruction, or an entry of one of the tables here. All
//! instructions have one size.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::fits::Reaching;
use crate::form::{At, BlockAt};
use crate::kinds::Known;
use crate::value::{FieldAt, Names, Value};

/// A part that names a value with this bit names a constant, and a place of the file
/// of values without it.
pub(crate) const K: u32 = 1 << 31;

/// A part that names nothing.
pub(crate) const NOTHING: u32 = u32::MAX;

/// The parts of an instruction whose place of the file of values holds a part of a
/// value that is computed, and is emptied once the instruction has read it.
pub(crate) const ENDS_B: u8 = 2;
pub(crate) const ENDS_C: u8 = 4;
pub(crate) const ENDS_D: u8 = 8;
/// The next instruction jumps by the plain number that this one gives.
pub(crate) const JUMPS: u8 = 16;
/// Of [`Op::PatReplace`]: `v[c + 1]` says how many matches there must be, and it is emptied
/// with `v[c]`.
pub(crate) const EXACTLY: u8 = 32;
/// Of [`Op::PatAll`]: it is `re.places`, and each match has its places.
pub(crate) const PLACES: u8 = 32;

/// Of [`Op::Kept`], in the place of the kept value: `v[a]` is the fact `d`, for which the host
/// is asked with the name of the file `b`. It is no instruction of its own, as each more makes
/// every loop dearer, and has none of [`Op::Fact`], which would cost each fact more.
pub(crate) const OF_FILE: u32 = u32::MAX;
/// Of [`Op::Kept`], in the same place: the host is asked for the use `a` of [`Stops::asks`]. Where
/// it does the action at once the row goes on with the next instruction. Else the row stops
/// here, and goes on there once the host has answered.
pub(crate) const ASKED: u32 = u32::MAX - 1;
/// Of [`Op::Fits`]: `v[a]` is `v[b]` as the declared record `d` reads it. It is no instruction
/// of its own, since one more makes each other one dearer.
pub(crate) const READS: u8 = 64;
/// Of [`Op::CallFn`]: `range` is called, and no list of its numbers is made: `i[a]` is the
/// first of them, `i[a + 1]` the step, and `i[a + 2]` how many there are. Of
/// [`Op::NextPlain`]: the next element is the next of the numbers that lie so from `i[b]` on.
/// Where `a` is 1, `i[b + 2]` is the number after the last from there on, as
/// [`Op::AgainPlain`] asks for it.
pub(crate) const NUMBERS: u8 = 128;
/// Of [`Op::NextPlain`]: it stands at the end of the steps of a loop, as [`Op::Again`] does.
pub(crate) const BACK: u8 = 1;

/// What an instruction does. Its parts are `a`, `b`, `c` and `d`; `i` stands for a
/// place of the file of plain numbers, `v` for a value, which lies in a place of the
/// file of values or is a constant, and `→` for the instruction that it may go on at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Op {
    /// Counts the units that are owed, and `d` more.
    Count,
    /// → `d`
    Jump,

    /// `i[a]` is the written number `c`.
    IntI,
    /// `i[a]` is the plain constant `d`.
    IntK,
    /// `i[a] = i[b]`
    IntMove,
    /// `i[a] = i[b] + i[c]`, and so on: ints, which fail past their range.
    IntAdd,
    IntSub,
    IntMul,
    IntRem,
    /// `i[a] = i[b] + c`, with `c` a written number.
    IntAddI,
    IntSubI,
    /// `i[a] += c`, a written number, and → `d` where `i[a] < i[b]`, or on past the next
    /// instruction where not: that is the comparison, which is done alone where the units
    /// are past the limit.
    StepLess,
    /// The same with `b` a written number.
    StepLessI,
    /// `i[a] = -i[b]`
    IntNeg,
    /// `i[a]` is whether `i[b] < i[c]`, and so on.
    IntLess,
    IntLessEq,
    IntEq,
    /// `i[a]` is `true` where `i[b]` is `false`.
    BoolNot,
    /// → `d` where `i[b] < i[c]`, and so on. With `Unless`, where not.
    IfIntLess,
    UnlessIntLess,
    IfIntLessEq,
    UnlessIntLessEq,
    IfIntEq,
    UnlessIntEq,
    /// The same with `c` a written number.
    IfIntLessI,
    UnlessIntLessI,
    IfIntLessEqI,
    UnlessIntLessEqI,
    IfIntEqI,
    UnlessIntEqI,
    /// → `d` where `i[b]` is 0, and where it is not.
    IfZero,
    UnlessZero,

    /// `v[a]` is the int, or the bool, of `i[b]`.
    OfInt,
    OfBool,
    /// `i[a]` is the int or the bool that `v[b]` is.
    ToPlain,
    /// `i[a]` is whether `v[b]` holds.
    Holds,

    /// `v[a] = v[b]`
    Move,
    /// The places `a` up to `b` of the file of values are emptied.
    Free,
    /// `v[a] = v[b] + v[c]`, and so on.
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    /// `v[a] = -v[b]`
    Neg,
    /// `v[a] = v[b][v[c]]`. Where `v[c]` is a written name, `d` is the number of the place
    /// where the field was found last, counted from 1.
    Index,
    /// `v[a] = v[b][v[c]] ?? v[d]`, with no failure made.
    IndexOr,
    /// `i[a]` is whether `v[b] == v[c]`, or whether not where `d` is 1.
    Equal,
    /// → `d` where `v[b] == v[c]`, and where not.
    IfEqual,
    UnlessEqual,
    /// `i[a]` is whether `v[b]` and `v[c]` stand in the order `d`.
    Order,
    /// `i[a]` is whether `v[b] in v[c]`, or whether not where `d` is 1.
    In,
    /// `i[a]` is whether `v[b]` starts with `v[c]`, or ends with it where `d` is 1.
    Starts,
    /// `i[a]` is whether `v[b]` matches the text with stars `d`.
    Stars,
    /// `i[a]` is whether `v[b]` matches the text with stars `v[c]`.
    StarsOf,
    /// `i[a]` is whether `v[b]` matches the pattern `d`.
    Matches,
    /// → `d` where `v[b]` holds, and where not.
    IfHolds,
    UnlessHolds,
    /// → `d` where `v[b]` is not `none`.
    UnlessNone,

    /// A list of `d` elements, or a record of `d` fields, is made: it is counted.
    MakeList,
    /// `v[a]` is the list of the `c` values from `v[b]` on.
    List,
    /// Fails where the list `v[a]` has no room for one more element.
    ListRoom,
    /// `v[b]` is put at the end of the list `v[a]`.
    ListPush,
    /// `v[a]` is a record without fields.
    RecordNew,
    /// `v[a]` is a record with the names of the record `v[b]`, a written one, and with `d`
    /// values, which are the ones from `v[c]` on. Their places are left empty.
    RecordLike,
    /// Fails where `v[b]`, a key in round brackets, is no text.
    KeyText,
    /// The record `v[a]` gets the field `v[b]` with the value `v[c]`.
    RecordSet,
    /// `v[a]` is a text without characters.
    /// It has room for `d` bytes.
    TextNew,
    /// The text `v[b]` is put at the end of the text `v[a]`.
    TextPut,
    /// `v[b]` as a text is put at the end of the text `v[a]`. Where `d` names a place, each
    /// of its later lines has the white space `v[d]` before it.
    TextShow,
    /// The text `v[a]` is made: it is counted.
    TextDone,

    /// `v[a]` is what the function `d` of the language gives for the values from
    /// `v[a]` on, with the keys `v[c]` where `c` names a place.
    CallFn,
    /// `v[a]` is what the function `d` of the language gives for `v[b]`, which is read
    /// where it lies: a use with one argument and no names.
    CallFn1,
    /// The same for the two arguments `v[b]` and `v[c]`.
    CallFn2,
    /// `v[a]` is a list without elements where `v[b]` is a list, with `i[c]` at 0; else
    /// → `d`.
    KeysBegin,
    /// `v[a]` is the fact `d` for the `c` values from `v[a]` on.
    Fact,
    /// `v[a]` is what the host keeps as the kept value `c` of the file `b`, and → `d`. Where
    /// it keeps nothing, the next instruction: the value of the `keep` follows there. See
    /// also [`OF_FILE`] and [`ASKED`].
    Kept,
    /// `v[a]` is what `re.find`, and `re.all`, give for `v[b]` and the pattern `d`: see
    /// [`PLACES`].
    PatFind,
    PatAll,
    /// `v[a]` is `v[b]` with what the pattern `d` matches replaced by `v[c]`: see [`EXACTLY`].
    PatReplace,
    /// `v[a]` is the list of what the pattern `d` matches in `v[b]`, as many as `v[c]`
    /// says where it is no `none`. The matches are kept for [`Op::PatEnd`].
    PatBegin,
    /// `v[a]` is `v[b]` with each kept match replaced by its element of the list `v[c]`.
    PatEnd,

    /// Fails where `v[b]` is not what the parameter `d` takes. With [`READS`] it reads a record.
    Fits,
    /// The same, and `i[a]` is the int or the bool that `v[b]` is.
    FitsPlain,
    /// Fails: the parameter `d` is needed, and nothing was given for it.
    Needs,

    /// A use of the unit `d`, whose places begin `b` and `c` after those of this one.
    Call,
    /// The use ends, and gives `i[b]` or `v[b]`.
    ReturnInt,
    ReturnVal,
    /// The row of a value of an action ends, and gives `v[b]`.
    EndVal,
    /// The row of a step of an action ends: the steps go on, or leave as `d` says,
    /// with `v[b]` for a `return`.
    EndStep,
    /// A failure up to the next [`Op::Done`] goes on at `d`, with the places of the file
    /// of values from `c` on emptied: one that says that the data has not got what was
    /// asked for, as a `??` of a text takes it.
    Try,
    /// As [`Op::Try`], for every failure but a limit: the test of a rule that holds no
    /// more.
    TryAll,
    Done,

    /// Fails where `v[a]` is no list; `i[b]` is 0. `d` says what goes through it.
    ForBegin,
    /// `i[a]` is the int `v[b]`: the number of a `take`.
    TakeInt,
    /// `v[c]` is the next element of the list `v[a]`, whose place is `i[b]`, and one
    /// element is counted; → `d` where the list has no more.
    Next,
    /// The same with the element in `i[c]`.
    NextPlain,
    /// The same as `Next` at the end of the steps of a loop: → `d` where the list has
    /// one more, and on with the instruction after this one where it has none.
    Again,
    /// `i[c]` is the next of the numbers of a `range`, at the end of the steps of a loop: the
    /// next is `i[b]`, the step `i[b + 1]`, and the number after the last `i[b + 2]`.
    AgainPlain,

    /// `set v[a][v[b]] = v[c]`, and `+=` where `d` is 1.
    Put1,
    /// The same with the `d / 2` places from `v[b]` on, and `+=` where `d` is odd.
    PutN,
    /// `set v[a] += v[b]`
    AddTo,
    /// `set v[a] += [v[b]]`, with no list of one made.
    Push,
    /// `v[b][v[c]] == v[a]` decided at once, where it can be: `v[b]` is a list with an
    /// element at the place `v[c]`, or a record with the field `v[c]`, the element or
    /// the field is a text and so is `v[a]`, and the units stay within the limit. The
    /// two instructions after this one, which read the element and then compare it,
    /// are passed over then, their units counted, and the row goes on where the
    /// second of them would. No text is made for a part of a text that is compared so.
    /// Where it cannot be decided at once, nothing is done here, and they do it.
    AtEqual,
    /// `set v[a][v[b]] = (v[a][v[b]] ?? v[c]) + v[d]` at once, where it can be done so:
    /// `v[a]` is a record that the name alone holds, `v[b]` a text, what is added to
    /// and `v[d]` are ints whose sum is an int, a field that is added has room, and
    /// the units stay within the limit. The three instructions after this one, which
    /// do the same a step at a time, are passed over then, and their units counted.
    /// Where it cannot be done at once, nothing is done here, and they do it.
    Bump,
    /// Fails with the failure that `v[b]` says.
    FailWith,
    /// Fails: `first` found no element.
    FailFirst,
    /// Fails: `re.replace` was given neither a text nor a function as `new`.
    FailNoNew,
    /// Fails: what `d` names is not built yet.
    Unbuilt,
}

impl Op {
    /// Whether the instruction counts the units that are owed before it does anything
    /// else. Every instruction that jumps, calls, returns, counts work of its own or
    /// asks the host does. The others do nothing that can be seen but fail, so what is
    /// owed at them is counted where they fail.
    pub(crate) const fn counts(self) -> bool {
        use Op::*;
        matches!(
            self,
            Count
                | Jump
                | IfIntLess
                | UnlessIntLess
                | IfIntLessEq
                | UnlessIntLessEq
                | IfIntEq
                | UnlessIntEq
                | IfIntLessI
                | UnlessIntLessI
                | IfIntLessEqI
                | UnlessIntLessEqI
                | IfIntEqI
                | UnlessIntEqI
                | IfZero
                | UnlessZero
                | Add
                | Index
                | IndexOr
                | Equal
                | IfEqual
                | UnlessEqual
                | Order
                | In
                | Starts
                | Stars
                | StarsOf
                | Matches
                | IfHolds
                | UnlessHolds
                | UnlessNone
                | MakeList
                | TextDone
                | Fits
                | CallFn
                | CallFn1
                | CallFn2
                | KeysBegin
                | Fact
                | Kept
                | PatFind
                | PatAll
                | PatReplace
                | PatBegin
                | PatEnd
                | Call
                | ReturnInt
                | ReturnVal
                | EndVal
                | EndStep
                | Next
                | NextPlain
                | Again
                | AgainPlain
                | Put1
                | PutN
                | AddTo
                | Push
        )
    }
}

/// One instruction.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Ins {
    pub(crate) op: Op,
    /// Which of its parts are emptied once it has read them.
    pub(crate) ends: u8,
    /// The units that are owed where it counts: those of the nodes that the text
    /// enters between the last count and what this instruction does.
    pub(crate) units: u16,
    pub(crate) a: u32,
    pub(crate) b: u32,
    pub(crate) c: u32,
    pub(crate) d: u32,
}

impl Ins {
    pub(crate) const fn new(op: Op) -> Self {
        Self {
            op,
            ends: 0,
            units: 0,
            a: 0,
            b: 0,
            c: 0,
            d: 0,
        }
    }
}

/// Where a name lies while its unit runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A place of the file of plain numbers: what is known to be an `int` or a `bool`.
    Int(u32),
    /// A place of the file of values.
    Val(u32),
}

/// What has names of its own: a `let` of a file, the value after `=` of a parameter, a
/// function or an action.
#[derive(Debug, Default)]
pub(crate) struct Unit {
    /// Its first instruction, where it is used as a whole.
    pub(crate) entry: u32,
    /// How many places a use of it needs in each file.
    pub(crate) ints: u32,
    pub(crate) vals: u32,
    /// How many of its places of the file of values are names.
    pub(crate) named: u32,
    /// What is known of the value that it gives. A plain number is given in the first
    /// place of the file of plain numbers, and any other value in the first of the
    /// file of values.
    pub(crate) gives: Known,
    /// Where each slot of the form lies. The parameters have the first slots.
    pub(crate) places: Vec<Place>,
    /// What is known of each slot: a plain number is an `int` or a `bool` by it.
    pub(crate) kinds: Vec<Known>,
    /// Whether it is an action that a step uses as a whole, for a use that would stand too
    /// deep: that says of what.
    pub(crate) is_action: bool,
}

/// A row of an action: its first instruction, and the unit whose names it works with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowAt {
    pub(crate) entry: u32,
    pub(crate) unit: u32,
}

/// Of an entry of [`Of::steps`]: the row stops at each use of an action of a pack, and goes on
/// with the answer. [`NOTHING`] has it too.
pub(crate) const STOPS: u32 = 1 << 31;

/// The units of one file, by what they are in its form.
#[derive(Debug, Default)]
pub(crate) struct Of {
    pub(crate) lets: Vec<u32>,
    pub(crate) functions: Vec<u32>,
    /// The unit of the first value after `=` among the parameters of each function. Those
    /// of its other parameters that have one follow it, in their order.
    pub(crate) function_defaults: Vec<u32>,
    pub(crate) actions: Vec<u32>,
    /// The unit of each action that a step uses as a whole, as that of a function is used,
    /// and [`NOTHING`] for the others.
    pub(crate) whole_actions: Vec<u32>,
    /// The same of each action.
    pub(crate) action_defaults: Vec<u32>,
    /// The first instruction of the row of each value that the steps of an action
    /// compute one at a time, by the number of its node. The value after `=` of a
    /// parameter of an action is among them, as a unit of its own.
    pub(crate) values: Vec<u32>,
    /// The first instruction of the row of each step that is done as a whole, by its
    /// block and its number in it, and with [`STOPS`] that of a loop whose row stops for
    /// the host.
    pub(crate) steps: Vec<Vec<u32>>,
    /// The unit of the action that each such value and each such block is of.
    pub(crate) value_units: Vec<u32>,
    pub(crate) block_units: Vec<u32>,
}

/// A parameter, for the instruction that holds a value to it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParamAt {
    pub(crate) form: u32,
    pub(crate) head: HeadAt,
    pub(crate) param: u32,
}

/// The function or the action of a file that has a parameter, by its number there.
#[derive(Clone, Copy, Debug)]
pub(crate) enum HeadAt {
    Function(u32),
    Action(u32),
}

/// An entry of a file: a fact that it reads, one of its patterns, or one of its texts
/// with stars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Entry {
    pub(crate) form: u32,
    pub(crate) at: u32,
}

/// How the steps go on after a step that was done as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Flow {
    /// With the next step.
    Next,
    Break,
    Return,
    Stop,
    /// With the next turn of the loop that the step stands in.
    Continue,
}

/// A use of an action of a pack by a step inside a row. The row stops there, with the
/// names and all that it is in the middle of in their places. Beside the step it holds what
/// each use needs of it, so that the step is looked up only where more is asked.
#[derive(Debug)]
pub(crate) struct Ask {
    /// The name of the action.
    pub(crate) action: Arc<str>,
    /// The names of its arguments.
    pub(crate) names: Rc<Names>,
    /// The first of the places that its arguments are computed into, and how many they are.
    pub(crate) args: u32,
    pub(crate) count: u32,
    /// Whether the arguments are known to fit what the action takes.
    pub(crate) fits: Cell<bool>,
    /// The file of the step, by its number among those that were loaded together.
    pub(crate) form: u32,
    /// The step.
    pub(crate) block: BlockAt,
    pub(crate) step: u32,
    /// The place of the name after its `as`, or [`NOTHING`].
    pub(crate) gives: u32,
    /// The instruction that the row goes on with.
    pub(crate) next: u32,
    /// The innermost `for` of the row that it stands in, by its number in
    /// [`Stops::passes`], or [`NOTHING`].
    pub(crate) within: u32,
}

/// A `for` of a row that may stop in the middle of it: where the places lie that say how far
/// it has come, so that a run which waits there can be written down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pass {
    /// The step.
    pub(crate) block: BlockAt,
    pub(crate) step: u32,
    /// The `for` around it in the row, or [`NOTHING`].
    pub(crate) within: u32,
    pub(crate) through: Passing,
    /// The plain place of how many elements its steps were done for, or [`NOTHING`] where
    /// they are done for every one.
    pub(crate) done: u32,
    /// The plain place of the number after its `take`, or [`NOTHING`].
    pub(crate) take: u32,
}

/// What such a `for` goes through.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Passing {
    /// A list in a place of the file of values, and the plain place of the next element's
    /// number.
    List { list: u32, next: u32 },
    /// The numbers of a `range`, in five plain places from this one on: the next number, the
    /// step to the one after it, what says where they end, the first number, and how many there
    /// are.
    Numbers(u32),
}

/// The files that were loaded together, as rows of instructions.
#[derive(Debug, Default)]
pub(crate) struct Program {
    pub(crate) code: Vec<Ins>,
    /// For each instruction that does not count, the units that are owed at it: they
    /// are counted where it fails.
    pub(crate) owed: Vec<u16>,
    pub(crate) consts: Vec<Value>,
    pub(crate) plains: Vec<i64>,
    pub(crate) units: Vec<Unit>,
    /// The units of each file.
    pub(crate) of: Vec<Of>,
    pub(crate) params: Vec<ParamAt>,
    /// The names of the facts that the files ask.
    pub(crate) facts: Vec<Box<str>>,
    /// Those of them that take an address, at a place that names its hosts.
    pub(crate) reaching: Option<Box<Reaching>>,
    /// The declared records that values are read by.
    pub(crate) records: Vec<Entry>,
    pub(crate) patterns: Vec<Entry>,
    pub(crate) stars: Vec<Entry>,
    /// Where each use of a field by a written name found it last.
    pub(crate) fields: Vec<FieldAt>,
    /// What is not built yet, by its name.
    pub(crate) unbuilt: Vec<&'static str>,
    /// The steps that stand inside a row, each with its instructions, in the order
    /// of where they begin, and of two that begin together the outer first.
    pub(crate) marks: Vec<Mark>,
    /// What the rows that stop for their host have. Most files have none.
    pub(crate) stops: Option<Box<Stops>>,
}

/// The uses at which rows stop for their host, and the `for`s that these stand in.
#[derive(Debug, Default)]
pub(crate) struct Stops {
    pub(crate) asks: Vec<Ask>,
    pub(crate) passes: Vec<Pass>,
}

/// A step that stands inside a row: the instructions that it was made into, from the
/// first up to the one past the last, and where it stands in its file. A failure of
/// one of those instructions is the failure of that step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) form: u32,
    pub(crate) block: BlockAt,
    pub(crate) step: u32,
}

impl Program {
    /// The row of a value that the steps of an action compute on its own.
    pub(crate) fn value_row(&self, form: u32, at: At) -> Option<RowAt> {
        let of = self.of.get(form as usize)?;
        let entry = *of.values.get(at as usize)?;
        let unit = *of.value_units.get(at as usize)?;
        (entry != NOTHING && unit != NOTHING).then_some(RowAt { entry, unit })
    }

    /// The innermost step inside a row that an instruction belongs to. An
    /// instruction of the head of a row's own step, of a value, and of a function that
    /// is a value belongs to none.
    pub(crate) fn step_of(&self, pc: usize) -> Option<&Mark> {
        let pc = pc as u32;
        let after = self.marks.partition_point(|mark| mark.start <= pc);
        // Of the steps that began at or before it, the last that has not ended holds
        // it, and those that it stands inside began earlier.
        self.marks[..after].iter().rev().find(|mark| pc < mark.end)
    }

    /// A use at which a row stops for its host, by its number.
    #[inline(always)]
    pub(crate) fn ask(&self, ask: u32) -> Option<&Ask> {
        self.stops.as_ref()?.asks.get(ask as usize)
    }

    /// The row of a step that is done as a whole.
    pub(crate) fn step_row(&self, form: u32, block: BlockAt, step: u32) -> Option<RowAt> {
        let of = self.of.get(form as usize)?;
        let entry = *of.steps.get(block as usize)?.get(step as usize)?;
        let unit = *of.block_units.get(block as usize)?;
        (entry & STOPS == 0 && unit != NOTHING).then_some(RowAt { entry, unit })
    }

    /// The row of a loop that stops for its host.
    pub(crate) fn row_that_stops(&self, form: u32, block: BlockAt, step: u32) -> Option<RowAt> {
        let of = self.of.get(form as usize)?;
        let entry = *of.steps.get(block as usize)?.get(step as usize)?;
        let unit = *of.block_units.get(block as usize)?;
        let is_one = entry != NOTHING && entry & STOPS != 0 && unit != NOTHING;
        let entry = entry & !STOPS;
        is_one.then_some(RowAt { entry, unit })
    }

    /// The instructions, a line for each: its number, what it does, the units that it
    /// counts, which of its parts it empties, and its parts. A line before the first
    /// instruction of each unit says how many places a use of the unit has.
    pub(crate) fn listing(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for (at, ins) in self.code.iter().enumerate() {
            for (number, unit) in self.units.iter().enumerate() {
                if unit.entry as usize == at {
                    let _ = writeln!(
                        out,
                        "unit {number}: {} places of plain numbers, {} of values, {} of them names",
                        unit.ints, unit.vals, unit.named
                    );
                }
            }
            let part = |part: u32| match part {
                NOTHING => "-".to_owned(),
                part if part & K != 0 => format!("k{}", part & !K),
                part => part.to_string(),
            };
            let _ = writeln!(
                out,
                "{at:5}  {:<18} {:>3} {:>2}  {:>4} {:>4} {:>4} {:>4}",
                format!("{:?}", ins.op),
                ins.units,
                ins.ends,
                part(ins.a),
                part(ins.b),
                part(ins.c),
                part(ins.d)
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instruction_is_twenty_bytes() {
        // What it does, what it empties and the units that it counts in four bytes,
        // and four parts of four bytes each.
        assert_eq!(size_of::<Ins>(), 20);
    }
}

//! The loop that does instructions.
//!
//! Between two instructions a run of a row is the number of its next instruction, the
//! two files of its places, and what is open in it: the uses of functions of a file
//! that it is inside, the `??`s whose first value is being computed, and the matches of
//! a `re.replace` that a function is given. Nothing of it lies on the stack of the
//! machine, so a function of a file that uses another takes none.
//!
//! The loop itself does the instructions on plain numbers, the jumps, and the uses of
//! functions of the file. Every other instruction is done by a function of its own that
//! the loop calls. The loop is kept that small for the processor: what it goes on with
//! from one instruction to the next, the number of the next instruction first, then
//! stays in registers.
//!
//! The units of the nodes that the text enters are counted where an instruction jumps,
//! calls, returns, counts work of its own or asks the host. The instructions between
//! two such counts do nothing that can be seen but fail, and where one fails, what was
//! owed at it is counted first: so a row counts what the reference counts wherever it
//! ends, and fails with `limit` where the reference does.

use std::mem::take;

use super::code::{
    ASKED, BACK, ENDS_B, ENDS_C, ENDS_D, EXACTLY, Flow, HeadAt, Ins, JUMPS, K, NOTHING, NUMBERS,
    OF_FILE, Op, PLACES, Program, READS, Unit,
};
use super::make::WHATS;
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::fits;
use crate::form::Form;
use crate::functions::{FUNCTIONS, patterns};
use crate::ops::{self, Stars};
use crate::reference::steps::handed_at_once;
use crate::reference::{Act, Facts, UsedBy, looks_at};
use crate::run::Counts;
use crate::time::Zone;
use crate::value::{self, Record, Text, Truth, Value, same};

/// A use of a unit that waits for a unit that it uses: where it goes on, and where its
/// places begin and end.
#[derive(Clone, Copy, Debug)]
struct Frame {
    ret: u32,
    ib: u32,
    vb: u32,
    vend: u32,
}

/// A `??` whose first value is being computed: where a failure goes on, and what is
/// given up then.
#[derive(Clone, Copy, Debug)]
struct Catch {
    /// Whether it takes every failure but a limit, and not only what the data has not
    /// got.
    all: bool,
    handler: u32,
    frames: u32,
    ib: u32,
    vb: u32,
    vend: u32,
    /// The places of the file of values from here on are emptied.
    from: u32,
    held: u32,
}

/// The places of a row, and what is open in it. They are kept from one row to the next,
/// so that a row allocates nothing where the last one had room.
#[derive(Debug, Default)]
pub(crate) struct Files {
    /// The file of plain numbers: what is known to be an `int` or a `bool`.
    pub(crate) ints: Vec<i64>,
    /// The file of values.
    pub(crate) vals: Vec<Value>,
    frames: Vec<Frame>,
    catches: Vec<Catch>,
    held: Vec<patterns::Matches>,
    /// The names of the condition of a rule, which is asked for each event. It is empty while
    /// none is computed.
    pub(crate) names: Vec<Value>,
}

impl Files {
    /// Holds the places to it that none has a value, in a build that checks itself: as
    /// after every row, whose names are taken back by then. A value that is left would be
    /// one more holder of what it shares, and what is changed in place would be copied.
    pub(super) fn held_empty(&self) {
        let is_empty = |value: &Value| matches!(value, Value::None);
        assert!(
            !crate::CHECKS || self.vals.iter().all(is_empty),
            "a place still holds a value"
        );
    }
}

/// What a row gave.
#[derive(Debug)]
pub(crate) enum Gave {
    Val(Value),
    /// An `int` or a `bool`, as the unit is known to give it.
    Plain(i64),
    /// How the steps of an action go on after a step, with the value of a `return`.
    Step(Flow, Value),
    /// The row has stopped at a use of an action of a pack, by its number in
    /// [`Stops::asks`](super::code::Stops::asks): the host does the action later, and the row
    /// goes on where the use says, among the places as they are.
    Asks(u32),
}

/// What does the rows of the files that were loaded together.
pub(crate) struct Engine<'a> {
    pub(crate) program: &'a Program,
    pub(crate) forms: &'a [Form],
    pub(crate) facts: &'a mut dyn Facts,
    pub(crate) zone: &'a dyn Zone,
    pub(crate) work: &'a mut Work,
    /// The counts of the run whose row it is, for the uses of actions of packs in it. A value
    /// has none, and uses none.
    pub(crate) counts: Option<&'a mut Counts>,
}

/// The file of values as the instructions of one use of a unit see it: the constants of
/// the program, and the places of the use.
struct Vals<'a> {
    consts: &'a [Value],
    file: &'a mut Vec<Value>,
    /// Where the places of the use begin in the file, and where they end.
    base: usize,
    end: usize,
}

impl Vals<'_> {
    /// A value that an instruction reads: a constant, or a place.
    #[inline(always)]
    fn get(&self, x: u32) -> &Value {
        if x & K != 0 {
            &self.consts[(x & !K) as usize]
        } else {
            &self.file[self.base + x as usize]
        }
    }

    /// The same as a value of its own: taken out of a place that ends at the
    /// instruction.
    #[inline(always)]
    fn own(&mut self, x: u32, ends: bool) -> Value {
        if x & K != 0 {
            self.consts[(x & !K) as usize].clone()
        } else if ends {
            take(&mut self.file[self.base + x as usize])
        } else {
            self.file[self.base + x as usize].clone()
        }
    }

    #[inline(always)]
    fn at(&self, place: u32) -> &Value {
        &self.file[self.base + place as usize]
    }

    #[inline(always)]
    fn at_mut(&mut self, place: u32) -> &mut Value {
        &mut self.file[self.base + place as usize]
    }

    #[inline(always)]
    fn put(&mut self, place: u32, value: Value) {
        value::put(&mut self.file[self.base + place as usize], value);
    }

    /// So many places from one on.
    #[inline(always)]
    fn some(&self, from: u32, count: usize) -> &[Value] {
        &self.file[self.base + from as usize..self.base + from as usize + count]
    }

    /// So many places from one on, to change.
    fn some_mut(&mut self, from: u32, count: usize) -> &mut [Value] {
        &mut self.file[self.base + from as usize..self.base + from as usize + count]
    }

    /// Empties so many places from one on.
    fn empty(&mut self, from: u32, count: usize) {
        for value in &mut self.file[self.base + from as usize..self.base + from as usize + count] {
            value::put(value, Value::None);
        }
    }

    /// Empties the places of the file from one to another, by where they lie in it.
    /// Most of them hold nothing by then.
    #[inline]
    fn empty_in_file(&mut self, from: usize, to: usize) {
        for value in &mut self.file[from..to] {
            if !matches!(value, Value::None) {
                value::empty(value);
            }
        }
    }

    /// Empties the places that an instruction has read and that hold parts of a value.
    #[inline(always)]
    fn ended(&mut self, ins: &Ins) {
        self.ended_two(ins);
        if ins.ends & ENDS_D != 0 {
            self.put(ins.d, Value::None);
        }
    }

    /// Empties the places of the two values that an instruction has read, where they
    /// hold parts of a value, whatever its other parts name.
    #[inline(always)]
    fn ended_two(&mut self, ins: &Ins) {
        if ins.ends & (ENDS_B | ENDS_C) == 0 {
            return;
        }
        if ins.ends & ENDS_B != 0 {
            self.put(ins.b, Value::None);
        }
        if ins.ends & ENDS_C != 0 {
            self.put(ins.c, Value::None);
        }
    }
}

/// What the loop works with besides the file of plain numbers: all that an instruction
/// outside the loop is done with.
struct Doing<'a> {
    program: &'a Program,
    forms: &'a [Form],
    facts: &'a mut dyn Facts,
    zone: &'a dyn Zone,
    work: &'a mut Work,
    v: Vals<'a>,
    frames: &'a mut Vec<Frame>,
    catches: &'a mut Vec<Catch>,
    held: &'a mut Vec<patterns::Matches>,
    /// Where the plain places of the use begin in their file.
    ib: usize,
    /// How deep the unit of the row stands, and how deep a unit may.
    depth: u32,
    deepest: u32,
    /// The places of the file of values before this one are kept when the row ends.
    keep: usize,
    counts: Option<&'a mut Counts>,
}

/// Where a row goes on that stops for its host: at no instruction.
const STOPS: usize = usize::MAX;

/// The failure of an instruction that met what the maker of the rows lets nothing be.
/// It stands where a panic would: no file makes the engine end the program.
#[cold]
fn broken(what: &str) -> Box<Failure> {
    Failure::by_language(
        FailureCode::Other("engine".into()),
        format!("the engine met {what}"),
    )
}

/// The failure of an operation that was done again for it, as the operation says it.
#[cold]
fn said(result: Fallible<Value>) -> Box<Failure> {
    match result {
        Err(failure) => failure,
        Ok(_) => broken("an int past its range that is none"),
    }
}

/// The failure of an instruction on plain numbers whose int is past the range, or that
/// divides by 0: the operation on values is done for it, which says it.
#[cold]
#[inline(never)]
fn past(op: Op, x: i64, y: i64, work: &mut Work) -> Box<Failure> {
    let (x, y) = (Value::Int(x), Value::Int(y));
    said(match op {
        Op::IntAdd | Op::IntAddI | Op::StepLess | Op::StepLessI => ops::add(&x, &y, work),
        Op::IntSub | Op::IntSubI => ops::subtract(&x, &y),
        Op::IntMul => ops::multiply(&x, &y),
        Op::IntRem => ops::remainder(&x, &y),
        _ => ops::negative(&x),
    })
}

#[cold]
pub(super) fn too_deep(deepest: u32) -> Box<Failure> {
    let message =
        format!("functions of the file stand more than {deepest} deep inside one another");
    Failure::of_limit("depth", u64::from(deepest), message)
}

/// A use of an action of the file that would stand deeper than the place lets one stand.
#[cold]
pub(crate) fn actions_too_deep(deepest: u32) -> Box<Failure> {
    Failure::by_language(
        FailureCode::Limit,
        format!("actions of the file stand more than {deepest} deep inside one another"),
    )
}

#[cold]
fn wrong_kind(given: &[&Value], message: String) -> Box<Failure> {
    crate::failure::wrong_kind(given, message)
}

/// `set NAME[KEY] = VALUE` for a record that has one holder and a key that is a text, as
/// the operation does it: the units that are owed and the one of the place in one count,
/// and the field looked for once.
#[inline(always)]
fn set_field(
    record: &mut Record,
    name: &Text,
    value: &Value,
    owed: u64,
    work: &mut Work,
) -> Fallible<()> {
    work.count_entered(owed + 1)?;
    match record.place(name) {
        Some(at) => *record.value_mut(at) = value.clone(),
        None => {
            work.list_fits(record.len() + 1)?;
            record.add(name.clone(), value.clone());
        }
    }
    Ok(())
}

/// Does `set NAME[KEY] = (NAME[KEY] ?? DEFAULT) + VALUE` at once where nothing in it
/// can fail or count more than `units`, and says whether it did. Nothing is changed and
/// nothing counted where it did not.
#[inline(always)]
fn bumped(
    target: &mut Value,
    key: &Value,
    default: &Value,
    more: &Value,
    units: u64,
    work: &mut Work,
) -> bool {
    let (Value::Record(record), Value::Text(name), Value::Int(more)) = (target, key, more) else {
        return false;
    };
    if !record.is_alone() {
        return false;
    }
    let at = record.place(name);
    // A field that is not there, or is `none`, gives the default.
    let had = match at.map(|at| record.value(at)) {
        None | Some(Value::None) => default,
        Some(had) => had,
    };
    let Value::Int(had) = had else {
        return false;
    };
    let Some(sum) = had.checked_add(*more) else {
        return false;
    };
    if at.is_none() && record.len() as u64 >= work.limits().list {
        return false;
    }
    if !work.count_within(units) {
        return false;
    }
    match at {
        Some(at) => value::put(record.value_mut(at), Value::Int(sum)),
        None => record.add(name.clone(), Value::Int(sum)),
    }
    true
}

/// Whether a text begins with another.
#[inline]
fn begins_with(text: &Text, part: &Text) -> bool {
    let (text, part) = (text.as_str().as_bytes(), part.as_str().as_bytes());
    text.get(..part.len()).is_some_and(|text| same(text, part))
}

/// [`Op::AgainPlain`], where there is one more number and the units of the turn are within the
/// limit. Else nothing is done.
#[inline(always)]
fn again_plain(ints: &mut [i64], ins: &Ins, work: &mut Work) -> bool {
    let first = ins.b as usize;
    let Some([number, step, end]) = ints.get_mut(first..first + 3) else {
        return false;
    };
    // What is owed, and one for the number that is gone through, in one count.
    if *number == *end || !work.count_within(u64::from(ins.units) + 1) {
        return false;
    }
    let element = *number;
    // The one after the last may be past an `int`, and is not gone through.
    *number = element.wrapping_add(*step);
    ints[ins.c as usize] = element;
    true
}

/// A plain number of a value that is known to be an `int` or a `bool`.
#[inline]
fn plain_of(value: &Value) -> Fallible<i64> {
    match value {
        Value::Int(int) => Ok(*int),
        Value::Bool(truth) => Ok(i64::from(*truth == Truth::Yes)),
        _ => Err(broken(
            "a value that was known to be a plain number, and is none",
        )),
    }
}

impl Engine<'_> {
    /// Does the row that begins at `entry`, in the places of `files`, until it ends.
    ///
    /// `unit` is the unit whose row it is, and `depth` how deep that unit stands among
    /// the functions and the `let`s of the file. With `names`, the places of the names
    /// of the unit are kept as they are when the row ends: they are those of an action,
    /// whose rows are done one after another. Without, every place is emptied.
    #[inline(never)]
    pub(crate) fn run(
        &mut self,
        files: &mut Files,
        entry: u32,
        unit: u32,
        depth: u32,
        names: bool,
    ) -> Fallible<Gave> {
        let program = self.program;
        let (code, plains, units) = (&program.code[..], &program.plains[..], &program.units[..]);
        let of = &units[unit as usize];
        let Files {
            ints: ints_file,
            vals,
            frames,
            catches,
            held,
            names: _,
        } = files;
        if ints_file.len() < of.ints as usize {
            ints_file.resize(of.ints as usize, 0);
        }
        if vals.len() < of.vals as usize {
            vals.resize_with(of.vals as usize, || Value::None);
        }
        let deepest = self.work.limits().depth;
        let mut doing = Doing {
            program,
            forms: self.forms,
            facts: &mut *self.facts,
            zone: self.zone,
            work: &mut *self.work,
            v: Vals {
                consts: &program.consts,
                file: vals,
                base: 0,
                end: of.vals as usize,
            },
            frames,
            catches,
            held,
            ib: 0,
            depth,
            deepest,
            keep: if names { of.named as usize } else { 0 },
            counts: self.counts.as_deref_mut(),
        };
        // The plain places of the use that is under way. They are taken again where
        // another use begins or ends, and where the file grows.
        let mut ints = &mut ints_file[..];
        let mut pc = entry as usize;
        'run: loop {
            let ins = &code[pc];
            pc += 1;
            let failure = 'step: {
                macro_rules! tried {
                    ($fallible:expr) => {
                        match $fallible {
                            Ok(given) => given,
                            Err(failure) => break 'step failure,
                        }
                    };
                }
                // The units that are owed are counted before the instruction does
                // anything else.
                macro_rules! count {
                    () => {
                        tried!(doing.work.count_entered(u64::from(ins.units)))
                    };
                }
                macro_rules! jump_if {
                    ($holds:expr) => {{
                        count!();
                        if $holds {
                            pc = ins.d as usize;
                        }
                    }};
                }
                // An int of two plain numbers, where it is in the range of an int.
                macro_rules! int {
                    ($x:expr, $y:expr, $checked:ident) => {{
                        let (x, y): (i64, i64) = ($x, $y);
                        match x.$checked(y) {
                            Some(int) => ints[ins.a as usize] = int,
                            None => break 'step past(ins.op, x, y, doing.work),
                        }
                    }};
                }
                // One more, and on where the comparison says. Where the units are past
                // the limit, the comparison behind it is done alone.
                macro_rules! step {
                    ($most:expr) => {{
                        int!(ints[ins.a as usize], i64::from(ins.c as i32), checked_add);
                        if doing.work.count_within(u64::from(ins.units)) {
                            pc = if ints[ins.a as usize] < $most {
                                ins.d as usize
                            } else {
                                pc + 1
                            };
                        }
                    }};
                }
                match ins.op {
                    Op::Count => {
                        count!();
                        if ins.d != 0 {
                            tried!(doing.work.count(u64::from(ins.d)));
                        }
                    }
                    Op::Jump => {
                        count!();
                        pc = ins.d as usize;
                    }

                    Op::IntI => ints[ins.a as usize] = i64::from(ins.c as i32),
                    Op::IntK => ints[ins.a as usize] = plains[ins.d as usize],
                    Op::IntMove => ints[ins.a as usize] = ints[ins.b as usize],
                    Op::IntAdd => int!(ints[ins.b as usize], ints[ins.c as usize], checked_add),
                    Op::IntAddI => int!(ints[ins.b as usize], i64::from(ins.c as i32), checked_add),
                    Op::IntSub => int!(ints[ins.b as usize], ints[ins.c as usize], checked_sub),
                    Op::IntSubI => int!(ints[ins.b as usize], i64::from(ins.c as i32), checked_sub),
                    Op::IntMul => int!(ints[ins.b as usize], ints[ins.c as usize], checked_mul),
                    Op::IntRem => {
                        let (x, y) = (ints[ins.b as usize], ints[ins.c as usize]);
                        match ops::rest_of_ints(x, y) {
                            Some(rest) => ints[ins.a as usize] = rest,
                            None => break 'step past(ins.op, x, y, doing.work),
                        }
                    }
                    Op::StepLess => step!(ints[ins.b as usize]),
                    Op::StepLessI => step!(i64::from(ins.b as i32)),
                    Op::IntNeg => {
                        let x = ints[ins.b as usize];
                        match x.checked_neg() {
                            Some(other) => ints[ins.a as usize] = other,
                            None => break 'step past(ins.op, x, 0, doing.work),
                        }
                    }
                    Op::IntLess => {
                        ints[ins.a as usize] =
                            i64::from(ints[ins.b as usize] < ints[ins.c as usize])
                    }
                    Op::IntLessEq => {
                        ints[ins.a as usize] =
                            i64::from(ints[ins.b as usize] <= ints[ins.c as usize])
                    }
                    Op::IntEq => {
                        ints[ins.a as usize] =
                            i64::from(ints[ins.b as usize] == ints[ins.c as usize])
                    }
                    Op::BoolNot => ints[ins.a as usize] = i64::from(ints[ins.b as usize] == 0),
                    Op::IfIntLess => jump_if!(ints[ins.b as usize] < ints[ins.c as usize]),
                    Op::UnlessIntLess => jump_if!(ints[ins.b as usize] >= ints[ins.c as usize]),
                    Op::IfIntLessEq => jump_if!(ints[ins.b as usize] <= ints[ins.c as usize]),
                    Op::UnlessIntLessEq => jump_if!(ints[ins.b as usize] > ints[ins.c as usize]),
                    Op::IfIntEq => jump_if!(ints[ins.b as usize] == ints[ins.c as usize]),
                    Op::UnlessIntEq => jump_if!(ints[ins.b as usize] != ints[ins.c as usize]),
                    Op::IfIntLessI => jump_if!(ints[ins.b as usize] < i64::from(ins.c as i32)),
                    Op::UnlessIntLessI => jump_if!(ints[ins.b as usize] >= i64::from(ins.c as i32)),
                    Op::IfIntLessEqI => jump_if!(ints[ins.b as usize] <= i64::from(ins.c as i32)),
                    Op::UnlessIntLessEqI => {
                        jump_if!(ints[ins.b as usize] > i64::from(ins.c as i32))
                    }
                    Op::IfIntEqI => jump_if!(ints[ins.b as usize] == i64::from(ins.c as i32)),
                    Op::UnlessIntEqI => jump_if!(ints[ins.b as usize] != i64::from(ins.c as i32)),
                    Op::IfZero => jump_if!(ints[ins.b as usize] == 0),
                    Op::UnlessZero => jump_if!(ints[ins.b as usize] != 0),

                    Op::Call => {
                        count!();
                        let of = &units[ins.d as usize];
                        tried!(doing.enter(of, pc, ins.b as usize, ins.c as usize));
                        let least = doing.ib + of.ints as usize;
                        if ints_file.len() < least {
                            ints_file.resize(least, 0);
                        }
                        ints = &mut ints_file[doing.ib..];
                        pc = of.entry as usize;
                    }
                    Op::ReturnInt => {
                        count!();
                        let given = ints[ins.b as usize];
                        match doing.leave(doing.v.base) {
                            Some(back) => {
                                // What the use gives lies in its first plain place.
                                ints[0] = given;
                                ints = &mut ints_file[doing.ib..];
                                pc = back;
                            }
                            None => return Ok(Gave::Plain(given)),
                        }
                    }
                    Op::ReturnVal => {
                        count!();
                        match doing.give_back(ins) {
                            Ok(back) => {
                                ints = &mut ints_file[doing.ib..];
                                pc = back;
                            }
                            Err(given) => return Ok(Gave::Val(given)),
                        }
                    }
                    Op::EndVal => {
                        count!();
                        return Ok(Gave::Val(doing.v.own(ins.b, ins.ends & ENDS_B != 0)));
                    }
                    Op::EndStep => {
                        count!();
                        return Ok(doing.end_step(ins, pc - 1));
                    }

                    Op::OfInt => doing.set(ins.a, Value::Int(ints[ins.b as usize])),
                    Op::OfBool => doing.set(ins.a, Value::bool(ints[ins.b as usize] != 0)),
                    Op::ToPlain | Op::Holds | Op::TakeInt => tried!(doing.plain(ints, ins)),
                    Op::Move | Op::Free => doing.moved(ins),
                    Op::Add => tried!(doing.add(ins)),
                    Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Neg => {
                        tried!(doing.arithmetic(ins))
                    }
                    Op::Index => tried!(doing.index(ins)),
                    Op::IndexOr => tried!(doing.index_or(ins)),
                    Op::Equal | Op::Order | Op::In | Op::Starts => {
                        pc = tried!(doing.tells(ints, ins, &code[pc], pc));
                    }
                    Op::Stars | Op::StarsOf | Op::Matches => tried!(doing.matches(ints, ins)),
                    Op::IfEqual | Op::UnlessEqual => pc = tried!(doing.if_equal(ins, pc)),
                    Op::IfHolds | Op::UnlessHolds | Op::UnlessNone => {
                        pc = tried!(doing.if_holds(ins, pc))
                    }
                    // In one count where both are within the limits, and else one after
                    // the other.
                    Op::MakeList
                        if u64::from(ins.d) <= doing.work.limits().list
                            && (doing.work)
                                .count_within(u64::from(ins.units) + u64::from(ins.d)) => {}
                    Op::MakeList | Op::List | Op::ListRoom | Op::ListPush => {
                        tried!(doing.list(ins))
                    }
                    Op::RecordNew | Op::RecordLike | Op::KeyText | Op::RecordSet => {
                        tried!(doing.record(ins))
                    }
                    Op::TextNew | Op::TextPut | Op::TextShow | Op::TextDone => {
                        tried!(doing.text(ins))
                    }
                    Op::CallFn => tried!(doing.call_fn(ints, ins)),
                    Op::CallFn1 | Op::CallFn2 => tried!(doing.call_few(ins)),
                    Op::KeysBegin => pc = tried!(doing.keys_begin(ints, ins, pc)),
                    Op::Fact => tried!(doing.fact(ins)),
                    // A use of an action is no kept value, and has no arm of its own: each
                    // more makes every loop dearer.
                    Op::Kept if ins.c == ASKED => {
                        pc = tried!(doing.use_of_pack(ins));
                        if pc == STOPS {
                            return Ok(Gave::Asks(ins.a));
                        }
                    }
                    Op::Kept => pc = tried!(doing.kept(ins, pc)),
                    Op::PatFind | Op::PatAll | Op::PatReplace | Op::PatBegin | Op::PatEnd => {
                        tried!(doing.pattern(ins));
                    }
                    Op::Fits | Op::FitsPlain | Op::Needs => tried!(doing.fits(ints, ins)),
                    Op::Try => doing.open(ins, false),
                    Op::TryAll => doing.open(ins, true),
                    Op::Done => {
                        doing.catches.pop();
                    }
                    Op::ForBegin => tried!(doing.for_begin(ints, ins)),
                    Op::Again => pc = tried!(doing.again(ints, ins, pc)),
                    Op::AgainPlain if again_plain(ints, ins, doing.work) => pc = ins.d as usize,
                    Op::Next | Op::NextPlain | Op::AgainPlain => {
                        pc = tried!(doing.next(ints, ins, pc));
                    }
                    Op::Put1 | Op::PutN | Op::AddTo => tried!(doing.put(ins)),
                    Op::Push => tried!(doing.push(ins)),
                    Op::Bump => pc = doing.bump(ins, code, pc),
                    Op::AtEqual => pc = doing.at_equal(ins, code, pc),
                    Op::FailWith | Op::FailFirst | Op::FailNoNew | Op::Unbuilt => {
                        break 'step doing.fails(ins);
                    }
                }
                continue 'run;
            };
            // The instruction failed. A `??` that is open takes the failure, and the
            // row goes on where it says.
            pc = doing.failed(failure, ins, pc - 1)?;
            ints = &mut ints_file[doing.ib..];
        }
    }
}

/// The instructions that the loop does not do itself. Each is a function of its own,
/// which is not laid into the loop.
impl Doing<'_> {
    /// A use of a unit begins: the use that is under way waits, and the places of the
    /// new one begin where the instruction says.
    #[inline]
    fn enter(&mut self, of: &Unit, back: usize, ints: usize, vals: usize) -> Fallible<()> {
        if self.depth + self.frames.len() as u32 >= self.deepest {
            return Err(match of.is_action {
                true => actions_too_deep(self.deepest),
                false => too_deep(self.deepest),
            });
        }
        self.frames.push(Frame {
            ret: back as u32,
            ib: self.ib as u32,
            vb: self.v.base as u32,
            vend: self.v.end as u32,
        });
        self.ib += ints;
        self.v.base += vals;
        self.v.end = self.v.base + of.vals as usize;
        if self.v.file.len() < self.v.end {
            self.v.file.resize_with(self.v.end, || Value::None);
        }
        Ok(())
    }

    /// A use of a unit ends: its places of values are emptied, from the one that is given
    /// on, and the use that waited for it goes on at the instruction that is given. `None`
    /// where no use waited, and the row ends. It is a call: laid into the loop of the
    /// engine it takes a register from what every instruction there reads.
    #[inline(never)]
    fn leave(&mut self, from: usize) -> Option<usize> {
        if from < self.v.end {
            self.v.empty_in_file(from, self.v.end);
        }
        let frame = self.frames.pop()?;
        (self.ib, self.v.base, self.v.end) =
            (frame.ib as usize, frame.vb as usize, frame.vend as usize);
        Some(frame.ret as usize)
    }

    /// A use of a unit ends with a value, which it takes out of its place. The value
    /// is put into the first place of the use, where the use that waited finds it;
    /// where no use waited, the row ends and gives it.
    #[inline(never)]
    fn give_back(&mut self, ins: &Ins) -> Result<usize, Value> {
        let given = self.v.own(ins.b, true);
        let first = self.v.base;
        // Where the value goes there is nothing to empty.
        match self.leave(first + usize::from(!self.frames.is_empty())) {
            Some(back) => {
                value::put(&mut self.v.file[first], given);
                Ok(back)
            }
            None => Err(given),
        }
    }

    /// A use of an action of a pack by a step inside the row: where the row goes on, if the
    /// host does the action at once, and [`STOPS`] where it does the action later.
    #[inline(never)]
    fn use_of_pack(&mut self, ins: &Ins) -> Fallible<usize> {
        self.work.count_entered(u64::from(ins.units))?;
        // Nothing is open in the engine there: the use is a step of the action whose row
        // this is, and no function and no `??` stands around a step.
        assert!(
            !crate::CHECKS
                || self.frames.is_empty() && self.catches.is_empty() && self.held.is_empty(),
            "a row stops in the middle of an instruction"
        );
        let program = self.program;
        let (Some(counts), Some(ask)) = (self.counts.as_deref_mut(), program.ask(ins.a)) else {
            return Ok(STOPS);
        };
        // The arguments stay in their places until the host has said that it does the action
        // later: no record is made of them where it does it at once.
        let places = self.v.some_mut(ask.args, ask.count as usize);
        if !ask.fits.get() {
            looks_at(self.forms, ask, places)?;
        }
        counts.call(self.work)?;
        if self.work.has_parts() || places.iter().any(Value::is_shared) {
            value::hand_out(places.iter(), self.work)?;
        }
        counts.ask();
        let Some(gave) = self.facts.act(&Act {
            values: places,
            by: UsedBy::Row {
                forms: self.forms,
                ask,
            },
            deferred: counts.deferred,
        }) else {
            return Ok(STOPS);
        };
        for place in places {
            value::put(place, Value::None);
        }
        // Most actions give nothing, and nothing is counted for it.
        if !matches!(gave, Ok(Value::None)) || ask.gives != NOTHING {
            let value = handed_at_once(gave, self.work)?;
            if ask.gives != NOTHING {
                self.v.put(ask.gives, value);
            }
        }
        Ok(ask.next as usize)
    }

    /// A step of an action ends: how the steps go on, with the value of a `return`.
    #[inline(never)]
    fn end_step(&mut self, ins: &Ins, at: usize) -> Gave {
        let flow = match ins.d {
            0 => Flow::Next,
            1 => Flow::Break,
            2 => Flow::Return,
            4 => Flow::Continue,
            _ => Flow::Stop,
        };
        let given = if flow == Flow::Return {
            if self.work.has_parts()
                && let Some(mark) = self.program.step_of(at)
            {
                self.work.returns_at((mark.block, mark.step));
            }
            self.v.get(ins.b).clone()
        } else {
            Value::None
        };
        // Steps that leave before their end let go of what they were in the middle of.
        if flow != Flow::Next {
            self.v.empty_in_file(self.keep, self.v.end);
        }
        Gave::Step(flow, given)
    }

    /// An instruction failed. What was owed at it is counted first, and a limit that
    /// this passes stands before the failure. A `??` that is open takes the failure,
    /// unless it is a limit: the row goes on at the instruction that is given.
    /// Without one the row ends, and its places are emptied.
    #[cold]
    #[inline(never)]
    fn failed(
        &mut self,
        failure: Box<Failure>,
        ins: &Ins,
        at: usize,
    ) -> Result<usize, Box<Failure>> {
        let mut failure = failure;
        if !ins.op.counts()
            && let Err(limit) = self.work.count_entered(u64::from(self.program.owed[at]))
        {
            failure = limit;
        }
        if failure.code != FailureCode::Limit {
            // The innermost `??` that takes the failure: one of a text takes what the
            // data has not got, and is passed by any other failure.
            let absence = failure.code.is_absence();
            while let Some(catch) = self.catches.pop() {
                if !(catch.all || absence) {
                    continue;
                }
                self.give_up(catch.frames as usize, catch.from as usize);
                self.held.truncate(catch.held as usize);
                (self.ib, self.v.base, self.v.end) =
                    (catch.ib as usize, catch.vb as usize, catch.vend as usize);
                return Ok(catch.handler as usize);
            }
        }
        // The row ends with the failure. It is the failure of the innermost step
        // inside the row that the instruction belongs to: of the unit that is under
        // way, or else of a unit that uses it, the nearest first.
        if failure.at.is_none() {
            let callers = self.frames.iter().rev();
            let callers = callers.map(|frame| (frame.ret as usize).saturating_sub(1));
            let mark = std::iter::once(at)
                .chain(callers)
                .find_map(|pc| self.program.step_of(pc));
            if let Some(mark) = mark {
                let form = &self.forms[mark.form as usize];
                failure.at = Some(form.origin((mark.block, mark.step)));
            }
        }
        self.give_up(0, self.keep);
        self.catches.clear();
        self.held.clear();
        Err(failure)
    }

    /// The use under way is given up, and with it those that wait, from the one of a
    /// number on: the places of values of all of them are emptied, from the one that is
    /// given on.
    ///
    /// The use under way is not always the one that ends last. One whose value is wanted
    /// in the last place of the use that waits for it begins there, and one that has no
    /// places of values ends where it begins: what was in that last place is not its own.
    fn give_up(&mut self, first: usize, from: usize) {
        let ends = self.frames[first..].iter().map(|frame| frame.vend as usize);
        let end = ends.fold(self.v.end, usize::max);
        self.v.empty_in_file(from, end);
        self.frames.truncate(first);
    }

    /// A `??` begins: a failure of its first value goes on where it says.
    #[inline(never)]
    fn open(&mut self, ins: &Ins, all: bool) {
        self.catches.push(Catch {
            all,
            handler: ins.d,
            frames: self.frames.len() as u32,
            ib: self.ib as u32,
            vb: self.v.base as u32,
            vend: self.v.end as u32,
            from: (self.v.base + ins.c as usize) as u32,
            held: self.held.len() as u32,
        });
    }

    /// Puts a value into a place.
    #[inline(never)]
    fn set(&mut self, place: u32, value: Value) {
        self.v.put(place, value);
    }

    /// A plain number of a value.
    #[inline(never)]
    fn plain(&mut self, ints: &mut [i64], ins: &Ins) -> Fallible<()> {
        let value = self.v.get(ins.b);
        let plain = match ins.op {
            Op::ToPlain => plain_of(value)?,
            Op::Holds => i64::from(value.holds()),
            _ => match value {
                Value::Int(take) => *take,
                other => {
                    return Err(wrong_kind(
                        &[other],
                        format!(
                            "`take` takes an int, and this is {}",
                            other.kind().with_article()
                        ),
                    ));
                }
            },
        };
        ints[ins.a as usize] = plain;
        self.v.ended(ins);
        Ok(())
    }

    /// A value from one place to another, or places that are emptied.
    #[inline(never)]
    fn moved(&mut self, ins: &Ins) {
        if ins.op == Op::Move {
            let value = self.v.own(ins.b, ins.ends & ENDS_B != 0);
            self.v.put(ins.a, value);
        } else {
            self.v.empty(ins.a, (ins.b - ins.a) as usize);
        }
    }

    #[inline(never)]
    fn add(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        // The kinds are looked at here for the pair that programs meet most; the
        // operation does every other.
        let sum = match (self.v.get(ins.b), self.v.get(ins.c)) {
            (Value::Int(x), Value::Int(y)) => match x.checked_add(*y) {
                Some(sum) => Value::Int(sum),
                None => return Err(past(Op::IntAdd, *x, *y, self.work)),
            },
            (x, y) => ops::add(x, y, self.work)?,
        };
        self.v.put(ins.a, sum);
        self.v.ended(ins);
        Ok(())
    }

    #[inline(never)]
    fn arithmetic(&mut self, ins: &Ins) -> Fallible<()> {
        let (x, y) = (self.v.get(ins.b), self.v.get(ins.c));
        let given = match ins.op {
            Op::Sub => ops::subtract(x, y)?,
            Op::Mul => ops::multiply(x, y)?,
            Op::Div => ops::divide(x, y)?,
            Op::Rem => ops::remainder(x, y)?,
            _ => ops::negative(x)?,
        };
        self.v.put(ins.a, given);
        self.v.ended(ins);
        Ok(())
    }

    /// A field that a written name asks for, looked for first where the instruction found
    /// it last. `at` is the number of its place among those of the program and one more,
    /// and 0 for a name that is not written.
    #[inline]
    fn field<'v>(&self, record: &'v Record, name: &Text, at: u32) -> Option<&'v Value> {
        match self.program.fields.get((at as usize).wrapping_sub(1)) {
            Some(last) => record.get_at(name, last),
            None => record.get(name),
        }
    }

    #[inline(never)]
    fn index(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let (base, key) = (self.v.get(ins.b), self.v.get(ins.c));
        let given = match (base, key) {
            (Value::List(list), Value::Int(place)) => {
                match ops::place(*place, list.len()).and_then(|place| list.get(place)) {
                    Some(element) => element,
                    None => ops::index(base, key, self.zone, self.work)?,
                }
            }
            (Value::Record(record), Value::Text(name))
                if let Some(value) = self.field(record, name, ins.d) =>
            {
                value.clone()
            }
            _ => match ops::index(base, key, self.zone, self.work) {
                Ok(part) => part,
                Err(failure) => {
                    return Err(ops::part_not_there(failure, base, key, ins.c & K != 0));
                }
            },
        };
        self.v.put(ins.a, given);
        self.v.ended_two(ins);
        Ok(())
    }

    /// `a[k] ?? b` where the three lie ready. No failure is made where the field or
    /// the element is not there.
    #[inline(never)]
    fn index_or(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let (base, key) = (self.v.get(ins.b), self.v.get(ins.c));
        let found = match (base, key) {
            (Value::Record(record), Value::Text(name)) => record.get(name).cloned(),
            (Value::List(list), Value::Int(place)) => {
                ops::place(*place, list.len()).and_then(|place| list.get(place))
            }
            _ => match ops::index(base, key, self.zone, self.work) {
                Ok(found) => Some(found),
                // A `??` takes what is not there, and no other failure.
                Err(failure) if failure.code.is_absence() => None,
                Err(failure) => return Err(failure),
            },
        };
        let given = match found {
            Some(Value::None) | None => self.v.get(ins.d).clone(),
            Some(found) => found,
        };
        self.v.put(ins.a, given);
        self.v.ended(ins);
        Ok(())
    }

    /// What two values are to each other, as a plain number. Gives the place of the next
    /// instruction, which stands at `at`: where it jumps by that number, that is done here.
    #[inline(never)]
    fn tells(&mut self, ints: &mut [i64], ins: &Ins, next: &Ins, at: usize) -> Fallible<usize> {
        // Two texts, and two whole numbers, are what conditions compare most: they are
        // compared here, with the units in one count, where that is within the limit.
        let units = u64::from(ins.units);
        let tells = match (ins.op, self.v.get(ins.b), self.v.get(ins.c)) {
            (Op::Equal | Op::Starts, Value::Text(x), Value::Text(y)) => {
                let through = (x.len().min(y.len()) as u64).div_ceil(64);
                (self.work.count_within(units + through)).then(|| match (ins.op, ins.d) {
                    (Op::Equal, no) => (x == y) != (no != 0),
                    (_, 0) => begins_with(x, y),
                    _ => x.as_str().ends_with(y.as_str()),
                })
            }
            (Op::Order, Value::Int(x), Value::Int(y)) => {
                (self.work.count_within(units)).then(|| match ins.d {
                    0 => x < y,
                    1 => x <= y,
                    2 => x > y,
                    _ => x >= y,
                })
            }
            _ => None,
        };
        let tells = match tells {
            Some(tells) => {
                self.v.ended_two(ins);
                tells
            }
            None => self.tells_slowly(ins)?,
        };
        ints[ins.a as usize] = i64::from(tells);
        if ins.ends & JUMPS == 0 || !self.work.count_within(u64::from(next.units)) {
            return Ok(at);
        }
        Ok(if tells == (next.op == Op::UnlessZero) {
            next.d as usize
        } else {
            at + 1
        })
    }

    /// The same, as the operations say it.
    #[inline(never)]
    fn tells_slowly(&mut self, ins: &Ins) -> Fallible<bool> {
        self.work.count_entered(u64::from(ins.units))?;
        let (x, y) = (self.v.get(ins.b), self.v.get(ins.c));
        let tells = match ins.op {
            Op::Equal => ops::equal(x, y, self.work)? != (ins.d != 0),
            Op::Order => {
                let order = ops::order(x, y, self.work)?;
                match ins.d {
                    0 => order.is_lt(),
                    1 => order.is_le(),
                    2 => order.is_gt(),
                    _ => order.is_ge(),
                }
            }
            Op::In => ops::within(x, y, self.work)? != (ins.d != 0),
            _ => ops::starts(x, y, ins.d != 0, self.work)?,
        };
        self.v.ended_two(ins);
        Ok(tells)
    }

    /// `matches`, with stars or a pattern.
    #[inline(never)]
    fn matches(&mut self, ints: &mut [i64], ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let left = self.v.get(ins.b);
        let matches = match ins.op {
            Op::Stars => {
                let entry = self.program.stars[ins.d as usize];
                let stars = &self.forms[entry.form as usize].stars[entry.at as usize];
                ops::matches_stars(left, stars, self.work)?
            }
            Op::StarsOf => {
                let right = self.v.get(ins.c);
                let Value::Text(stars) = right else {
                    return Err(wrong_kind(
                        &[right],
                        format!(
                            "`matches` takes a text with stars or a pattern on its right, and this is {}",
                            right.kind().with_article()
                        ),
                    ));
                };
                self.work.through_text(stars.len())?;
                let stars = Stars::new(stars.as_str());
                ops::matches_stars(left, &stars, self.work)?
            }
            _ => {
                let entry = self.program.patterns[ins.d as usize];
                let pattern = &self.forms[entry.form as usize].patterns[entry.at as usize];
                patterns::matches(left, pattern, self.work)?
            }
        };
        ints[ins.a as usize] = i64::from(matches);
        if ins.op == Op::StarsOf {
            self.v.ended(ins);
        } else {
            self.v.ended_two(ins);
        }
        Ok(())
    }

    /// A jump where two values are equal, or where they are not. The instruction that
    /// the row goes on with is given.
    #[inline(never)]
    fn if_equal(&mut self, ins: &Ins, next: usize) -> Fallible<usize> {
        self.work.count_entered(u64::from(ins.units))?;
        let equal = match (self.v.get(ins.b), self.v.get(ins.c)) {
            (Value::Text(x), Value::Text(y)) => {
                self.work.through_text(x.len().min(y.len()))?;
                x == y
            }
            (x, y) => ops::equal(x, y, self.work)?,
        };
        self.v.ended_two(ins);
        Ok(if equal == (ins.op == Op::IfEqual) {
            ins.d as usize
        } else {
            next
        })
    }

    /// A jump where a value holds, where it does not, or where it is not `none`.
    #[inline(never)]
    fn if_holds(&mut self, ins: &Ins, next: usize) -> Fallible<usize> {
        self.work.count_entered(u64::from(ins.units))?;
        let value = self.v.get(ins.b);
        let jumps = match ins.op {
            Op::IfHolds => value.holds(),
            Op::UnlessHolds => !value.holds(),
            _ => !matches!(value, Value::None),
        };
        if ins.op != Op::UnlessNone {
            self.v.ended_two(ins);
        }
        Ok(if jumps { ins.d as usize } else { next })
    }

    /// A list that is put together.
    #[inline(never)]
    fn list(&mut self, ins: &Ins) -> Fallible<()> {
        match ins.op {
            Op::MakeList => {
                self.work.count_entered(u64::from(ins.units))?;
                self.work.make_list(ins.d as usize)?;
            }
            Op::List => {
                let (from, count) = (self.v.base + ins.b as usize, ins.c as usize);
                let elements: Vec<Value> = self.v.file[from..from + count]
                    .iter_mut()
                    .map(take)
                    .collect();
                self.v.put(ins.a, Value::list(elements));
            }
            Op::ListRoom => {
                if let Value::List(list) = self.v.at(ins.a) {
                    self.work.list_fits(list.len() + 1)?;
                }
            }
            _ => {
                let element = self.v.own(ins.b, ins.ends & ENDS_B != 0);
                match self.v.at_mut(ins.a) {
                    Value::List(list) => list.change().push(element),
                    _ => return Err(broken("a list that is built, and is none")),
                }
            }
        }
        Ok(())
    }

    /// A record that is put together.
    #[inline(never)]
    fn record(&mut self, ins: &Ins) -> Fallible<()> {
        match ins.op {
            Op::RecordNew => self.v.put(ins.a, Value::Record(Record::default())),
            Op::RecordLike => {
                let values = self.v.some_mut(ins.c, ins.d as usize);
                let values: Vec<Value> = values.iter_mut().map(take).collect();
                let record = match self.v.get(ins.b) {
                    Value::Record(like) => like.like(values),
                    _ => return Err(broken("the names of a record, and none")),
                };
                self.v.put(ins.a, Value::Record(record));
            }
            Op::KeyText => {
                let key = self.v.get(ins.b);
                if !matches!(key, Value::Text(_)) {
                    return Err(wrong_kind(
                        &[key],
                        format!(
                            "a key in round brackets is a text, and this is {}",
                            key.kind().with_article()
                        ),
                    ));
                }
            }
            _ => {
                let key = match self.v.get(ins.b) {
                    Value::Text(key) => key.clone(),
                    _ => return Err(broken("a key that is no text")),
                };
                let value = self.v.own(ins.c, ins.ends & ENDS_C != 0);
                if ins.ends & ENDS_B != 0 {
                    self.v.put(ins.b, Value::None);
                }
                match self.v.at_mut(ins.a) {
                    Value::Record(record) => record.set(key, value),
                    _ => return Err(broken("a record that is put together, and is none")),
                }
            }
        }
        Ok(())
    }

    /// A text that is put together.
    #[inline(never)]
    fn text(&mut self, ins: &Ins) -> Fallible<()> {
        match ins.op {
            Op::TextNew => self
                .v
                .put(ins.a, Value::Text(Text::with_room(ins.d as usize))),
            Op::TextDone => {
                self.work.count_entered(u64::from(ins.units))?;
                if let Value::Text(whole) = self.v.at(ins.a) {
                    self.work.through_text(whole.len())?;
                }
            }
            _ if ins.d != 0 => self.text_aligned(ins)?,
            _ => {
                // The text is taken out of its place while it is added to, so that the
                // value is read where it lies.
                let Value::Text(mut whole) = take(self.v.at_mut(ins.a)) else {
                    return Err(broken("a text that is put together, and is none"));
                };
                let shown = match self.v.get(ins.b) {
                    Value::Text(written) => {
                        whole.characters_mut().push_str(written.as_str());
                        Ok(())
                    }
                    value => ops::show(value, self.zone, whole.characters_mut()),
                };
                let long = whole.len();
                self.v.put(ins.a, Value::Text(whole));
                shown?;
                if ins.ends & ENDS_B != 0 {
                    self.v.put(ins.b, Value::None);
                }
                self.work.text_fits(long)?;
            }
        }
        Ok(())
    }

    /// Adds a value to a text, with white space before each of its later lines.
    #[inline(never)]
    fn text_aligned(&mut self, ins: &Ins) -> Fallible<()> {
        let Value::Text(mut whole) = take(self.v.at_mut(ins.a)) else {
            return Err(broken("a text that is put together, and is none"));
        };
        let (begins, text) = (whole.len(), whole.characters_mut());
        let mut shown = ops::show(self.v.get(ins.b), self.zone, text);
        if let Value::Text(white) = self.v.get(ins.d) {
            shown = shown.and_then(|()| ops::align(text, begins, white.as_str(), self.work));
        }
        let long = whole.len();
        self.v.put(ins.a, Value::Text(whole));
        shown?;
        if ins.ends & ENDS_B != 0 {
            self.v.put(ins.b, Value::None);
        }
        self.work.text_fits(long)
    }

    /// A use of a function of the language.
    #[inline(never)]
    fn call_fn(&mut self, ints: &mut [i64], ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let (number, count) = ((ins.d & 0xffff) as usize, (ins.d >> 16) as usize);
        let Some(function) = FUNCTIONS.get(number) else {
            return Err(broken("a function that the language does not have"));
        };
        if ins.ends & NUMBERS != 0 {
            let numbers = function.numbers(self.v.some(ins.b, count), self.work);
            self.v.empty(ins.b, count);
            let numbers = numbers?;
            let first = ins.a as usize;
            ints[first..first + 3].copy_from_slice(&[
                numbers.from,
                numbers.step,
                numbers.count as i64,
            ]);
            return Ok(());
        }
        let args = self.v.some(ins.b, count);
        let keys = match self.v.file.get(self.v.base + ins.c as usize) {
            Some(Value::List(keys)) if ins.c != NOTHING => Some(keys),
            _ => None,
        };
        let given = function.call(args, keys, self.zone, self.work);
        // What the function was given is let go as it ends.
        self.v.empty(ins.b, count);
        if ins.c != NOTHING {
            self.v.put(ins.c, Value::None);
        }
        self.v.put(ins.a, given?);
        Ok(())
    }

    /// A use of a function of the language with one or two arguments, which are read
    /// where they lie.
    #[inline(never)]
    fn call_few(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let number = ins.d as usize;
        let Some(function) = FUNCTIONS.get(number) else {
            return Err(broken("a function that the language does not have"));
        };
        let two = ins.op == Op::CallFn2;
        let args = [
            self.v.own(ins.b, ins.ends & ENDS_B != 0),
            if two {
                self.v.own(ins.c, ins.ends & ENDS_C != 0)
            } else {
                Value::None
            },
        ];
        let given = function.call(&args[..1 + usize::from(two)], None, self.zone, self.work);
        // What the function was given is let go as it ends.
        args.into_iter().for_each(value::let_go);
        self.v.put(ins.a, given?);
        Ok(())
    }

    /// An element of a list or a field of a record compared with a text where it
    /// lies, where that can be done at once. The instruction that the row goes on
    /// with is given: where the two that read the element and compare it would go
    /// on, or the first of them.
    #[inline(never)]
    fn at_equal(&mut self, ins: &Ins, code: &[Ins], next: usize) -> usize {
        let Some([index, jump]) = code.get(next..next + 2) else {
            return next;
        };
        let Value::Text(other) = self.v.get(ins.a) else {
            return next;
        };
        let found = match (self.v.get(ins.b), self.v.get(ins.c)) {
            (Value::List(list), Value::Int(place)) => {
                ops::place(*place, list.len()).and_then(|place| list.text_at(place))
            }
            (Value::Record(record), Value::Text(name)) => match self.field(record, name, index.d) {
                Some(Value::Text(text)) => Some(text.as_str()),
                _ => None,
            },
            _ => None,
        };
        let Some(found) = found else {
            return next;
        };
        // What the two count: what is owed at each, and the shorter of the two texts.
        let through = (found.len().min(other.len()) as u64).div_ceil(64);
        if !self
            .work
            .count_within(u64::from(index.units) + u64::from(jump.units) + through)
        {
            return next;
        }
        if (found == other.as_str()) == (jump.op == Op::IfEqual) {
            jump.d as usize
        } else {
            next + 2
        }
    }

    /// The names of a call that are looked at one by one, where there are any.
    #[inline(never)]
    fn keys_begin(&mut self, ints: &mut [i64], ins: &Ins, next: usize) -> Fallible<usize> {
        self.work.count_entered(u64::from(ins.units))?;
        if !matches!(self.v.at(ins.b), Value::List(_)) {
            return Ok(ins.d as usize);
        }
        self.v.put(ins.a, Value::list(Vec::new()));
        ints[ins.c as usize] = 0;
        Ok(next)
    }

    /// A fact that the host is asked for.
    #[inline(never)]
    fn fact(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let name = &*self.program.facts[ins.d as usize];
        let given = if ins.c == 0 {
            self.facts.fact(name, &[])?
        } else {
            let args = self.v.some(ins.b, ins.c as usize);
            if let Some(reaching) = self.program.reaching.as_deref() {
                fits::reach(Some(reaching), (ins.d, name), args, self.work)?;
            }
            value::hand_out(args.iter(), self.work)?;
            let given = self.facts.fact(name, args);
            self.v.empty(ins.b, ins.c as usize);
            given?
        };
        // A fact that is read counts as a function that made what it gives.
        given.hand_over();
        given.count_made(self.work)?;
        self.v.put(ins.a, given);
        Ok(())
    }

    /// One that the host is asked for with the name of the file. Its units are counted.
    #[cold]
    #[inline(never)]
    fn fact_of_file(&mut self, ins: &Ins) -> Fallible<()> {
        let name = &*self.program.facts[ins.d as usize];
        let file = &*self.forms[ins.b as usize].name;
        let given = self.facts.fact_of_file(file, name)?;
        given.hand_over();
        given.count_made(self.work)?;
        self.v.put(ins.a, given);
        Ok(())
    }

    /// A kept value that the host is asked for. Where it keeps one, the row goes on
    /// with it past the value of the `keep`; where it keeps none, that value is
    /// computed next.
    #[inline(never)]
    fn kept(&mut self, ins: &Ins, next: usize) -> Fallible<usize> {
        self.work.count_entered(u64::from(ins.units))?;
        if ins.c == OF_FILE {
            return self.fact_of_file(ins).map(|()| next);
        }
        let form = &self.forms[ins.b as usize];
        let name = &form.keeps[ins.c as usize].name;
        Ok(match self.facts.kept(&form.name, name) {
            Some(kept) => {
                kept.hand_over();
                self.v.put(ins.a, kept);
                ins.d as usize
            }
            None => next,
        })
    }

    /// `NAME(x)` of a declared record.
    #[inline(never)]
    fn read(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let entry = self.program.records[ins.d as usize];
        let record = &self.forms[entry.form as usize].records[entry.at as usize];
        let value = self.v.get(ins.b);
        let read = record.call(value, self.work)?;
        let given = read.unwrap_or_else(|| value.clone());
        self.v.ended_two(ins);
        self.v.put(ins.a, given);
        Ok(())
    }

    /// The functions of patterns whose pattern is written in the file.
    #[inline(never)]
    fn pattern(&mut self, ins: &Ins) -> Fallible<()> {
        self.work.count_entered(u64::from(ins.units))?;
        let entry = self.program.patterns[ins.d as usize];
        let pattern = &self.forms[entry.form as usize].patterns[entry.at as usize];
        let text = self.v.get(ins.b);
        let given = match ins.op {
            Op::PatFind => patterns::find(text, pattern, self.work)?,
            Op::PatAll if ins.ends & PLACES != 0 => {
                patterns::all_with_places(text, pattern, self.work)?
            }
            Op::PatAll => patterns::all(text, pattern, self.work)?,
            Op::PatReplace if ins.ends & EXACTLY != 0 => {
                let (new, exactly) = (self.v.get(ins.c), self.v.get(ins.c + 1));
                let given = patterns::replace(text, pattern, new, exactly, self.work);
                self.v.empty(ins.c, 2);
                given?
            }
            Op::PatReplace => {
                let new = self.v.get(ins.c);
                patterns::replace(text, pattern, new, &Value::None, self.work)?
            }
            Op::PatBegin => {
                let exactly = self.v.get(ins.c);
                let matches = patterns::Matches::to_replace(text, pattern, exactly, self.work)?;
                let found = matches.values(text, pattern, self.work)?;
                self.held.push(matches);
                self.v.put(ins.a, found);
                return Ok(());
            }
            _ => {
                let Some(matches) = self.held.pop() else {
                    return Err(broken("no matches where `re.replace` ends"));
                };
                let Value::List(new) = self.v.get(ins.c) else {
                    return Err(broken("what replaces the matches, which is no list"));
                };
                patterns::replace_each(text, &matches, new, self.zone, self.work)?
            }
        };
        self.v.ended_two(ins);
        self.v.put(ins.a, given);
        Ok(())
    }

    /// What a parameter of a unit of the file takes.
    #[inline(never)]
    fn fits(&mut self, ints: &mut [i64], ins: &Ins) -> Fallible<()> {
        if ins.ends & READS != 0 {
            return self.read(ins);
        }
        // A list may count its elements, so what is owed is counted before it. The
        // other two never have a list that fits.
        if ins.op == Op::Fits {
            self.work.count_entered(u64::from(ins.units))?;
        }
        let of = self.program.params[ins.d as usize];
        let form = &self.forms[of.form as usize];
        let (name, params) = match of.head {
            HeadAt::Function(at) => {
                let function = &form.functions[at as usize];
                (&function.name, &function.params)
            }
            HeadAt::Action(at) => {
                let action = &form.actions[at as usize];
                (&action.name, &action.params)
            }
        };
        let param = &params[of.param as usize];
        if ins.op == Op::Needs {
            return Err(fits::needs(name, param.name.as_str()));
        }
        let value = self.v.get(ins.b);
        if let Some(read) = fits::taken_by(param, name, value, self.work)? {
            // Only a list and a record are made anew, and neither is a plain number.
            self.v.put(ins.b, read);
            return Ok(());
        }
        if ins.op == Op::FitsPlain {
            ints[ins.a as usize] = match value {
                Value::Int(int) => *int,
                Value::Bool(truth) => i64::from(*truth == Truth::Yes),
                _ => {
                    return Err(broken(
                        "a parameter of a plain number that took another value",
                    ));
                }
            };
            self.v.ended(ins);
        }
        Ok(())
    }

    /// A `for` begins: what it goes through is looked at.
    #[inline(never)]
    fn for_begin(&mut self, ints: &mut [i64], ins: &Ins) -> Fallible<()> {
        let what = WHATS[(ins.d as usize).min(WHATS.len() - 1)];
        ops::elements(self.v.at(ins.a), what)?;
        ints[ins.b as usize] = 0;
        Ok(())
    }

    /// The next element of a list into a place of the file of values, at the end of
    /// the steps of a loop, which is how most loops ask for it. The instruction that
    /// the row goes on with is given.
    #[inline(never)]
    fn again(&mut self, ints: &mut [i64], ins: &Ins, next: usize) -> Fallible<usize> {
        // The list is another place than the element, and its values are made, about
        // always: the element goes from the one to the other.
        let (list, to) = (self.v.base + ins.a as usize, self.v.base + ins.c as usize);
        let place = &mut ints[ins.b as usize];
        if let Ok([Value::List(list), to]) = self.v.file.get_disjoint_mut([list, to])
            && let Some(element) = list.made_at(*place as usize)
            // What is owed, and one for the element that is gone through, in one count.
            && self.work.count_within(u64::from(ins.units) + 1)
        {
            *place += 1;
            value::put(to, element.clone());
            return Ok(ins.d as usize);
        }
        self.next(ints, ins, next)
    }

    /// The next element of a list that is gone through, and a jump: where there is
    /// none at the head of a loop, and where there is one at the end of its steps. The
    /// instruction that the row goes on with is given.
    #[inline(never)]
    fn next(&mut self, ints: &mut [i64], ins: &Ins, next: usize) -> Fallible<usize> {
        let units = u64::from(ins.units);
        if ins.ends & NUMBERS != 0 || ins.op == Op::AgainPlain {
            return self.next_number(ints, ins, next);
        }
        let again = ins.op == Op::Again || ins.ends & BACK != 0;
        let place = ints[ins.b as usize];
        let element = match self.v.at(ins.a) {
            Value::List(list) => usize::try_from(place)
                .ok()
                .and_then(|place| list.get(place)),
            _ => {
                self.work.count_entered(units)?;
                return Err(broken("a list that is gone through, and is none"));
            }
        };
        let Some(element) = element else {
            self.work.count_entered(units)?;
            return Ok(if again { next } else { ins.d as usize });
        };
        // What is owed, and one for the element that is gone through, in one count:
        // past the limit it leaves what the two counts leave one after the other.
        self.work.count_entered(units + 1)?;
        ints[ins.b as usize] = place + 1;
        if matches!(ins.op, Op::Next | Op::Again) {
            self.v.put(ins.c, element);
        } else {
            ints[ins.c as usize] = match element {
                Value::Int(int) => int,
                Value::Bool(truth) => i64::from(truth == Truth::Yes),
                _ => {
                    return Err(broken(
                        "an element that was known to be a plain number, and is none",
                    ));
                }
            };
        }
        Ok(if again { ins.d as usize } else { next })
    }

    /// [`Self::next`] for the numbers of a `range`.
    fn next_number(&mut self, ints: &mut [i64], ins: &Ins, next: usize) -> Fallible<usize> {
        let units = u64::from(ins.units);
        // At the end of the steps the number after the last is held, and at their head how many
        // are left.
        let again = ins.op == Op::AgainPlain;
        let first = ins.b as usize;
        let Some([number, step, end]) = ints.get_mut(first..first + 3) else {
            return Err(broken("the numbers of a `range`"));
        };
        if *end == if again { *number } else { 0 } {
            self.work.count_entered(units)?;
            return Ok(if again { next } else { ins.d as usize });
        }
        self.work.count_entered(units + 1)?;
        let element = *number;
        // The one after the last may be past an `int`, and is not gone through. It is the
        // next one only where none is left: that many steps stay below 2 to the 64.
        *number = element.wrapping_add(*step);
        if !again {
            *end -= 1;
            if ins.a == 1 {
                *end = number.wrapping_add(step.wrapping_mul(*end));
            }
        }
        ints[ins.c as usize] = element;
        Ok(if again { ins.d as usize } else { next })
    }

    /// `set` on a name, with its keys or with `+=`.
    #[inline(never)]
    fn put(&mut self, ins: &Ins) -> Fallible<()> {
        // The name lets go of its value while that is changed, so that the value is
        // changed in place where nothing else holds it.
        let mut target = take(self.v.at_mut(ins.a));
        // A field of a record that the name alone holds is what programs set most. It
        // is done here as the operation does it: what is owed and the one unit of the
        // place in one count, and the field looked for once.
        if let (Op::Put1, 0, Value::Record(record), Value::Text(name)) =
            (ins.op, ins.d, &mut target, self.v.get(ins.b))
            && record.is_alone()
        {
            let put = set_field(
                record,
                name,
                self.v.get(ins.c),
                u64::from(ins.units),
                self.work,
            );
            self.v.put(ins.a, target);
            self.v.ended_two(ins);
            return put;
        }
        if let Err(limit) = self.work.count_entered(u64::from(ins.units)) {
            self.v.put(ins.a, target);
            return Err(limit);
        }
        let keys = (ins.d >> 1) as usize;
        let put = match ins.op {
            Op::Put1 => {
                let key = std::slice::from_ref(self.v.get(ins.b));
                ops::put(&mut target, key, self.v.get(ins.c), ins.d != 0, self.work)
            }
            Op::PutN => {
                let all = self.v.some(ins.b, keys);
                ops::put(
                    &mut target,
                    all,
                    self.v.get(ins.c),
                    ins.d & 1 != 0,
                    self.work,
                )
            }
            _ => ops::put(&mut target, &[], self.v.get(ins.b), true, self.work),
        };
        self.v.put(ins.a, target);
        if ins.op == Op::PutN {
            self.v.empty(ins.b, keys);
            if ins.ends & ENDS_C != 0 {
                self.v.put(ins.c, Value::None);
            }
        } else {
            self.v.ended_two(ins);
        }
        put
    }

    /// `set NAME += [VALUE]`. It counts what the text counts: the list of one that it
    /// makes, the `+=`, and what is added.
    #[inline(never)]
    fn push(&mut self, ins: &Ins) -> Fallible<()> {
        // A list that the name alone holds, with room for one more: the four counts
        // of the text are one, which past the limit leaves what the four leave.
        if ins.b & K == 0 {
            let (to, from) = (self.v.base + ins.a as usize, self.v.base + ins.b as usize);
            if let Ok([Value::List(list), element]) = self.v.file.get_disjoint_mut([to, from])
                && let Some(values) = list.alone_mut()
                && (values.len() as u64) < self.work.limits().list
                && self.work.count_within(u64::from(ins.units) + 3)
            {
                values.push(element.clone());
                return Ok(());
            }
        }
        self.work.count_entered(u64::from(ins.units))?;
        self.work.make_list(1)?;
        self.work.count(1)?;
        let element = self.v.get(ins.b).clone();
        match self.v.at_mut(ins.a) {
            Value::List(list) => {
                let whole = list.len() + 1;
                self.work.list_fits(whole)?;
                let counted = if list.is_alone() { 1 } else { whole };
                self.work.count(counted as u64)?;
                list.change().push(element);
            }
            // Any other value is added to as the operation does it.
            target => {
                let one = Value::list(vec![element]);
                ops::add_to(target, &one, self.work)?;
            }
        }
        Ok(())
    }

    /// `set NAME[KEY] = (NAME[KEY] ?? DEFAULT) + VALUE` at once, where it can be done
    /// so. The instruction that the row goes on with is given: the one after the
    /// three that do the same a step at a time, or the first of them.
    #[inline(never)]
    fn bump(&mut self, ins: &Ins, code: &[Ins], next: usize) -> usize {
        let Some([first, second, third]) = code.get(next..next + 3) else {
            return next;
        };
        // What the three count: what is owed at each, and the one unit of the place.
        let units = u64::from(first.units) + u64::from(second.units) + u64::from(third.units) + 1;
        // The name lets go of its value while that is looked at and changed.
        let mut target = take(self.v.at_mut(ins.a));
        let (key, default, more) = (self.v.get(ins.b), self.v.get(ins.c), self.v.get(ins.d));
        let done = bumped(&mut target, key, default, more, units, self.work);
        self.v.put(ins.a, target);
        if done { next + 3 } else { next }
    }

    /// The failure of an instruction that does nothing but fail.
    #[cold]
    #[inline(never)]
    fn fails(&mut self, ins: &Ins) -> Box<Failure> {
        match ins.op {
            Op::FailWith => Failure::from_value(self.v.get(ins.b)),
            Op::FailFirst => Failure::by_language(
                FailureCode::NotThere,
                "`first` found no such element in the list",
            ),
            Op::FailNoNew => wrong_kind(
                &[],
                "`re.replace` takes a text or a function as `new`".to_owned(),
            ),
            _ => {
                let what = self
                    .program
                    .unbuilt
                    .get(ins.d as usize)
                    .copied()
                    .unwrap_or("this");
                crate::form::not_built(what)
            }
        }
    }
}

impl Files {
    /// Room for so many places in each file.
    #[inline(always)]
    pub(crate) fn room(&mut self, ints: u32, vals: u32) {
        if self.ints.len() < ints as usize {
            self.ints.resize(ints as usize, 0);
        }
        if self.vals.len() < vals as usize {
            self.vals.resize_with(vals as usize, || Value::None);
        }
    }
}

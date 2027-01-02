//! Makes the rows of instructions of the files that were loaded together.
//!
//! A value is gone through as the reference goes through it: along a chain in a loop,
//! and into what stands in brackets by a call. So the units that the instructions count
//! are those of the nodes in the order in which the text enters them, and a chain as
//! long as a file is takes no more of the stack here than there.
//!
//! What is known to be an `int` or a `bool` lies in the file of plain numbers, and every
//! other value in the file of values. A part of a value that is being computed lies in
//! a place above the names, and the instruction that reads it empties it: a value that
//! such a place still held would have one holder more than the text gives it.

mod steps;

use std::rc::Rc;

use crate::tables::HashMap;

use super::code::{
    BACK, ENDS_B, ENDS_C, ENDS_D, EXACTLY, Entry, HeadAt, Ins, JUMPS, K, NOTHING, NUMBERS, OF_FILE,
    Of, Op, PLACES, ParamAt, Place, Program, READS, Unit,
};
use crate::about::Spot;
use crate::fits;
use crate::flow;
use crate::form::{At, BlockAt, FieldKey, Form, Given, Node, Order, Param, Part, PatternUse, Row};
use crate::kinds::{Known, MOST_VERSIONS, OfUse, of_use};
use crate::tree::{Operator, Quantity};
use crate::value::{FieldAt, Record, Text, Value};

/// The number of an instruction that is not written yet.
type Label = u32;

/// The most units that one instruction counts.
const MOST_OWED: u32 = u16::MAX as u32;

/// How deep a condition is followed into its `and`s, `or`s and `not`s before it is
/// computed as any value is.
const DEEPEST_CONDITION: u32 = 16;

/// What goes through a list, for the failure of what is no list.
pub(crate) const WHATS: [&str; 6] = [
    "a `for`",
    "a search",
    "a list that is built",
    "`re.replace`",
    "a call for each element",
    "a record that is built",
];
const WHAT_FOR: u32 = 0;
const WHAT_SEARCH: u32 = 1;
const WHAT_BUILD: u32 = 2;
const WHAT_REPLACE: u32 = 3;
const WHAT_BUILD_RECORD: u32 = 5;

/// Whether what is known of a value puts it into the file of plain numbers.
pub(crate) fn is_plain(known: Known) -> bool {
    matches!(known, Known::Int | Known::Bool)
}

/// A value that an instruction reads: a place of the file of values or a constant, and
/// whether the place holds a part of a value that is computed, which the instruction
/// empties.
#[derive(Clone, Copy, Debug)]
struct Val {
    at: u32,
    temp: bool,
}

/// Where that lies which a loop goes through.
#[derive(Clone, Copy, Debug)]
enum Through {
    /// A list in a place of the file of values, and the place of its next element in one
    /// of the file of plain numbers.
    List(u32, u32),
    /// The numbers of a `range`: the next one, the step to the one after it, and how many are
    /// left, from the first of these places of the file of plain numbers on. The second is that
    /// of the name that gets them.
    Numbers(u32, u32),
}

/// The step that is being made, by its block and its number in it.
type StepAt = (BlockAt, u32);

/// Where a loop asks for its next element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// Before each turn: past the last element, it goes on where it is told.
    Each,
    /// The same, before the first turn only: [`Turn::Again`] asks for the others.
    First,
    /// At the end of the steps: it goes on where it is told with the next element, and with
    /// the instruction after it past the last.
    Again,
}

/// Where a value lies once it is computed.
#[derive(Clone, Copy, Debug)]
enum Cur {
    /// In a place of the file of plain numbers, as an `int` or a `bool`.
    Plain(u32, Known),
    Val(Val),
}

/// The two places that a value may be computed into: one of each file.
#[derive(Clone, Copy, Debug)]
struct Into {
    v: u32,
    i: u32,
}

/// Where what is computed should lie.
#[derive(Clone, Copy, Debug)]
enum Want {
    Val(u32),
    Int(u32),
}

/// A node of a chain whose left part is being computed.
struct Open {
    at: At,
    /// Of a `??`: where a failure of its first value goes on.
    handler: Label,
}

/// Where two ways through a value meet: after the second value of an `and`, an `or` or
/// a `??`, and after the `else` of an `if`.
struct Join {
    /// How many nodes were open when it was begun.
    depth: usize,
    label: Label,
    /// Whether the value lies in the file of plain numbers there.
    plain: Option<Known>,
}

/// What is being made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Making {
    /// A `let` of a file or the value after `=` of a parameter, and a function: a use
    /// of it ends with what it gives.
    Unit,
    /// A row of an action: it ends where the steps of the action go on.
    Action,
}

/// A loop of steps that is open, for a `break` and for a `continue`: where it ends,
/// and where its next turn begins.
struct Loop {
    end: Label,
    next: Label,
}

/// A constant that is kept once.
#[derive(PartialEq, Eq, Hash)]
enum Small {
    None,
    Bool(bool),
    Int(i64),
}

struct Maker<'a> {
    forms: &'a [Form],
    form: &'a Form,
    form_at: u32,
    /// For each file, whether each of its nodes reaches a use of a function of a file.
    reaches: &'a [Vec<bool>],
    program: Program,
    smalls: HashMap<Small, u32>,
    plains: HashMap<i64, u32>,
    facts: HashMap<Entry, u32>,
    records: HashMap<Entry, u32>,
    patterns: HashMap<Entry, u32>,
    stars: HashMap<Entry, u32>,
    /// For each file, the units of the versions of each function, and `NOTHING` for one that
    /// nothing uses. A file has them from the first use of one.
    versions: Vec<Vec<[u32; MOST_VERSIONS]>>,
    /// Those that are still to be made: the file, the function and the number of each.
    to_make: Vec<(u32, u32, u32)>,
    /// What is known of the nodes of the file in the version that is being made. It is empty
    /// where what is known for any use holds.
    in_version: Vec<Known>,

    making: Making,
    /// The unit that is being made.
    unit: u32,
    /// Where each slot of the unit lies, and what is known of it.
    places: Vec<Place>,
    slot_kinds: Vec<Known>,
    /// What the unit gives.
    gives: Known,
    /// How many places of each file are names.
    named_ints: u32,
    named_vals: u32,
    /// The next free place of each file, and the most that the unit has used.
    it: u32,
    vt: u32,
    ints: u32,
    vals: u32,
    /// The units of the nodes that were entered since the last instruction.
    owe: u32,
    /// The units that are owed since the last instruction that counts.
    running: u32,
    labels: Vec<u32>,
    /// The instructions whose part `d` is a label.
    jumps: Vec<usize>,
    /// Whether a label stands at the next instruction.
    at_label: bool,
    loops: Vec<Loop>,
    /// The step that is being made.
    at: StepAt,
    /// The names of the action, by their slots, that a `defer` before that step reads: what is
    /// put off does so where the run has reached a limit too. Empty where no `defer` stands.
    read_later: Vec<bool>,
    /// Whether the row stops for its host, and the innermost `for` that is open in such a
    /// row, by its number in the passes of the program, or [`NOTHING`].
    stops: bool,
    within: u32,
}

/// A record with the names of the fields, where each of them is written and stands once.
/// What the record holds under them is of no use.
fn with_names_of(fields: &[(FieldKey, At)]) -> Option<Record> {
    let mut names = Record::default();
    for (key, _) in fields {
        let FieldKey::Name(name) = key else {
            return None;
        };
        names.set(name.clone(), Value::None);
    }
    (!fields.is_empty() && names.len() == fields.len()).then(|| names.sharing())
}

/// Makes the rows of the files that were loaded together.
pub(crate) fn make(forms: &[Form]) -> Program {
    if forms.is_empty() {
        return Program::default();
    }
    let reaches: Vec<Vec<bool>> = forms.iter().map(reaches).collect();
    let mut program = Program::default();
    program.of.reserve_exact(forms.len());
    // Where every name lies is worked out first: a use of a function computes its
    // arguments into the places of the function.
    for form in forms {
        let mut of = Of::default();
        let unit = |program: &mut Program, kinds: &[Known], gives: Known| {
            program.units.push(layout(kinds, gives));
            program.units.len() as u32 - 1
        };
        for (_, row) in &form.lets {
            of.lets
                .push(unit(&mut program, &row.kinds, kind_of(form, row.value)));
        }
        let defaults = |program: &mut Program, params: &[Param]| -> u32 {
            let first = program.units.len() as u32;
            for row in params.iter().filter_map(|param| param.default.as_ref()) {
                let gives = kind_of(form, row.value);
                program.units.push(layout(&row.kinds, gives));
            }
            first
        };
        for function in &form.functions {
            of.function_defaults
                .push(defaults(&mut program, &function.params));
            of.functions
                .push(unit(&mut program, &function.kinds, function.gives));
        }
        of.actions.reserve_exact(form.actions.len());
        of.whole_actions.reserve_exact(form.actions.len());
        of.action_defaults.reserve_exact(form.actions.len());
        for action in &form.actions {
            of.action_defaults
                .push(defaults(&mut program, &action.params));
            of.actions
                .push(unit(&mut program, &action.kinds, Known::Any));
            // One that a step uses as a whole is a second unit: a host may begin with the
            // action all the same, or a step use it in a way that waits, and then its steps
            // are done one at a time.
            of.whole_actions.push(match action.is_used_whole {
                true => {
                    let whole = unit(&mut program, &action.kinds, action.gives);
                    program.units[whole as usize].is_action = true;
                    whole
                }
                false => NOTHING,
            });
        }
        of.values = vec![NOTHING; form.nodes.len()];
        of.steps = form
            .blocks
            .iter()
            .map(|block| vec![NOTHING; block.steps.len()])
            .collect();
        of.value_units = vec![NOTHING; form.nodes.len()];
        of.block_units = vec![NOTHING; form.blocks.len()];
        program.of.push(of);
    }
    let mut maker = Maker {
        forms,
        form: &forms[0],
        form_at: 0,
        reaches: &reaches,
        program,
        smalls: HashMap::default(),
        plains: HashMap::default(),
        facts: HashMap::default(),
        records: HashMap::default(),
        patterns: HashMap::default(),
        stars: HashMap::default(),
        versions: vec![Vec::new(); forms.len()],
        to_make: Vec::new(),
        in_version: Vec::new(),
        making: Making::Unit,
        unit: 0,
        places: Vec::new(),
        slot_kinds: Vec::new(),
        gives: Known::Any,
        named_ints: 0,
        named_vals: 0,
        it: 0,
        vt: 0,
        ints: 0,
        vals: 0,
        owe: 0,
        running: 0,
        labels: Vec::new(),
        jumps: Vec::new(),
        at_label: false,
        loops: Vec::new(),
        at: (0, 0),
        read_later: Vec::new(),
        stops: false,
        within: NOTHING,
    };
    for (at, form) in forms.iter().enumerate() {
        maker.form = form;
        maker.form_at = at as u32;
        maker.file();
    }
    maker.of_versions();
    let mut program = maker.program;
    program
        .marks
        .sort_by_key(|mark| (mark.start, std::cmp::Reverse(mark.end)));
    program
}

/// What is known of the value of a node.
fn kind_of(form: &Form, at: At) -> Known {
    form.kinds.get(at as usize).copied().unwrap_or_default()
}

/// Where the slots of a unit lie, by what is known of each, and what a use of it needs
/// before any part of a value is computed.
fn layout(kinds: &[Known], gives: Known) -> Unit {
    let (mut ints, mut vals) = (0, 0);
    let places = kinds
        .iter()
        .map(|known| {
            if is_plain(*known) {
                ints += 1;
                Place::Int(ints - 1)
            } else {
                vals += 1;
                Place::Val(vals - 1)
            }
        })
        .collect();
    Unit {
        entry: NOTHING,
        ints,
        vals,
        named: vals,
        gives,
        places,
        kinds: kinds.to_vec(),
        is_action: false,
    }
}

/// For each node of a file, whether it reaches a use of a function of a file. A part
/// stands before the node that holds it, so one turn through the nodes is enough.
fn reaches(form: &Form) -> Vec<bool> {
    let mut reaches = vec![false; form.nodes.len()];
    let mut parts = Vec::new();
    for (at, node) in form.nodes.iter().enumerate() {
        parts.clear();
        flow::parts(node, &mut parts);
        reaches[at] = matches!(node, Node::CallFile { .. })
            || parts
                .iter()
                .any(|part| reaches.get(*part as usize).copied().unwrap_or(true));
    }
    reaches
}

impl<'a> Maker<'a> {
    /// The rows of one file.
    fn file(&mut self) {
        let form = self.form;
        let at = self.form_at as usize;
        for (number, (_, row)) in form.lets.iter().enumerate() {
            let unit = self.program.of[at].lets[number];
            self.row(unit, row);
        }
        for (number, function) in form.functions.iter().enumerate() {
            let defaults = function.params.iter();
            let defaults = defaults.filter_map(|param| param.default.as_ref());
            for (unit, row) in (self.program.of[at].function_defaults[number]..).zip(defaults) {
                self.row(unit, row);
            }
            let unit = self.program.of[at].functions[number];
            self.function(unit, function.body, &function.kinds);
        }
        for (number, action) in form.actions.iter().enumerate() {
            // The value after `=` of a parameter is a unit that the steps of a run do,
            // where a use of the action begins. They find it by its node.
            let defaults = action.params.iter();
            let defaults = defaults.filter_map(|param| param.default.as_ref());
            for (unit, row) in (self.program.of[at].action_defaults[number]..).zip(defaults) {
                self.row(unit, row);
                self.program.of[at].values[row.value as usize] =
                    self.program.units[unit as usize].entry;
                self.program.of[at].value_units[row.value as usize] = unit;
            }
            let unit = self.program.of[at].actions[number];
            self.action(unit, action);
            let whole = self.program.of[at].whole_actions[number];
            if whole != NOTHING {
                self.whole_action(whole, action);
            }
        }
    }

    /// Begins a unit: its names lie where its layout says, and nothing is owed.
    fn begin(&mut self, unit: u32, making: Making, kinds: &[Known]) {
        let of = &self.program.units[unit as usize];
        self.unit = unit;
        self.places = of.places.clone();
        self.slot_kinds = kinds.to_vec();
        self.gives = of.gives;
        (self.named_ints, self.named_vals) = (of.ints, of.vals);
        (self.it, self.vt) = (of.ints, of.vals);
        // What it gives lies in the first place of one file.
        self.ints = of
            .ints
            .max(u32::from(is_plain(of.gives) && making == Making::Unit));
        self.vals = of
            .vals
            .max(u32::from(!is_plain(of.gives) && making == Making::Unit));
        self.making = making;
        (self.owe, self.running) = (0, 0);
        self.labels.clear();
        self.jumps.clear();
        self.loops.clear();
        self.read_later.clear();
    }

    /// Ends a unit: its jumps go to the instructions that their labels stand at, and
    /// a use of it has the places that it used.
    fn end(&mut self, unit: u32) {
        for at in std::mem::take(&mut self.jumps) {
            let ins = &mut self.program.code[at];
            ins.d = self.labels[ins.d as usize];
        }
        let of = &mut self.program.units[unit as usize];
        (of.ints, of.vals) = (self.ints, self.vals);
    }

    /// A `let` of a file, or the value after `=` of a parameter.
    fn row(&mut self, unit: u32, row: &Row) {
        self.begin(unit, Making::Unit, &row.kinds);
        self.program.units[unit as usize].entry = self.program.code.len() as u32;
        self.tail(row.value);
        self.end(unit);
    }

    // ---- places, labels and instructions ----

    fn int_temp(&mut self) -> u32 {
        self.ints_temp(1)
    }

    /// So many places of the file of plain numbers, one after another.
    fn ints_temp(&mut self, count: u32) -> u32 {
        self.it += count;
        self.ints = self.ints.max(self.it);
        self.it - count
    }

    fn val_temp(&mut self) -> u32 {
        self.vals_temp(1)
    }

    /// So many places of the file of values, one after another.
    fn vals_temp(&mut self, count: u32) -> u32 {
        self.vt += count;
        self.vals = self.vals.max(self.vt);
        self.vt - count
    }

    fn mark(&self) -> (u32, u32) {
        (self.it, self.vt)
    }

    fn release(&mut self, mark: (u32, u32)) {
        (self.it, self.vt) = mark;
    }

    /// Whether a place of the file of values holds a part of a value, and no name.
    fn is_temp(&self, at: u32) -> bool {
        at & K == 0 && at >= self.named_vals
    }

    fn label(&mut self) -> Label {
        self.labels.push(NOTHING);
        self.labels.len() as Label - 1
    }

    /// The label stands at the next instruction. What is owed is counted before it:
    /// whatever jumps to it has counted its own.
    fn here(&mut self, label: Label) {
        self.settle();
        self.labels[label as usize] = self.program.code.len() as u32;
        self.at_label = true;
    }

    /// Counts what is owed: where that is past the limit, nothing after it is done.
    fn settle(&mut self) {
        self.running += std::mem::take(&mut self.owe);
        if self.running > 0 {
            self.emit(Ins::new(Op::Count));
        }
    }

    fn emit(&mut self, mut ins: Ins) -> usize {
        self.at_label = false;
        self.running += std::mem::take(&mut self.owe);
        while self.running > MOST_OWED {
            let mut count = Ins::new(Op::Count);
            count.units = MOST_OWED as u16;
            self.program.code.push(count);
            self.program.owed.push(0);
            self.running -= MOST_OWED;
        }
        if ins.op.counts() {
            ins.units = self.running as u16;
            self.running = 0;
            self.program.owed.push(0);
        } else {
            self.program.owed.push(self.running as u16);
        }
        self.program.code.push(ins);
        self.program.code.len() - 1
    }

    /// As [`Self::here`] for a label that everything that jumps to it stands before: where
    /// nothing does, there is no label, and what is owed is counted later.
    fn here_if_met(&mut self, label: Label) {
        let code = &self.program.code;
        if self.jumps.iter().rev().any(|at| code[*at].d == label) {
            self.here(label);
        }
    }

    /// An instruction that may go on at a label.
    fn jump(&mut self, mut ins: Ins, to: Label) {
        ins.d = to;
        self.with_the_last(&ins);
        let at = self.emit(ins);
        self.jumps.push(at);
    }

    /// Lets the instruction before a jump do both at once, where it makes the plain number
    /// that the jump asks for. The jump stands behind it as before, and is done alone where
    /// the units of both are past the limit. Where a label stands between the two, they are
    /// left apart: what jumps there does the second without the first.
    fn with_the_last(&mut self, jump: &Ins) {
        self.running += std::mem::take(&mut self.owe);
        let Some(last) = self.program.code.len().checked_sub(1) else {
            return;
        };
        if self.at_label || self.running > MOST_OWED {
            return;
        }
        let before = &mut self.program.code[last];
        match (before.op, jump.op) {
            // One more, and a comparison with another number: the end of a turn of most
            // loops.
            (Op::IntAddI, Op::IfIntLess | Op::IfIntLessI)
                if before.a == before.b
                    && before.a == jump.b
                    && !(jump.op == Op::IfIntLess && jump.c == jump.b) =>
            {
                before.op = if jump.op == Op::IfIntLess {
                    Op::StepLess
                } else {
                    Op::StepLessI
                };
                (before.b, before.d) = (jump.c, jump.d);
                before.units = self.running as u16;
                self.jumps.push(last);
            }
            (Op::Order | Op::Equal | Op::In | Op::Starts, Op::IfZero | Op::UnlessZero)
                if before.a == jump.b =>
            {
                before.ends |= JUMPS;
            }
            _ => {}
        }
    }

    /// An instruction with a place that it writes and up to three values that it reads.
    /// `into_vals` says whether the place that it writes is of the file of values: a
    /// value that it reads from that same place is not emptied then.
    fn op(&mut self, op: Op, a: u32, into_vals: bool, read: [Option<Val>; 3], d: u32) {
        let mut ins = Ins::new(op);
        (ins.a, ins.d) = (a, d);
        let bits = [ENDS_B, ENDS_C, ENDS_D];
        for (at, val) in read.into_iter().enumerate() {
            let Some(val) = val else { continue };
            match at {
                0 => ins.b = val.at,
                1 => ins.c = val.at,
                _ => ins.d = val.at,
            }
            if val.temp && !(into_vals && val.at == a) {
                ins.ends |= bits[at];
            }
        }
        if op == Op::Index
            && ins.c & K != 0
            && matches!(self.program.consts[(ins.c & !K) as usize], Value::Text(_))
        {
            self.program.fields.push(FieldAt::default());
            ins.d = self.program.fields.len() as u32;
        }
        self.emit(ins);
    }

    fn free(&mut self, from: u32, to: u32) {
        if from < to {
            let mut ins = Ins::new(Op::Free);
            (ins.a, ins.b) = (from, to);
            self.emit(ins);
        }
    }

    // ---- constants and entries ----

    fn constant(&mut self, value: &Value) -> Val {
        let small = match value {
            Value::None => Some(Small::None),
            Value::Bool(truth) => Some(Small::Bool(*truth == crate::value::Truth::Yes)),
            Value::Int(int) => Some(Small::Int(*int)),
            _ => None,
        };
        let consts = &mut self.program.consts;
        let at = match small {
            Some(small) => *self.smalls.entry(small).or_insert_with(|| {
                consts.push(value.clone());
                consts.len() as u32 - 1
            }),
            None => {
                consts.push(value.clone());
                consts.len() as u32 - 1
            }
        };
        Val {
            at: K | at,
            temp: false,
        }
    }

    /// A plain number into a place: written in the instruction where it is small.
    fn plain_constant(&mut self, into: u32, number: i64) {
        match i32::try_from(number) {
            Ok(small) => {
                let mut ins = Ins::new(Op::IntI);
                (ins.a, ins.c) = (into, small as u32);
                self.emit(ins);
            }
            Err(_) => {
                let plains = &mut self.program.plains;
                let at = *self.plains.entry(number).or_insert_with(|| {
                    plains.push(number);
                    plains.len() as u32 - 1
                });
                let mut ins = Ins::new(Op::IntK);
                (ins.a, ins.d) = (into, at);
                self.emit(ins);
            }
        }
    }

    fn fact(&mut self, at: u32) -> u32 {
        let entry = Entry {
            form: self.form_at,
            at,
        };
        let facts = &mut self.program.facts;
        *self.facts.entry(entry).or_insert_with(|| {
            facts.push(self.form.facts[at as usize].clone());
            let number = facts.len() as u32 - 1;
            if let Some(reaching) = &self.form.reaching
                && let Some((_, params)) = reaching.0.iter().find(|(fact, _)| *fact == at)
            {
                let reaching = self.program.reaching.get_or_insert_default();
                reaching.0.push((number, Rc::clone(params)));
            }
            number
        })
    }

    fn pattern(&mut self, at: u32) -> u32 {
        let entry = Entry {
            form: self.form_at,
            at,
        };
        let patterns = &mut self.program.patterns;
        *self.patterns.entry(entry).or_insert_with(|| {
            patterns.push(entry);
            patterns.len() as u32 - 1
        })
    }

    fn record(&mut self, at: u32) -> u32 {
        let entry = Entry {
            form: self.form_at,
            at,
        };
        let records = &mut self.program.records;
        *self.records.entry(entry).or_insert_with(|| {
            records.push(entry);
            records.len() as u32 - 1
        })
    }

    fn stars(&mut self, at: u32) -> u32 {
        let entry = Entry {
            form: self.form_at,
            at,
        };
        let stars = &mut self.program.stars;
        *self.stars.entry(entry).or_insert_with(|| {
            stars.push(entry);
            stars.len() as u32 - 1
        })
    }

    fn unbuilt(&mut self, what: &'static str) {
        self.program.unbuilt.push(what);
        let mut ins = Ins::new(Op::Unbuilt);
        ins.d = self.program.unbuilt.len() as u32 - 1;
        self.emit(ins);
    }

    // ---- what is known of a node ----

    fn known(&self, at: At) -> Known {
        match self.in_version.get(at as usize) {
            Some(known) => *known,
            None => kind_of(self.form, at),
        }
    }

    /// The unit of a function for a use of it: that of the version with what is known of what
    /// the use gives, where there is one.
    fn unit_for(&mut self, of: u32, function: u32, args: &[Option<At>]) -> u32 {
        let for_any = self.program.of[of as usize].functions[function as usize];
        let form = &self.forms[of as usize];
        let head = &form.functions[function as usize];
        if head.versions.is_empty() {
            return for_any;
        }
        let known = |at| Some(self.known(at));
        let of_default = |at| Some(kind_of(form, at));
        let OfUse::More(given) = of_use(head, args, known, of_default) else {
            return for_any;
        };
        let made = head.versions.iter().position(|made| made.given == given);
        let Some(at) = made else {
            return for_any;
        };
        let units = &mut self.versions[of as usize];
        if units.is_empty() {
            units.resize(form.functions.len(), [NOTHING; MOST_VERSIONS]);
        }
        let unit = &mut units[function as usize][at];
        if *unit == NOTHING {
            let version = &head.versions[at];
            *unit = self.program.units.len() as u32;
            let made = layout(&version.slots, version.gives);
            self.program.units.push(made);
            self.to_make.push((of, function, at as u32));
        }
        *unit
    }

    /// The versions of functions that something uses. One may use another.
    fn of_versions(&mut self) {
        // What is known in each file, with that of a version where one is being made.
        let mut known: Vec<Vec<Known>> = Vec::new();
        known.resize_with(self.forms.len(), Vec::new);
        while let Some((of, function, at)) = self.to_make.pop() {
            let unit = self.versions[of as usize][function as usize][at as usize];
            self.form = &self.forms[of as usize];
            self.form_at = of;
            let function = &self.form.functions[function as usize];
            let version = &function.versions[at as usize];
            self.in_version = std::mem::take(&mut known[of as usize]);
            if self.in_version.is_empty() {
                self.in_version.clone_from(&self.form.kinds);
            }
            for (at, known) in &version.nodes {
                self.in_version[*at as usize] = *known;
            }
            self.function(unit, function.body, &version.slots);
            for (at, _) in &version.nodes {
                self.in_version[*at as usize] = kind_of(self.form, *at);
            }
            known[of as usize] = std::mem::take(&mut self.in_version);
        }
    }

    /// The int that a node writes, where it is one that an instruction can hold.
    fn written_int(&self, at: At) -> Option<i32> {
        match &self.form.nodes[at as usize] {
            Node::Constant(Value::Int(int)) => i32::try_from(*int).ok(),
            _ => None,
        }
    }

    /// Whether a node reaches a use of a function of a file.
    fn calls(&self, at: At) -> bool {
        let reaches = &self.reaches[self.form_at as usize];
        reaches.get(at as usize).copied().unwrap_or(true)
    }

    /// A value that lies somewhere as it is: a constant, or a name of the file of
    /// values. Reading it takes no instruction.
    fn lies(&mut self, at: At) -> Option<Val> {
        let form = self.form;
        match &form.nodes[at as usize] {
            Node::Constant(value) => Some(self.constant(value)),
            Node::Slot(slot) => match self.places.get(*slot as usize) {
                Some(Place::Val(place)) => Some(Val {
                    at: *place,
                    temp: false,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    // ---- a value where it is wanted ----

    /// A value that is put at the end of a text, with white space before its later lines.
    fn text_show(&mut self, text: u32, value: At, white: Option<&Text>) {
        let value = self.operand(value);
        let mut ins = Ins::new(Op::TextShow);
        (ins.a, ins.b) = (text, value.at);
        if let Some(white) = white {
            ins.d = self.constant(&Value::Text(white.clone())).at;
        }
        ins.ends = u8::from(value.temp) * ENDS_B;
        self.emit(ins);
    }

    /// A value for an instruction to read: where it lies, or in a new place.
    fn operand(&mut self, at: At) -> Val {
        if let Some(lies) = self.lies(at) {
            return lies;
        }
        let place = self.val_temp();
        self.value_into(at, place);
        Val {
            at: place,
            temp: true,
        }
    }

    /// A value that lies in a name is read there, and not copied, unless a function of
    /// a file is used before the instruction that reads it: such a function may change
    /// a value in place while it has one holder, and the text has copied this one.
    fn steady(&mut self, val: Val, before: At) -> Val {
        if val.temp || val.at & K != 0 || !self.calls(before) {
            return val;
        }
        self.copied(val)
    }

    fn copied(&mut self, val: Val) -> Val {
        let place = self.val_temp();
        self.op(Op::Move, place, true, [Some(val), None, None], 0);
        Val {
            at: place,
            temp: true,
        }
    }

    /// Where an element of a list or a field of a record is compared with a value,
    /// and the three lie ready: the instruction that compares the element where it
    /// lies, before those that read it and then compare it. Where it stands is given.
    /// Its parts are written once the two after it are made.
    fn at_equal(&mut self, left: At, right: At) -> Option<usize> {
        let form = self.form;
        let Node::Index { base, key } = &form.nodes[left as usize] else {
            return None;
        };
        let lies = |at: At| matches!(form.nodes[at as usize], Node::Constant(_) | Node::Slot(_));
        (lies(*base) && lies(*key) && lies(right)).then(|| self.emit(Ins::new(Op::AtEqual)))
    }

    /// Holds the instruction that compares an element where it lies against the two
    /// that were made after it: it passes over two, so they must be the two that do
    /// what it does, an element read from places that lie ready and compared with
    /// one that does. It takes its parts from them. Where they are not, it is made to
    /// do nothing.
    fn at_equal_held(&mut self, at_once: usize) {
        let code = &mut self.program.code;
        let last = code.len() - 1;
        let (index, jump) = (code[(at_once + 1).min(last)], code[last]);
        let held = last == at_once + 2
            && index.op == Op::Index
            && index.ends == 0
            && matches!(jump.op, Op::IfEqual | Op::UnlessEqual)
            && jump.b == index.a
            && jump.ends == ENDS_B;
        if held {
            let ins = &mut code[at_once];
            (ins.a, ins.b, ins.c) = (jump.c, index.b, index.c);
        } else {
            // Places that are emptied, none of them: an instruction that does nothing.
            code[at_once] = Ins::new(Op::Free);
        }
    }

    /// Two values for an instruction to read, the left computed first.
    fn pair(&mut self, left: At, right: At) -> (Val, Val) {
        let left = self.operand(left);
        let left = self.steady(left, right);
        (left, self.operand(right))
    }

    /// A value into a place of the file of values.
    fn value_into(&mut self, at: At, into: u32) {
        let cur = self.compute(at, Want::Val(into));
        self.val_of(cur, into);
    }

    /// An `int` or a `bool` into a place of the file of plain numbers.
    fn plain_into(&mut self, at: At, into: u32) {
        let cur = self.compute(at, Want::Int(into));
        self.int_of(cur, into);
    }

    /// An `int` or a `bool` where it lies, or in a new place.
    fn plain_operand(&mut self, at: At) -> u32 {
        let form = self.form;
        if let Node::Slot(slot) = &form.nodes[at as usize]
            && let Some(Place::Int(place)) = self.places.get(*slot as usize)
        {
            return *place;
        }
        let place = self.int_temp();
        self.plain_into(at, place);
        place
    }

    fn val_of(&mut self, cur: Cur, into: u32) {
        match cur {
            Cur::Val(val) if val.at == into => {}
            Cur::Val(val) => self.op(Op::Move, into, true, [Some(val), None, None], 0),
            Cur::Plain(place, known) => {
                let mut ins = Ins::new(if known == Known::Bool {
                    Op::OfBool
                } else {
                    Op::OfInt
                });
                (ins.a, ins.b) = (into, place);
                self.emit(ins);
            }
        }
    }

    fn int_of(&mut self, cur: Cur, into: u32) {
        match cur {
            Cur::Plain(place, _) if place == into => {}
            Cur::Plain(place, _) => {
                let mut ins = Ins::new(Op::IntMove);
                (ins.a, ins.b) = (into, place);
                self.emit(ins);
            }
            Cur::Val(val) if val.at & K != 0 => {
                // A constant that is written is a plain number at once.
                match self.program.consts.get((val.at & !K) as usize) {
                    Some(Value::Int(int)) => self.plain_constant(into, *int),
                    Some(Value::Bool(truth)) => {
                        self.plain_constant(into, i64::from(*truth == crate::value::Truth::Yes));
                    }
                    _ => self.op(Op::ToPlain, into, false, [Some(val), None, None], 0),
                }
            }
            // Which of the two it is shows in the value.
            Cur::Val(val) => self.op(Op::ToPlain, into, false, [Some(val), None, None], 0),
        }
    }

    /// A value as something that an instruction of values reads.
    fn as_val(&mut self, cur: Cur, into: u32) -> Val {
        match cur {
            Cur::Val(val) => val,
            Cur::Plain(..) => {
                self.val_of(cur, into);
                Val {
                    at: into,
                    temp: true,
                }
            }
        }
    }

    // ---- a value, along its chain ----

    /// Computes a value, and says where it lies: in the place that is wanted, in the
    /// place of the other file that this made for it, or where it lay already. What
    /// this gives is read at once by whoever asked.
    ///
    /// A chain is gone along as the reference goes along it: the nodes whose left part
    /// is still to come are written down, the innermost part is computed, and each of
    /// them then takes what its left part gave. What stands after an `else`, after a
    /// `let`, and on the right of `and`, `or` and `??` is the next turn of the loop.
    fn compute(&mut self, at: At, want: Want) -> Cur {
        let form = self.form;
        let mark = self.mark();
        // The two places that the parts of this value go through. The place that is
        // wanted is one of them where no name lies in it: a name may be read by the
        // value that is computed.
        let v = match want {
            Want::Val(into) if self.is_temp(into) => into,
            _ => NOTHING,
        };
        let i = match want {
            Want::Int(into) if into >= self.named_ints => into,
            _ => NOTHING,
        };
        let mut through = Into { v, i };
        let mut open: Vec<Open> = Vec::new();
        let mut joins: Vec<Join> = Vec::new();
        let mut at = at;
        let cur = loop {
            // Down to the part that is computed first.
            let mut cur = loop {
                let node = &form.nodes[at as usize];
                match node {
                    Node::Index { base: left, .. } | Node::Arithmetic { left, .. } => {
                        self.owe += 1;
                        open.push(Open { at, handler: 0 });
                        at = *left;
                    }
                    Node::Default { first, second, all } => {
                        let whole = open.is_empty() && joins.is_empty();
                        if !*all
                            && let Some(fused) =
                                self.index_or(*first, *second, want, whole, &mut through)
                        {
                            break fused;
                        }
                        self.owe += 1;
                        self.through(&mut through);
                        let handler = self.label();
                        let mut ins = Ins::new(if *all { Op::TryAll } else { Op::Try });
                        ins.c = through.v;
                        self.jump(ins, handler);
                        open.push(Open { at, handler });
                        at = *first;
                    }
                    Node::And { first, .. } | Node::Or { first, .. } => {
                        self.owe += 1;
                        open.push(Open { at, handler: 0 });
                        at = *first;
                    }
                    Node::Let { slot, value, then } => {
                        self.let_value(*slot, *value);
                        at = *then;
                    }
                    Node::If {
                        test,
                        then,
                        otherwise,
                    } => {
                        self.owe += 1;
                        self.through(&mut through);
                        let (no, end) = (self.label(), self.label());
                        self.cond(*test, no, false, 0);
                        let plain = Some(self.known(at)).filter(|known| is_plain(*known));
                        self.deliver_node(*then, plain, through);
                        self.jump(Ins::new(Op::Jump), end);
                        self.here(no);
                        joins.push(Join {
                            depth: open.len(),
                            label: end,
                            plain,
                        });
                        at = *otherwise;
                    }
                    _ => {
                        // What is wanted is where the whole value should lie: a part
                        // of it goes through the places of this value.
                        let whole = open.is_empty() && joins.is_empty();
                        let into = match want {
                            _ if !whole => {
                                self.through(&mut through);
                                through
                            }
                            Want::Val(into) => Into {
                                v: into,
                                i: NOTHING,
                            },
                            Want::Int(into) => Into {
                                v: NOTHING,
                                i: into,
                            },
                        };
                        break self.single(at, into);
                    }
                }
            };
            // Back out: each node that is open takes what its left part gave, or the
            // value goes on with its right part.
            let next = loop {
                // Where two ways meet, what was computed lies in the place of both.
                while joins.last().is_some_and(|join| join.depth == open.len()) {
                    let Some(join) = joins.pop() else { break };
                    cur = self.deliver(cur, join.plain, through);
                    self.here(join.label);
                }
                let Some(outer) = open.pop() else {
                    break None;
                };
                let whole = open.is_empty() && joins.is_empty();
                let known = self.known(outer.at);
                match &form.nodes[outer.at as usize] {
                    Node::Index { key, .. } => {
                        self.through(&mut through);
                        let step = self.mark();
                        let base = self.as_val(cur, through.v);
                        let base = self.steady(base, *key);
                        let key = self.operand(*key);
                        let into = match want {
                            Want::Val(into) if whole => into,
                            _ => through.v,
                        };
                        self.op(Op::Index, into, true, [Some(base), Some(key), None], 0);
                        self.release(step);
                        cur = Cur::Val(Val {
                            at: into,
                            temp: self.is_temp(into),
                        });
                    }
                    Node::Arithmetic {
                        operator, right, ..
                    } => {
                        self.through(&mut through);
                        let step = self.mark();
                        // Two ints give an int by every operator but `/`, which gives
                        // a `num` and is not known to be an int.
                        if known == Known::Int && self.known(*right) == Known::Int {
                            let into = match want {
                                Want::Int(into) if whole => into,
                                _ => through.i,
                            };
                            self.int_arithmetic(*operator, cur, *right, into);
                            cur = Cur::Plain(into, Known::Int);
                        } else {
                            let left = self.as_val(cur, through.v);
                            let left = self.steady(left, *right);
                            let right = self.operand(*right);
                            let op = match operator {
                                Operator::Add => Op::Add,
                                Operator::Subtract => Op::Sub,
                                Operator::Multiply => Op::Mul,
                                Operator::Divide => Op::Div,
                                Operator::Remainder => Op::Rem,
                            };
                            let into = match want {
                                Want::Val(into) if whole => into,
                                _ => through.v,
                            };
                            self.op(op, into, true, [Some(left), Some(right), None], 0);
                            cur = Cur::Val(Val {
                                at: into,
                                temp: self.is_temp(into),
                            });
                        }
                        self.release(step);
                    }
                    Node::Default { second, .. } => {
                        let plain = Some(known).filter(|known| is_plain(*known));
                        cur = self.deliver(cur, plain, through);
                        self.emit(Ins::new(Op::Done));
                        let skip = self.label();
                        match cur {
                            // A plain number is never `none`.
                            Cur::Plain(..) => self.jump(Ins::new(Op::Jump), skip),
                            Cur::Val(val) => {
                                let mut ins = Ins::new(Op::UnlessNone);
                                ins.b = val.at;
                                self.jump(ins, skip);
                            }
                        }
                        self.here(outer.handler);
                        joins.push(Join {
                            depth: open.len(),
                            label: skip,
                            plain,
                        });
                        break Some(*second);
                    }
                    node @ (Node::And { second, .. } | Node::Or { second, .. }) => {
                        let is_and = matches!(node, Node::And { .. });
                        self.through(&mut through);
                        let plain = Some(known).filter(|known| is_plain(*known));
                        cur = self.deliver(cur, plain, through);
                        let skip = self.label();
                        let mut ins = Ins::new(match (cur, is_and) {
                            (Cur::Plain(..), true) => Op::IfZero,
                            (Cur::Plain(..), false) => Op::UnlessZero,
                            (Cur::Val(_), true) => Op::UnlessHolds,
                            (Cur::Val(_), false) => Op::IfHolds,
                        });
                        ins.b = match cur {
                            Cur::Plain(place, _) => place,
                            Cur::Val(val) => val.at,
                        };
                        self.jump(ins, skip);
                        joins.push(Join {
                            depth: open.len(),
                            label: skip,
                            plain,
                        });
                        break Some(*second);
                    }
                    _ => {}
                }
            };
            match next {
                Some(next) => at = next,
                None => break cur,
            }
        };
        self.release(mark);
        cur
    }

    /// The places that the parts of a value go through are made where they are not
    /// there yet.
    fn through(&mut self, through: &mut Into) {
        if through.v == NOTHING {
            through.v = self.val_temp();
        }
        if through.i == NOTHING {
            through.i = self.int_temp();
        }
    }

    /// What was computed lies in the place where two ways meet: that of plain numbers
    /// where the value is known to be one, and that of values otherwise.
    fn deliver(&mut self, cur: Cur, plain: Option<Known>, through: Into) -> Cur {
        match plain {
            Some(known) => {
                self.int_of(cur, through.i);
                Cur::Plain(through.i, known)
            }
            None => {
                self.val_of(cur, through.v);
                Cur::Val(Val {
                    at: through.v,
                    temp: true,
                })
            }
        }
    }

    /// A value into the place where two ways meet.
    fn deliver_node(&mut self, at: At, plain: Option<Known>, through: Into) {
        match plain {
            Some(_) => self.plain_into(at, through.i),
            None => self.value_into(at, through.v),
        }
    }

    /// The value of a `let` into its name.
    fn let_value(&mut self, slot: u32, value: At) {
        match self.places.get(slot as usize).copied() {
            Some(Place::Int(place)) => self.plain_into(value, place),
            Some(Place::Val(place)) => self.value_into(value, place),
            None => {}
        }
    }

    /// `a[k] ?? b` where its three parts lie somewhere: one instruction, which makes no
    /// failure. It counts what the two nodes count.
    fn index_or(
        &mut self,
        first: At,
        second: At,
        want: Want,
        whole: bool,
        through: &mut Into,
    ) -> Option<Cur> {
        let form = self.form;
        let Node::Index { base, key } = &form.nodes[first as usize] else {
            return None;
        };
        let (base, key, second) = (self.lies(*base)?, self.lies(*key)?, self.lies(second)?);
        let into = match want {
            Want::Val(into) if whole => into,
            _ => {
                self.through(through);
                through.v
            }
        };
        self.owe += 2;
        self.op(
            Op::IndexOr,
            into,
            true,
            [Some(base), Some(key), Some(second)],
            0,
        );
        Some(Cur::Val(Val {
            at: into,
            temp: self.is_temp(into),
        }))
    }

    /// `left + right` and so on, of two ints, into a place.
    fn int_arithmetic(&mut self, operator: Operator, left: Cur, right: At, into: u32) {
        let mark = self.mark();
        let left = match left {
            Cur::Plain(place, _) => place,
            cur @ Cur::Val(_) => {
                let place = self.int_temp();
                self.int_of(cur, place);
                place
            }
        };
        let mut ins = match (operator, self.written_int(right)) {
            (Operator::Add, Some(written)) => {
                let mut ins = Ins::new(Op::IntAddI);
                ins.c = written as u32;
                ins
            }
            (Operator::Subtract, Some(written)) => {
                let mut ins = Ins::new(Op::IntSubI);
                ins.c = written as u32;
                ins
            }
            (operator, _) => {
                let mut ins = Ins::new(match operator {
                    Operator::Add => Op::IntAdd,
                    Operator::Subtract => Op::IntSub,
                    Operator::Multiply => Op::IntMul,
                    // A division of two ints gives a `num`, and does not come here.
                    Operator::Remainder | Operator::Divide => Op::IntRem,
                });
                ins.c = self.plain_operand(right);
                ins
            }
        };
        (ins.a, ins.b) = (into, left);
        self.emit(ins);
        self.release(mark);
    }

    // ---- a value that is no chain ----

    /// Computes a value that is no chain into one of two places, and says where it
    /// lies: where it lay already, or in the place of its file.
    fn single(&mut self, at: At, into: Into) -> Cur {
        let form = self.form;
        let mark = self.mark();
        let known = self.known(at);
        let mut into = into;
        // A value of the other file than the one that was wanted needs a place there.
        let need_v = |maker: &mut Self, into: &mut Into| {
            if into.v == NOTHING {
                into.v = maker.val_temp();
            }
            into.v
        };
        let need_i = |maker: &mut Self, into: &mut Into| {
            if into.i == NOTHING {
                into.i = maker.int_temp();
            }
            into.i
        };
        let val = |at: u32, maker: &Self| {
            Cur::Val(Val {
                at,
                temp: maker.is_temp(at),
            })
        };
        let cur = match &form.nodes[at as usize] {
            Node::Constant(value) => Cur::Val(self.constant(value)),
            Node::Slot(slot) => match self.places.get(*slot as usize).copied() {
                Some(Place::Int(place)) => Cur::Plain(place, known),
                Some(Place::Val(place)) => Cur::Val(Val {
                    at: place,
                    temp: false,
                }),
                None => Cur::Val(self.constant(&Value::None)),
            },
            Node::FileLet { form: of, number } => {
                let unit = self.program.of[*of as usize].lets[*number as usize];
                self.call(unit, 0, &mut into, |_, _, _| {})
            }
            Node::Kept { keep, begins } => {
                // What the host keeps, or the value of the `keep`, which the
                // instructions after this one compute where it keeps nothing.
                let v = need_v(self, &mut into);
                let found = self.label();
                let mut ins = Ins::new(Op::Kept);
                (ins.a, ins.b, ins.c) = (v, self.form_at, *keep);
                self.jump(ins, found);
                self.value_into(*begins, v);
                self.here(found);
                val(v, self)
            }
            Node::Fact {
                fact,
                of_file,
                args,
            } => {
                self.owe += 1;
                let (op, first, count) = match of_file {
                    true => (Op::Kept, self.form_at, OF_FILE),
                    false => (Op::Fact, self.arguments(args), args.len() as u32),
                };
                let fact = self.fact(*fact);
                let v = need_v(self, &mut into);
                let mut ins = Ins::new(op);
                (ins.a, ins.b, ins.c, ins.d) = (v, first, count, fact);
                self.emit(ins);
                val(v, self)
            }
            Node::Not { value, times } => {
                self.owe += 1;
                self.count_now(times.saturating_sub(1));
                let i = need_i(self, &mut into);
                let odd = times % 2 == 1;
                if self.known(*value) == Known::Bool {
                    let held = self.plain_operand(*value);
                    let mut ins = Ins::new(if odd { Op::BoolNot } else { Op::IntMove });
                    (ins.a, ins.b) = (i, held);
                    self.emit(ins);
                } else {
                    let held = self.operand(*value);
                    self.op(Op::Holds, i, false, [Some(held), None, None], 0);
                    if odd {
                        let mut ins = Ins::new(Op::BoolNot);
                        (ins.a, ins.b) = (i, i);
                        self.emit(ins);
                    }
                }
                Cur::Plain(i, Known::Bool)
            }
            Node::Equal {
                left,
                right,
                negated,
            } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let (of_left, of_right) = (self.known(*left), self.known(*right));
                if is_plain(of_left) && of_left == of_right {
                    let left = self.plain_operand(*left);
                    let right = self.plain_operand(*right);
                    let mut ins = Ins::new(Op::IntEq);
                    (ins.a, ins.b, ins.c) = (i, left, right);
                    self.emit(ins);
                    if *negated {
                        let mut ins = Ins::new(Op::BoolNot);
                        (ins.a, ins.b) = (i, i);
                        self.emit(ins);
                    }
                } else {
                    let (left, right) = self.pair(*left, *right);
                    self.op(
                        Op::Equal,
                        i,
                        false,
                        [Some(left), Some(right), None],
                        u32::from(*negated),
                    );
                }
                Cur::Plain(i, Known::Bool)
            }
            Node::Order { left, right, order } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                if self.known(*left) == Known::Int && self.known(*right) == Known::Int {
                    let left = self.plain_operand(*left);
                    let right = self.plain_operand(*right);
                    let (op, b, c) = match order {
                        Order::Less => (Op::IntLess, left, right),
                        Order::LessEqual => (Op::IntLessEq, left, right),
                        Order::Greater => (Op::IntLess, right, left),
                        Order::GreaterEqual => (Op::IntLessEq, right, left),
                    };
                    let mut ins = Ins::new(op);
                    (ins.a, ins.b, ins.c) = (i, b, c);
                    self.emit(ins);
                } else {
                    let (left, right) = self.pair(*left, *right);
                    self.op(
                        Op::Order,
                        i,
                        false,
                        [Some(left), Some(right), None],
                        *order as u32,
                    );
                }
                Cur::Plain(i, Known::Bool)
            }
            Node::In {
                left,
                right,
                negated,
            } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let (left, right) = self.pair(*left, *right);
                self.op(
                    Op::In,
                    i,
                    false,
                    [Some(left), Some(right), None],
                    u32::from(*negated),
                );
                Cur::Plain(i, Known::Bool)
            }
            Node::Starts {
                left,
                right,
                at_end,
            } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let (left, right) = self.pair(*left, *right);
                self.op(
                    Op::Starts,
                    i,
                    false,
                    [Some(left), Some(right), None],
                    u32::from(*at_end),
                );
                Cur::Plain(i, Known::Bool)
            }
            Node::Stars { left, stars } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let left = self.operand(*left);
                let stars = self.stars(*stars);
                self.op(Op::Stars, i, false, [Some(left), None, None], stars);
                Cur::Plain(i, Known::Bool)
            }
            Node::StarsOf { left, right } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let (left, right) = self.pair(*left, *right);
                self.op(Op::StarsOf, i, false, [Some(left), Some(right), None], 0);
                Cur::Plain(i, Known::Bool)
            }
            Node::Matches { left, pattern } => {
                self.owe += 1;
                let i = need_i(self, &mut into);
                let left = self.operand(*left);
                let pattern = self.pattern(*pattern);
                self.op(Op::Matches, i, false, [Some(left), None, None], pattern);
                Cur::Plain(i, Known::Bool)
            }
            Node::Negative(value) => {
                self.owe += 1;
                if known == Known::Int && self.known(*value) == Known::Int {
                    let i = need_i(self, &mut into);
                    let held = self.plain_operand(*value);
                    let mut ins = Ins::new(Op::IntNeg);
                    (ins.a, ins.b) = (i, held);
                    self.emit(ins);
                    Cur::Plain(i, Known::Int)
                } else {
                    let v = need_v(self, &mut into);
                    let held = self.operand(*value);
                    self.op(Op::Neg, v, true, [Some(held), None, None], 0);
                    val(v, self)
                }
            }
            Node::List(elements) => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                self.make_list(elements.len());
                let first = self.arguments(elements);
                let mut ins = Ins::new(Op::List);
                (ins.a, ins.b, ins.c) = (v, first, elements.len() as u32);
                self.emit(ins);
                val(v, self)
            }
            Node::Record(fields) => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                self.make_list(fields.len());
                if let Some(like) = with_names_of(fields) {
                    // The values are made first, so a field may read the name that the
                    // record is for.
                    let values: Vec<At> = fields.iter().map(|(_, value)| *value).collect();
                    let first = self.arguments(&values);
                    let mut ins = Ins::new(Op::RecordLike);
                    (ins.a, ins.b) = (v, self.constant(&Value::Record(like)).at);
                    (ins.c, ins.d) = (first, values.len() as u32);
                    self.emit(ins);
                } else {
                    // The record is put together in a place that no name of the text has:
                    // the value of a field may read the name that the record is for.
                    let record = self.val_temp();
                    let mut ins = Ins::new(Op::RecordNew);
                    ins.a = record;
                    self.emit(ins);
                    for (key, value) in fields {
                        self.field(record, key, *value);
                    }
                    let record = Val {
                        at: record,
                        temp: true,
                    };
                    self.op(Op::Move, v, true, [Some(record), None, None], 0);
                }
                val(v, self)
            }
            Node::TextWith(parts) => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                // It is put together where it goes, where no part of it can read that place.
                let direct = self.is_temp(v);
                let text = if direct { v } else { self.val_temp() };
                let mut ins = Ins::new(Op::TextNew);
                ins.a = text;
                // Room for what is written, and for a word or a number at each value.
                let room = parts.iter().map(|part| match part {
                    Part::Text(written) => written.len().min(1 << 12),
                    Part::Value(_) | Part::Aligned(_) => 12,
                });
                ins.d = room.sum::<usize>().min(1 << 16) as u32;
                self.emit(ins);
                for part in parts {
                    let step = self.mark();
                    match part {
                        Part::Text(written) => {
                            let written = self.constant(&Value::Text(written.clone()));
                            let mut ins = Ins::new(Op::TextPut);
                            (ins.a, ins.b) = (text, written.at);
                            self.emit(ins);
                        }
                        Part::Value(value) => self.text_show(text, *value, None),
                        Part::Aligned(aligned) => self.text_show(text, aligned.0, Some(&aligned.1)),
                    }
                    self.release(step);
                }
                let mut ins = Ins::new(Op::TextDone);
                ins.a = text;
                self.emit(ins);
                if !direct {
                    let text = Val {
                        at: text,
                        temp: true,
                    };
                    self.op(Op::Move, v, true, [Some(text), None, None], 0);
                }
                val(v, self)
            }
            Node::Search {
                quantity,
                slot,
                list,
                filter,
            } => {
                self.owe += 1;
                self.search(*quantity, *slot, *list, *filter, &mut into)
            }
            build @ Node::Build { .. } => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                self.build(build, v);
                val(v, self)
            }
            Node::Call { function, args, by } => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                let args = self.handed(args);
                // One or two arguments without names are read where they lie.
                match (by, args) {
                    (None, [one]) => {
                        let one = self.operand(*one);
                        self.op(Op::CallFn1, v, true, [Some(one), None, None], *function);
                        return val(v, self);
                    }
                    (None, [left, right]) => {
                        let (left, right) = self.pair(*left, *right);
                        self.op(
                            Op::CallFn2,
                            v,
                            true,
                            [Some(left), Some(right), None],
                            *function,
                        );
                        return val(v, self);
                    }
                    _ => {}
                }
                let first = self.arguments(args);
                let keys = match (by, args.is_empty()) {
                    (Some(by), false) => self.keys(first, *by),
                    _ => NOTHING,
                };
                let mut ins = Ins::new(Op::CallFn);
                (ins.a, ins.b, ins.c) = (v, first, keys);
                ins.d = *function | (args.len() as u32) << 16;
                self.emit(ins);
                val(v, self)
            }
            Node::CallFile {
                form: of,
                function,
                args,
            } => {
                self.owe += 1;
                let forms = self.forms;
                let (of, function) = (*of, *function);
                let unit = self.unit_for(of, function, args);
                let head = &forms[of as usize].functions[function as usize];
                self.call(unit, head.params.len(), &mut into, |maker, ints, vals| {
                    let head = (HeadAt::Function(function), &head.params[..]);
                    maker.given(of, unit, head, args, ints, vals);
                })
            }
            Node::Pattern {
                which,
                text,
                pattern,
                new,
                exactly,
                each,
            } => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                let pattern = self.pattern(*pattern);
                match (which, new, each) {
                    (PatternUse::Find | PatternUse::All, ..) => {
                        let text = self.operand(*text);
                        let op = if *which == PatternUse::Find {
                            Op::PatFind
                        } else {
                            Op::PatAll
                        };
                        self.op(op, v, true, [Some(text), None, None], pattern);
                    }
                    (PatternUse::Places, ..) => {
                        let text = self.operand(*text);
                        let mut ins = Ins::new(Op::PatAll);
                        ins.ends = PLACES | (u8::from(text.temp && text.at != v) * ENDS_B);
                        (ins.a, ins.b, ins.d) = (v, text.at, pattern);
                        self.emit(ins);
                    }
                    (PatternUse::Replace, Some(new), _) if exactly.is_some() => {
                        let text = self.operand(*text);
                        let mut ins = Ins::new(Op::PatReplace);
                        ins.ends = EXACTLY | (u8::from(text.temp) * ENDS_B);
                        let given: Vec<At> = std::iter::once(*new).chain(*exactly).collect();
                        (ins.a, ins.b) = (v, text.at);
                        (ins.c, ins.d) = (self.arguments(&given), pattern);
                        self.emit(ins);
                    }
                    (PatternUse::Replace, Some(new), _) => {
                        let (text, new) = self.pair(*text, *new);
                        self.op(
                            Op::PatReplace,
                            v,
                            true,
                            [Some(text), Some(new), None],
                            pattern,
                        );
                    }
                    (PatternUse::Replace, None, Some(each)) => {
                        self.replace_each((*text, pattern, *exactly), *each, v);
                    }
                    (PatternUse::Replace, None, None) => {
                        self.operand(*text);
                        self.emit(Ins::new(Op::FailNoNew));
                    }
                }
                val(v, self)
            }
            Node::Read { record, value } => {
                self.owe += 1;
                let v = need_v(self, &mut into);
                let record = self.record(*record);
                let value = self.operand(*value);
                let mut ins = Ins::new(Op::Fits);
                (ins.a, ins.b, ins.d) = (v, value.at, record);
                ins.ends = READS | (u8::from(value.temp && value.at != v) * ENDS_B);
                self.emit(ins);
                val(v, self)
            }
            Node::Unbuilt(what) => {
                self.owe += 1;
                self.unbuilt(what);
                Cur::Val(self.constant(&Value::None))
            }
            // A chain is gone along where a value is computed.
            Node::Index { .. }
            | Node::Arithmetic { .. }
            | Node::Default { .. }
            | Node::And { .. }
            | Node::Or { .. }
            | Node::Let { .. }
            | Node::If { .. } => {
                if is_plain(known) {
                    let i = need_i(self, &mut into);
                    self.plain_into(at, i);
                    Cur::Plain(i, known)
                } else {
                    let v = need_v(self, &mut into);
                    self.value_into(at, v);
                    val(v, self)
                }
            }
        };
        // A place that was made here is read at once by whoever asked.
        self.release(mark);
        cur
    }

    /// Units that are counted now, before what follows: the `not`s after the first.
    fn count_now(&mut self, units: u32) {
        if units > 0 {
            let mut ins = Ins::new(Op::Count);
            ins.d = units;
            self.emit(ins);
        }
    }

    /// The arguments that a function of the language is handed. What was left out at the end
    /// is not: a function finds `none` for it. So `split(t, " ")` has two arguments, though it
    /// may have three.
    fn handed<'n>(&self, args: &'n [At]) -> &'n [At] {
        let nodes = &self.form.nodes;
        let is_given = |at: &At| !matches!(nodes[*at as usize], Node::Constant(Value::None));
        let given = args.iter().rposition(is_given).unwrap_or(0) + 1;
        &args[..given.min(args.len())]
    }

    /// Values into places of the file of values, one after another: the arguments of a
    /// function of the language or of a fact, and the elements of a list. The first of
    /// the places is given.
    fn arguments(&mut self, args: &[At]) -> u32 {
        let first = self.vals_temp(args.len() as u32);
        for (at, arg) in args.iter().enumerate() {
            self.value_into(*arg, first + at as u32);
        }
        first
    }

    // ---- uses of what a file has ----

    /// A use of a unit. Its places begin above those that this unit uses, or at the
    /// place that is wanted where that is the last one made: what the unit gives lies
    /// in its first place of one file. `given` computes what it is given, into its
    /// places.
    fn call(
        &mut self,
        unit: u32,
        params: usize,
        into: &mut Into,
        given: impl FnOnce(&mut Self, u32, u32),
    ) -> Cur {
        let gives = self.program.units[unit as usize].gives;
        let plain = is_plain(gives);
        let at_top_int = into.i != NOTHING && into.i >= self.named_ints && into.i + 1 == self.it;
        let at_top_val = into.v != NOTHING && self.is_temp(into.v) && into.v + 1 == self.vt;
        let ints = if plain && at_top_int { into.i } else { self.it };
        let vals = if !plain && at_top_val {
            into.v
        } else {
            self.vt
        };
        let mark = self.mark();
        // The places of its parameters, and of what it gives, are its own from here.
        let places = self.program.units[unit as usize].places.iter().take(params);
        let params_ints = places
            .clone()
            .filter(|place| matches!(place, Place::Int(_)))
            .count() as u32;
        let params_vals = params as u32 - params_ints;
        self.it = self.it.max(ints + params_ints.max(u32::from(plain)));
        self.vt = self.vt.max(vals + params_vals.max(u32::from(!plain)));
        self.ints = self.ints.max(self.it);
        self.vals = self.vals.max(self.vt);
        given(self, ints, vals);
        let mut ins = Ins::new(Op::Call);
        (ins.b, ins.c, ins.d) = (ints, vals, unit);
        self.emit(ins);
        self.release(mark);
        if plain {
            if into.i == NOTHING {
                into.i = self.int_temp();
            }
            let cur = Cur::Plain(ints, gives);
            self.int_of(cur, into.i);
            Cur::Plain(into.i, gives)
        } else {
            if into.v == NOTHING {
                into.v = self.val_temp();
            }
            let gave = Val {
                at: vals,
                temp: true,
            };
            self.val_of(Cur::Val(gave), into.v);
            Cur::Val(Val {
                at: into.v,
                temp: self.is_temp(into.v),
            })
        }
    }

    /// What a function or an action of the file `of` is given, into the places of its unit,
    /// which begin at `ints` and `vals`: its arguments in the order of its parameters, and
    /// for one that is left out the value after `=` of its parameter. Each is held to its
    /// parameter as it is computed.
    fn given(
        &mut self,
        of: u32,
        unit: u32,
        (head, params): (HeadAt, &[Param]),
        args: &[Option<At>],
        ints: u32,
        vals: u32,
    ) {
        let units = &self.program.of[of as usize];
        let mut next = match head {
            HeadAt::Function(at) => units.function_defaults[at as usize],
            HeadAt::Action(at) => units.action_defaults[at as usize],
        };
        for (at, param) in params.iter().enumerate() {
            let default = param.default.as_ref().map(|_| next);
            next += u32::from(default.is_some());
            let mark = self.mark();
            let place = self.program.units[unit as usize].places.get(at).copied();
            let param_at = ParamAt {
                form: of,
                head,
                param: at as u32,
            };
            let held = |maker: &mut Self| {
                maker.program.params.push(param_at);
                maker.program.params.len() as u32 - 1
            };
            let arg = args.get(at).copied().flatten();
            match (arg, default, place) {
                (Some(arg), _, Some(Place::Int(place))) => {
                    let known = self.known(arg);
                    if is_plain(known) && fits_at_once(param, known) {
                        self.plain_into(arg, ints + place);
                    } else {
                        let value = self.operand(arg);
                        let param = held(self);
                        self.op(
                            Op::FitsPlain,
                            ints + place,
                            false,
                            [Some(value), None, None],
                            param,
                        );
                    }
                }
                (Some(arg), _, Some(Place::Val(place))) => {
                    self.value_into(arg, vals + place);
                    if !fits_at_once(param, self.known(arg)) {
                        let mut ins = Ins::new(Op::Fits);
                        (ins.b, ins.d) = (vals + place, held(self));
                        self.emit(ins);
                    }
                }
                (None, Some(row), Some(place)) => {
                    let gives = self.program.units[row as usize].gives;
                    let gave = match (place, is_plain(gives)) {
                        // What the value gives lies in the place of the parameter.
                        (Place::Int(place), true) => {
                            let mut ins = Ins::new(Op::Call);
                            (ins.b, ins.c, ins.d) = (ints + place, self.vt, row);
                            self.emit(ins);
                            Cur::Plain(ints + place, gives)
                        }
                        (Place::Val(place), false) => {
                            let mut ins = Ins::new(Op::Call);
                            (ins.b, ins.c, ins.d) = (self.it, vals + place, row);
                            self.emit(ins);
                            Cur::Val(Val {
                                at: vals + place,
                                temp: false,
                            })
                        }
                        (_, plain) => {
                            let mut ins = Ins::new(Op::Call);
                            (ins.b, ins.c, ins.d) = (self.it, self.vt, row);
                            self.emit(ins);
                            if plain {
                                Cur::Plain(self.int_temp(), gives)
                            } else {
                                Cur::Val(Val {
                                    at: self.val_temp(),
                                    temp: true,
                                })
                            }
                        }
                    };
                    match (place, gave) {
                        (Place::Int(_), Cur::Plain(_, known)) if fits_at_once(param, known) => {}
                        (Place::Int(place), gave) => {
                            let boxed = self.val_temp();
                            let value = self.as_val(gave, boxed);
                            let param = held(self);
                            self.op(
                                Op::FitsPlain,
                                ints + place,
                                false,
                                [Some(value), None, None],
                                param,
                            );
                        }
                        (Place::Val(place), gave) => {
                            self.val_of(gave, vals + place);
                            if !fits_at_once(param, gives) {
                                let mut ins = Ins::new(Op::Fits);
                                (ins.b, ins.d) = (vals + place, held(self));
                                self.emit(ins);
                            }
                        }
                    }
                }
                // The reader lets no use of the file leave out what is needed.
                _ => {
                    let mut ins = Ins::new(Op::Needs);
                    ins.d = held(self);
                    self.emit(ins);
                }
            }
            self.release(mark);
        }
    }

    // ---- lists that a value goes through ----

    /// What a loop goes through, into places of its own. The numbers of a `range` that is
    /// written there are counted, and no list of them is made: the name of such a loop is known
    /// to hold an int.
    fn loop_through(&mut self, list: At, slot: u32) -> Through {
        if let Some((function, args)) = self.form.range(list)
            && let Some(Place::Int(number)) = self.places.get(slot as usize).copied()
        {
            self.owe += 1;
            let args = self.handed(args);
            let mark = self.mark();
            let first = self.arguments(args);
            let numbers = self.ints_temp(3);
            let mut ins = Ins::new(Op::CallFn);
            (ins.a, ins.b, ins.c) = (numbers, first, NOTHING);
            ins.d = function | (args.len() as u32) << 16;
            ins.ends = NUMBERS;
            self.emit(ins);
            // The numbers stay, and the places of what the function was given do not.
            self.vt = mark.1;
            return Through::Numbers(numbers, number);
        }
        let held = self.val_temp();
        self.value_into(list, held);
        Through::List(held, NOTHING)
    }

    /// Fails where a loop goes through what is no list. `what` says what goes through it.
    fn checked(&mut self, through: Through, what: u32) -> Through {
        match through {
            Through::List(held, _) => Through::List(held, self.list_check(held, what)),
            // What `range` gives is one.
            Through::Numbers(..) => through,
        }
    }

    /// A loop is done with what it went through.
    fn gone_through(&mut self, through: Through) {
        if let Through::List(held, _) = through {
            self.free(held, held + 1);
        }
    }

    /// The next element of what a loop goes through into a name, and a jump: `at` says where
    /// that is asked for.
    fn next(&mut self, through: Through, slot: u32, at: Turn, to: Label) {
        let place = self.places.get(slot as usize).copied();
        let again = at == Turn::Again;
        let back = u8::from(again) * BACK;
        let (op, a, b, c, ends) = match (through, place) {
            (Through::Numbers(first, number), _) if again => (Op::AgainPlain, 0, first, number, 0),
            (Through::Numbers(first, number), _) => {
                let then = u32::from(at == Turn::First);
                (Op::NextPlain, then, first, number, NUMBERS)
            }
            (Through::List(list, index), Some(Place::Int(place))) => {
                (Op::NextPlain, list, index, place, back)
            }
            (Through::List(list, index), place) => {
                let place = match place {
                    Some(Place::Val(place)) => place,
                    _ => list,
                };
                (
                    if again { Op::Again } else { Op::Next },
                    list,
                    index,
                    place,
                    0,
                )
            }
        };
        let mut ins = Ins::new(op);
        (ins.a, ins.b, ins.c, ins.ends) = (a, b, c, ends);
        self.jump(ins, to);
    }

    fn list_check(&mut self, held: u32, what: u32) -> u32 {
        let index = self.int_temp();
        let mut ins = Ins::new(Op::ForBegin);
        (ins.a, ins.b, ins.d) = (held, index, what);
        self.emit(ins);
        index
    }

    /// The number of a `take` into a place of the file of plain numbers.
    fn take_int(&mut self, value: Val) -> u32 {
        let place = self.int_temp();
        self.op(Op::TakeInt, place, false, [Some(value), None, None], 0);
        place
    }

    /// `any x in xs where c`, and `all`, `count` and `first`.
    fn search(
        &mut self,
        quantity: Quantity,
        slot: u32,
        list: At,
        filter: Option<At>,
        into: &mut Into,
    ) -> Cur {
        let through = self.loop_through(list, slot);
        let through = self.checked(through, WHAT_SEARCH);
        let (head, end, out) = (self.label(), self.label(), self.label());
        let counted = (quantity == Quantity::Count).then(|| {
            let counted = self.int_temp();
            self.plain_constant(counted, 0);
            counted
        });
        if quantity != Quantity::First && into.i == NOTHING {
            into.i = self.int_temp();
        }
        if quantity == Quantity::First && into.v == NOTHING {
            into.v = self.val_temp();
        }
        self.here(head);
        self.next(through, slot, Turn::Each, end);
        // An element for which the value after `where` does not hold is passed over.
        let holds = |maker: &mut Self, to: Label, when: bool| match filter {
            Some(filter) => maker.cond(filter, to, when, 0),
            // Without one, every element holds.
            None if when => maker.jump(Ins::new(Op::Jump), to),
            None => {}
        };
        let cur = match quantity {
            Quantity::Any | Quantity::All => {
                let found = quantity == Quantity::Any;
                // `any` ends at the first that holds, and `all` at the first that
                // does not.
                holds(self, head, !found);
                self.gone_through(through);
                self.plain_constant(into.i, i64::from(found));
                self.jump(Ins::new(Op::Jump), out);
                self.here(end);
                self.gone_through(through);
                self.plain_constant(into.i, i64::from(!found));
                Cur::Plain(into.i, Known::Bool)
            }
            Quantity::Count => {
                holds(self, head, false);
                let counted = counted.unwrap_or(into.i);
                let mut ins = Ins::new(Op::IntAddI);
                (ins.a, ins.b, ins.c) = (counted, counted, 1);
                self.emit(ins);
                self.jump(Ins::new(Op::Jump), head);
                self.here(end);
                self.gone_through(through);
                let mut ins = Ins::new(Op::IntMove);
                (ins.a, ins.b) = (into.i, counted);
                self.emit(ins);
                Cur::Plain(into.i, Known::Int)
            }
            Quantity::First => {
                holds(self, head, false);
                // The element is what its name holds.
                let element = match self.places.get(slot as usize).copied() {
                    Some(Place::Int(place)) => {
                        let known = self.slot_kinds.get(slot as usize).copied();
                        Cur::Plain(place, known.unwrap_or(Known::Int))
                    }
                    Some(Place::Val(place)) => Cur::Val(Val {
                        at: place,
                        temp: false,
                    }),
                    None => Cur::Val(self.constant(&Value::None)),
                };
                self.val_of(element, into.v);
                self.gone_through(through);
                self.jump(Ins::new(Op::Jump), out);
                self.here(end);
                self.gone_through(through);
                self.emit(Ins::new(Op::FailFirst));
                Cur::Val(Val {
                    at: into.v,
                    temp: self.is_temp(into.v),
                })
            }
        };
        self.here(out);
        cur
    }

    /// A list of so many elements, or a record of so many fields, is counted, and held to
    /// the limit of the place.
    fn make_list(&mut self, elements: usize) {
        let mut ins = Ins::new(Op::MakeList);
        ins.d = elements as u32;
        self.emit(ins);
    }

    /// A field of a record that is put together: its name, which is a text, and its
    /// value.
    fn field(&mut self, record: u32, key: &FieldKey, value: At) {
        let step = self.mark();
        let key = match key {
            FieldKey::Name(name) => self.constant(&Value::Text(name.clone())),
            FieldKey::Computed(key) => {
                let key = self.operand(*key);
                let mut ins = Ins::new(Op::KeyText);
                ins.b = key.at;
                self.emit(ins);
                self.steady(key, value)
            }
        };
        let value = self.operand(value);
        let mut ins = Ins::new(Op::RecordSet);
        (ins.a, ins.b, ins.c) = (record, key.at, value.at);
        ins.ends = (u8::from(key.temp) * ENDS_B) | (u8::from(value.temp) * ENDS_C);
        self.emit(ins);
        self.release(step);
    }

    /// `[v for x in xs where c take n]` and `{(k): v for x in xs where c take n}`,
    /// into a place.
    fn build(&mut self, build: &Node, into: u32) {
        let &Node::Build {
            key,
            value,
            slot,
            list,
            filter,
            take,
        } = build
        else {
            return;
        };
        let through = self.loop_through(list, slot);
        // The number of `take` is looked at before the list is.
        let take = take.map(|take| {
            let take = self.operand(take);
            self.take_int(take)
        });
        let what = if key.is_some() {
            WHAT_BUILD_RECORD
        } else {
            WHAT_BUILD
        };
        let through = self.checked(through, what);
        let built = self.val_temp();
        let mut ins = Ins::new(if key.is_some() {
            Op::RecordNew
        } else {
            Op::List
        });
        (ins.a, ins.b, ins.c) = (built, built, 0);
        self.emit(ins);
        let taken = take.map(|_| {
            let taken = self.int_temp();
            self.plain_constant(taken, 0);
            taken
        });
        let (head, end) = (self.label(), self.label());
        self.here(head);
        // The elements after the last that is taken are not looked at.
        if let (Some(take), Some(taken)) = (take, taken) {
            let mut ins = Ins::new(Op::IfIntLessEq);
            (ins.b, ins.c) = (take, taken);
            self.jump(ins, end);
        }
        let straight = take.is_none();
        let turn = if straight { Turn::First } else { Turn::Each };
        self.next(through, slot, turn, end);
        let (body, next) = (self.label(), self.label());
        if straight {
            self.here(body);
        }
        if let Some(filter) = filter {
            self.cond(filter, if straight { next } else { head }, false, 0);
        }
        if let Some(key) = key {
            // The record always has room: it gets no more fields than the list has
            // elements, and a list is never longer than a record may be.
            self.field(built, &FieldKey::Computed(key), value);
        } else {
            let mut ins = Ins::new(Op::ListRoom);
            ins.a = built;
            self.emit(ins);
            let step = self.mark();
            let element = self.operand(value);
            let mut ins = Ins::new(Op::ListPush);
            (ins.a, ins.b) = (built, element.at);
            ins.ends = u8::from(element.temp) * ENDS_B;
            self.emit(ins);
            self.release(step);
        }
        if let Some(taken) = taken {
            let mut ins = Ins::new(Op::IntAddI);
            (ins.a, ins.b, ins.c) = (taken, taken, 1);
            self.emit(ins);
        }
        self.here_if_met(next);
        if straight {
            self.next(through, slot, Turn::Again, body);
        } else {
            self.jump(Ins::new(Op::Jump), head);
        }
        self.here(end);
        self.gone_through(through);
        let built = Val {
            at: built,
            temp: true,
        };
        self.op(Op::Move, into, true, [Some(built), None, None], 0);
    }

    /// The keys that a function written for `by` gives for the elements of the first
    /// argument, where that is a list: into a place, which is given.
    fn keys(&mut self, first: u32, by: Given) -> u32 {
        let keys = self.val_temp();
        let index = self.int_temp();
        let (body, end) = (self.label(), self.label());
        let mut ins = Ins::new(Op::KeysBegin);
        (ins.a, ins.b, ins.c) = (keys, first, index);
        self.jump(ins, end);
        let through = Through::List(first, index);
        self.next(through, by.slot, Turn::First, end);
        self.here(body);
        let step = self.mark();
        let key = self.operand(by.value);
        let mut ins = Ins::new(Op::ListPush);
        (ins.a, ins.b) = (keys, key.at);
        ins.ends = u8::from(key.temp) * ENDS_B;
        self.emit(ins);
        self.release(step);
        self.next(through, by.slot, Turn::Again, body);
        self.here(end);
        keys
    }

    /// `re.replace` with a function: the function is given each match, and what it
    /// gives replaces it.
    fn replace_each(
        &mut self,
        (text, pattern, exactly): (At, u32, Option<At>),
        each: Given,
        into: u32,
    ) {
        let held = self.val_temp();
        self.value_into(text, held);
        let found = self.val_temp();
        let mut ins = Ins::new(Op::PatBegin);
        (ins.a, ins.b, ins.d) = (found, held, pattern);
        // It lies in the place that the matches get, so that no other is kept for it.
        ins.c = match exactly {
            Some(exactly) => {
                self.value_into(exactly, found);
                found
            }
            None => self.constant(&Value::None).at,
        };
        self.emit(ins);
        let through = self.checked(Through::List(found, NOTHING), WHAT_REPLACE);
        let new = self.val_temp();
        let mut ins = Ins::new(Op::List);
        (ins.a, ins.b, ins.c) = (new, new, 0);
        self.emit(ins);
        let (head, end) = (self.label(), self.label());
        self.here(head);
        self.next(through, each.slot, Turn::Each, end);
        let step = self.mark();
        let one = self.operand(each.value);
        let mut ins = Ins::new(Op::ListPush);
        (ins.a, ins.b) = (new, one.at);
        ins.ends = u8::from(one.temp) * ENDS_B;
        self.emit(ins);
        self.release(step);
        self.jump(Ins::new(Op::Jump), head);
        self.here(end);
        self.free(found, found + 1);
        let mut ins = Ins::new(Op::PatEnd);
        (ins.a, ins.b, ins.c) = (into, held, new);
        ins.ends = ENDS_B | ENDS_C;
        self.emit(ins);
    }

    // ---- conditions ----

    /// On at `to` where a value holds, or where it does not: `when` says which. A
    /// comparison and the jump that follows it are one instruction.
    fn cond(&mut self, at: At, to: Label, when: bool, depth: u32) {
        let form = self.form;
        let mark = self.mark();
        let node = &form.nodes[at as usize];
        match node {
            Node::Constant(value) => {
                if value.holds() == when {
                    self.jump(Ins::new(Op::Jump), to);
                }
            }
            Node::Not { value, times } if depth < DEEPEST_CONDITION => {
                self.owe += 1;
                self.count_now(times.saturating_sub(1));
                self.cond(*value, to, when ^ (times % 2 == 1), depth + 1);
            }
            Node::And { first, second } if depth < DEEPEST_CONDITION => {
                self.owe += 1;
                if when {
                    let skip = self.label();
                    self.cond(*first, skip, false, depth + 1);
                    self.cond(*second, to, true, depth + 1);
                    self.here(skip);
                } else {
                    self.cond(*first, to, false, depth + 1);
                    self.cond(*second, to, false, depth + 1);
                }
            }
            Node::Or { first, second } if depth < DEEPEST_CONDITION => {
                self.owe += 1;
                if when {
                    self.cond(*first, to, true, depth + 1);
                    self.cond(*second, to, true, depth + 1);
                } else {
                    let skip = self.label();
                    self.cond(*first, skip, true, depth + 1);
                    self.cond(*second, to, false, depth + 1);
                    self.here(skip);
                }
            }
            Node::Order { left, right, order }
                if self.known(*left) == Known::Int && self.known(*right) == Known::Int =>
            {
                self.owe += 1;
                // `a > b` is `b < a`, and `a >= b` is `b <= a`.
                let (left, right, or_equal) = match order {
                    Order::Less => (*left, *right, false),
                    Order::LessEqual => (*left, *right, true),
                    Order::Greater => (*right, *left, false),
                    Order::GreaterEqual => (*right, *left, true),
                };
                let mut ins = match (self.written_int(right), self.written_int(left)) {
                    (Some(written), _) => {
                        let mut ins = Ins::new(match (or_equal, when) {
                            (false, true) => Op::IfIntLessI,
                            (false, false) => Op::UnlessIntLessI,
                            (true, true) => Op::IfIntLessEqI,
                            (true, false) => Op::UnlessIntLessEqI,
                        });
                        (ins.b, ins.c) = (self.plain_operand(left), written as u32);
                        ins
                    }
                    // `3 < a` is not `a <= 3`, and `3 <= a` is not `a < 3`.
                    (None, Some(written)) => {
                        let mut ins = Ins::new(match (or_equal, when) {
                            (false, true) => Op::UnlessIntLessEqI,
                            (false, false) => Op::IfIntLessEqI,
                            (true, true) => Op::UnlessIntLessI,
                            (true, false) => Op::IfIntLessI,
                        });
                        (ins.b, ins.c) = (self.plain_operand(right), written as u32);
                        ins
                    }
                    (None, None) => {
                        let mut ins = Ins::new(match (or_equal, when) {
                            (false, true) => Op::IfIntLess,
                            (false, false) => Op::UnlessIntLess,
                            (true, true) => Op::IfIntLessEq,
                            (true, false) => Op::UnlessIntLessEq,
                        });
                        // The two are computed in the order of the text, whichever of
                        // them the instruction reads first.
                        (ins.b, ins.c) = if matches!(order, Order::Greater | Order::GreaterEqual) {
                            let second = self.plain_operand(right);
                            (self.plain_operand(left), second)
                        } else {
                            let first = self.plain_operand(left);
                            (first, self.plain_operand(right))
                        };
                        ins
                    }
                };
                ins.d = 0;
                self.jump(ins, to);
            }
            Node::Equal {
                left,
                right,
                negated,
            } => {
                self.owe += 1;
                let when = when ^ negated;
                let (of_left, of_right) = (self.known(*left), self.known(*right));
                if is_plain(of_left) && of_left == of_right {
                    let mut ins = match (of_left == Known::Int, self.written_int(*right)) {
                        (true, Some(written)) => {
                            let mut ins =
                                Ins::new(if when { Op::IfIntEqI } else { Op::UnlessIntEqI });
                            (ins.b, ins.c) = (self.plain_operand(*left), written as u32);
                            ins
                        }
                        _ => {
                            let mut ins =
                                Ins::new(if when { Op::IfIntEq } else { Op::UnlessIntEq });
                            let held = self.plain_operand(*left);
                            (ins.b, ins.c) = (held, self.plain_operand(*right));
                            ins
                        }
                    };
                    ins.d = 0;
                    self.jump(ins, to);
                } else {
                    let at_once = self.at_equal(*left, *right);
                    let (left, right) = self.pair(*left, *right);
                    let mut ins = Ins::new(if when { Op::IfEqual } else { Op::UnlessEqual });
                    (ins.b, ins.c) = (left.at, right.at);
                    ins.ends = (u8::from(left.temp) * ENDS_B) | (u8::from(right.temp) * ENDS_C);
                    self.jump(ins, to);
                    if let Some(at_once) = at_once {
                        self.at_equal_held(at_once);
                    }
                }
            }
            _ if is_plain(self.known(at)) => {
                let held = self.plain_operand(at);
                let mut ins = Ins::new(if when { Op::UnlessZero } else { Op::IfZero });
                ins.b = held;
                self.jump(ins, to);
            }
            _ => {
                let held = self.operand(at);
                let mut ins = Ins::new(if when { Op::IfHolds } else { Op::UnlessHolds });
                ins.b = held.at;
                ins.ends = u8::from(held.temp) * ENDS_B;
                self.jump(ins, to);
            }
        }
        self.release(mark);
    }

    // ---- what a unit gives ----

    /// A value that is all that is left of a unit: the unit ends with it. The `else`
    /// of an `if` and what follows a `let` are gone along in a loop.
    fn tail(&mut self, at: At) {
        let form = self.form;
        let mut at = at;
        loop {
            match &form.nodes[at as usize] {
                Node::Let { slot, value, then } => {
                    self.let_value(*slot, *value);
                    at = *then;
                }
                Node::If {
                    test,
                    then,
                    otherwise,
                } => {
                    self.owe += 1;
                    let no = self.label();
                    self.cond(*test, no, false, 0);
                    self.tail(*then);
                    self.here(no);
                    at = *otherwise;
                }
                _ => {
                    self.give(at);
                    return;
                }
            }
        }
    }

    /// The unit ends, and gives a value.
    fn give(&mut self, at: At) {
        let mark = self.mark();
        if is_plain(self.gives) {
            let held = self.plain_operand(at);
            let mut ins = Ins::new(Op::ReturnInt);
            ins.b = held;
            self.emit(ins);
        } else {
            let held = self.operand(at);
            let mut ins = Ins::new(Op::ReturnVal);
            ins.b = held.at;
            self.emit(ins);
        }
        self.release(mark);
    }
}

/// Whether a value of which so much is known fits a parameter whatever it is, so that
/// nothing is looked at where it is given.
fn fits_at_once(param: &Param, known: Known) -> bool {
    let Some(schema) = &param.schema else {
        return true;
    };
    let sample = match known {
        Known::Int => Value::Int(0),
        Known::Bool => Value::bool(false),
        Known::Num => match Value::num(0.5) {
            Some(num) => num,
            None => return false,
        },
        Known::Any => return false,
    };
    schema.one_of.is_none() && fits::refuses(schema, &sample, &Spot::Named("")).is_none()
}

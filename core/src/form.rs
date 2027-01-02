//! The form that is run: a file after its names are found.
//!
//! Flat lists of nodes, with numbers for one another. A name of a value or of the steps
//! is the number of a slot, a fact is an entry of a list, a function of the language is
//! its number in the table, and each node still knows where it stands in the text.
//! Everything that computes reads this form, and nothing but the part that makes it
//! reads the tree.

use std::cell::Cell;
use std::rc::Rc;

use crate::failure::{Failure, FailureCode};
use crate::fits::Reaching;
use crate::functions::{FUNCTIONS, KindSet};
use crate::head::ActionHead;
use crate::kinds::Known;
use crate::ops::Stars;
use crate::pack::{Answer, Schema};
use crate::pattern::Pattern;
use crate::reads::{Declaration, Reads};
use crate::span::{Origin, Position, Span};
use crate::tables::{HashMap, HashSet};
use crate::tree::{Mode, Operator, Quantity};
use crate::value::{Names, Text, Value};

/// The number of a node of a value.
pub(crate) type At = u32;

/// A node of a value.
#[derive(Debug)]
pub(crate) enum Node {
    /// A value that is written.
    Constant(Value),
    /// A name of the value or of the steps.
    Slot(u32),
    /// A `let` of a file, which is computed where it is read: of the file itself, or
    /// of one that it uses. `form` is the number of that file among those that were
    /// loaded together.
    FileLet {
        form: u32,
        number: u32,
    },
    /// A fact of the place, with its arguments in the order of its parameters.
    Fact {
        fact: u32,
        /// Whether the host is asked for it with the name of the file.
        of_file: bool,
        args: Vec<At>,
    },
    /// A kept value of the file, by its number among them: what the host keeps
    /// under its name, and where nothing was set, `begins`, the value of its `keep`.
    Kept {
        keep: u32,
        begins: At,
    },
    /// `a.name` and `a[k]`.
    Index {
        base: At,
        key: At,
    },
    /// `a ?? b`: the second value where the first is `none` or fails because the data
    /// has not got what was asked for, with `not_there` or with `bad_input`. With
    /// `all`, for every failure of the first but a limit: no text writes that, and the
    /// test of a rule that holds no more is made of it, since a condition that fails
    /// does not hold whatever it fails with.
    Default {
        first: At,
        second: At,
        all: bool,
    },
    And {
        first: At,
        second: At,
    },
    Or {
        first: At,
        second: At,
    },
    /// `not`, written so many times.
    Not {
        value: At,
        times: u32,
    },
    /// `==`, and `!=` with `negated`.
    Equal {
        left: At,
        right: At,
        negated: bool,
    },
    /// `<`, `<=`, `>` and `>=`.
    Order {
        left: At,
        right: At,
        order: Order,
    },
    /// `in`, and `not in` with `negated`.
    In {
        left: At,
        right: At,
        negated: bool,
    },
    /// `starts`, and `ends` with `at_end`.
    Starts {
        left: At,
        right: At,
        at_end: bool,
    },
    /// `matches` with a text that is written: the pattern with stars is read once.
    Stars {
        left: At,
        stars: u32,
    },
    /// `matches` with a text that is computed.
    StarsOf {
        left: At,
        right: At,
    },
    /// `matches` with a pattern.
    Matches {
        left: At,
        pattern: u32,
    },
    Arithmetic {
        operator: Operator,
        left: At,
        right: At,
    },
    Negative(At),
    If {
        test: At,
        then: At,
        otherwise: At,
    },
    List(Vec<At>),
    Record(Vec<(FieldKey, At)>),
    /// A text with values: `f"…"`.
    TextWith(Vec<Part>),
    /// `any x in xs where c`, and `all`, `count` and `first`.
    Search {
        quantity: Quantity,
        slot: u32,
        list: At,
        filter: Option<At>,
    },
    /// `[v for x in xs where c take n]`, and with a key a record:
    /// `{(k): v for x in xs where c take n}`
    Build {
        key: Option<At>,
        value: At,
        slot: u32,
        list: At,
        filter: Option<At>,
        take: Option<At>,
    },
    /// A `let` at the head of a value: the name, its value, and what follows.
    Let {
        slot: u32,
        value: At,
        then: At,
    },
    /// A use of a function of the language, by its number in the table, with its
    /// arguments in the order of its parameters and `none` for one that is left out.
    /// With `by`, a function was written for the parameter that takes one.
    Call {
        function: u32,
        args: Vec<At>,
        by: Option<Given>,
    },
    /// A use of a function of a file, the file itself or one that it uses, with its
    /// arguments in the order of its parameters. One that is left out has the value
    /// after `=` of its parameter.
    CallFile {
        form: u32,
        function: u32,
        args: Vec<Option<At>>,
    },
    /// `NAME(x)`: a value read by a declared record, by its number among those of the form.
    Read {
        record: u32,
        value: At,
    },
    /// `re.find`, `re.all`, `re.places` and `re.replace`.
    Pattern {
        which: PatternUse,
        text: At,
        pattern: u32,
        new: Option<At>,
        /// How many matches there must be, where `re.replace` is given that.
        exactly: Option<At>,
        each: Option<Given>,
    },
    /// What is not built yet: it fails where it is reached, and says what it is.
    Unbuilt(&'static str),
}

/// A function that is written where it is given: `x => VALUE`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Given {
    pub(crate) slot: u32,
    pub(crate) value: At,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternUse {
    Find,
    All,
    Places,
    Replace,
}

impl PatternUse {
    /// The functions of patterns, by their names.
    const NAMES: [(Self, &str); 4] = [
        (Self::Find, "re.find"),
        (Self::All, "re.all"),
        (Self::Places, "re.places"),
        (Self::Replace, "re.replace"),
    ];

    /// The function of that name.
    pub(crate) fn of(name: &str) -> Option<Self> {
        let found = Self::NAMES.into_iter().find(|(_, named)| *named == name);
        found.map(|(which, _)| which)
    }

    pub(crate) fn name(self) -> &'static str {
        let found = Self::NAMES.into_iter().find(|(which, _)| *which == self);
        found.map_or("", |(_, name)| name)
    }
}

/// The key of a field of a record that is written.
#[derive(Debug)]
pub(crate) enum FieldKey {
    Name(Text),
    /// A key in round brackets, which is computed and must be a text.
    Computed(At),
}

/// A part of a text with values.
#[derive(Debug)]
pub(crate) enum Part {
    Text(Text),
    Value(At),
    /// A value, and the white space that stands before each of its later lines in a text
    /// block. It is held apart, so that no other part is larger for it.
    Aligned(Box<(At, Text)>),
}

impl Part {
    /// The value that it is, where it is no text.
    pub(crate) fn value(&self) -> Option<At> {
        match self {
            Self::Text(_) => None,
            Self::Value(value) => Some(*value),
            Self::Aligned(aligned) => Some(aligned.0),
        }
    }
}

/// A value with the slots that computing it needs: a `let` of the file, and the value
/// after `=` of a parameter.
#[derive(Debug)]
pub(crate) struct Row {
    pub(crate) value: At,
    pub(crate) slots: u32,
    /// What is known of each slot, once the kinds are worked out.
    pub(crate) kinds: Vec<Known>,
}

/// What an [`Node::Unbuilt`] is where no part of a `match` fits. The kinds of its value have
/// said that one does, so nothing comes here: a value that did would go on as another.
pub(crate) const NO_PART: &str = "a value that no part of a `match` fits";

/// What a node is whose `match` waits for the declaration that its value was read by.
pub(crate) const OPEN: &str = "a `match` on a value of which nothing is known";

/// A `match` as the text has it. What runs is made of the tests of an `if`; this is what the
/// file is held to, and what those tests of records are made of that are left open.
#[derive(Debug)]
pub(crate) struct Matched {
    /// The value, or nothing where no test reads one.
    pub(crate) of: Option<At>,
    /// From the word to the end of the value.
    pub(crate) head: Span,
    pub(crate) among_steps: bool,
    /// Where a part has records: the slot of the text that says which one the value is, and
    /// the node that gives it.
    pub(crate) tag: Option<(u32, At)>,
    pub(crate) parts: Vec<MatchedPart>,
    /// The part that has the value `none`: the first that names it, or the `else`, which is
    /// the last.
    pub(crate) none: Option<u32>,
}

#[derive(Debug)]
pub(crate) struct MatchedPart {
    pub(crate) cases: Vec<(Span, CaseOf)>,
    pub(crate) is_else: bool,
    pub(crate) head: Span,
    /// The test of its records, which is left open.
    pub(crate) by_tag: Option<At>,
}

/// What a part fits.
#[derive(Debug)]
pub(crate) enum CaseOf {
    Record(Rc<Declaration>),
    Written(Value),
}

/// What tells the records of a `match` apart.
#[derive(Debug)]
pub(crate) struct Told {
    /// The number of the `match`.
    pub(crate) number: u32,
    pub(crate) tag: Text,
    /// Whether the value may be `none`, of which no field is read.
    pub(crate) may_be_none: bool,
    /// For each part the texts of its records, and whether it takes all texts but these.
    pub(crate) parts: Vec<(Vec<Value>, bool)>,
}

/// The failure of what was not made into something that runs.
#[cold]
pub(crate) fn not_built(what: &'static str) -> Box<Failure> {
    if [NO_PART, OPEN].contains(&what) {
        return Failure::by_language(FailureCode::WrongKind, what);
    }
    Failure::by_language(
        FailureCode::Other("not_built".into()),
        format!("{what} is not built yet"),
    )
}

/// The number of a block of steps.
pub(crate) type BlockAt = u32;

/// A block of steps, each with where it stands in the text.
#[derive(Debug, Default)]
pub(crate) struct Block {
    pub(crate) steps: Vec<Step>,
    pub(crate) spans: Vec<Span>,
}

impl Block {
    /// Puts a step before all others.
    pub(crate) fn begin_with(&mut self, step: Step, span: Span) {
        self.steps.insert(0, step);
        self.spans.insert(0, span);
    }
}

/// A step.
#[derive(Debug)]
pub(crate) enum Step {
    /// A use of an action.
    Call(Box<Call>),
    /// `let NAME = VALUE`
    Let {
        slot: u32,
        value: At,
    },
    /// `set NAME = VALUE`, with the places after the name, and `+=` where `add` is set.
    Set {
        slot: u32,
        places: Vec<At>,
        add: bool,
        value: At,
    },
    /// `set NAME = VALUE` where the name is a kept value of the file, by its number
    /// among them: the host keeps what the name then has.
    Keep {
        keep: u32,
        places: Vec<At>,
        add: bool,
        value: At,
    },
    /// `if`: the blocks with their values, and the block of the last `else`.
    If {
        arms: Vec<(At, BlockAt)>,
        otherwise: Option<BlockAt>,
    },
    /// `for NAME in LIST where VALUE take VALUE { }`
    For {
        slot: u32,
        list: At,
        filter: Option<At>,
        take: Option<At>,
        block: BlockAt,
    },
    /// `for NAME in FACT`, where the fact gives its elements one at a time: the fact,
    /// by its number among those that the file reads, with its arguments in the order
    /// of its parameters.
    ForStream {
        slot: u32,
        fact: u32,
        /// Whether the host asks a program or the source of its events for the elements.
        asks_outside: bool,
        args: Vec<At>,
        filter: Option<At>,
        take: Option<At>,
        block: BlockAt,
    },
    While {
        test: At,
        block: BlockAt,
    },
    /// `wait DURATION`
    Wait(At),
    /// The wait of `every` between two doings of a rule's steps: a `wait` after which
    /// the run has the calls of its place anew, as its units are after any wait.
    Every(At),
    /// `wait until VALUE up to DURATION`
    WaitUntil {
        test: At,
        limit: At,
        otherwise: Option<Else>,
    },
    Defer(BlockAt),
    Return(At),
    Stop,
    Break,
    Continue,
    Fail(At),
    /// A slot has no value from here on, so that what it had has a holder less: no text writes
    /// it, and it counts nothing. A `match` lets its value go before the steps that change it.
    Free(u32),
    /// What is not built yet: the step fails where it is reached, and says what it is.
    Unbuilt(&'static str),
}

/// A kept value of a file.
#[derive(Debug)]
pub(crate) struct Keep {
    pub(crate) name: Box<str>,
    /// The value of its `keep`, which it has until it is set: a node that reads the
    /// row of that value, which stands among the `let`s of the file under a name
    /// that no text can write.
    pub(crate) begins: At,
}

/// What follows `else` after a step.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Else {
    /// `else pass`
    Pass,
    /// `else { }`: its steps, and the slot of `failed` in them.
    Steps { block: BlockAt, failed: u32 },
}

/// One use of an action, as a step.
#[derive(Debug)]
pub(crate) struct Call {
    pub(crate) action: Callee,
    pub(crate) retry: Option<Retry>,
    pub(crate) each: Option<Each>,
    /// The slot of the name after `as`.
    pub(crate) result: Option<u32>,
    pub(crate) otherwise: Option<Else>,
    /// Whether it is done as a whole, as a use of a function is: a plain use of an action of
    /// a file that does not wait. [`mark_actions`] says so, once the files are loaded.
    pub(crate) is_whole: bool,
    /// The line on which its step begins, once a run has asked its host for a use of it, and
    /// 0 before: it is looked for once.
    pub(crate) line: Cell<u32>,
}

impl Call {
    /// Whether it uses its action once, and does nothing where that fails.
    fn is_plain(&self) -> bool {
        self.each.is_none() && self.retry.is_none() && self.otherwise.is_none()
    }
}

/// The action that a call uses, with what it is given.
#[derive(Debug)]
pub(crate) enum Callee {
    /// An action of a pack, by its number among those that the file uses, with its
    /// arguments by their names, in the order of the text. The records of them have
    /// these names together.
    OfPack {
        action: u32,
        args: Vec<(Text, At)>,
        names: Rc<Names>,
        fits: Cell<Fits>,
    },
    /// An action of a file, the file itself or one that it uses, with its arguments
    /// in the order of its parameters. One that is left out has the value after `=`
    /// of its parameter.
    OfFile {
        form: u32,
        action: u32,
        args: Vec<Option<At>>,
    },
}

/// `retry N wait D`
#[derive(Debug)]
pub(crate) struct Retry {
    pub(crate) times: Tries,
    pub(crate) wait: Option<At>,
}

/// How many more times a call uses its action when it fails.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Tries {
    /// A number that the text writes: the tools count with it.
    Written(u32),
    /// A value, computed when a use begins.
    Value(At),
}

/// The `for` of a call: one use for each element.
#[derive(Debug)]
pub(crate) struct Each {
    pub(crate) slot: u32,
    pub(crate) list: At,
    pub(crate) filter: Option<At>,
    pub(crate) take: Option<At>,
    /// The most uses that go on at a time, where the call says `concurrent` or
    /// `parallel`.
    pub(crate) most: Option<At>,
    /// Whether the call says `parallel`: its uses are apart from the run, and a host
    /// may do those of an action of the file elsewhere than in the run.
    pub(crate) apart: bool,
}

/// A parameter of a function or of an action of the file. The parameters have the first
/// slots, in their order.
#[derive(Debug)]
pub(crate) struct Param {
    pub(crate) name: Text,
    /// The value after its `=`, where it has one.
    pub(crate) default: Option<Row>,
    /// What it takes, where its head says so: a value that does not fit is
    /// `bad_arguments` at use.
    pub(crate) schema: Option<Schema>,
    /// What reads the value, where its type is a list of a type or a declared record: the
    /// parameter then is what that gives. Few have one, and each rule has parameters.
    pub(crate) reads: Option<Box<Reads>>,
    /// Whether it is one of an action that names no type, and so is a text.
    pub(crate) untyped: bool,
    /// Where its name stands in the text of its file.
    pub(crate) at: Span,
}

/// An argument of an answer, which becomes a field of a record: what it must be is
/// looked at before the file runs.
#[derive(Debug)]
pub(crate) struct Answered {
    pub(crate) at: At,
    pub(crate) kinds: crate::pack::Kinds,
    /// What it takes of the elements of a list, where its type says that.
    pub(crate) items: Option<crate::pack::Kinds>,
    /// The parameter, and the name of its answer.
    pub(crate) param: Box<str>,
    pub(crate) answer: Box<str>,
}

/// What a function of the file gives.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Body {
    /// A value.
    Value(At),
    /// What its steps return.
    Steps(BlockAt),
}

/// A function of the file.
#[derive(Debug)]
pub(crate) struct Function {
    pub(crate) name: Box<str>,
    pub(crate) params: Vec<Param>,
    pub(crate) body: Body,
    pub(crate) slots: u32,
    /// What is known of each slot, once the kinds are worked out.
    pub(crate) kinds: Vec<Known>,
    /// What is known of the value that it gives, before anything runs.
    pub(crate) gives: Known,
    /// What is known in it where uses give it more than its head says.
    pub(crate) versions: crate::kinds::Versions,
}

/// An action of the file.
#[derive(Debug)]
pub(crate) struct Action {
    pub(crate) name: Box<str>,
    /// Where it stands in the text, from its name to the end of its steps.
    pub(crate) span: Span,
    pub(crate) params: Vec<Param>,
    /// Its head as the file writes it, for a host that shows it and fills it.
    pub(crate) head: ActionHead,
    pub(crate) block: BlockAt,
    pub(crate) slots: u32,
    /// The name that each slot has in the text, and where that name is given: a
    /// parameter, the name of a `let`, of an `as` or of a `for`, and `match` for a value of
    /// one that its parts read. A slot without one is none that the steps read later. What a
    /// host writes down of a run that waits names its values so, and by no number.
    pub(crate) names: Vec<Option<(Box<str>, Span)>>,
    /// What is known of each slot, once the kinds are worked out.
    pub(crate) kinds: Vec<Known>,
    /// What is known of the value that it gives, before anything runs.
    pub(crate) gives: Known,
    /// Whether a use of it may have uses of its own going on side by side: a call
    /// with `concurrent` or `parallel` stands in its steps, or in those of an action
    /// that it reaches. [`mark_actions`] says so, once the files are loaded.
    pub(crate) side_by_side: bool,
    /// Whether a use of it may wait for a time or for a change, and whether it may use an
    /// action that the host asks a program or its source for: in its steps, or in those of an
    /// action that it reaches. The one keeps its uses in a run that is held to `units` or to
    /// `calls`, and the other in every run. [`mark_actions`] says this too.
    pub(crate) may_rest: bool,
    pub(crate) asks_outside: bool,
    /// Whether a step uses it as a whole, as a function is used: neither it nor an action
    /// that it uses waits. [`mark_actions`] says this too.
    pub(crate) is_used_whole: bool,
}

/// Says of the actions of the files, once all of them are loaded, what is known only with
/// those that they use, in their file or in one that it uses.
///
/// Whether a use of an action may have uses of its own going on side by side: whether a call
/// with `concurrent` or `parallel` stands in its steps, or in those of an action that it
/// uses, itself or through others. A use of such an action apart from the run is handed a
/// share of the place's `parallel` for them, and a use of any other counts as one.
///
/// And whether a use of it is done as a whole, as that of a function is: whether no step of
/// it, and of the actions that it uses, needs the host, waits, is put off or ends the run.
/// Actions that use one another are done so where none of them has such a step.
pub(crate) fn mark_actions(forms: &mut [Form]) {
    // The actions of all files, those of each behind those of the files before it. Every
    // file that is read pays for this, and most use no action of theirs: one table then.
    let mut count = 0;
    let firsts: Vec<usize> = forms
        .iter()
        .map(|form| {
            let first = count;
            count += form.actions.len();
            first
        })
        .collect();
    let mut marks = vec![Marks::default(); count];
    let mut users: Vec<User> = Vec::new();
    let mut any_plainly = false;
    for (form, first) in forms.iter().zip(&firsts) {
        for (action, user) in form.actions.iter().zip(*first..) {
            let uses = form.uses_of(action.block);
            marks[user].side_by_side = uses.side_by_side;
            marks[user].waits = uses.waits;
            marks[user].rests = uses.rests;
            marks[user].asks_outside = uses.asks_outside;
            for (form, action, is_plain) in uses.of_files {
                let used = &mut marks[firsts[form as usize] + action as usize];
                let before = used.last_user.replace(users.len() as u32);
                users.push(User {
                    action: user as u32,
                    before,
                });
                used.plainly |= is_plain;
                any_plainly |= is_plain;
            }
        }
    }
    if !users.is_empty() {
        said_of_users(&mut marks, &users, |of| &mut of.side_by_side);
        said_of_users(&mut marks, &users, |of| &mut of.rests);
        said_of_users(&mut marks, &users, |of| &mut of.asks_outside);
    }
    // Most files use no action of theirs so, and nothing is looked at for them.
    if any_plainly {
        said_of_users(&mut marks, &users, |of| &mut of.waits);
    }
    for (form, first) in forms.iter_mut().zip(&firsts) {
        for (action, of) in form.actions.iter_mut().zip(&marks[*first..]) {
            action.side_by_side = of.side_by_side;
            action.may_rest = of.rests;
            action.asks_outside = of.asks_outside;
            action.is_used_whole = of.plainly && !of.waits;
        }
        if any_plainly {
            let steps = form.blocks.iter_mut().flat_map(|block| &mut block.steps);
            for step in steps {
                if let Step::Call(call) = step
                    && call.is_plain()
                    && let Callee::OfFile { form, action, .. } = &call.action
                {
                    call.is_whole = !marks[firsts[*form as usize] + *action as usize].waits;
                }
            }
        }
    }
}

/// What [`mark_actions`] says of an action.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    side_by_side: bool,
    waits: bool,
    rests: bool,
    asks_outside: bool,
    /// Whether a step uses it plainly.
    plainly: bool,
    /// The last of those that use it, in the list of all uses.
    last_user: Option<u32>,
}

/// An action that uses another one.
#[derive(Debug)]
struct User {
    /// Its place among the actions of all files.
    action: u32,
    /// The one before it that uses the same.
    before: Option<u32>,
}

/// What is said of an action is said of every one that uses it, itself or through others:
/// each is gone through once.
fn said_of_users(marks: &mut [Marks], users: &[User], said: impl Fn(&mut Marks) -> &mut bool) {
    let mut open: Vec<usize> = Vec::new();
    for (action, marks) in marks.iter_mut().enumerate() {
        if *said(marks) {
            open.push(action);
        }
    }
    while let Some(action) = open.pop() {
        let mut next = marks[action].last_user;
        while let Some(at) = next {
            let user = &users[at as usize];
            next = user.before;
            let mark = said(&mut marks[user.action as usize]);
            if !*mark {
                *mark = true;
                open.push(user.action as usize);
            }
        }
    }
}

/// What the steps of an action say of it, without those of the actions that it uses.
#[derive(Debug, Default)]
struct Uses {
    /// Whether a call with `concurrent` or `parallel` stands in them.
    side_by_side: bool,
    /// Whether one of them needs the host, waits, is put off or ends the run.
    waits: bool,
    /// Whether one of them waits for a time or for a change, the `wait` of a `retry` too.
    rests: bool,
    /// Whether one of them uses an action that the host asks a program or its source for.
    asks_outside: bool,
    /// The actions of files that they use, each with whether that is a plain use.
    of_files: Vec<(u32, u32, bool)>,
}

/// An action of a pack that the file uses.
#[derive(Debug)]
pub(crate) struct PackAction {
    /// Each call that a run asks of its host names it so.
    pub(crate) name: std::sync::Arc<str>,
    /// The pack that has it.
    pub(crate) pack: Box<str>,
    /// What it takes: arguments that do not fit are `bad_arguments` at use.
    pub(crate) params: Schema,
    /// What it gives. The host of a run holds what it answers to this. A run that was
    /// made again looks, since its answer may be older than the pack. `None` where any
    /// value will do, as with most actions.
    pub(crate) gives: Option<Box<Schema>>,
    /// Whether the host asks a program or the source of its events for it.
    pub(crate) is_asked_for: bool,
}

/// An event that sets a rule off, with what it is asked for.
#[derive(Debug)]
pub(crate) struct Trigger {
    pub(crate) event: Box<str>,
    pub(crate) asked: Option<Value>,
}

/// A rule of the file. Its condition, and what follows when it is set off, are each an
/// action of the file whose name no text can write, and whose one argument is the
/// event. So whatever does the steps of an action does those of a rule.
#[derive(Debug)]
pub(crate) struct Rule {
    /// Where it stands in the text, from `on` to the end of its steps or of its value.
    pub(crate) span: Span,
    /// Its head on one line: `on`, and its events with what each is asked for, as a
    /// file writes them. A list of effects and a trial name it by this.
    pub(crate) said: Box<str>,
    pub(crate) triggers: Vec<Trigger>,
    /// The answers that every one of its events takes: what a run of it may give.
    pub(crate) answers: Vec<Answer>,
    pub(crate) mode: Mode,
    /// Whether a run of it may give an answer: its events take one, and it has `=>`, or a
    /// `return` in its own steps whose value is not a written `none`.
    pub(crate) may_answer: bool,
    /// Whether it has `held`, and whether it has `every`: both are steps of what
    /// follows, and a host that shows a rule says them.
    pub(crate) held: bool,
    pub(crate) every: bool,
    /// The action that gives the value of its `when`, where it has one.
    pub(crate) when: Option<u32>,
    /// Where the value of its `when` stands in the text: a trial shows it.
    pub(crate) condition: Option<Span>,
    /// The action that does what follows: its steps, or the computing of its answer,
    /// with the waits of `held` and of `every` around them.
    pub(crate) then: u32,
}

/// An example of a value, `example VALUE [given RECORD] gives VALUE`, or with `fails` in
/// the place of `gives`: its values by their numbers among the `let`s of the file.
#[derive(Debug)]
pub(crate) struct Example {
    pub(crate) span: Span,
    /// Where it stands in the text, as a line and a column: a file that uses this one
    /// tells of an example that does not hold, and has not this text.
    pub(crate) at: Position,
    pub(crate) value: u32,
    pub(crate) given: Option<u32>,
    /// What stands after `gives`, or after `fails`.
    pub(crate) wanted: u32,
    pub(crate) fails: bool,
}

/// An example of an action, which stands directly after it: `example RECORD gives
/// VALUE`, or with `fails`, and with `keeps RECORD`. The record is what is given, and the
/// values stand among the `let`s.
#[derive(Debug)]
pub(crate) struct ActionExample {
    pub(crate) span: Span,
    /// Where it stands in the text, as that of an example of a value is.
    pub(crate) at: Position,
    /// The action, by its number in the file: of an example of a rule, the action
    /// that does what follows the rule.
    pub(crate) action: u32,
    /// The rule, by its number in the file, where the example is one of a rule.
    pub(crate) rule: Option<u32>,
    pub(crate) given: u32,
    /// What stands after `gives`, or after `fails`. Without it only what is kept is said.
    pub(crate) wanted: Option<u32>,
    pub(crate) fails: bool,
    /// The record after `keeps`: kept values of the file, each as it must be after the run.
    pub(crate) keeps: Option<u32>,
}

/// A `use` of a file: where its path stands, the path as it is written, and the file
/// that it names, by the number of its form.
#[derive(Debug)]
pub(crate) struct UseOf {
    pub(crate) span: Span,
    pub(crate) path: Box<str>,
    pub(crate) form: u32,
}

/// A file, ready to be run.
#[derive(Debug, Default)]
pub(crate) struct Form {
    /// The name under which the file was loaded.
    pub(crate) name: std::sync::Arc<str>,
    /// What tells whether the file is the same later on.
    pub(crate) hash: crate::same::Hash,
    /// The files that the file uses, in the order of the text.
    pub(crate) uses: Vec<UseOf>,
    /// The offset at which each line of the text begins: a run says the line of a
    /// step with them.
    pub(crate) line_starts: Vec<u32>,
    pub(crate) nodes: Vec<Node>,
    /// Where each node stands in the text.
    pub(crate) spans: Vec<Span>,
    /// What is known of the value of each node, before anything runs. The engine is
    /// made from it, and the reference holds what it computes against it where a
    /// build checks itself.
    pub(crate) kinds: Vec<Known>,
    /// The kinds that the value of each node may have, as the findings go by them. They
    /// are there where a build checks itself, and the reference holds what it computes
    /// against them.
    pub(crate) ahead: Vec<KindSet>,
    /// The `let`s of the file, with their names. After them stand the values of the
    /// examples, under names that no text can write: they have a space.
    pub(crate) lets: Vec<(Box<str>, Row)>,
    /// The examples of values, in the order of the text.
    pub(crate) examples: Vec<Example>,
    /// The examples of actions, in the order of the text.
    pub(crate) action_examples: Vec<ActionExample>,
    pub(crate) functions: Vec<Function>,
    /// The actions of the file, in the order of the text, and after them those of its
    /// rules.
    pub(crate) actions: Vec<Action>,
    /// The rules of the file, in the order of the text.
    pub(crate) rules: Vec<Rule>,
    pub(crate) blocks: Vec<Block>,
    /// The actions of packs that the file uses.
    pub(crate) pack_actions: Vec<PackAction>,
    /// The names of the facts that the file reads.
    pub(crate) facts: Vec<Box<str>>,
    /// Those of them that take an address, at a place that names its hosts.
    pub(crate) reaching: Option<Box<Reaching>>,
    /// The arguments that uses of facts leave out, in the order of the nodes: each
    /// stands in the form as `none`, and is none that the file writes.
    pub(crate) left_out: Vec<At>,
    /// The uses of a function of one list whose arguments all stand without their names,
    /// in the order of the nodes.
    pub(crate) unnamed: Vec<At>,
    /// The kept values of the file, in the order of the text.
    pub(crate) keeps: Vec<Keep>,
    /// The arguments of the answers that the file writes.
    pub(crate) answered: Vec<Answered>,
    /// The declared records of the file, in the order of the text, and behind them those of
    /// others that values are read by.
    pub(crate) records: Vec<Rc<Declaration>>,
    pub(crate) patterns: Vec<Pattern>,
    pub(crate) stars: Vec<Stars>,
    /// What is known of its `match`es. Most files have none, and hold no table for them.
    pub(crate) matches: Option<Box<Matches>>,
}

/// What a file is held to that has a `match`, or a record that is one of several.
#[derive(Debug, Default)]
pub(crate) struct Matches {
    /// In the order in which their values are read.
    pub(crate) all: Vec<Matched>,
    /// The nodes that a `match` makes, of which nothing is told as of a value of the text.
    pub(crate) nodes: HashSet<At>,
    /// The nodes that read the value of a `match` inside one of its parts, with the number of
    /// the `match` and that of the part.
    pub(crate) in_part: HashMap<At, (u32, u32)>,
    /// What the file calls the declared records that a part may name.
    pub(crate) called: HashMap<*const Declaration, Box<str>>,
}

/// Whether the text writes a name of the form. The action of a rule, the value of a `keep`
/// and those of the examples have no name there: the form has one for them with a space,
/// which no name of a text can hold.
pub(crate) fn is_written(name: &str) -> bool {
    !name.contains(' ')
}

impl Action {
    /// Its name, where the text gives it one: the steps of a rule are an action without.
    pub(crate) fn own_name(&self) -> Option<&str> {
        Some(&*self.name).filter(|name| is_written(name))
    }
}

/// Whether the arguments of a call are what its action takes, as far as a run has asked. A file
/// may have many calls that are used once: only one that is used again is looked at for what
/// can be known of all its uses.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Fits {
    /// It was not used yet.
    Unused,
    /// The arguments of one use were held to what the action takes.
    Used,
    /// They fit whatever the data is.
    Always,
    /// The arguments of each use have to be looked at.
    Looked,
}

impl Form {
    /// The `range` that is written at a node, by its number among the functions of the
    /// language, and what it is given. A loop over it goes through its numbers, and no list
    /// of them is made.
    pub(crate) fn range(&self, at: At) -> Option<(u32, &[At])> {
        match &self.nodes[at as usize] {
            Node::Call {
                function,
                args,
                by: None,
            } if FUNCTIONS[*function as usize].is_range() => Some((*function, args)),
            _ => None,
        }
    }

    /// Whether an argument of a fact is one that the use leaves out.
    pub(crate) fn leaves_out(&self, argument: At) -> bool {
        self.left_out.binary_search(&argument).is_ok()
    }

    /// Whether the arguments of a use of a function of one list all stand without their
    /// names.
    pub(crate) fn has_unnamed(&self, used: At) -> bool {
        self.unnamed.binary_search(&used).is_ok()
    }

    /// What the steps of a block and of the blocks inside it say of the action that has them.
    fn uses_of(&self, block: BlockAt) -> Uses {
        let mut uses = Uses::default();
        self.each_step(block, |step, _| match step {
            Step::Call(call) => {
                uses.side_by_side |= call.each.as_ref().is_some_and(|each| each.most.is_some());
                let is_plain = call.is_plain();
                uses.waits |= !is_plain;
                uses.rests |= call
                    .retry
                    .as_ref()
                    .is_some_and(|retry| retry.wait.is_some());
                match &call.action {
                    Callee::OfFile { form, action, .. } => {
                        uses.of_files.push((*form, *action, is_plain));
                    }
                    Callee::OfPack { action, .. } => {
                        uses.waits = true;
                        uses.asks_outside |= self.pack_actions[*action as usize].is_asked_for;
                    }
                }
            }
            Step::Wait(_) | Step::Every(_) | Step::WaitUntil { .. } => {
                uses.waits = true;
                uses.rests = true;
            }
            Step::ForStream { asks_outside, .. } => {
                uses.waits = true;
                uses.asks_outside |= asks_outside;
            }
            Step::Keep { .. } | Step::Defer(_) | Step::Stop => uses.waits = true,
            Step::Let { .. }
            | Step::Set { .. }
            | Step::Free(_)
            | Step::If { .. }
            | Step::For { .. }
            | Step::While { .. }
            | Step::Return(_)
            | Step::Break
            | Step::Continue
            | Step::Fail(_)
            | Step::Unbuilt(_) => {}
        });
        uses
    }

    /// Goes through the steps of a block and of the blocks inside it, in no order that
    /// means anything: in a loop, since they may stand as deep as a file writes them.
    pub(crate) fn each_step<'f>(&'f self, block: BlockAt, mut each: impl FnMut(&'f Step, Span)) {
        let mut open = vec![block];
        while let Some(at) = open.pop() {
            let block = &self.blocks[at as usize];
            for (step, span) in block.steps.iter().zip(&block.spans) {
                each(step, *span);
                match step {
                    Step::Call(call) => {
                        if let Some(Else::Steps { block, .. }) = call.otherwise {
                            open.push(block);
                        }
                    }
                    Step::If { arms, otherwise } => {
                        open.extend(arms.iter().map(|(_, block)| *block));
                        open.extend(*otherwise);
                    }
                    Step::For { block, .. }
                    | Step::ForStream { block, .. }
                    | Step::While { block, .. }
                    | Step::Defer(block)
                    | Step::WaitUntil {
                        otherwise: Some(Else::Steps { block, .. }),
                        ..
                    } => open.push(*block),
                    Step::Let { .. }
                    | Step::Set { .. }
                    | Step::Keep { .. }
                    | Step::Wait(_)
                    | Step::Every(_)
                    | Step::WaitUntil { .. }
                    | Step::Return(_)
                    | Step::Stop
                    | Step::Break
                    | Step::Continue
                    | Step::Fail(_)
                    | Step::Free(_)
                    | Step::Unbuilt(_) => {}
                }
            }
        }
    }

    /// Whether a `return` stands in a block, or in one inside it, whose value is not a
    /// written `none`.
    pub(crate) fn returns_a_value(&self, block: BlockAt) -> bool {
        let mut returns = false;
        self.each_step(block, |step, _| {
            if let Step::Return(value) = step {
                let node = &self.nodes[*value as usize];
                returns |= !matches!(node, Node::Constant(Value::None));
            }
        });
        returns
    }

    /// The value nodes that the steps of a block compute, and those of the blocks inside.
    pub(crate) fn values_in(&self, block: BlockAt, into: &mut Vec<At>) {
        self.each_step(block, |step, _| crate::flow::values_of(step, into));
    }

    /// Where a step of a block stands in the text of the file.
    pub(crate) fn origin(&self, at: (BlockAt, u32)) -> Origin {
        let start = self.blocks[at.0 as usize].spans[at.1 as usize].start;
        let line = self.line_starts.partition_point(|&begins| begins <= start);
        Origin {
            file: self.name.clone(),
            line: line.max(1) as u32,
        }
    }

    /// Where a step stands that uses an action, which is kept with it.
    pub(crate) fn origin_of(&self, call: &Call, at: (BlockAt, u32)) -> Origin {
        if call.line.get() == 0 {
            call.line.set(self.origin(at).line);
        }
        Origin {
            file: self.name.clone(),
            line: call.line.get(),
        }
    }

    pub(crate) fn node(&mut self, node: Node, span: Span) -> At {
        self.nodes.push(node);
        self.spans.push(span);
        self.nodes.len() as At - 1
    }

    /// Writes the tests that a `match` has left open, once it is known by which declaration
    /// its value was read: a field of the record says which one it is.
    pub(crate) fn settle(&mut self, all: Vec<Told>) {
        let Some(matches) = self.matches.take() else {
            return;
        };
        for told in all {
            let matched = &matches.all[told.number as usize];
            let Some((slot, tag)) = matched.tag else {
                continue;
            };
            let open = matched
                .parts
                .iter()
                .map(|part| part.by_tag)
                .collect::<Vec<_>>();
            if let Node::If { otherwise, .. } = self.nodes[tag as usize]
                && let Node::Index { base, key } = self.nodes[otherwise as usize]
            {
                self.nodes[key as usize] = Node::Constant(Value::Text(told.tag));
                if !told.may_be_none {
                    self.nodes[tag as usize] = Node::Index { base, key };
                }
            }
            for (at, (mut texts, are_others)) in open.into_iter().zip(told.parts) {
                let Some(at) = at else { continue };
                let span = self.spans[at as usize];
                let left = self.node(Node::Slot(slot), span);
                let test = match texts.len() {
                    0 => Node::Constant(Value::bool(are_others)),
                    1 => Node::Equal {
                        left,
                        right: self.node(Node::Constant(texts.remove(0)), span),
                        negated: are_others,
                    },
                    _ => Node::In {
                        left,
                        right: self.node(Node::Constant(Value::list(texts)), span),
                        negated: are_others,
                    },
                };
                self.nodes[at as usize] = test;
            }
        }
        self.matches = Some(matches);
    }

    pub(crate) fn matches_mut(&mut self) -> &mut Matches {
        self.matches.get_or_insert_default()
    }
}

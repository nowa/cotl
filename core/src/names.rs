//! The part of the reader that finds names (RFC 0017, "The language: values", "steps",
//! "rules" and "Places").
//!
//! It goes through the tree once with the place and the packs of the host, and says of
//! every name what it is: a name of the steps, a name of the file, a fact, an action, an
//! event, a function. What is none of them is a finding, and so is what the place does
//! not take: a name that it does not mount, or a part of the language above its level.
//! The arguments that are written are checked against what takes them, and the calls
//! among the functions and the actions of the file are followed for a chain that closes.

pub(crate) mod arguments;
pub(crate) mod lower;
mod matches;
mod only;
pub(crate) mod records;
mod shadows;
mod steps;
mod stops;
#[cfg(test)]
mod tests;
mod values;
pub(crate) use values::never_taken;

use crate::tables::{HashMap, HashSet};
use std::collections::VecDeque;
use std::rc::Rc;

pub(crate) use values::{kinds_taken, taken};

use crate::about::{About, Spot};
use crate::finding::{Code, Found, Kept};
use crate::functions;
use crate::head::ActionHead;
use crate::host::{Host, Mounted, nearest_within};
use crate::pack::{Answer, Event, Fact, Schema};
use crate::reads::Declaration;
use crate::span::{Lines, Span};
use crate::token::is_word;
use crate::tree::{
    Action, Example, Field, File, Function, FunctionBody, Item, ItemKind, Key, ModifierKind, Name,
    Param, Rule, Then, Type, Value, ValueKind, Word,
};
use crate::untyped::Untyped;
use records::Records;

/// The work that one reading of a text spends on the nearest names to names that
/// are nothing, among the names that the text gives: pairs of characters held
/// against each other. A text can give thousands of names and tell a hundred
/// findings, and each finding would hold its name against each of them. Past this
/// a finding has no nearest names.
pub(crate) const NEAR_WORK: u64 = 1 << 24;

/// The hint of a step that waits, at a place whose runs do not.
const WAITS_FOR_CALLS: &str =
    "here a run waits for the answer to a use of an action, and for nothing else";

/// The hint of an action that a `defer` must not use.
const PUT_OFF: &str = "the steps of a `defer` use actions that neither wait nor end the run";

/// What a file gives to a file that uses it: its `let`s, its functions and its actions,
/// but those whose names begin with `_`, which are its own.
#[derive(Debug, Default)]
pub(crate) struct Exports {
    lets: HashSet<String>,
    /// The patterns that a `let` of the file names, by their names.
    pub(crate) patterns: HashMap<String, Box<str>>,
    functions: HashMap<String, Vec<Head>>,
    /// The records that the file declares.
    records: HashMap<String, Rc<Declaration>>,
    actions: HashMap<String, Vec<Head>>,
    /// The number of each of them in the form of the file.
    let_at: HashMap<String, u32>,
    function_at: HashMap<String, u32>,
    action_at: HashMap<String, u32>,
    /// The number of that form among those that were loaded together, where it was
    /// made.
    pub(crate) form: Option<u32>,
    /// The actions of the file that wait or end the run, by any chain, each with the
    /// step that does.
    pub(crate) held: Held,
    /// What of the file uses something that is of the run, by any chain.
    pub(crate) of_run: OfRun,
    /// Who uses what in the file, for the lists of a file that uses it.
    pub(crate) reach: only::Reach,
}

/// What of a file uses something that is of the run, by any chain: its `let`s and its
/// functions, and its actions, each with what it uses, as a message names it.
#[derive(Debug, Default)]
pub(crate) struct OfRun {
    pub(crate) values: HashMap<String, String>,
    pub(crate) actions: HashMap<String, String>,
}

/// What is said to a call with `parallel` that reaches something of the run.
const APART: &str =
    "`concurrent N` does the uses in turns inside the run, where they have what is of the run";
/// What such a call is told after what it reaches.
const OF_RUN: &str = "of the run: the uses of a call with `parallel` are apart from the run";

/// The actions of a file that wait or end the run, each with the step that does, as a
/// message names it.
pub(crate) type Held = HashMap<String, &'static str>;

/// A parameter of a head of a used file.
#[derive(Debug)]
pub(crate) struct Head {
    name: String,
    needed: bool,
    schema: Option<Schema>,
    untyped: bool,
}

/// A file's name for a file that it uses, with what that file gives, or nothing where
/// it was not read.
pub(crate) type Used<'a> = (&'a str, Option<Rc<Exports>>);

impl Exports {
    /// The records that the file declares for others, in the order of their names.
    fn records_in_order(&self) -> Vec<(&str, &Rc<Declaration>)> {
        let all = self.records.iter();
        let mut all: Vec<_> = all.map(|(name, of)| (name.as_str(), of)).collect();
        all.sort_unstable_by_key(|(name, _)| *name);
        all
    }
}

/// What a file gives to one that uses it.
pub(crate) fn exports(file: &File, records: &Records, used: &[Used<'_>]) -> Exports {
    let heads = |params: &[crate::tree::Param], of_action: bool| -> Vec<Head> {
        params
            .iter()
            .map(|param| {
                let slot = arguments::Slot::of_param(param, of_action, records, used);
                Head {
                    name: slot.name.to_owned(),
                    needed: slot.needed,
                    schema: slot.schema.map(std::borrow::Cow::into_owned),
                    untyped: slot.untyped,
                }
            })
            .collect()
    };
    let mut exports = Exports {
        records: records
            .given()
            .map(|(name, of)| (name.to_owned(), of.clone()))
            .collect(),
        ..Exports::default()
    };
    // The number of each in the form of the file counts its own names as well.
    let (mut lets, mut functions, mut actions) = (0, 0, 0);
    for item in &file.items {
        match &item.kind {
            // A pattern is no value, and has no number among the values.
            ItemKind::Let {
                name,
                value:
                    Value {
                        kind: ValueKind::Pattern(pattern),
                        ..
                    },
            } => {
                if !name.text.starts_with('_') {
                    let given = exports.patterns.entry(name.text.to_string());
                    given.or_insert_with(|| pattern.clone());
                }
            }
            ItemKind::Let { name, .. } => {
                if !name.text.starts_with('_') {
                    exports.lets.insert(name.text.to_string());
                    exports.let_at.entry(name.text.to_string()).or_insert(lets);
                }
                lets += 1;
            }
            // Where a file gives a name twice, which is its error, the first is the name.
            ItemKind::Function(function) => {
                if !function.name.text.starts_with('_') {
                    let name = function.name.text.to_string();
                    exports.function_at.entry(name.clone()).or_insert(functions);
                    let given = exports.functions.entry(name);
                    given.or_insert_with(|| heads(&function.params, false));
                }
                functions += 1;
            }
            ItemKind::Action(action) => {
                if !action.name.text.starts_with('_') {
                    let name = action.name.text.to_string();
                    exports.action_at.entry(name.clone()).or_insert(actions);
                    let given = exports.actions.entry(name);
                    given.or_insert_with(|| heads(&action.params, true));
                }
                actions += 1;
            }
            _ => {}
        }
    }
    exports
}

/// Finds the names of a file at a place, and adds what is wrong to the findings. With
/// them it gives the actions of the file that wait or end the run, what of the file
/// uses something that is of the run, and who uses what in it.
pub(crate) fn find<'a>(
    file: &'a File,
    lines: &'a Lines<'a>,
    host: &'a Host,
    used: &'a [Used<'a>],
    records: &'a Records,
    found: Vec<Found>,
    near: &mut u64,
) -> (Vec<Found>, Held, OfRun, only::Reach) {
    let mut finder = Finder::new(lines, host, used, records, found);
    finder.near = *near;
    finder.collect(file);
    let after = stood_after(file);
    for (item, after) in file.items.iter().zip(after) {
        if finder.full() {
            break;
        }
        finder.item(file, after, item);
    }
    for told in std::mem::take(&mut finder.untyped).told(lines) {
        finder.found.keep(told);
    }
    finder.unfit_heads(file);
    finder.stops(file);
    finder.cycles();
    let held = finder.put_off();
    let of_run = finder.put_apart();
    finder.hold();
    let reach = finder.reach_of();
    *near = finder.near;
    let mut found = finder.found;
    if found.has_error() || !were_read(used) {
        for one in finder.unbracketed {
            found.keep(one);
        }
    }
    (found.in_order(), held, of_run, reach)
}

/// Whether each file that is used was read. The kinds that values may have are looked at
/// only then, and in a file without an error: every name is something there.
pub(crate) fn were_read(used: &[Used<'_>]) -> bool {
    let read = |exports: &Rc<Exports>| exports.form.is_some();
    used.iter()
        .all(|(_, exports)| exports.as_ref().is_some_and(read))
}

/// How a name of the steps or of a value was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    /// By `let` among the steps: `set` may change it.
    Let,
    /// By `as` after a call: `set` may change it.
    As,
    /// A parameter of the head. `always` where its type does not take `none`: it has a
    /// value then in every use.
    Param { always: bool },
    /// The element of a `for`, of a search, of what is built of a list or of a function
    /// that is given, and a `let` at the head of a value.
    Element,
}

/// What calls are followed among: a function or an action of the file, or a `let` of
/// the file, which is computed where it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Unit<'a> {
    Let(&'a str),
    Function(&'a str),
    Action(&'a str),
}

/// What a name in a value is.
#[derive(Clone, Debug)]
enum Lookup<'a> {
    /// A name of the value or of the steps, with its slot.
    Local(u32),
    /// A `let` of the file.
    Let(&'a str),
    /// A `let` of the file that names a pattern, with the text of the pattern.
    Pattern(&'a str),
    Keep,
    /// A name of a file that this one uses.
    Used,
    Event,
    /// The name of the event that set the rule off.
    EventName,
    Failed,
    /// A fact of the place: so many of the name's words are its name, and the others
    /// are fields of its value. Of a family, the name is the one that was written,
    /// `var.file` for `var.*`.
    Fact {
        fact: &'a Fact,
        name: String,
        words: usize,
    },
    /// `math.pi`, which is the language's where nothing else has the name.
    Pi,
    /// A pack of the host has the name, and the place does not mount it.
    NotMounted(String),
    Nothing,
}

/// What a name before brackets is.
#[derive(Clone, Copy, Debug)]
enum Called<'a> {
    /// A function of the file.
    OfFile(&'a Function),
    /// A record that the file declares.
    Declared,
    /// A name behind this file's name for another file.
    OfUsed,
    /// A fact of the place that takes arguments.
    Fact(&'a Fact),
    /// An answer of the events of the rule.
    Answer(&'a Answer),
    OfLanguage(&'static functions::Function),
    /// A fact of the place that takes no arguments: brackets after it are an error.
    PlainFact(&'a Fact),
    /// A pack of the host has a fact of this name, and the place does not mount it.
    NotMounted,
    Nothing,
}

struct Finder<'a> {
    source: &'a str,
    lines: &'a Lines<'a>,
    host: &'a Host,
    level: u8,
    found: Kept,
    /// The work that is left for the nearest names: see [`NEAR_WORK`].
    near: u64,
    lets: HashSet<&'a str>,
    /// The patterns that a `let` of the file names.
    patterns: HashMap<&'a str, &'a str>,
    keeps: HashSet<&'a str>,
    functions: HashMap<&'a str, &'a Function>,
    actions: HashMap<&'a str, &'a Action>,
    /// The records that the file declares, and those of them that values are read by.
    declared: HashSet<&'a str>,
    records: &'a Records,
    /// This file's names for the files that it uses, each with the path of its file.
    uses: HashMap<&'a str, &'a str>,
    /// What those files give, where they were read.
    used: &'a [Used<'a>],
    /// The names of the values and of the steps that are open, each with how it was
    /// given: the innermost last, where one name was given inside another of its kind.
    locals: HashMap<&'a str, Vec<(Local, u32)>>,
    /// How many names were given in the function, the action, the rule or the value
    /// that is being read. Each has the next number, which is that of its slot.
    slots: u32,
    /// The slots that a name of the text has, each with that name, and those of a `match` that
    /// its parts read: those that were given since this was last taken.
    named: Vec<(u32, &'a str, Span)>,
    /// The names that each open block gave, to take them back when it ends, and the slots that
    /// there were before it.
    scopes: Vec<(u32, Vec<&'a str>)>,
    /// The names of the steps that stand in the way of one outside of their block.
    shadows: shadows::Shadows<'a>,
    /// What takes arguments, read once for all its uses.
    callees: HashMap<arguments::CalleeKey, Rc<arguments::Callee<'a>>>,
    /// The rule whose condition or steps are read: `event` is there.
    rule: Option<&'a Rule>,
    /// Whether `failed` is there: in the block after `else`.
    failed: bool,
    /// The answers that every event of the rule takes.
    answers: Vec<&'a Answer>,
    /// The rule whose answers those are.
    answering: Option<&'a Rule>,
    in_function: bool,
    /// Whether the value of a `keep` is being read: it names no fact and nothing of
    /// the file.
    in_keep: bool,
    in_defer: bool,
    /// The calls `min(a, b)`, which the look at the kinds of values tells of with more
    /// that is known of `a`.
    unbracketed: Vec<Found>,
    unit: Option<Unit<'a>>,
    /// Who reaches whom.
    edges: Vec<(Unit<'a>, Unit<'a>)>,
    /// The functions, the actions and the `let`s of the file in the order of the text,
    /// each with where its name stands.
    units: Vec<(Unit<'a>, Span)>,
    /// The actions of the file that wait or end the run, each with the first step of
    /// it that does, as a message names it.
    held: HashMap<&'a str, &'static str>,
    /// The uses of actions of the file inside a `defer`.
    deferred: Vec<(Span, &'a str)>,
    /// The `let`s, the functions and the actions of the file that themselves use
    /// something of the run, each with the first such thing, as a message names it,
    /// and with the name of a used file that brought it, where one did.
    bound: HashMap<Unit<'a>, (String, Option<String>)>,
    /// The calls with `parallel` that use an action of the file, each with where the
    /// word stands.
    apart: Vec<(Span, &'a str)>,
    /// The units that reach one another, together, each after those that it reaches.
    parts: Vec<Vec<usize>>,
    /// What the units use of the place and of used files, and the lists of the file.
    noted: only::Noted<'a>,
    /// What is given for the parameters of the file's actions that name no type.
    untyped: Untyped,
}

impl<'a> Finder<'a> {
    fn new(
        lines: &'a Lines<'a>,
        host: &'a Host,
        used: &'a [Used<'a>],
        records: &'a Records,
        found: Vec<Found>,
    ) -> Self {
        Self {
            records,
            declared: HashSet::default(),
            source: lines.source(),
            lines,
            host,
            used,
            level: host.place().level,
            found: Kept::of(found),
            near: NEAR_WORK,
            lets: HashSet::default(),
            patterns: HashMap::default(),
            keeps: HashSet::default(),
            functions: HashMap::default(),
            actions: HashMap::default(),
            uses: HashMap::default(),
            locals: HashMap::default(),
            slots: 0,
            named: Vec::new(),
            scopes: Vec::new(),
            shadows: shadows::Shadows::default(),
            callees: HashMap::default(),
            rule: None,
            failed: false,
            answers: Vec::new(),
            answering: None,
            in_function: false,
            in_keep: false,
            in_defer: false,
            unbracketed: Vec::new(),
            unit: None,
            edges: Vec::new(),
            units: Vec::new(),
            held: HashMap::default(),
            deferred: Vec::new(),
            bound: HashMap::default(),
            apart: Vec::new(),
            parts: Vec::new(),
            noted: only::Noted::default(),
            untyped: Untyped::default(),
        }
    }

    /// The function, the action or the `let` that is being read uses something that
    /// is of the run.
    fn binds(&mut self, what: impl FnOnce() -> String) {
        if let Some(unit) = self.unit {
            self.bound.entry(unit).or_insert_with(|| (what(), None));
        }
    }

    /// The same, where a name of a used file brings what is of the run.
    fn binds_by(&mut self, what: &str, by: String) {
        if let Some(unit) = self.unit {
            let brought = || (what.to_owned(), Some(by));
            self.bound.entry(unit).or_insert_with(brought);
        }
    }

    /// Whether a name may stand where it stands, by what it is: the value of a
    /// `keep` is what the kept value is before anything is set, so it is one value,
    /// which the text says alone, and names no fact and nothing of the file.
    fn written_out(&mut self, span: Span, text: &str, what: &str) -> bool {
        if !self.in_keep {
            return true;
        }
        let message = format!(
            "`{text}` is {what}, and the value of a `keep` names no fact and nothing of the file: it is what the kept value is before anything is set"
        );
        let hint = "a rule or an action gives the kept value another value: `set NAME = VALUE`";
        self.report(Found::error(Code::NotHere, span, message).hint(hint));
        false
    }

    /// A call with `parallel` uses an action that uses something of the run.
    fn not_apart(&mut self, word: Span, message: String) {
        self.report(
            Found::error(Code::NotHere, word, message)
                .hint(APART)
                .fix("concurrent"),
        );
    }

    /// The action that is being read waits, or ends the run, with this step.
    fn holds(&mut self, step: &'static str) {
        if let Some(Unit::Action(name)) = self.unit {
            self.held.entry(name).or_insert(step);
        }
    }

    fn report(&mut self, mut found: Found) {
        // An error about a name stands at that name.
        let of_name = matches!(
            found.code,
            Code::NoFact | Code::NoFunction | Code::NoAction | Code::NoEvent | Code::EventField
        );
        if of_name && found.about.is_none() {
            // The sentence may be about the first word alone, as of `failed.message`.
            let name = found.span.of(self.source);
            let first = name.split('.').next().unwrap_or(name);
            let is_said = |name: &&str| {
                name.split('.').all(is_word) && found.message.contains(&format!("`{name}`"))
            };
            let said = [name, first].into_iter().find(is_said);
            if let Some(name) = said {
                found = found.about(About::named(name));
            }
        }
        self.found.keep(found);
    }

    fn place(&self) -> &'a str {
        let host = self.host;
        host.place().name()
    }

    /// What is used by the function, the action or the `let` that is being read.
    fn reach(&mut self, to: Unit<'a>) {
        if let Some(from) = self.unit {
            self.edges.push((from, to));
        }
    }

    /// What the file under one of this file's names gives, where it was read.
    fn given_by(&self, name: &str) -> Option<&'a Exports> {
        let used = self.used;
        used.get(self.noted.number(name)?)?.1.as_deref()
    }

    /// Whether the file has its hundred errors: nothing more is looked for then. The
    /// warnings of a file, however many, do not end the search for its errors.
    fn full(&self) -> bool {
        self.found.full()
    }

    /// What is told beside a name that a used file does not give, where the place or the
    /// language has it: the file's name for the other took it from this file.
    fn hidden_by_use(&self, file: &str, whole: &str, of_place: bool) -> Option<String> {
        let whose = if of_place {
            format!("the place `{}`", self.place())
        } else {
            functions::function_named(whole)?;
            "the language".to_owned()
        };
        let path = self.uses.get(file)?;
        Some(format!(
            "`{file}` is this file's name for `{path}`, which hides `{whole}` of {whose}: with another name after `as`, this file has both"
        ))
    }

    fn local(&self, word: &str) -> Option<Local> {
        let given = self.locals.get(word)?;
        given.last().map(|(how, _)| *how)
    }

    /// The slot of a name of the values and of the steps that are open.
    fn slot_of(&self, word: &str) -> Option<u32> {
        let given = self.locals.get(word)?;
        given.last().map(|(_, slot)| *slot)
    }

    /// The names of the values and of the steps that are open.
    fn locals(&self) -> impl Iterator<Item = (&'a str, Local)> + '_ {
        let open = self.locals.iter();
        open.filter_map(|(name, given)| given.last().map(|(how, _)| (*name, *how)))
    }

    /// Opens a block of names.
    fn open(&mut self) {
        self.scopes.push((self.slots, Vec::new()));
    }

    /// Opens a block of names with one name in it.
    fn open_with(&mut self, name: &'a Word, how: Local) {
        self.open();
        self.declare(name, how);
    }

    /// Opens a block of names with the parameters of a head in it.
    fn open_params(&mut self, params: &'a [crate::tree::Param], of_action: bool) {
        self.open();
        for param in params {
            // A parameter of an action that names no type is a text.
            let typed = match &param.kind {
                Some((kind, _)) => *kind != Type::Any,
                None => of_action,
            };
            let none = matches!(&param.default, Some(value) if value.kind == ValueKind::None);
            let always = typed && !none;
            self.declare(&param.name, Local::Param { always });
        }
    }

    /// Ends a block of names: what it gave is given no longer.
    fn close(&mut self) {
        for name in self.scopes.pop().unwrap_or_default().1 {
            if let Some(given) = self.locals.get_mut(name)
                && let Some((_, slot)) = given.pop()
                && self.shadows.has_unread()
            {
                self.shadow_ends(slot);
            }
        }
    }

    /// Gives a name to what follows, to the end of its block, and says its slot.
    fn declare(&mut self, name: &'a Word, how: Local) -> u32 {
        let slot = self.slots;
        self.slots += 1;
        self.named.push((slot, &name.text, name.span));
        let given = self.locals.entry(&name.text).or_default();
        self.shadows.is_again = !given.is_empty();
        given.push((how, slot));
        match self.scopes.last_mut() {
            Some((_, scope)) => scope.push(&name.text),
            None => self.scopes.push((slot, vec![&name.text])),
        }
        slot
    }

    /// What a name before brackets is, in the order in which it is looked for: what
    /// the file writes, what its place gives for use with arguments, and the language.
    /// A fact without arguments, and one that the place does not mount, come after
    /// all of them: neither can be what the brackets mean, so neither takes a function
    /// of the language from the file.
    fn called(&self, name: &Name) -> Called<'a> {
        let first = &*name.words[0].text;
        if let [_] = &*name.words {
            if let Some(function) = self.functions.get(first).copied() {
                return Called::OfFile(function);
            }
            if self.declared.contains(first) {
                return Called::Declared;
            }
        } else if self.uses.contains_key(first) {
            // A name of the steps does not stand in the way: no value is called.
            return Called::OfUsed;
        }
        let text = name.text();
        let host = self.host;
        let fact = host.fact(&text);
        if let Mounted::Here(fact) = fact
            && fact.params.is_some()
        {
            return Called::Fact(fact);
        }
        if let Some(answer) = self.answers.iter().find(|answer| answer.name == text) {
            return Called::Answer(answer);
        }
        if let Some(function) = functions::function_named(&text) {
            return Called::OfLanguage(function);
        }
        match fact {
            Mounted::Here(fact) => Called::PlainFact(fact),
            Mounted::NotHere => Called::NotMounted,
            Mounted::Nothing => Called::Nothing,
        }
    }

    /// What a name is, in the order in which it is looked for: a name of the value or
    /// of the steps, a name of the file, `event`, `event_name` and `failed` where they
    /// are, and the longest beginning that is a fact of the place.
    fn lookup(&self, words: &[&str]) -> Lookup<'a> {
        let Some(&first) = words.first() else {
            return Lookup::Nothing;
        };
        if let Some(slot) = self.slot_of(first) {
            return Lookup::Local(slot);
        }
        if let Some(name) = self.lets.get(first) {
            return Lookup::Let(name);
        }
        if let Some(pattern) = self.patterns.get(first) {
            return Lookup::Pattern(pattern);
        }
        if self.keeps.contains(&first) {
            return Lookup::Keep;
        }
        if words.len() > 1 && self.uses.contains_key(first) {
            return Lookup::Used;
        }
        if first == "event" && self.rule.is_some() {
            return Lookup::Event;
        }
        if first == "event_name" && self.rule.is_some() {
            return Lookup::EventName;
        }
        if first == "failed" && self.failed {
            return Lookup::Failed;
        }
        let host = self.host;
        let mut elsewhere = None;
        // No beginning that is longer than the longest name of a fact is one.
        for count in (1..=words.len().min(host.longest_fact())).rev() {
            let head = words[..count].join(".");
            match host.fact(&head) {
                // Behind a fact that needs arguments stand brackets, and here a dot: so a
                // longer name that is not mounted is what was meant, as `env.names` is
                // where a place has `env` alone.
                Mounted::Here(fact) if fact.needs_arguments() && elsewhere.is_some() => break,
                Mounted::Here(fact) => {
                    return Lookup::Fact {
                        fact,
                        name: head,
                        words: count,
                    };
                }
                Mounted::NotHere if elsewhere.is_none() => elsewhere = Some(head),
                Mounted::NotHere | Mounted::Nothing => {}
            }
        }
        if matches!(words, ["math", "pi", ..]) {
            return Lookup::Pi;
        }
        elsewhere.map_or(Lookup::Nothing, Lookup::NotMounted)
    }

    /// Whether a name is an action, of the file or of a pack of the host.
    fn is_action(&self, name: &str) -> bool {
        self.actions.contains_key(name) || !matches!(self.host.action(name), Mounted::Nothing)
    }

    /// The names that the file gives, before anything is looked for: a function may be
    /// used above the line that writes it.
    fn collect(&mut self, file: &'a File) {
        let mut values: HashSet<&'a str> = HashSet::default();
        for item in &file.items {
            let name = match &item.kind {
                ItemKind::Use {
                    name,
                    path,
                    path_span,
                    only,
                } => {
                    if !path.ends_with(".cotl") {
                        let message = "`use` takes a file of cotl, whose name ends with `.cotl`";
                        self.report(Found::syntax(*path_span, message));
                    }
                    // One that begins names of the place or functions of the language is
                    // the file's: what the file writes comes first, so neither a pack
                    // that gains names nor a language that gains functions breaks a file.
                    self.uses.insert(&name.text, path);
                    self.noted.used(&name.text, only.as_ref());
                    name
                }
                ItemKind::Let {
                    name,
                    value:
                        Value {
                            kind: ValueKind::Pattern(pattern),
                            ..
                        },
                } => {
                    self.patterns.entry(&name.text).or_insert(pattern);
                    name
                }
                ItemKind::Let { name, .. } => {
                    self.lets.insert(&name.text);
                    self.units.push((Unit::Let(&name.text), name.span));
                    name
                }
                ItemKind::Keep { name, .. } => {
                    self.keeps.insert(&name.text);
                    name
                }
                ItemKind::Function(function) => {
                    self.functions
                        .entry(&function.name.text)
                        .or_insert(function);
                    self.units
                        .push((Unit::Function(&function.name.text), function.name.span));
                    &function.name
                }
                ItemKind::Record(declared) => {
                    self.declared.insert(&declared.name.text);
                    &declared.name
                }
                // The actions have names of their own: a step names an action, and a
                // value never does.
                ItemKind::Action(action) => {
                    if self.actions.contains_key(&*action.name.text) {
                        self.twice(&action.name);
                    } else {
                        self.actions.insert(&action.name.text, action);
                        self.units
                            .push((Unit::Action(&action.name.text), action.name.span));
                    }
                    continue;
                }
                ItemKind::Rule(_) | ItemKind::Example(_) | ItemKind::Place(_) => continue,
            };
            if !values.insert(&name.text) {
                self.twice(name);
            }
        }
    }

    fn twice(&mut self, name: &Word) {
        let message = format!("the name `{}` is given twice in this file", name.text);
        self.report(Found::syntax(name.span, message));
    }

    /// A name of a pack of the host that the place does not mount, with why where the
    /// host can say it.
    fn not_mounted(&mut self, name: &str, span: Span, message: String) {
        let found = Found::error(Code::NotHere, span, message).about(About::named(name));
        self.report(match self.host.left_out(name) {
            Some(hint) => found.hint(hint),
            None => found,
        });
    }

    /// What a place of level 1 does not take.
    fn level_one(&mut self, span: Span, what: &str, hint: &str) {
        if self.level > 1 {
            return;
        }
        let message = format!(
            "the place `{}` is of level 1 and takes values alone: no {what}",
            self.place()
        );
        self.report(Found::error(Code::NotHere, span, message).hint(hint));
    }

    /// What makes a run wait for a time or for a change, at a place whose runs do not.
    fn no_wait(&mut self, span: Span, what: &str, hint: &str) {
        if self.host.place().waits {
            return;
        }
        let message = format!(
            "the runs of the place `{}` do not wait: no {what}",
            self.place()
        );
        self.report(Found::error(Code::NotHere, span, message).hint(hint));
    }

    fn item(&mut self, file: &'a File, after: Option<usize>, item: &'a Item) {
        match &item.kind {
            // The line of a place names nothing of the file: who reads the file
            // holds it against where the file is read.
            ItemKind::Place(_) => {}
            ItemKind::Use { name, .. } => {
                let hint = "at level 1 a file has `let`, `fn`, `record`, `example`, and rules that give a value with `=>`";
                self.level_one(item.span.to(name.span), "`use`", hint);
            }
            ItemKind::Let {
                value:
                    Value {
                        kind: ValueKind::Pattern(pattern),
                        span,
                    },
                ..
            } => self.pattern(pattern, *span),
            ItemKind::Let { name, value } => {
                self.unit = Some(Unit::Let(&name.text));
                self.value(value);
                self.unit = None;
            }
            ItemKind::Keep { name, value } => {
                let span = item.span.to(name.span);
                if self.level == 1 {
                    self.level_one(
                        span,
                        "`keep`",
                        "a `let` gives a name that is computed where it is read",
                    );
                } else if !self.host.place().keeps {
                    let message = format!(
                        "the place `{}` does not keep, and takes no `keep`",
                        self.place()
                    );
                    let hint = "a `let` gives a name that is computed where it is read";
                    self.report(Found::error(Code::NotHere, span, message).hint(hint));
                }
                self.in_keep = true;
                self.value(value);
                self.in_keep = false;
            }
            ItemKind::Function(function) => self.function(function),
            // What is wrong with one was told where it was made: see [`records`].
            ItemKind::Record(_) => {}
            ItemKind::Action(action) => self.action(item, action),
            ItemKind::Rule(rule) => self.rule(item, rule),
            ItemKind::Example(example) => self.example(file, after, example),
        }
    }

    /// The actions that the host could not begin by their heads, by its own rule.
    fn unfit_heads(&mut self, file: &'a File) {
        let Some(rule) = self.host.head_rule() else {
            return;
        };
        let actions = file.items.iter().filter_map(|item| match &item.kind {
            ItemKind::Action(action) => Some(action),
            _ => None,
        });
        let actions: Vec<&Action> = actions.collect();
        let heads: Vec<ActionHead> = actions
            .iter()
            .map(|action| lower::head_of(self.source, action, &[], self.records, self.used))
            .collect();
        for unfit in rule(&heads) {
            let action = actions.get(unfit.action);
            if let Some(param) = action.and_then(|action| action.params.get(unfit.param)) {
                let tell = if unfit.is_error {
                    Found::error
                } else {
                    Found::warning
                };
                let found = tell(Code::UnfitHead, param.name.span, unfit.message);
                self.report(found.hint(unfit.hint));
            }
        }
    }

    fn function(&mut self, function: &'a Function) {
        self.unit = Some(Unit::Function(&function.name.text));
        self.defaults(&function.name.text, &function.params, false);
        self.open_params(&function.params, false);
        match &function.body {
            FunctionBody::Value(body) => self.body(body),
            FunctionBody::Steps(block) => {
                self.in_function = true;
                self.block(block);
                self.in_function = false;
            }
        }
        self.close();
        self.unit = None;
    }

    fn action(&mut self, item: &Item, action: &'a Action) {
        let hint = "what only computes is a function: `fn NAME(…) = VALUE`";
        self.level_one(item.span.to(action.name.span), "action", hint);
        let what = format!("`{}`", action.name.text);
        // What calls an action from outside the file says of no value what it is.
        if !action.name.text.starts_with('_') {
            for param in &action.params {
                if let Some((Type::Any, span)) = &param.kind {
                    let message = format!(
                        "`any` is no type of a parameter of {what}, which is called from outside this file"
                    );
                    let hint = "name the type, or let the name of the action begin with `_`: only this file calls it then";
                    self.report(Found::syntax(*span, message).hint(hint));
                }
            }
        }
        self.unit = Some(Unit::Action(&action.name.text));
        self.defaults(&action.name.text, &action.params, true);
        self.open_params(&action.params, true);
        self.block(&action.block);
        self.close();
        self.unit = None;
    }

    fn rule(&mut self, item: &Item, rule: &'a Rule) {
        let host = self.host;
        let head = item.span.to(rule
            .triggers
            .last()
            .map_or(item.span, |trigger| trigger.name.span()));
        let hears = host.hears();
        if !hears {
            let message = format!(
                "the place `{}` mounts no event, and takes no rule",
                self.place()
            );
            let found = Found::error(Code::NotHere, head, message);
            let mut triggers = rule.triggers.iter();
            let hint =
                triggers.find_map(|trigger| host.left_out_of_a_program(&trigger.name.text()));
            self.report(match hint {
                Some(hint) => found.hint(hint),
                None => found,
            });
        }
        let mut answers = None;
        for trigger in &rule.triggers {
            let name = trigger.name.text();
            let span = trigger.name.span();
            if let Some(asked) = &trigger.asked {
                self.value(asked);
            }
            match host.event(&name) {
                Mounted::Here(event) => {
                    takes_too(&mut answers, event);
                    match (&trigger.asked, &event.asked_for) {
                        (Some(asked), None) => {
                            let message = format!("the event `{name}` is asked for nothing");
                            self.report(Found::error(Code::BadArguments, asked.span, message));
                        }
                        (Some(asked), Some(schema)) => {
                            let words = format!("what the event `{name}` is asked for");
                            let at = Spot::Said {
                                words: &words,
                                name: &name,
                            };
                            self.fits(asked, schema, &at);
                        }
                        (None, _) => {}
                    }
                }
                Mounted::NotHere if hears => {
                    let message = format!(
                        "the place `{}` does not mount the event `{name}`",
                        self.place()
                    );
                    self.not_mounted(&name, span, message);
                }
                Mounted::Nothing if hears => {
                    let near = nearest_within(
                        &name,
                        host.events().map(|event| event.name.as_str()),
                        &mut self.near,
                    );
                    let message = format!("no event is named `{name}`");
                    self.report(Found::error(Code::NoEvent, span, message).nearest(near));
                }
                Mounted::NotHere | Mounted::Nothing => {}
            }
        }
        let steps = matches!(rule.then, Then::Steps(_));
        if steps || !rule.modifiers.is_empty() {
            let what = if steps {
                "rule with steps"
            } else {
                "rule with a modifier"
            };
            let hint =
                "at level 1 a rule gives its answer as a value: `on EVENT when CONDITION => VALUE`";
            self.level_one(head, what, hint);
        }
        for modifier in &rule.modifiers {
            let (what, value) = match &modifier.kind {
                ModifierKind::Held(value) => ("`held`", value),
                ModifierKind::Every(value) => ("`every`", value),
                ModifierKind::Mode(_) => continue,
            };
            let hint = "here a rule is set off by its event alone, each time that it comes";
            self.no_wait(modifier.span, what, hint);
            self.value(value);
        }
        self.rule = Some(rule);
        self.answers_are(rule, answers);
        if let Some(when) = &rule.when {
            self.value(when);
        }
        match &rule.then {
            Then::Value(value) => {
                self.value(value);
                self.answer(value);
            }
            Then::Steps(block) => self.block(block),
        }
        self.rule = None;
        self.no_answers();
    }

    /// The names of the answers of a rule are functions from here on.
    fn answers_are(&mut self, rule: &'a Rule, answers: Option<Vec<&'a Answer>>) {
        self.answers = answers.unwrap_or_default();
        self.answering = Some(rule);
    }

    /// The same for an example of a rule, whose events are not looked up yet.
    fn answers_of(&mut self, rule: &'a Rule) {
        let mut answers = None;
        for trigger in &rule.triggers {
            if let Mounted::Here(event) = self.host.event(&trigger.name.text()) {
                takes_too(&mut answers, event);
            }
        }
        self.answers_are(rule, answers);
    }

    fn no_answers(&mut self) {
        self.answers.clear();
        self.answering = None;
    }

    /// The events of the rule that is read, as the head of a sentence: "the event `x` does".
    fn heard(&self) -> String {
        let names: Vec<String> = self
            .rule
            .iter()
            .flat_map(|rule| &rule.triggers)
            .map(|trigger| format!("`{}`", trigger.name.text()))
            .collect();
        match names.as_slice() {
            [one] => format!("the event {one} does"),
            _ => format!("the events {} do", listed(&names, "and")),
        }
    }

    /// An answer that is written as a record, where the events of the rule do not take it.
    fn answer(&mut self, value: &'a Value) {
        let ValueKind::Record(fields) = &value.kind else {
            return;
        };
        for field in fields {
            let named =
                matches!(&field.key, Key::Word(word) | Key::Text(word) if &*word.text == "answer");
            let ValueKind::Text { text, .. } = &field.value.kind else {
                continue;
            };
            if named && !self.answers.iter().any(|answer| answer.name == **text) {
                self.bad_answer(text, field.value.span);
            }
        }
    }

    fn bad_answer(&mut self, name: &str, span: Span) {
        let taken: Vec<String> = self
            .answers
            .iter()
            .map(|answer| format!("`{}`", answer.name))
            .collect();
        let message = format!("{} not take the answer `{name}`", self.heard());
        let hint = if taken.is_empty() {
            "it takes no answer".to_owned()
        } else {
            format!("it takes {}", listed(&taken, "and"))
        };
        let answers = self.answers.iter().map(|answer| answer.name.as_str());
        let near = nearest_within(name, answers, &mut self.near);
        self.report(
            Found::error(Code::BadAnswer, span, message)
                .hint(hint)
                .nearest(near),
        );
    }

    /// An example: one of the rule or the action that it stands after, where its first
    /// value is a written record with no `given`, and one of a value otherwise. The
    /// names of what is given are looked at when the example is computed.
    fn example(&mut self, file: &'a File, after: Option<usize>, example: &'a Example) {
        if of_steps(file, after, example) {
            let params = match after.map(|after| &file.items[after].kind) {
                Some(ItemKind::Action(action)) => action.params.as_slice(),
                _ => &[],
            };
            self.given(&example.value, params);
            // What a rule gives is an answer, and stands here as the rule writes it.
            // A failure is none.
            if let Some(rule) = rule_before(file, after).filter(|_| !example.fails) {
                self.answers_of(rule);
            }
        } else {
            self.value(&example.value);
        }
        if let Some(given) = &example.given {
            self.given(given, &[]);
        }
        if let Some(wanted) = &example.wanted {
            self.value(wanted);
        }
        self.no_answers();
        if let Some(keeps) = &example.keeps {
            self.kept(keeps, of_steps(file, after, example));
        }
    }

    /// What an example says to be kept after the run: a written record of kept values of
    /// the file.
    fn kept(&mut self, value: &'a Value, of_steps: bool) {
        const HINT: &str =
            "`keeps {NAME: VALUE}` names kept values of the file, each as it is after the run";
        let bad = |span, message: &str| Found::error(Code::BadExample, span, message);
        if !of_steps {
            self.value(value);
            let message = "an example of a value sets no kept value";
            self.report(bad(value.span, message).hint(
                "`keeps` stands in an example of a rule or of an action, directly after it: `example {NAME: VALUE} keeps {NAME: VALUE}`",
            ));
            return;
        }
        let ValueKind::Record(fields) = &value.kind else {
            self.value(value);
            self.report(bad(value.span, "what is kept is a written record").hint(HINT));
            return;
        };
        if fields.is_empty() {
            self.report(bad(value.span, "an empty record says nothing of what is kept").hint(HINT));
        }
        for field in fields {
            match &field.key {
                Key::Word(name) | Key::Text(name) if self.keeps.contains(&*name.text) => {}
                Key::Word(name) | Key::Text(name) => {
                    let message = format!("the file has no kept value `{}`", name.text);
                    let mut names: Vec<&str> = self.keeps.iter().copied().collect();
                    names.sort_unstable();
                    let near = nearest_within(&name.text, names.into_iter(), &mut self.near);
                    self.report(bad(name.span, &message).hint(HINT).nearest(near));
                }
                Key::Computed(key) | Key::Use(key) => {
                    self.value(key);
                    self.report(bad(key.span, "the name of a kept value is written").hint(HINT));
                }
            }
            self.value(&field.value);
        }
    }

    /// What an example is given: a written record. The values in it are read, and its
    /// names are those of facts, kept values and actions, and of the parameters of the
    /// action that it is an example of.
    fn given(&mut self, value: &'a Value, params: &[Param]) {
        let ValueKind::Record(fields) = &value.kind else {
            let message = "what an example is given is a written record: `given {NAME: VALUE}`";
            self.report(Found::syntax(value.span, message));
            return;
        };
        let mut failing = HashSet::default();
        for field in fields {
            self.outcome(field, Some(""), params, &mut failing);
            self.hides_action(field, params);
        }
        if fields.len() > 1 {
            self.given_twice(fields);
        }
    }

    /// A field of what an example is given. `before` is the name that stands before its record: an
    /// empty one for that of the example itself, and none where a fact or an action can have no
    /// name. Only what has one may fail, and `failing` are the names that do.
    fn outcome(
        &mut self,
        field: &'a Field,
        before: Option<&str>,
        params: &[Param],
        failing: &mut HashSet<String>,
    ) {
        let (mut name, mut what) = (None, PART.to_owned());
        match (&field.key, before) {
            (Key::Computed(key), _) => self.value(key),
            (Key::Word(word) | Key::Text(word), Some("")) => match self.own_name(word, params) {
                Some(of) => what = format!("`{}` is {of}", word.text),
                None => name = Some(word.text.to_string()),
            },
            (Key::Word(word) | Key::Text(word), Some(before)) => {
                name = Some(format!("{before}.{}", word.text));
            }
            _ => {}
        }
        match &field.value.kind {
            ValueKind::Record(fields) => {
                for field in fields {
                    self.outcome(field, name.as_deref(), params, failing);
                }
            }
            ValueKind::Fails(failure) => {
                self.value(failure);
                // A call is held to the place where what is given is computed.
                if matches!(field.key, Key::Use(_)) {
                    return;
                }
                let span = field.value.span;
                match name {
                    Some(name) if self.host.has(&name) => {
                        if failing.contains(&name) {
                            self.given_again(&name, span);
                        }
                        failing.insert(name);
                    }
                    Some(name) => {
                        let what = format!("the place `{}` has none named `{name}`", self.place());
                        let host = self.host;
                        let facts = host.facts().map(|fact| fact.name.as_str());
                        let all = facts.chain(host.actions().map(|action| action.name.as_str()));
                        let near = nearest_within(&name, all, &mut self.near);
                        self.report(cannot_fail(span, &what).nearest(near));
                    }
                    None => self.report(cannot_fail(span, &what)),
                }
            }
            _ => self.value(&field.value),
        }
    }

    /// What a key names of the file, which then takes the value that is given under it.
    fn own_name(&self, name: &Word, params: &[Param]) -> Option<&'static str> {
        if params.iter().any(|param| param.name.text == name.text) {
            Some("a parameter of the action")
        } else if self.keeps.contains(&&*name.text) {
            Some("a kept value of the file")
        } else {
            None
        }
    }

    fn given_again(&mut self, name: &str, span: Span) {
        let message = format!("`{name}` is given twice");
        self.report(Found::error(Code::BadExample, span, message));
    }

    /// A fact or an action, or one call of it, that stands twice in what an example is given.
    /// A record would keep the later one and say nothing.
    fn given_twice(&mut self, fields: &'a [Field]) {
        let mut met: HashSet<&str> = HashSet::default();
        for field in fields {
            let (name, span, is_call) = match &field.key {
                Key::Word(name) | Key::Text(name) => (&*name.text, name.span, false),
                Key::Use(call) => (call.span.of(self.source), call.span, true),
                Key::Computed(_) => continue,
            };
            if !met.insert(name) && (is_call || self.host.has(name)) {
                self.given_again(name, span);
            }
        }
    }

    /// A key that names a kept value or a parameter gives that its value. Where the
    /// value is a record with what an action gives, `{machine: {ask: …}}`, it was
    /// meant for the action `machine.ask`, which is then given nothing.
    fn hides_action(&mut self, field: &Field, params: &[Param]) {
        let (Key::Word(name), ValueKind::Record(inside)) = (&field.key, &field.value.kind) else {
            return;
        };
        let Some(what) = self.own_name(name, params) else {
            return;
        };
        let host = self.host;
        let whole = inside.iter().find_map(|field| {
            let (Key::Word(word) | Key::Text(word)) = &field.key else {
                return None;
            };
            let whole = format!("{}.{}", name.text, word.text);
            let is_there = matches!(host.action(&whole), Mounted::Here(_))
                || matches!(host.fact(&whole), Mounted::Here(_));
            is_there.then_some(whole)
        });
        let Some(whole) = whole else { return };
        let message = format!(
            "`{}` is {what} here, and takes what is meant for `{whole}`",
            name.text
        );
        let hint = format!("a name with dots is written whole in quotes: `\"{whole}\": VALUE`");
        self.report(Found::warning(Code::HidesAction, name.span, message).hint(hint));
    }

    /// What is put off waits for nothing but its calls, and does not end the run. So
    /// it uses no action of the file that waits or stops, by any chain of actions.
    /// Those actions are given, each with the step that waits or stops, for a file
    /// that uses this one.
    fn put_off(&mut self) -> Held {
        if self.held.is_empty() {
            return Held::default();
        }
        // The actions that use each action. The uses were put in order when the chains
        // that close were looked for.
        let mut users: HashMap<&str, Vec<&str>> = HashMap::default();
        for (from, to) in &self.edges {
            if let (Unit::Action(from), Unit::Action(to)) = (from, to) {
                users.entry(to).or_default().push(from);
            }
        }
        // Each action that reaches one with such a step, with the one that it reaches.
        let mut holders: Vec<&str> = self.held.keys().copied().collect();
        holders.sort();
        let mut reaches: HashMap<&str, &str> = holders.iter().map(|name| (*name, *name)).collect();
        let mut pending: VecDeque<&str> = holders.into();
        while let Some(name) = pending.pop_front() {
            let holder = reaches[name];
            for user in users.get(name).into_iter().flatten() {
                if !reaches.contains_key(user) {
                    reaches.insert(user, holder);
                    pending.push_back(user);
                }
            }
        }
        for (span, name) in std::mem::take(&mut self.deferred) {
            let Some(holder) = reaches.get(name) else {
                continue;
            };
            let step = self.held[holder];
            let message = if *holder == name {
                format!(
                    "the action `{name}` has {step}, and what is put off does its calls and nothing else"
                )
            } else {
                format!(
                    "the action `{name}` reaches `{holder}`, which has {step}, and what is put off does its calls and nothing else"
                )
            };
            self.report(Found::error(Code::NotHere, span, message).hint(PUT_OFF));
        }
        let held = reaches.iter();
        held.map(|(name, holder)| ((*name).to_owned(), self.held[holder]))
            .collect()
    }

    /// The uses of a call with `parallel` are apart from the run. So such a call uses
    /// no action of the file that uses something of the run, by any chain of actions,
    /// functions and `let`s. What does is given, for a file that uses this one.
    fn put_apart(&mut self) -> OfRun {
        if self.bound.is_empty() {
            return OfRun::default();
        }
        // What uses each function, action or `let`. The uses were put in order when
        // the chains that close were looked for.
        let mut users: HashMap<Unit<'a>, Vec<Unit<'a>>> = HashMap::default();
        for (from, to) in &self.edges {
            users.entry(*to).or_default().push(*from);
        }
        // Each one that reaches a use of something of the run, with the one that has it.
        let mut holders: Vec<Unit<'a>> = self.bound.keys().copied().collect();
        holders.sort();
        let mut reaches: HashMap<Unit<'a>, Unit<'a>> =
            holders.iter().map(|unit| (*unit, *unit)).collect();
        let mut pending: VecDeque<Unit<'a>> = holders.into();
        while let Some(unit) = pending.pop_front() {
            let holder = reaches[&unit];
            for user in users.get(&unit).into_iter().flatten() {
                if !reaches.contains_key(user) {
                    reaches.insert(*user, holder);
                    pending.push_back(*user);
                }
            }
        }
        for (word, name) in std::mem::take(&mut self.apart) {
            let Some(holder) = reaches.get(&Unit::Action(name)) else {
                continue;
            };
            let what = match &self.bound[holder] {
                (what, None) => what.clone(),
                (what, Some(by)) => format!("{what} by `{by}`"),
            };
            let message = match holder {
                Unit::Action(holder) if *holder == name => {
                    format!("the action `{name}` uses {what}, which is {OF_RUN}")
                }
                Unit::Action(holder) => format!(
                    "the action `{name}` reaches the action `{holder}`, which uses {what}, and that is {OF_RUN}"
                ),
                Unit::Function(holder) => format!(
                    "the action `{name}` reaches the function `{holder}`, which uses {what}, and that is {OF_RUN}"
                ),
                Unit::Let(holder) => format!(
                    "the action `{name}` reaches the `let` `{holder}`, which uses {what}, and that is {OF_RUN}"
                ),
            };
            self.not_apart(word, message);
        }
        let mut of_run = OfRun::default();
        for (unit, holder) in &reaches {
            let what = self.bound[holder].0.clone();
            match unit {
                Unit::Action(name) => of_run.actions.insert((*name).to_owned(), what),
                Unit::Let(name) | Unit::Function(name) => {
                    of_run.values.insert((*name).to_owned(), what)
                }
            };
        }
        of_run
    }

    /// The chains of calls that close. At levels 1 and 2 none may; at level 3 only
    /// the `let`s of a file may not be computed from one another.
    fn cycles(&mut self) {
        let index: HashMap<Unit<'a>, usize> = self
            .units
            .iter()
            .enumerate()
            .map(|(at, (unit, _))| (*unit, at))
            .collect();
        self.edges.sort();
        self.edges.dedup();
        let mut next: Vec<Vec<usize>> = vec![Vec::new(); self.units.len()];
        for (from, to) in &self.edges {
            if let (Some(&from), Some(&to)) = (index.get(from), index.get(to)) {
                next[from].push(to);
            }
        }
        let mut closed = Vec::new();
        self.parts = components(&next);
        for component in &self.parts {
            let alone = component.len() == 1;
            if alone && !next[component[0]].contains(&component[0]) {
                continue;
            }
            let lets_alone = component
                .iter()
                .all(|&at| matches!(self.units[at].0, Unit::Let(_)));
            if self.level >= 3 && !lets_alone {
                continue;
            }
            let mut component = component.clone();
            component.sort();
            closed.push((chain(&next, &component), component, lets_alone));
        }
        for (chain, component, lets_alone) in closed {
            let by: Vec<&str> = chain.iter().map(|&at| name_of(self.units[at].0)).collect();
            let by = if by.len() > 8 {
                format!("{} → …", by[..8].join(" → "))
            } else {
                by.join(" → ")
            };
            for at in component {
                let (unit, span) = self.units[at];
                let message = match unit {
                    Unit::Let(name) => format!("the `let` `{name}` is computed from itself: {by}"),
                    Unit::Function(name) => format!("the function `{name}` reaches itself: {by}"),
                    Unit::Action(name) => format!("the action `{name}` reaches itself: {by}"),
                };
                let mut found = Found::error(Code::Cycle, span, message);
                // What may reach itself at level 3 is a function or an action. A `let`
                // on such a chain is told that it is, and no more: it reaches itself at
                // no level by its own doing.
                if !lets_alone && !matches!(unit, Unit::Let(_)) {
                    found = found.hint(format!(
                        "a function or an action that reaches itself is of level 3, and the place `{}` is of level {}",
                        self.place(),
                        self.level
                    ));
                }
                self.report(found);
            }
        }
    }
}

/// For each item of a file, the number of the item that it stands after: the last
/// one before it that is no example. They are found in one pass. A look back from
/// each example would take the square of the examples that stand in a row.
pub(crate) fn stood_after(file: &File) -> Vec<Option<usize>> {
    let mut last = None;
    let after = file.items.iter().enumerate().map(|(at, item)| {
        let after = last;
        if !matches!(item.kind, ItemKind::Example(_)) {
            last = Some(at);
        }
        after
    });
    after.collect()
}

/// Leaves of the answers of a rule those that one more of its events takes: a rule on
/// several events gives the answers that all of them take.
fn takes_too<'a>(answers: &mut Option<Vec<&'a Answer>>, event: &'a Event) {
    match answers {
        None => *answers = Some(event.answers.iter().collect()),
        Some(so_far) => {
            so_far.retain(|answer| event.answers.iter().any(|also| also.name == answer.name));
        }
    }
}

/// What a `fails` is at that is neither a fact nor an action.
const PART: &str = "this is a part of a value";

fn cannot_fail(span: Span, what: &str) -> Found {
    let message = format!("`fails` says how a fact or an action fails, and {what}");
    Found::error(Code::BadExample, span, message)
}

/// The rule that an example stands after, where it stands after one.
fn rule_before(file: &File, after: Option<usize>) -> Option<&Rule> {
    match &file.items[after?].kind {
        ItemKind::Rule(rule) => Some(rule),
        _ => None,
    }
}

/// Whether an example is one of the rule or the action that it stands after: its
/// first value is a written record with no `given` after it, and the item that it
/// stands after is a rule or an action.
pub(crate) fn of_steps(file: &File, after: Option<usize>, example: &Example) -> bool {
    let after = after.map(|after| &file.items[after].kind);
    example.given.is_none()
        && matches!(example.value.kind, ValueKind::Record(_))
        && matches!(after, Some(ItemKind::Rule(_) | ItemKind::Action(_)))
}

fn name_of(unit: Unit<'_>) -> &str {
    match unit {
        Unit::Let(name) | Unit::Function(name) | Unit::Action(name) => name,
    }
}

/// The parts of a graph in which each node reaches every other, by Tarjan's way, with
/// its own stack in place of calls inside one another: a file may chain thousands of
/// functions.
fn components(next: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const NEW: usize = usize::MAX;
    let mut number = vec![NEW; next.len()];
    let mut low = vec![0; next.len()];
    let mut waits = vec![false; next.len()];
    let mut waiting = Vec::new();
    let mut count = 0;
    let mut found = Vec::new();
    for root in 0..next.len() {
        if number[root] != NEW {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&(node, at)) = work.last() {
            if at == 0 && number[node] == NEW {
                number[node] = count;
                low[node] = count;
                count += 1;
                waiting.push(node);
                waits[node] = true;
            }
            if let Some(&to) = next[node].get(at) {
                if let Some(top) = work.last_mut() {
                    top.1 += 1;
                }
                if number[to] == NEW {
                    work.push((to, 0));
                } else if waits[to] {
                    low[node] = low[node].min(number[to]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[node]);
            }
            if low[node] == number[node] {
                let mut component = Vec::new();
                while let Some(top) = waiting.pop() {
                    waits[top] = false;
                    component.push(top);
                    if top == node {
                        break;
                    }
                }
                found.push(component);
            }
        }
    }
    found
}

/// A shortest chain inside a component from its first node back to it, the node named
/// at both ends.
fn chain(next: &[Vec<usize>], component: &[usize]) -> Vec<usize> {
    let Some(&start) = component.first() else {
        return Vec::new();
    };
    let mut from: HashMap<usize, usize> = HashMap::default();
    let mut turn = vec![start];
    while !turn.is_empty() {
        let mut after = Vec::new();
        for &node in &turn {
            for &to in &next[node] {
                if to == start {
                    let mut back = vec![start, node];
                    let mut at = node;
                    while at != start {
                        let Some(&before) = from.get(&at) else { break };
                        back.push(before);
                        at = before;
                    }
                    back.reverse();
                    return back;
                }
                if component.binary_search(&to).is_ok() && !from.contains_key(&to) {
                    from.insert(to, node);
                    after.push(to);
                }
            }
        }
        turn = after;
    }
    vec![start, start]
}

/// Words with commas between them, and `and` or `or` before the last.
pub(crate) fn listed(words: &[String], last: &str) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}

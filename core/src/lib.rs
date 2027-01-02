#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod about;
mod ahead;
mod apart;
mod as_json;
mod assumed;
mod bytes;
mod changes;
mod check;
mod describe;
mod effects;
mod elsewhere;
mod engine;
mod examples;
mod failure;
mod finding;
mod fits;
mod flow;
mod form;
mod functions;
mod gathered;
mod head;
mod host;
mod hosts;
mod json;
mod kinds;
mod layout;
mod listed;
mod marks;
mod missing;
mod names;
mod near;
mod one_of;
mod opens;
mod ops;
mod pack;
mod parse;
mod pattern;
mod places;
mod public;
mod purse;
mod reads;
pub mod ready;
mod reference;
mod rules;
mod run;
mod said;
mod same;
mod saved;
mod schemas;
mod sha256;
mod shape;
mod shell;
mod sources;
mod span;
mod tables;
mod time;
mod token;
pub mod tools;
mod tree;
mod unpack;
mod untyped;
mod uses;
mod value;
mod wire;

use std::fmt;

use failure::Work;

pub use about::{About, By, Step, Why};
pub use apart::{Sent, SentFailure, UseApart};
pub use as_json::TimeFields;
pub use bytes::Bytes;
pub use changes::{ChangedFails, ChangedUse, Changes, OtherSources, Since, changes};
pub use describe::Entry;
pub use effects::{Effect, Piece};
pub use examples::{Call, Condition, READS, Tried};
pub use failure::{Failure, FailureCode, Fallible, StopWord};
pub use finding::{Code, FailedWith, Finding, Level};
pub use fits::{Misfit, Taker};
pub use functions::KindSet;
pub use head::{ActionHead, HeadParam, ParamType};
pub use host::{Host, UnfitHead};
pub use hosts::Address;
pub use layout::{LayoutError, laid_out};
pub use near::Nearest;
pub use opens::{OpenElement, Outside};
pub use pack::{DataError, Event, Kinds, Limits, NotHeld, Pack, Place, Schema, UnreadField};
pub use reference::steps::Waiting;
pub use reference::{Act, Facts};
pub use rules::{Mode, RuleHead, Watched, answer_of};
pub use run::{Counted, Needs, Reply, Run, SaveError, Spent};
pub use said::{Part, Said, SaidPlace, said};
pub use shape::Shape;
pub use sources::{ArgumentSources, Listed, ListedUse, Source, SourceKind, SourcePlace};
pub use span::{Origin, Position};
pub use time::{Ahead, Zone};
pub use token::is_word;
pub use uses::{Files, UseError, Used};
pub use value::{Duration, Kind, List, Num, Record, RecordIter, Text, Time, Truth, Value};

/// Whether this build checks itself: what the engine computes is computed by the reference
/// as well, and what a faster way gives by the plain one. A difference ends the program,
/// and its message shows the data that the two differ in.
///
/// So this is for the tests of cotl, which have the feature `checks`, and not for a debug
/// build of a program that has the crate built in. A release build has no checks with the
/// feature either: a test there goes the way that a person's file goes.
pub(crate) const CHECKS: bool = cfg!(all(feature = "checks", debug_assertions));

/// The version of the language that this crate reads (RFC 0017, "Stability and version").
pub const LANGUAGE: u32 = 0;

/// The most bytes of a file, where a place sets no other limit (RFC 0017, "The language: limits").
pub const FILE_LIMIT: usize = 1 << 20;

/// Reads the text of a file by the grammar alone, and gives what is found in it, in the
/// order of the text.
///
/// Nothing is looked for by its name: a fact, an action or a function that does not
/// exist is not found here. [`check()`] reads a file at a place.
pub fn read_text(source: &str) -> Vec<Finding> {
    let lines = span::Lines::new(source);
    let parsed = parse::parse(source, FILE_LIMIT);
    parsed
        .findings
        .into_iter()
        .map(|found| found.place(&lines))
        .collect()
}

/// The heads of the actions that a text gives, each with the line of its name, in the
/// order of the text, read by the grammar alone: nothing is looked for by its name, and
/// of the place only how long a file may be is asked. An action whose name begins with
/// `_` is the file's own and is not among them.
///
/// A host that lists the actions of several files reads their heads so before it reads
/// any file at its place, where the actions of the others are mounted. They are the
/// heads that [`Loaded::heads`] gives once the text is loaded, but that a list which a file
/// that is used declares is a [`ParamType::Named`] here: no such file is read.
///
/// # Errors
///
/// What the grammar refuses of the text, where it refuses something.
pub fn action_heads(source: &str, host: &Host) -> Result<Vec<(ActionHead, u32)>, Vec<Finding>> {
    let lines = span::Lines::new(source);
    let limit = usize::try_from(host.place().limits().file).unwrap_or(usize::MAX);
    let parsed = parse::parse(source, limit);
    let refused = parsed
        .findings
        .iter()
        .any(|found| found.level == Level::Error);
    if refused {
        let findings = parsed.findings.into_iter();
        return Err(findings.map(|found| found.place(&lines)).collect());
    }
    let records = names::records::lists_of(&parsed.file, source, host.place().limits());
    let mut heads = Vec::new();
    for item in &parsed.file.items {
        if let tree::ItemKind::Action(action) = &item.kind
            && !action.name.text.starts_with('_')
        {
            let head = names::lower::head_of(source, action, &item.comment, &records, &[]);
            heads.push((head, lines.position(action.name.span.start).line));
        }
    }
    Ok(heads)
}

/// Reads the text of a file at a place of a host, and gives what is found in it, in the
/// order of the text: what the grammar refuses, and every name that the place does not
/// have or does not take.
///
/// Names are looked for once the text is of the grammar: while a part of it could not be
/// read, the findings are those of the grammar alone. The examples are not computed here.
///
/// No file that the text takes with `use` is read, and what it takes from one is not
/// checked: [`check_file`] reads them.
pub fn check(source: &str, host: &Host) -> Vec<Finding> {
    read_at("", source, host, None)
}

/// Reads a file as [`check()`] does, with the files that it uses, which the host hands
/// over through `files`. Each is read at the same place, and an error in one is an error
/// of the file that uses it, told where its `use` stands.
///
/// `name` is the name under which the host knows the file, as [`Used::name`] is: a file
/// that is used and uses this one back is seen by it.
///
/// Where the file has no error its examples are computed, and one that does not hold
/// is a finding, `bad_example`. Behind them stand the warnings about the examples.
pub fn check_file(name: &str, source: &str, host: &Host, files: &mut dyn Files) -> Vec<Finding> {
    match load(name, source, host, files) {
        Ok(loaded) => {
            let mut findings = loaded.warnings.clone();
            findings.extend(examples::checked(&loaded, source, host, &Ahead(0)));
            findings
        }
        Err(findings) => findings,
    }
}

/// A file that was read at a place and has no error: it is ready to be run.
#[derive(Debug)]
pub struct Loaded {
    /// The files that were read, each after those that it uses: each has a number
    /// that the others name it by.
    forms: std::rc::Rc<Vec<form::Form>>,
    /// The file itself, by its number: the last of the forms where a host loaded it.
    /// A file that it uses is looked at as a file of its own with the same forms and
    /// rows, for its examples, and is then this one.
    main: usize,
    /// The same files as rows of instructions.
    program: std::rc::Rc<engine::Program>,
    /// The places that the last value was computed in, which the next one takes: a
    /// value that is computed often, as a condition is, takes no memory each time.
    places: std::cell::RefCell<engine::Files>,
    /// The name of the event that a condition was last looked at for. A host asks one rule
    /// after another about one event, and each of them reads the same text.
    event_name: std::cell::RefCell<Option<Value>>,
    /// The `let`s of the file by their names, each with its number among them:
    /// put together when the first one is asked for by its name.
    numbers: std::cell::OnceCell<tables::HashMap<Box<str>, usize>>,
    warnings: Vec<Finding>,
    /// The units of a value at the place, where it sets them.
    units: Option<u64>,
    /// The calls of a run at the place, where it sets them.
    calls: Option<u64>,
    /// The most uses of calls for each element that go on at a time at the place.
    parallel: u32,
    /// Whether each run ends by its limits at the latest: below level 3.
    bounded: bool,
    limits: Limits,
}

/// Reads a value that is written as a file writes one, as the `VALUE` of
/// `--assume NAME=VALUE` is: a text in quotes, a number, a list, a record, `none`, or
/// a use of the language's functions. It is read at a place that mounts nothing, so
/// it names no fact, and it is one value on its own.
///
/// # Errors
///
/// Where the text is not one value so written, and where computing the value fails.
pub fn read_value(written: &str) -> Result<Value, ValueError> {
    let loaded = value_alone(written).map_err(ValueError::NotWritten)?;
    let computed = loaded
        .compute("it", &mut Nothing, &Ahead(0))
        .ok_or_else(|| ValueError::NotWritten("this is no value".to_owned()))?;
    computed.value.map_err(ValueError::Failed)
}

/// Reads a value that is written whole, and computes nothing: a text, a number, a
/// duration, `true`, `false` or `none`, or a list or a record of such values. `None`
/// where the text is no value, and where it is one that is computed, as the use of a
/// function is.
///
/// It takes time in proportion to the text. [`read_value`] takes what computing the value
/// takes, which the length of the text does not bound.
pub fn read_literal(written: &str) -> Option<Value> {
    let loaded = value_alone(written).ok()?;
    let form = loaded.files().last()?;
    let (_, of) = form.lets.first()?;
    effects::written(form, of.value)
}

/// Why [`read_value`] gave no value.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ValueError {
    /// The text is not one value as a file writes one: what is wrong with it, in a
    /// sentence.
    NotWritten(String),
    /// The text is a value, and computing it failed.
    Failed(Box<Failure>),
}

/// The sentence, or the failure as it writes itself.
impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWritten(why) => f.write_str(why),
            Self::Failed(failure) => fmt::Display::fmt(failure, f),
        }
    }
}

impl std::error::Error for ValueError {}

/// What a value on its own is given: no file, and no fact.
struct Nothing;

impl Files for Nothing {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("a value uses no file, and this names `{path}`").into())
    }
}

impl Facts for Nothing {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::by_language(
            FailureCode::NotThere,
            format!("a value reads no fact, and this names `{name}`"),
        ))
    }
}

/// A value on its own as the one `let` of a text, read at a place that mounts
/// nothing.
fn value_alone(written: &str) -> Result<Loaded, String> {
    let text = format!("let it = {written}");
    let place = Place::from_json(r#"{"place": "value", "level": 3, "packs": []}"#)
        .expect("a place that is written here is read");
    let host = Host::new(place, Vec::new()).expect("a place with no pack fits no pack");
    let loaded = load("value", &text, &host, &mut Nothing).map_err(|findings| {
        let first = findings.iter().find(|finding| finding.is_error());
        first.map_or_else(
            || "this is no value".to_owned(),
            |first| first.message.clone(),
        )
    })?;
    // Whatever stands behind the value is an item of its own: another `let`, one that names
    // a pattern, a function, an action, a rule or an example.
    if parse::parse(&text, FILE_LIMIT).file.items.len() != 1 {
        return Err("this is more than one value".to_owned());
    }
    Ok(loaded)
}

/// What computing a value gave: the value or its failure, and the units that it counted.
#[derive(Debug)]
#[non_exhaustive]
pub struct Computed {
    /// The value, or the failure in its place.
    pub value: Fallible<Value>,
    /// The units that were counted.
    pub units: u64,
}

/// Reads a file at a place, with the files that it uses, and makes it ready to be run.
/// A file with an error is not loaded: its findings are given in its place.
pub fn load(
    name: &str,
    source: &str,
    host: &Host,
    files: &mut dyn Files,
) -> Result<Loaded, Vec<Finding>> {
    loaded(name, source, uses::Reader::new(host, Some(files)), host)
}

/// Reads a file as [`load`] does, and takes the work for its nearest names from `nearest`.
/// A host that reads many files of somebody else has one [`Nearest`] for all of them: with
/// a bound for each file alone, many small files with wrong names are much work together.
///
/// # Errors
///
/// The findings of a file with an error.
pub fn load_with(
    name: &str,
    source: &str,
    host: &Host,
    files: &mut dyn Files,
    nearest: &mut Nearest,
) -> Result<Loaded, Vec<Finding>> {
    let reader = uses::Reader::new(host, Some(files)).within(nearest.left());
    loaded(name, source, reader, host)
}

fn loaded(
    name: &str,
    source: &str,
    mut reader: uses::Reader<'_, '_>,
    host: &Host,
) -> Result<Loaded, Vec<Finding>> {
    let lines = span::Lines::new(source);
    let (found, forms) = reader.load(name, source);
    let findings = found.into_iter().map(|found| found.place(&lines)).collect();
    match forms {
        Some(mut forms) => Ok(Loaded {
            program: {
                form::mark_actions(&mut forms);
                std::rc::Rc::new(engine::make(&forms))
            },
            places: std::cell::RefCell::default(),
            event_name: std::cell::RefCell::default(),
            numbers: std::cell::OnceCell::new(),
            main: forms.len() - 1,
            forms: std::rc::Rc::new(forms),
            warnings: findings,
            units: host.place().units,
            calls: host.place().calls,
            parallel: host.place().parallel,
            bounded: host.place().level < 3,
            limits: host.place().limits(),
        }),
        None => Err(findings),
    }
}

/// Why [`Loaded::resume`] made no run of what a host wrote down, in a few words:
/// the text has no such rule, step or name any more, or what was written is not
/// what this crate writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeError {
    message: String,
    code: FailureCode,
}

impl ResumeError {
    /// What is wrong, in a few words.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// [`FailureCode::BadInput`] where the text is none that [`Run::save`] gives, and
    /// [`FailureCode::Refused`] where the run is one that these files do not go on with, as
    /// where one of them is another by now.
    #[must_use]
    pub fn code(&self) -> FailureCode {
        self.code.clone()
    }
}

impl fmt::Display for ResumeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ResumeError {}

impl Loaded {
    /// The file itself, which stands after those that it uses.
    fn main(&self) -> &form::Form {
        &self.forms[self.main]
    }

    /// The file and those that it uses, the file itself last.
    fn files(&self) -> &[form::Form] {
        &self.forms[..=self.main]
    }

    /// The files of a run of this file, which the run holds: with their rows where
    /// the run is done with them.
    fn held(&self, rows: bool) -> run::Held {
        run::Held::new(&self.forms, self.main, rows.then_some(&self.program))
    }

    /// A file that this one uses, by the number of its form, as a file that was
    /// loaded on its own: it is the last of its files. The forms and the rows are
    /// those of this file, and nothing is read or made again.
    fn used(&self, form: usize) -> Self {
        Self {
            forms: std::rc::Rc::clone(&self.forms),
            main: form,
            program: std::rc::Rc::clone(&self.program),
            places: std::cell::RefCell::default(),
            event_name: std::cell::RefCell::default(),
            numbers: std::cell::OnceCell::new(),
            warnings: Vec::new(),
            units: self.units,
            calls: self.calls,
            parallel: self.parallel,
            bounded: self.bounded,
            limits: self.limits,
        }
    }

    /// The warnings of the file.
    pub fn warnings(&self) -> &[Finding] {
        &self.warnings
    }

    /// The names of the `let`s of the file, in the order of the text.
    pub fn lets(&self) -> impl Iterator<Item = &str> {
        // After the `let`s stand the values of the `keep`s and of the examples.
        let lets = self.main().lets.iter().map(|(name, _)| &**name);
        lets.filter(|name| form::is_written(name))
    }

    /// The public names of the file, in the order of the text: the actions, the functions
    /// and the `let`s that another file may name behind its `use`, each with its head,
    /// the comment above it and the kinds of value that it may give. `source` is the text
    /// that was loaded. It is read again and nothing is computed: a tool that shows a
    /// file asks for it, and a host that runs one has [`Loaded::heads`].
    pub(crate) fn public(&self, source: &str, host: &Host) -> Vec<public::PublicName> {
        public::of(self.files(), source, host)
    }

    /// The kept values of the file and of the files that it uses, each with the name
    /// of its file as [`Facts::kept`] says it, the file itself last. A host that keeps
    /// lets go of what it kept under a name that no `keep` has any more.
    pub fn keeps(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files().iter().flat_map(|form| {
            let keeps = form.keeps.iter();
            keeps.map(move |keep| (&*form.name, &*keep.name))
        })
    }

    /// Computes the examples of the file, and gives a finding for each that does not
    /// hold: `bad_example`, which names both values. `source` is the text that was
    /// loaded, for the lines of the findings.
    ///
    /// An example is computed with what it is given and with nothing of the machine:
    /// a fact that it is not given is the empty value of its type. It is held to
    /// 10,000,000 units where the place sets no limit.
    pub fn examples(&self, source: &str, host: &Host, zone: &dyn Zone) -> Vec<Finding> {
        examples::compute(self, source, host, zone)
    }

    /// The uses of the file that have an effect, read from its text: for each action
    /// that the file gives, the actions and the facts of packs that its run may use
    /// and that their pack writes an effect for, with the arguments that are written
    /// and the most times of each use where the text says it. What an action or a
    /// function of the file, or of a file that it uses, does is among them.
    ///
    /// # Errors
    ///
    /// The list has 65,536 uses at most, where a use counts for each action and each
    /// rule that it is listed under. A file that asks for more has no list, and never a
    /// part of one, and in its place a finding of the code `limit`. The file itself runs
    /// as any other.
    pub fn effects(&self, host: &Host) -> Result<Vec<Effect>, Box<Finding>> {
        let files = self.files();
        let reach = effects::reach(files, host, &shape::Names::new(files));
        let own = files.last().expect("the file itself");
        Ok(effects::of(own, &reach)?.into_iter().flatten().collect())
    }

    /// What `cotl effects` lists: for each action that the file gives and for each of
    /// its rules the uses of [`Loaded::effects`], each with what its arguments are
    /// computed from and with what decides whether it is made, and what decides whether
    /// a run ends with a failure. `shown` is the name under which the list shows the
    /// file: a host may know it by a longer one.
    ///
    /// # Errors
    ///
    /// Those of [`Loaded::effects`], and the same where the list would be longer than
    /// `cotl_core::tools::LIST_WRITTEN` as `cotl effects` writes it. What is longer than that by its
    /// sources is found here. What writes the list finds the rest, with
    /// [`Listed::passes`].
    pub fn listed(&self, host: &Host, shown: &str) -> Result<Vec<Listed>, Box<Finding>> {
        sources::of(self.files(), host, shown)
    }

    /// The actions that the file gives, and after them each action, function and
    /// `let` that they reach, in the file and in those that it uses: each once, with
    /// the uses that stand in it and the others that it uses. A host whose files
    /// give actions to one another follows them so from file to file, in time that
    /// grows with the text: [`Loaded::effects`] puts together what each action does
    /// in all, which takes the text times its uses. What a rule of the file does is
    /// not among them.
    pub fn pieces(&self, host: &Host) -> Vec<Piece> {
        effects::pieces(self.files(), host)
    }

    /// The elements of the commands that the file writes which begin with a value
    /// from outside the file, and which no written `"--"` stands before, in the
    /// order of the text: a program reads such an element as an option where the
    /// value begins with `-`. A value from outside is a parameter of an action that
    /// the file gives, and a fact of which `named` says so by its name, as a host
    /// does for text that a program gave. `source` is the text that was loaded, for
    /// the places of the elements.
    ///
    /// The text is read as it is written and nothing is computed, in time that
    /// grows with the text. A name that has such a value is followed through `let`,
    /// `set`, `for` and `each`, and into an action of the file that is given it;
    /// what a function or an action gives is not. No more elements are listed than
    /// a file has warnings: 100. A file that is used is not gone into: a host asks
    /// [`Loaded::open_elements_of_used`] of it.
    pub fn open_elements(&self, source: &str, named: &dyn Fn(&str) -> bool) -> Vec<OpenElement> {
        opens::of(self.main(), self.main as u32, source, named)
    }

    /// The files that the file uses, and those that they use, each once: the names
    /// under which the host handed them over.
    pub fn used_files(&self) -> impl Iterator<Item = &str> {
        self.forms[..self.main].iter().map(|form| &*form.name)
    }

    /// What [`Loaded::open_elements`] lists, of a file that this one uses: `number`
    /// is its number among [`Loaded::used_files`], and `source` the text that the
    /// host handed over for it. Its parameters are those of the actions that it
    /// gives, to whatever file uses it. Nothing where no file has that number.
    pub fn open_elements_of_used(
        &self,
        number: usize,
        source: &str,
        named: &dyn Fn(&str) -> bool,
    ) -> Vec<OpenElement> {
        match self.forms[..self.main].get(number) {
            Some(form) => opens::of(form, number as u32, source, named),
            None => Vec::new(),
        }
    }

    /// Works out the action that stands on a line of the file, and does nothing:
    /// what `cotl try` shows. `given` is what an example gives an action, as a
    /// record: its arguments, the facts, and what each action gives, under their
    /// names. `None` where no action stands on that line. `source` is the text that
    /// was loaded: the condition of a rule is shown as it is written there.
    pub(crate) fn try_action(
        &self,
        line: u32,
        given: &Record,
        source: &str,
        host: &Host,
        zone: &dyn Zone,
    ) -> Option<Tried> {
        examples::try_action(self, line, given, source, host, zone)
    }

    /// Works out the action of the file that has a name, as [`Loaded::try_action`] works
    /// out the one on a line. An action of the file alone, whose name begins with `_`,
    /// is one as well.
    pub(crate) fn try_named(
        &self,
        name: &str,
        given: &Record,
        host: &Host,
        zone: &dyn Zone,
    ) -> Option<Tried> {
        examples::try_named(self, name, given, host, zone)
    }

    /// The names of all actions of the file, in the order of the text, with those of the
    /// file alone, which [`Loaded::actions`] does not have.
    pub(crate) fn own_actions(&self) -> impl Iterator<Item = &str> {
        let actions = self.main().actions.iter();
        actions.filter_map(form::Action::own_name)
    }

    /// Why the `event_name` in what a trial is given names no event of the rule on that
    /// line, in a sentence, or nothing where it is not given or the rule names it. A
    /// tool asks before [`Loaded::try_action`], and tells it as a wrong use.
    pub(crate) fn no_event_on(&self, line: u32, given: &Record) -> Option<String> {
        examples::no_event_on(self, line, given)
    }

    /// The event by which a trial sets off the rule on that line: the one that the
    /// `event_name` in what it is given names, and the first of the rule where none is
    /// given. A tool that is told the event as JSON has the times of its fields by it
    /// ([`Event::read_wire`]).
    pub(crate) fn event_on(&self, line: u32, given: &Record) -> Option<&str> {
        examples::event_on(self, line, given)
    }

    /// The number of a `let` of the file among its `let`s, by its name. The names
    /// are put in a table at the first question, so that a host that computes many
    /// values of one file, as the conditions of a key are, does not look through
    /// all of them for each.
    fn number(&self, name: &str) -> Option<usize> {
        let lets = &self.main().lets;
        // A few names are gone through in less time than one is hashed in.
        if lets.len() <= 16 {
            return lets.iter().position(|(of, _)| **of == *name);
        }
        let numbers = self.numbers.get_or_init(|| {
            let mut numbers = tables::HashMap::default();
            for (number, (of, _)) in lets.iter().enumerate() {
                numbers.entry(Box::<str>::from(&**of)).or_insert(number);
            }
            numbers
        });
        numbers.get(name).copied()
    }

    /// Computes a row among the `let`s by its number, held to the units that are
    /// given: by the engine, and where a build checks itself by the reference too.
    fn compute_number(
        &self,
        number: usize,
        units: Option<u64>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Computed {
        if !CHECKS {
            return self.by_engine(number, units, facts, zone);
        }
        let mut told = check::Told::new(facts);
        let computed = self.by_engine(number, units, &mut told, zone);
        let mut again = told.again();
        let by_reference = self.by_reference(number, units, &mut again, zone);
        again.ended();
        check::same_computed(&self.main().lets[number].0, &computed, &by_reference);
        computed
    }

    /// Computes a `let` of the file, with the facts that a host gives and the limits of
    /// the place. `None` where the file has no `let` of that name.
    ///
    /// It is computed by the engine. Where a build checks itself, the reference
    /// computes it as well, with what the host answered the first time, and the two
    /// are held against each other.
    #[must_use]
    pub fn compute(&self, name: &str, facts: &mut dyn Facts, zone: &dyn Zone) -> Option<Computed> {
        if CHECKS {
            return self.compute_checked(name, facts, zone);
        }
        let number = self.number(name)?;
        Some(self.by_engine(number, self.units, facts, zone))
    }

    /// Computes a `let` of the file as [`Loaded::compute`] does, held to `most` units
    /// where that is less than the place gives a value: for a host whose place gives
    /// its units to several values together, as the conditions of one key have theirs,
    /// and which gives each value what the ones before it left.
    #[must_use]
    pub fn compute_within(
        &self,
        name: &str,
        most: u64,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Option<Computed> {
        let number = self.number(name)?;
        let units = self.units.map_or(most, |units| units.min(most));
        Some(self.compute_number(number, Some(units), facts, zone))
    }

    /// Computes a `let` of the file as [`Loaded::compute`] does, and looks at a word of the
    /// host while it computes, as a run does with [`Run::stop_at`]: once the word is set, the
    /// value fails with `limit`, which nothing in the file takes, and the word is put back.
    #[must_use]
    pub fn compute_until(
        &self,
        name: &str,
        word: impl Into<StopWord>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Option<Computed> {
        let number = self.number(name)?;
        let mut work = Work::new(self.units, self.limits).watching(Some(word.into()));
        let mut told = check::Told::new(facts);
        let facts: &mut dyn Facts = if CHECKS { &mut told } else { told.facts() };
        let computed = self.counted_in(&mut work, number, facts, zone);
        // The word may come at any moment, and the reference would find it at another.
        let failure = computed.value.as_ref().err();
        let is_limit = failure.is_some_and(|failure| failure.code == FailureCode::Limit);
        let is_stopped = is_limit && work.take_stopped();
        if CHECKS && !is_stopped {
            let mut again = told.again();
            let by_reference = self.by_reference(number, self.units, &mut again, zone);
            again.ended();
            check::same_computed(name, &computed, &by_reference);
        }
        Some(computed)
    }

    /// Computes a `let` of the file and checks itself in any build: by the engine, and
    /// by the reference with what the host answered the first time. A difference
    /// between the two ends the program. A module for the web has no reference, and so
    /// can neither do this nor the like of it, unless it is a build that checks itself.
    #[doc(hidden)]
    pub fn compute_checked(
        &self,
        name: &str,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Option<Computed> {
        let number = self.number(name)?;
        let mut told = check::Told::new(facts);
        let computed = self.by_engine(number, self.units, &mut told, zone);
        let mut again = told.again();
        let by_reference = self.by_reference(number, self.units, &mut again, zone);
        again.ended();
        check::same_computed(name, &computed, &by_reference);
        Some(computed)
    }

    /// Computes a `let` of the file by its number, with the engine.
    fn by_engine(
        &self,
        number: usize,
        units: Option<u64>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Computed {
        self.counted_in(&mut Work::new(units, self.limits), number, facts, zone)
    }

    /// The same with what counts it, which a caller may have to look at afterwards.
    #[inline(always)]
    fn counted_in(
        &self,
        work: &mut Work,
        number: usize,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Computed {
        let unit = self.program.of[self.main].lets[number];
        let mut engine = engine::Engine {
            counts: None,
            program: &self.program,
            forms: self.files(),
            facts,
            zone,
            work: &mut *work,
        };
        // A value that is computed while another is, by the host that a fact asks,
        // finds the places lent and takes its own.
        let value = match self.places.try_borrow_mut() {
            Ok(mut places) => engine.unit(&mut places, unit, 0),
            Err(_) => engine.unit(&mut engine::Files::default(), unit, 0),
        };
        let value = value::out_of_a_run(value, work);
        Computed {
            value,
            units: work.units(),
        }
    }

    /// Computes a `let` of the file by its number, with the reference.
    fn by_reference(
        &self,
        number: usize,
        units: Option<u64>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Computed {
        let row = &self.main().lets[number].1;
        let mut work = Work::new(units, self.limits);
        let mut reference = reference::Reference {
            forms: self.files(),
            form: self.main(),
            form_at: self.main as u32,
            rows: None,
            facts,
            zone,
            work: &mut work,
            depth: 0,
        };
        let value = reference.row(row);
        let value = value::out_of_a_run(value, &mut work);
        Computed {
            value,
            units: work.units(),
        }
    }

    /// The rows of instructions that the file and those that it uses were made into, a
    /// line for each instruction. It is for a look at what the engine does, and its
    /// form is no part of what this crate promises.
    #[doc(hidden)]
    pub fn rows(&self) -> String {
        self.program.listing()
    }

    /// Computes a `let` of the file with the reference, which walks the nodes of the
    /// file and is written to be read beside the specification. It is here for what
    /// holds the engine against it, and for nothing that a person runs.
    #[doc(hidden)]
    pub fn compute_by_reference(
        &self,
        name: &str,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Option<Computed> {
        let number = self.number(name)?;
        Some(self.by_reference(number, self.units, facts, zone))
    }

    /// The names of the actions that the file gives, in the order of the text. An
    /// action whose name begins with `_` is the file's own, and is not among them.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        self.heads().map(|head| head.name.as_str())
    }

    /// The names of the facts that the file reads, and those that the files which it
    /// uses read. A host that gives a fact at a cost, or that does something else
    /// once a fact is named, asks here before anything runs.
    pub fn facts(&self) -> impl Iterator<Item = &str> {
        self.files()
            .iter()
            .flat_map(|form| form.facts.iter().map(|name| &**name))
    }

    /// The heads of the actions that the file gives, in the order of the text: what a
    /// host lists, and what it fills the arguments of a run from. An action whose name
    /// begins with `_` is the file's own, and is not among them, and neither is an
    /// action of a file that this one uses.
    pub fn heads(&self) -> impl Iterator<Item = &ActionHead> {
        let actions = self.main().actions.iter();
        actions
            .map(|action| &action.head)
            .filter(|head| !head.name.starts_with('_'))
    }

    /// Why an action would not begin with these arguments: see [`tools::refused`].
    pub(crate) fn refused(&self, action: &str, args: &Record) -> Option<Box<Failure>> {
        let mut actions = self.main().actions.iter();
        let action = actions.find(|of| &*of.name == action)?;
        let mut work = Work::new(None, self.limits);
        args.iter().find_map(|(name, value)| {
            let param = action.params.iter().find(|param| param.name == *name)?;
            let value = fits::from_host(param, value);
            fits::taken_by(param, &action.name, &value, &mut work).err()
        })
    }

    /// A run of an action that the file gives, with its arguments by their names and
    /// the limits of the place. `None` where the file gives no action of that name.
    ///
    /// Nothing is done yet: [`Run::go`] does the steps. What a step computes, and a
    /// step that does not wait, is done by the engine. Where a build checks itself,
    /// the reference does the run as well, with what the host answered the first
    /// time, and the two are held against each other each time the run needs its
    /// host.
    #[must_use = "nothing is done until `Run::go` does the steps"]
    pub fn start(&self, action: &str, args: Record) -> Option<Run> {
        self.started(action, args, true, CHECKS)
    }

    /// A run of an action by the reference alone, which goes through the nodes of the
    /// file. It is here for what holds the engine against it, and for nothing that a
    /// person runs.
    #[doc(hidden)]
    pub fn start_by_reference(&self, action: &str, args: Record) -> Option<Run> {
        self.started(action, args, false, false)
    }

    /// A run of an action by the engine alone in any build, as [`Self::start`] gives one
    /// in a build with optimizations. A run that checks itself holds what its host gave,
    /// and so cannot show what a run counts where nothing holds it.
    #[doc(hidden)]
    pub fn start_alone(&self, action: &str, args: Record) -> Option<Run> {
        self.started(action, args, true, false)
    }

    /// A run of an action that checks itself in any build: by the engine, and by the
    /// reference beside it. A difference between the two ends the program.
    #[doc(hidden)]
    pub fn start_checked(&self, action: &str, args: Record) -> Option<Run> {
        self.started(action, args, true, true)
    }

    /// The heads of the rules of the file, in the order of the text: the events that
    /// set each off, and what happens when one is set off while a run of it goes on.
    /// A rule is named by its place in this list. The rules of a file that this one
    /// uses are not among them.
    pub fn rules(&self) -> Vec<RuleHead> {
        rules::heads(self.main())
    }

    /// Whether the `when` of a rule holds for an event, with the facts that a host
    /// gives and the limits of the place. A rule without a `when` holds. A condition
    /// that fails does not hold: its failure is given, for the host to keep for the
    /// person. `None` where the file has no such rule.
    ///
    /// `by` is the name of the event, which the rule reads as `event_name`. Without
    /// it, that is the first event that the rule names.
    pub fn holds(
        &self,
        rule: usize,
        by: Option<&str>,
        event: &Record,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Option<Fallible<bool>> {
        self.look(rule, by, event, facts, zone, &mut 0)
    }

    /// The same as [`Loaded::holds`], and `most` is raised to what the condition counted
    /// toward the `units` of the place, where that is more. A rule without a `when` leaves it
    /// as it is.
    // A place that is given, and no result that holds the units too: a host asks this of each
    // rule for each event, and the larger result is carried through its loop.
    pub fn look(
        &self,
        rule: usize,
        by: Option<&str>,
        event: &Record,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
        most: &mut u64,
    ) -> Option<Fallible<bool>> {
        let Some(when) = self.main().rules.get(rule)?.when else {
            return Some(Ok(true));
        };
        // Without the name of the event it is the default of its parameter, which is a
        // value of the file: a run computes that.
        let Some(by) = by else {
            let (holds, units) = self.condition_by_run(when, None, event, facts, zone);
            self.looked(units, most);
            return Some(holds);
        };
        if !CHECKS {
            return Some(self.condition(when, by, event, facts, zone, most));
        }
        let mut told = check::Told::new(facts);
        let mut units = 0;
        let holds = self.condition(when, by, event, &mut told, zone, &mut units);
        let mut again = told.again();
        let by_run = self.condition_by_run(when, Some(by), event, &mut again, zone);
        again.ended();
        let mut units_by_run = 0;
        self.looked(by_run.1, &mut units_by_run);
        check::same_condition((&holds, units), (&by_run.0, units_by_run));
        self.looked(units, most);
        Some(holds)
    }

    /// Raises `most` to the units of a condition, where they are more. The work that passed
    /// the limit is not done, and was counted.
    fn looked(&self, units: u64, most: &mut u64) {
        if units > *most {
            *most = units.min(self.units.unwrap_or(u64::MAX));
        }
    }

    /// The condition of a rule as a run of its own, with the units that it took: what
    /// [`Self::condition`] is held against.
    fn condition_by_run(
        &self,
        when: u32,
        by: Option<&str>,
        event: &Record,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> (Fallible<bool>, u64) {
        let mut run = self.of_rule(when, None, by, event.clone());
        let holds = match run.go(None, facts, zone) {
            Needs::Done(value) => Ok(value.holds()),
            Needs::Failed(failure) => Err(failure),
            // A value waits for nothing.
            _ => Err(Failure::by_language(
                FailureCode::Refused,
                "the condition of a rule asked its host for what a value does not ask",
            )),
        };
        (holds, run.units())
    }

    /// A run of a rule that an event set off, with the limits of the place. What the
    /// run gives is the rule's answer to the event, or `none`: [`answer_of`]. It is
    /// held to the answers that the events of the rule take, and a run that gives
    /// another fails, [`Run::go`]. With `held`, the run waits before its steps, and
    /// ends with nothing done where its `when` holds no more; with `every`, it does
    /// its steps again for as long as the `when` holds. `None` where the file has no
    /// such rule.
    ///
    /// Whether the rule is set off is the host's to say before: by [`Loaded::holds`],
    /// and by the `mode` of the rule.
    /// `by` is the name of the event, as [`Loaded::holds`] takes it.
    pub fn set_off(&self, rule: usize, by: Option<&str>, event: Record) -> Option<Run> {
        let then = self.main().rules.get(rule)?.then;
        Some(self.of_rule(then, Some(rule), by, event))
    }

    /// The condition of a rule, computed at once: it is one value, so that nothing of a
    /// run is needed for it. `most` is raised to the units that it took.
    fn condition(
        &self,
        when: u32,
        by: &str,
        event: &Record,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
        most: &mut u64,
    ) -> Fallible<bool> {
        let main = self.main();
        let action = &main.actions[when as usize];
        let mut work = Work::new(self.units, self.limits);
        // The event and its name, as every action of a rule has them. What a host hands
        // over is held to the sizes of values, and counts as what made it: for the first
        // rule that is asked it is gone through, and for the others it is known. The host
        // holds it still.
        let (event, by) = (Value::Record(event.clone()), self.name_of_event(by));
        for given in [&by, &event] {
            given.hand_over();
            if let Err(failure) = given.count_made(&mut work) {
                self.looked(work.units(), most);
                return Err(failure);
            }
        }
        let mut places = self.places.try_borrow_mut();
        let mut own;
        let files = match &mut places {
            Ok(places) => &mut **places,
            Err(_) => {
                own = engine::Files::default();
                &mut own
            }
        };
        // The names of the last condition are empty, and their places are taken again.
        let mut slots = std::mem::take(&mut files.names);
        slots.extend([event, by]);
        slots.resize_with(action.slots as usize, || Value::None);
        let mut reference = reference::Reference {
            forms: self.files(),
            form: main,
            form_at: self.main as u32,
            rows: Some(reference::Rows {
                program: &self.program,
                files: &mut *files,
            }),
            facts,
            zone,
            work: &mut work,
            depth: 1,
        };
        // Its only step is a `return`, which every action has as one row.
        let holds = match reference.whole_step(action.block, 0, &mut slots) {
            Some(Ok((_, value))) => Ok(value.holds()),
            Some(Err(mut failure)) => {
                // One of a step inside a function that the condition uses has the place of
                // that step.
                if failure.at.is_none() {
                    failure.at = Some(main.origin((action.block, 0)));
                }
                Err(failure)
            }
            None => Err(Failure::by_language(
                FailureCode::Refused,
                "the condition of a rule is no step that gives a value",
            )),
        };
        value::let_all_go(&mut slots);
        files.names = slots;
        self.looked(work.units(), most);
        holds
    }

    /// The name of an event as a value: that of the last look, where it is the same.
    fn name_of_event(&self, name: &str) -> Value {
        let mut last = self.event_name.borrow_mut();
        match &*last {
            Some(Value::Text(text)) if text.as_str() == name => Value::Text(text.clone()),
            _ => last.insert(Value::text(name)).clone(),
        }
    }

    /// The counts of a run that begins.
    fn counts(&self, units: Option<u64>, calls: Option<u64>, parallel: u32) -> run::Counts {
        run::Counts::new(units, calls, parallel, self.limits).bounded(self.bounded)
    }

    /// A run of an action of a rule, by its number, with the event and its name as its
    /// arguments.
    fn of_rule(&self, action: u32, rule: Option<usize>, by: Option<&str>, event: Record) -> Run {
        let counts = || self.counts(self.units, self.calls, self.parallel);
        let beside = CHECKS.then(counts);
        Run::new(
            self.held(true),
            action,
            rule,
            rules::given(by, event),
            counts(),
            beside,
        )
    }

    /// The run that a host wrote down, [`Run::written`], made again against the
    /// file as it is loaded now. It waits as it waited: [`Run::waits`] says for
    /// what, and the host answers that when the time has come, counted from when
    /// the run began to wait, or once it knows what became of the call. The run does
    /// not ask for that call again. What is wrong is told in a few words: the text has
    /// no such rule, step or name any more, a call has arguments that its action does
    /// not take any more, the place lets actions stand less deep inside one another than
    /// the run does, or what was written is not what this crate writes. A host
    /// then lets the run go, as RFC 0017 says of a run whose file is no longer the
    /// same. That the text of the file is the same is for the host to see, by a hash
    /// that it keeps with the run.
    ///
    /// # Errors
    ///
    /// Where the run is not made again, for one of these reasons.
    pub fn resume(&self, written: &Record) -> Result<Run, ResumeError> {
        self.resumed(written).map_err(|message| ResumeError {
            message,
            code: FailureCode::Refused,
        })
    }

    /// The run that a host put away with [`Run::save`], made again. It waits as it waited:
    /// [`Run::waits`] says for what, with the number that the answer goes with, and nothing
    /// is asked a second time. A wait is counted from when the run began it, so the host
    /// answers at the moment that it kept with the text. Of a call it finds out what became,
    /// and where nobody can tell, it answers with a failure that has the code `lost` and is
    /// final.
    ///
    /// The file and those that it uses have to be the same, with the names under which they
    /// were loaded.
    ///
    /// # Errors
    ///
    /// Where the files are others by now, where the place no longer takes the run, or where
    /// the text is no run that was put away.
    pub fn resume_saved(&self, saved: &str) -> Result<Run, ResumeError> {
        let (written, time) =
            saved::read(saved, same::Hash::of_all(self.files())).map_err(|why| match why {
                saved::NoRun::NotOne => ResumeError {
                    message: "this is no run that was put away".to_owned(),
                    code: FailureCode::BadInput,
                },
                saved::NoRun::OfOthers => ResumeError {
                    message: "the file, or one that it uses, is another one than when the run was put away"
                        .to_owned(),
                    code: FailureCode::Refused,
                },
            })?;
        let mut run = self.resume(&written)?;
        if let Some(time) = time {
            run.is_to_wait(time);
        }
        Ok(run)
    }

    /// The run of [`Self::resume`], or what is wrong in a few words.
    fn resumed(&self, written: &Record) -> Result<Run, String> {
        let main = self.main();
        let count = |name: &str| match written.get_str(name) {
            Some(Value::Int(count)) => {
                u64::try_from(*count).map_err(|_| format!("`{name}` is less than nothing"))
            }
            _ => Err(format!("`{name}` is no int")),
        };
        // The run of an action that the text names, or that of a rule, by where the
        // rule stands.
        let of = match written.get_str("action") {
            Some(Value::Text(name)) => {
                let named = main
                    .actions
                    .iter()
                    .position(|action| action.own_name() == Some(name.as_str()));
                let Some(action) = named else {
                    return Err(format!(
                        "the text has no action `{}` any more",
                        name.as_str()
                    ));
                };
                (action as u32, None)
            }
            _ => {
                let stands = (count("line")? as i64, count("column")? as i64);
                let rule = main
                    .rules
                    .iter()
                    .position(|rule| reference::steps::stands(main, rule.span.start) == stands);
                let Some(rule) = rule else {
                    return Err(format!(
                        "the text has no rule at line {}, column {} any more",
                        stands.0, stands.1
                    ));
                };
                (main.rules[rule].then, Some(rule))
            }
        };
        let uses = written.get_str("uses").ok_or("the run has no uses")?;
        let deepest = self.limits.depth;
        let again = || reference::steps::Machine::resumed(self.files(), of.0, uses, deepest);
        let twin = CHECKS.then(again).transpose()?;
        let before = run::Before {
            units: count("units")?,
            since: count("since")?,
            calls: count("calls")?,
            spent: count("spent")?,
        };
        if before.since > before.units {
            return Err("the run has counted more since a wait than it has counted".to_owned());
        }
        let counts = || self.counts(self.units, self.calls, self.parallel);
        Ok(Run::resumed(
            self.held(true),
            of,
            (again()?, twin),
            counts,
            before,
        ))
    }

    /// A run of a use that another run handed to its host, [`Needs::Use`]: of the
    /// same files, loaded at the same place. It gives what the use gives, and
    /// [`Run::has_stopped`] says whether it ended with `stop`. `None` where these
    /// files have no such action, which is so where they are not the same.
    pub fn start_apart(&self, of: UseApart) -> Option<Run> {
        let form = self.files().get(of.form as usize)?;
        form.actions.get(of.action as usize)?;
        // The uses inside it have the share of the place that it was handed.
        let room = of.room.clamp(1, self.parallel.max(1));
        let counts = || self.counts(self.units, self.calls, room);
        // The reference beside it would count a second time what the run has with others.
        let beside = (CHECKS && of.purse.is_none()).then(counts);
        Some(Run::of_use(self.held(true), of, counts(), beside))
    }

    /// Whether a run at this place may hand uses to its host, [`Run::apart`]: the
    /// place sets no `units` and no `calls`, which are counted in one run.
    pub fn may_hand_out(&self) -> bool {
        self.units.is_none() && self.calls.is_none()
    }

    /// A run of an action of the file by its number, for an example: it is held to
    /// the units and the calls that are given, whatever the place sets.
    fn worked_out(&self, action: u32, args: Record, units: u64, calls: u64) -> Run {
        let counts = || self.counts(Some(units), Some(calls), self.parallel);
        let beside = CHECKS.then(counts);
        // An example of a rule is held to the answers of its events, as the rule is.
        let mut rules = self.main().rules.iter();
        let rule = rules.position(|rule| rule.then == action);
        Run::new(self.held(true), action, rule, args, counts(), beside)
    }

    fn started(&self, action: &str, args: Record, rows: bool, checked: bool) -> Option<Run> {
        // An action whose name begins with `_` is the file's own, which no host
        // begins ([`Self::heads`]). The number of an action counts those too.
        let mut actions = self.main().actions.iter();
        let at = actions.position(|of| &*of.name == action && !of.head.name.starts_with('_'))?;
        let counts = || self.counts(self.units, self.calls, self.parallel);
        let beside = checked.then(counts);
        Some(Run::new(
            self.held(rows),
            at as u32,
            None,
            args,
            counts(),
            beside,
        ))
    }
}

fn read_at(name: &str, source: &str, host: &Host, files: Option<&mut dyn Files>) -> Vec<Finding> {
    let lines = span::Lines::new(source);
    let (found, _) = uses::Reader::new(host, files).file(name, source);
    found.into_iter().map(|found| found.place(&lines)).collect()
}

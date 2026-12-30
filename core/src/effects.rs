//! The uses of a file that have an effect, read from its text: what `cotl effects`
//! lists (RFC 0017, "The tool").
//!
//! Each action that the file gives is gone through, with the actions and the
//! functions of files that it uses and the `let`s that it reads: what a used action
//! does counts in the run that uses it. A rule is gone through as an action is, its
//! condition with what follows it. A use is an action of a pack in a step, or a
//! fact in a value, whose pack writes an effect for it. Nothing is computed but the
//! length of a `range` of written numbers.
//!
//! An action, a function and a `let` are each gone through once, for what stands in
//! them: the uses with an effect, and the others of the three that they use. What an
//! action does in all follows from that, from what it uses upwards, with no call
//! inside a call: a use that is reached in several ways is listed once, with the
//! times of the ways added up. So a file takes time in proportion to its text times
//! the actions that it gives, however its parts use one another, and memory in
//! proportion to its text and to the list, which has a bound.

use crate::tables::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::failure::Work;
use crate::finding::{Code, Finding, Level};
use crate::form::{At, BlockAt, Body, Callee, Else, FieldKey, Form, Node, Param, Part, Step};
use crate::functions::FUNCTIONS;
use crate::host::{Host, Mounted};
use crate::pack::{Limits, Schema, Words};
use crate::shape::{Names, Shape};
use crate::span::Position;
use crate::time::Ahead;
use crate::value::{Record, Value};

/// A use of a name that has an effect, or of an action of which it is not known.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Effect {
    /// The file in which the use stands.
    pub file: Arc<str>,
    /// Its line.
    pub line: u32,
    /// The action of the file whose run reaches the use, or the head of the rule.
    pub within: Arc<str>,
    /// The name that is used: an action or a fact of a pack.
    pub name: String,
    /// What it does, as its pack writes it: `starts`, `writes`, `reads`. `None` where the
    /// pack does not say it: nobody knows then what the use does, and a host that asks its
    /// user for permission has to say so, or to refuse the file.
    pub effect: Option<Vec<String>>,
    /// For an action of a pack whose program the host starts, the command of that
    /// program, as the file of the pack writes it. Empty for every other use.
    pub program: Vec<String>,
    /// The arguments that are written, by their names.
    pub with: Record,
    /// The names of the arguments that are computed.
    pub computed: Vec<String>,
    /// Of those, the ones of which the text says something, with what it says.
    pub(crate) shapes: Rc<[(String, Shape)]>,
    /// Whether the use stands in a `defer`.
    pub deferred: bool,
    /// The most times that the use happens in one run, where the text says it.
    pub times: Option<u64>,
    /// Where the use stands: the number of its file among those that were loaded, and
    /// the byte of the file at which it begins. The condition of a rule stands in the
    /// form more than once, and is one use by this.
    pub(crate) place: (u32, u32),
}

impl Effect {
    /// The byte of its file at which the use begins. With the file it tells one
    /// use from another, also where a file is loaded more than once, with each
    /// file that takes it in.
    #[must_use]
    pub fn at(&self) -> u32 {
        self.place.1
    }

    /// Of the arguments that are computed, those of which the text says something, with
    /// what it says: in `["git", "tag", name]` all but the last element is written.
    pub fn shapes(&self) -> &[(String, Shape)] {
        &self.shapes
    }

    /// All that a list says of it but where it stands, under the names of the fields of
    /// `cotl effects --json` and in their order. What is not said of it is left out.
    #[must_use]
    pub(crate) fn as_value(&self) -> Record {
        let texts = |all: &[String]| {
            let all = all.iter().map(|text| Value::text(text.as_str()));
            Value::list(all.collect())
        };
        let mut of = Record::default();
        of.set("name".into(), Value::text(self.name.as_str()));
        let effect = self.effect.as_deref().map_or(Value::None, texts);
        of.set("effect".into(), effect);
        if !self.program.is_empty() {
            of.set("program".into(), texts(&self.program));
        }
        of.set("with".into(), Value::Record(self.with.clone()));
        of.set("computed".into(), texts(&self.computed));
        if !self.shapes.is_empty() {
            let mut shape = Record::default();
            for (name, of) in self.shapes.iter() {
                shape.set(name.as_str().into(), of.as_value());
            }
            of.set("shape".into(), Value::Record(shape));
        }
        if self.deferred {
            of.set("deferred".into(), Value::bool(true));
        }
        // No count passes what a whole number holds: see `counted`.
        if let Some(times) = self.times.and_then(|times| i64::try_from(times).ok()) {
            of.set("times".into(), Value::Int(times));
        }
        of
    }
}

/// An action, a function or a `let` of a file or of a file that it uses, with what
/// stands in it and not in what it uses: what [`crate::Loaded::pieces`] lists.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Piece {
    /// The name, where it is an action.
    pub action: Option<String>,
    /// Whether it is an action that the file gives: one of the file itself whose
    /// name begins with no `_`.
    pub given: bool,
    /// The uses that stand in it, in the order of its text: each action of a pack,
    /// whether its pack writes an effect for it or not, and each fact with an
    /// effect. `within` is empty, and `times` is of one use of this piece.
    pub uses: Vec<Effect>,
    /// The others that it uses, by their places in the list, each once.
    pub pieces: Vec<u32>,
}

/// Something of a file that is gone into: an action, a function or a `let`, by the
/// number of its file and its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Unit {
    Action(u32, u32),
    Function(u32, u32),
    Let(u32, u32),
}

impl Unit {
    /// The number of its file.
    pub(crate) const fn file(self) -> u32 {
        match self {
            Self::Action(file, _) | Self::Function(file, _) | Self::Let(file, _) => file,
        }
    }

    /// Its parameters.
    pub(crate) fn params(self, forms: &[Form]) -> &[Param] {
        match self {
            Self::Action(form, at) => &forms[form as usize].actions[at as usize].params,
            Self::Function(form, at) => &forms[form as usize].functions[at as usize].params,
            Self::Let(..) => &[],
        }
    }
}

/// A use with an effect as one of the three reaches it: which use, by its number
/// among those that were found, how often in one use of that one, and whether in a
/// `defer`.
#[derive(Clone, Copy, Debug)]
struct Entry {
    at: u32,
    times: Option<u64>,
    deferred: bool,
}

/// What stands in one of the three, in the order of its text.
#[derive(Clone, Copy, Debug)]
enum Item {
    /// A use with an effect.
    Use(Entry),
    /// A use of another of the three, with where it stands.
    Unit(Unit, Around),
}

/// Where a use stands: how often it may happen, and whether in a `defer`.
#[derive(Clone, Copy, Debug)]
struct Around {
    times: Option<u64>,
    deferred: bool,
}

impl Around {
    fn times(self, more: Option<u64>) -> Self {
        Self {
            times: counted(self.times.zip(more).and_then(|(a, b)| a.checked_mul(b))),
            ..self
        }
    }
}

/// Whether a use of an action stands in a list, by what it does: also where that is not
/// known.
pub(crate) fn is_listed(does: &Option<Vec<String>>) -> bool {
    does.as_ref().is_none_or(|words| !words.is_empty())
}

/// The walk through one action, function or `let`.
struct Walk<'a, 'f> {
    forms: &'a [Form],
    host: &'a Host,
    names: &'a Names<'f>,
    /// Every use with an effect that was found, in any of them.
    found: &'a mut Vec<Effect>,
    /// Whether a use of an action that has no effect is found as well.
    every: bool,
    /// What stands in this one.
    items: Vec<Item>,
}

/// The value of a node that is written whole: a constant, a number or a duration
/// with `-` before it, or a list or a record of such values.
pub(crate) fn written(form: &Form, at: At) -> Option<Value> {
    match &form.nodes[at as usize] {
        Node::Constant(value) => Some(value.clone()),
        // No text writes a number below zero in another way.
        Node::Negative(inside) => match &form.nodes[*inside as usize] {
            Node::Constant(value) => crate::ops::negative(value).ok(),
            _ => None,
        },
        Node::List(items) => {
            let items: Option<Vec<Value>> = items.iter().map(|&at| written(form, at)).collect();
            items.map(Value::list)
        }
        Node::Record(fields) => {
            let mut record = Record::default();
            for (key, at) in fields {
                let FieldKey::Name(name) = key else {
                    return None;
                };
                record.set(name.clone(), written(form, *at)?);
            }
            Some(Value::Record(record))
        }
        _ => None,
    }
}

/// The most elements that a loop takes, where the text says it: the least of a
/// written `take`, the length of a written list and that of a `range` of written
/// numbers.
fn most(form: &Form, list: At, take: Option<At>) -> Option<u64> {
    let taken = take.and_then(|at| match written(form, at) {
        Some(Value::Int(count)) => u64::try_from(count).ok(),
        _ => None,
    });
    let length = match &form.nodes[list as usize] {
        Node::Call {
            function,
            args,
            by: None,
        } if FUNCTIONS[*function as usize].name == "range" => {
            let args: Option<Vec<Value>> = args.iter().map(|&at| written(form, at)).collect();
            let mut work = Work::new(Some(10_000_000), Limits::default());
            let range = &FUNCTIONS[*function as usize];
            match args.map(|args| range.call(&args, None, &Ahead(0), &mut work)) {
                Some(Ok(Value::List(list))) => Some(list.len() as u64),
                _ => None,
            }
        }
        _ => match written(form, list) {
            Some(Value::List(list)) => Some(list.len() as u64),
            _ => None,
        },
    };
    match (taken, length) {
        (Some(taken), Some(length)) => Some(taken.min(length)),
        (taken, length) => taken.or(length),
    }
}

/// Notes what the text says of an argument that is computed, where it says something.
fn shape(names: &Names<'_>, form: u32, at: At, argument: &str, into: &mut Shapes) {
    let shape = names.shape(form, at);
    if !shape.is_computed() {
        into.push((argument.to_owned(), shape));
    }
}

/// What the text says of the arguments that are computed.
type Shapes = Vec<(String, Shape)>;

/// The arguments of a use of a fact: those that are written, the names of the others,
/// and what the text says of these. They stand in the order of the parameters.
fn given_to_fact(
    names: &Names<'_>,
    form: &Form,
    form_at: u32,
    params: Option<&Vec<(Words, Schema)>>,
    args: &[At],
) -> (Record, Vec<String>, Shapes) {
    let mut with = Record::default();
    let mut computed = Vec::new();
    let mut shapes = Vec::new();
    for (number, at) in args.iter().enumerate() {
        if form.leaves_out(*at) {
            continue;
        }
        let name = params
            .and_then(|params| params.get(number))
            .map_or_else(|| (number + 1).to_string(), |(name, _)| name.to_string());
        match written(form, *at) {
            Some(value) => with.set(name.as_str().into(), value),
            None => {
                shape(names, form_at, *at, &name, &mut shapes);
                computed.push(name);
            }
        }
    }
    (with, computed, shapes)
}

/// A use of a fact as a file writes it, with `…` for each part that is computed.
pub(crate) fn fact_as_written(
    forms: &[Form],
    host: &Host,
    names: &Names<'_>,
    form_at: u32,
    fact: u32,
    args: &[At],
) -> String {
    let form = &forms[form_at as usize];
    let name = &*form.facts[fact as usize];
    let params = match host.fact(name) {
        Mounted::Here(of) => of.params.as_ref().map(|params| &params.properties),
        _ => None,
    };
    let (with, computed, shapes) = given_to_fact(names, form, form_at, params, args);
    host.use_with(name, &with, &computed, &shapes)
}

impl Walk<'_, '_> {
    fn line(form: &Form, at: At) -> u32 {
        let start = form.spans[at as usize].start;
        form.line_starts.partition_point(|&begins| begins <= start) as u32
    }

    /// A use with an effect stands here.
    fn add(&mut self, effect: Effect) {
        let entry = Entry {
            at: self.found.len() as u32,
            times: effect.times,
            deferred: effect.deferred,
        };
        self.found.push(effect);
        self.items.push(Item::Use(entry));
    }

    /// Another of the three is used here: it is noted, and not gone into.
    fn enter(&mut self, unit: Unit, around: Around) {
        self.items.push(Item::Unit(unit, around));
    }

    /// Goes through what stands in one of the three, used once.
    fn unit(&mut self, unit: Unit) {
        let once = Around {
            times: Some(1),
            deferred: false,
        };
        // The value after the `=` of a parameter is worked out by a use that leaves its
        // argument out, and whoever begins an action may do so.
        let params = unit.params(self.forms).iter();
        for default in params.filter_map(|param| param.default.as_ref()) {
            self.value(unit.file(), default.value, once);
        }
        match unit {
            Unit::Action(form, at) => {
                let block = self.forms[form as usize].actions[at as usize].block;
                self.block(form, block, once);
            }
            Unit::Function(form, at) => match self.forms[form as usize].functions[at as usize].body
            {
                Body::Value(value) => self.value(form, value, once),
                Body::Steps(block) => self.block(form, block, once),
            },
            Unit::Let(form, at) => {
                let value = self.forms[form as usize].lets[at as usize].1.value;
                self.value(form, value, once);
            }
        }
    }

    fn otherwise(&mut self, form: u32, otherwise: Option<Else>, around: Around) {
        if let Some(Else::Steps { block, .. }) = otherwise {
            self.block(form, block, around);
        }
    }

    fn block(&mut self, form_at: u32, block_at: BlockAt, around: Around) {
        let form = &self.forms[form_at as usize];
        let unknown = Around {
            times: None,
            ..around
        };
        for (number, step) in form.blocks[block_at as usize].steps.iter().enumerate() {
            let line = form.origin((block_at, number as u32)).line;
            let start = form.blocks[block_at as usize].spans[number].start;
            match step {
                Step::Call(call) => {
                    // The `for` of a call counts as a `for` around its use, and each
                    // use may be tried once more than its `retry` says.
                    let mut each = around;
                    if let Some(of) = &call.each {
                        self.value(form_at, of.list, around);
                        each = around.times(most(form, of.list, of.take));
                        for at in [of.filter, of.take, of.most].into_iter().flatten() {
                            self.value(form_at, at, each);
                        }
                    }
                    let tries = match call.retry.as_ref().map(|retry| retry.times) {
                        None => Some(1),
                        Some(crate::form::Tries::Written(times)) => Some(u64::from(times) + 1),
                        // How often is known when the file runs, and not from its text.
                        Some(crate::form::Tries::Value(times)) => {
                            self.value(form_at, times, each);
                            None
                        }
                    };
                    let tried = each.times(tries);
                    if let Some(wait) = call.retry.as_ref().and_then(|retry| retry.wait) {
                        self.value(form_at, wait, tried);
                    }
                    match &call.action {
                        Callee::OfPack { action, args, .. } => {
                            for (_, at) in args {
                                self.value(form_at, *at, each);
                            }
                            let name = &*form.pack_actions[*action as usize].name;
                            // An action that the host does not have is not listed,
                            // and neither is one that does nothing outside the file
                            // where only the others are asked for. What stands in the
                            // `else` of the step is gone through all the same.
                            let listed = match self.host.action(name) {
                                Mounted::Here(of) => {
                                    Some(of.does(args.iter().map(|(name, _)| name.as_str())))
                                }
                                _ => None,
                            };
                            let listed = listed.filter(|does| self.every || is_listed(does));
                            if let Some(effect) = listed {
                                let mut with = Record::default();
                                let mut computed = Vec::new();
                                let mut shapes = Vec::new();
                                for (argument, at) in args {
                                    match written(form, *at) {
                                        Some(value) => with.set(argument.clone(), value),
                                        None => {
                                            let name = argument.as_str().to_owned();
                                            shape(self.names, form_at, *at, &name, &mut shapes);
                                            computed.push(name);
                                        }
                                    }
                                }
                                let program = self.host.pack_of_program(name);
                                self.add(Effect {
                                    file: form.name.clone(),
                                    line,
                                    within: "".into(),
                                    name: name.to_owned(),
                                    effect,
                                    program: program.map_or(Vec::new(), |of| of.program.clone()),
                                    with,
                                    computed,
                                    shapes: shapes.into(),
                                    deferred: tried.deferred,
                                    times: tried.times,
                                    place: (form_at, start),
                                });
                            }
                        }
                        Callee::OfFile {
                            form: of,
                            action,
                            args,
                        } => {
                            for at in args.iter().flatten() {
                                self.value(form_at, *at, each);
                            }
                            self.enter(Unit::Action(*of, *action), tried);
                        }
                    }
                    self.otherwise(form_at, call.otherwise, tried);
                }
                Step::Let { value, .. } => self.value(form_at, *value, around),
                Step::Set { places, value, .. } | Step::Keep { places, value, .. } => {
                    for at in places {
                        self.value(form_at, *at, around);
                    }
                    self.value(form_at, *value, around);
                }
                Step::If { arms, otherwise } => {
                    for (test, block) in arms {
                        self.value(form_at, *test, around);
                        self.block(form_at, *block, around);
                    }
                    if let Some(block) = otherwise {
                        self.block(form_at, *block, around);
                    }
                }
                Step::For {
                    list,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    self.value(form_at, *list, around);
                    let each = around.times(most(form, *list, *take));
                    for at in [*filter, *take].into_iter().flatten() {
                        self.value(form_at, at, each);
                    }
                    self.block(form_at, *block, each);
                }
                Step::ForStream {
                    fact,
                    args,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    self.fact(form_at, *fact, args, (line, start), around);
                    // How many elements a stream gives, no text says.
                    for at in [*filter, *take].into_iter().flatten() {
                        self.value(form_at, at, unknown);
                    }
                    self.block(form_at, *block, unknown);
                }
                Step::While { test, block } => {
                    self.value(form_at, *test, unknown);
                    self.block(form_at, *block, unknown);
                }
                Step::Wait(value)
                | Step::Every(value)
                | Step::Return(value)
                | Step::Fail(value) => {
                    self.value(form_at, *value, around);
                }
                Step::WaitUntil {
                    test,
                    limit,
                    otherwise,
                } => {
                    // The value is worked out again each time a fact changes.
                    self.value(form_at, *test, unknown);
                    self.value(form_at, *limit, around);
                    self.otherwise(form_at, *otherwise, around);
                }
                Step::Defer(block) => {
                    let deferred = Around {
                        deferred: true,
                        ..around
                    };
                    self.block(form_at, *block, deferred);
                }
                Step::Stop | Step::Break | Step::Continue | Step::Unbuilt(_) => {}
            }
        }
    }

    /// A fact that is read, with its arguments, on a line and from a byte of its file.
    fn fact(
        &mut self,
        form_at: u32,
        fact: u32,
        args: &[At],
        (line, start): (u32, u32),
        around: Around,
    ) {
        let form = &self.forms[form_at as usize];
        for at in args {
            self.value(form_at, *at, around);
        }
        let name = &*form.facts[fact as usize];
        let Mounted::Here(of) = self.host.fact(name) else {
            return;
        };
        // The arguments of a fact stand in the order of its parameters, and one that
        // the use leaves out has its place among them.
        let names = of.params.as_ref().map(|params| &params.properties);
        let given = names.into_iter().flatten().zip(args);
        let given = given.filter(|(_, at)| !form.leaves_out(**at));
        let given = given.map(|((name, _), _)| &**name);
        let effect = of.effect.of_use(of.params.as_ref(), given);
        if effect.is_empty() {
            return;
        }
        let (with, computed, shapes) = given_to_fact(self.names, form, form_at, names, args);
        self.add(Effect {
            file: form.name.clone(),
            line,
            within: "".into(),
            name: name.to_owned(),
            effect: Some(effect),
            program: Vec::new(),
            with,
            computed,
            shapes: shapes.into(),
            deferred: around.deferred,
            times: around.times,
            place: (form_at, start),
        });
    }

    /// Goes through a value and all that stands in it, in the order in which it is
    /// computed. `a + b + c`, `a ?? b ?? c`, a value with an `else if` and one with a
    /// `let` go on for as long as a file is, so what is still to come is written down.
    fn value(&mut self, form_at: u32, at: At, around: Around) {
        let form = &self.forms[form_at as usize];
        let mut next = vec![(at, around)];
        while let Some((at, around)) = next.pop() {
            let unknown = Around {
                times: None,
                ..around
            };
            // What comes first is to be taken first.
            let mut then = |nodes: &[At], around: Around| {
                next.extend(nodes.iter().rev().map(|node| (*node, around)));
            };
            match &form.nodes[at as usize] {
                Node::Constant(_) | Node::Slot(_) | Node::Unbuilt(_) => {}
                Node::FileLet { form: of, number } => self.enter(Unit::Let(*of, *number), around),
                // The value of a `keep` names nothing but functions of the language.
                Node::Kept { .. } => {}
                Node::Fact { fact, args } => {
                    let stands = (Self::line(form, at), form.spans[at as usize].start);
                    self.fact(form_at, *fact, args, stands, around);
                }
                Node::Index { base: a, key: b }
                | Node::Default {
                    first: a,
                    second: b,
                    ..
                }
                | Node::And {
                    first: a,
                    second: b,
                }
                | Node::Or {
                    first: a,
                    second: b,
                }
                | Node::Equal {
                    left: a, right: b, ..
                }
                | Node::Order {
                    left: a, right: b, ..
                }
                | Node::In {
                    left: a, right: b, ..
                }
                | Node::Starts {
                    left: a, right: b, ..
                }
                | Node::StarsOf { left: a, right: b }
                | Node::Arithmetic {
                    left: a, right: b, ..
                } => then(&[*a, *b], around),
                Node::Not { value, .. } | Node::Negative(value) => then(&[*value], around),
                Node::Stars { left, .. } | Node::Matches { left, .. } => then(&[*left], around),
                Node::If {
                    test,
                    then: one,
                    otherwise,
                } => then(&[*test, *one, *otherwise], around),
                Node::List(items) => then(items, around),
                Node::Record(fields) => {
                    let nodes = fields.iter().flat_map(|(key, value)| match key {
                        FieldKey::Computed(key) => [Some(*key), Some(*value)],
                        FieldKey::Name(_) => [None, Some(*value)],
                    });
                    then(&nodes.flatten().collect::<Vec<_>>(), around);
                }
                Node::TextWith(parts) => {
                    let nodes = parts.iter().filter_map(|part| match part {
                        Part::Value(value) => Some(*value),
                        Part::Text(_) => None,
                    });
                    then(&nodes.collect::<Vec<_>>(), around);
                }
                // What is computed for each element of a list.
                Node::Search { list, filter, .. } => {
                    let each = around.times(most(form, *list, None));
                    then(filter.as_slice(), each);
                    then(&[*list], around);
                }
                Node::Build {
                    key,
                    value,
                    list,
                    filter,
                    take,
                    ..
                } => {
                    let each = around.times(most(form, *list, *take));
                    let nodes = [*key, Some(*value), *filter, *take].into_iter();
                    then(&nodes.flatten().collect::<Vec<_>>(), each);
                    then(&[*list], around);
                }
                Node::Let {
                    value, then: then_, ..
                } => then(&[*value, *then_], around),
                Node::Call { args, by, .. } => {
                    // A function that is given is used as often as the function that
                    // takes it says, which no text does.
                    then(by.as_ref().map(|by| by.value).as_slice(), unknown);
                    then(args, around);
                }
                Node::Read { value, .. } => then(&[*value], around),
                // Its arguments stand in brackets, and brackets have an end.
                Node::CallFile {
                    form: of,
                    function,
                    args,
                } => {
                    for arg in args.iter().flatten() {
                        self.value(form_at, *arg, around);
                    }
                    self.enter(Unit::Function(*of, *function), around);
                }
                Node::Pattern {
                    text,
                    new,
                    exactly,
                    each,
                    ..
                } => {
                    then(each.as_ref().map(|each| each.value).as_slice(), unknown);
                    then(exactly.as_slice(), around);
                    then(new.as_slice(), around);
                    then(&[*text], around);
                }
            }
        }
    }
}

/// The groups of those that reach one another, each group after every group that it
/// uses: one alone where it reaches no other that reaches it. They are found with a
/// list of what is open, and no call inside a call, since a file may have thousands
/// that use one another in a row.
fn groups(roots: &[Unit], items: &HashMap<Unit, Vec<Item>>) -> Vec<Vec<Unit>> {
    let used = |unit: &Unit| {
        items[unit].iter().filter_map(|item| match item {
            Item::Unit(used, _) => Some(*used),
            Item::Use(_) => None,
        })
    };
    // The number at which each was first reached, and the least such number that it
    // reaches among those that are still open.
    let mut first: HashMap<Unit, usize> = HashMap::default();
    let mut least: HashMap<Unit, usize> = HashMap::default();
    let mut open: Vec<Unit> = Vec::new();
    let mut is_open: HashSet<Unit> = HashSet::default();
    let mut found = Vec::new();
    for root in roots {
        if first.contains_key(root) {
            continue;
        }
        // Each that is gone through, with those that it uses and how far it has come.
        let mut going: Vec<(Unit, Vec<Unit>, usize)> = Vec::new();
        let begin = |unit: Unit,
                     going: &mut Vec<(Unit, Vec<Unit>, usize)>,
                     first: &mut HashMap<Unit, usize>,
                     least: &mut HashMap<Unit, usize>,
                     open: &mut Vec<Unit>,
                     is_open: &mut HashSet<Unit>| {
            let number = first.len();
            first.insert(unit, number);
            least.insert(unit, number);
            open.push(unit);
            is_open.insert(unit);
            going.push((unit, used(&unit).collect(), 0));
        };
        begin(
            *root,
            &mut going,
            &mut first,
            &mut least,
            &mut open,
            &mut is_open,
        );
        while let Some((unit, uses, at)) = going.last_mut() {
            let unit = *unit;
            if let Some(&next) = uses.get(*at) {
                *at += 1;
                if !first.contains_key(&next) {
                    begin(
                        next,
                        &mut going,
                        &mut first,
                        &mut least,
                        &mut open,
                        &mut is_open,
                    );
                } else if is_open.contains(&next) {
                    let reached = first[&next].min(least[&unit]);
                    least.insert(unit, reached);
                }
                continue;
            }
            going.pop();
            if let Some((above, _, _)) = going.last() {
                let reached = least[&unit].min(least[above]);
                least.insert(*above, reached);
            }
            if least[&unit] == first[&unit] {
                let mut group = Vec::new();
                while let Some(member) = open.pop() {
                    is_open.remove(&member);
                    group.push(member);
                    if member == unit {
                        break;
                    }
                }
                group.sort();
                found.push(group);
            }
        }
    }
    found
}

/// An action that the file gives, or a rule of it: what is listed under one name.
#[derive(Debug)]
pub(crate) struct Root<'f> {
    /// The action, or the condition of the rule and what follows it.
    pub(crate) units: Vec<Unit>,
    /// The rule, where it is one: what sets it off is no argument.
    pub(crate) is_rule: bool,
    /// The name of the action, or the head of the rule on one line.
    pub(crate) name: &'f str,
    /// The byte at which it stands.
    pub(crate) start: u32,
}

/// Those that reach one another, or one that reaches no other that reaches it.
#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) units: Vec<Unit>,
    /// Whether it is one alone, which does not reach itself.
    pub(crate) is_alone: bool,
}

/// What the actions and the rules of a file reach.
pub(crate) struct Reach<'f> {
    pub(crate) roots: Vec<Root<'f>>,
    /// What they reach, each group after every group that it uses.
    pub(crate) groups: Vec<Group>,
    /// What stands in each of those.
    items: HashMap<Unit, Vec<Item>>,
    /// Every use with an effect that stands in any of them.
    found: Vec<Effect>,
}

/// Goes through what the last of the files gives and through all that it reaches, each
/// once.
pub(crate) fn reach<'f>(forms: &'f [Form], host: &Host, names: &Names<'f>) -> Reach<'f> {
    let own = forms.len() as u32 - 1;
    let form = &forms[own as usize];
    let given = form.actions.iter().enumerate();
    let mut roots: Vec<Root<'_>> = given
        .filter(|(_, action)| !action.name.starts_with('_'))
        .map(|(at, action)| Root {
            units: vec![Unit::Action(own, at as u32)],
            is_rule: false,
            name: &action.name,
            start: action.span.start,
        })
        .collect();
    // A rule is listed under its head: what its condition reads, with what follows
    // it.
    for rule in &form.rules {
        let when = rule.when.map(|when| Unit::Action(own, when));
        let then = Unit::Action(own, rule.then);
        roots.push(Root {
            units: when.into_iter().chain([then]).collect(),
            is_rule: true,
            name: &rule.said,
            start: rule.span.start,
        });
    }
    let units = roots.iter().flat_map(|root| root.units.iter().copied());
    let units: Vec<Unit> = units.collect();
    // What stands in each of those that the actions reach, gone through once.
    let mut found: Vec<Effect> = Vec::new();
    let mut items: HashMap<Unit, Vec<Item>> = HashMap::default();
    let mut next: Vec<Unit> = units.clone();
    while let Some(unit) = next.pop() {
        if items.contains_key(&unit) {
            continue;
        }
        let mut walk = Walk {
            forms,
            host,
            names,
            found: &mut found,
            every: false,
            items: Vec::new(),
        };
        walk.unit(unit);
        for item in &walk.items {
            if let Item::Unit(used, _) = item
                && !items.contains_key(used)
            {
                next.push(*used);
            }
        }
        items.insert(unit, walk.items);
    }
    let groups = groups(&units, &items).into_iter().map(|units| {
        let is_itself = |item: &Item| matches!(item, Item::Unit(used, _) if *used == units[0]);
        Group {
            is_alone: units.len() == 1 && !items[&units[0]].iter().any(is_itself),
            units,
        }
    });
    Reach {
        roots,
        groups: groups.collect(),
        items,
        found,
    }
}

/// The most uses that the list of one file has. A use counts once for each action and
/// each rule that it is listed under.
pub(crate) const LISTED: usize = 65_536;

/// The most bytes that the list of one file has as a tool writes it.
pub const LIST_WRITTEN: usize = 64 << 20;

/// Where an action or a rule begins, for what is said of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Head {
    is_rule: bool,
    /// The byte, and how many follow: the name of the action, or the `on` of the rule.
    bytes: (u32, u32),
    pub(crate) start: Position,
}

impl Head {
    pub(crate) fn new(form: &Form, root: &Root<'_>) -> Self {
        let begins = &form.line_starts;
        let line = begins.partition_point(|&begins| begins <= root.start);
        Self {
            is_rule: root.is_rule,
            bytes: (
                root.start,
                if root.is_rule {
                    2
                } else {
                    root.name.len() as u32
                },
            ),
            // Before either of the two a line has nothing but ASCII.
            start: Position {
                line: line as u32,
                column: root.start - begins[line - 1] + 1,
            },
        }
    }

    /// What a file has in the place of a list that would pass this bound with what
    /// begins here.
    pub(crate) fn passes(self, bound: &str) -> Box<Finding> {
        let what = if self.is_rule { "rule" } else { "action" };
        let (at, long) = self.bytes;
        Box::new(Finding {
            start: self.start,
            end: Position {
                column: self.start.column + long,
                ..self.start
            },
            bytes: (at, at + long),
            level: Level::Error,
            code: Code::Limit,
            message: format!(
                "the list of what this file may use passes {bound} with this {what}, so the \
                 file has no list"
            ),
            hint: Some(
                "a part of a list would hide the rest; an action whose name begins with `_` is \
                 listed only where another reaches it"
                    .to_owned(),
            ),
            nearest: Vec::new(),
            fix: None,
            about: None,
        })
    }
}

/// Times that are known, of which there are more: none are where one is not known.
fn more(times: Option<u64>, others: Option<u64>) -> Option<u64> {
    counted(times.zip(others).and_then(|(a, b)| a.checked_add(b)))
}

/// A count of times that a whole number holds. A greater one is not known, as that of a
/// loop without a bound: a list says no count, and never one that is too small.
fn counted(times: Option<u64>) -> Option<u64> {
    times.filter(|times| i64::try_from(*times).is_ok())
}

/// What stands in a group, in the order of its text.
#[derive(Clone, Copy, Debug)]
enum Held {
    /// A use with an effect.
    Use(Entry),
    /// A use of another group, by its number.
    Group(u32, Around),
}

/// The most uses of a group that are put together for all that use it. One root after
/// another may come to the same thousands of groups, and so finds the uses of those that
/// have few at the first. Whoever reaches a group with more has as many in its list,
/// which has a bound, so there are not many of them.
const FEW: usize = 32;

/// The uses that a group reaches, each once and with its times, where they are few and
/// those of each group that it uses are put together.
fn few(held: &[Held], number: u32, all: &[Vec<Held>], most: usize) -> Option<Vec<Held>> {
    let mut few: Vec<Entry> = Vec::new();
    let add = |few: &mut Vec<Entry>, entry: Entry| {
        let same = |known: &&mut Entry| (known.at, known.deferred) == (entry.at, entry.deferred);
        match few.iter_mut().find(same) {
            Some(known) => known.times = more(known.times, entry.times),
            None => few.push(entry),
        }
        few.len() <= most
    };
    for held in held {
        let (of, around) = match *held {
            Held::Use(entry) if add(&mut few, entry) => continue,
            Held::Use(_) => return None,
            // The same again, in a `defer`.
            Held::Group(used, around) if used == number => {
                (few.iter().copied().map(Held::Use).collect(), around)
            }
            Held::Group(used, _) if all[used as usize].len() > most => return None,
            Held::Group(used, around) => (all[used as usize].clone(), around),
        };
        for held in of {
            let Held::Use(entry) = held else {
                return None;
            };
            let entry = Entry {
                at: entry.at,
                times: around.times(entry.times).times,
                deferred: entry.deferred || around.deferred,
            };
            if !add(&mut few, entry) {
                return None;
            }
        }
    }
    Some(few.into_iter().map(Held::Use).collect())
}

/// What stands in each group, and the number of the group of each unit. A group that
/// reaches no use with an effect is left out of those that use it. `most` is how many
/// uses are [`few`].
fn held(reach: &Reach<'_>, most: usize) -> (HashMap<Unit, u32>, Vec<Vec<Held>>) {
    let mut numbers: HashMap<Unit, u32> = HashMap::default();
    let mut all: Vec<Vec<Held>> = Vec::with_capacity(reach.groups.len());
    for (group, number) in reach.groups.iter().zip(0..) {
        numbers.extend(group.units.iter().map(|unit| (*unit, number)));
        // Inside what reaches itself no number of times is known.
        let known = |times: Option<u64>| times.filter(|_| group.is_alone);
        let mut held = Vec::new();
        let mut once: HashMap<(u32, bool), usize> = HashMap::default();
        // Whether one of a group that reaches itself uses another of it in a `defer`.
        let mut put_off = false;
        for item in group.units.iter().flat_map(|unit| &reach.items[unit]) {
            match *item {
                Item::Use(entry) => held.push(Held::Use(Entry {
                    times: known(entry.times),
                    ..entry
                })),
                Item::Unit(used, around) => {
                    let used = numbers[&used];
                    if used != number && all[used as usize].is_empty() {
                        continue;
                    }
                    let times = known(around.times);
                    if used == number {
                        put_off |= around.deferred;
                    } else if let Some(&at) = once.get(&(used, around.deferred)) {
                        if let Held::Group(_, before) = &mut held[at] {
                            before.times = more(before.times, times);
                        }
                    } else {
                        once.insert((used, around.deferred), held.len());
                        held.push(Held::Group(used, Around { times, ..around }));
                    }
                }
            }
        }
        // What such a group reaches may be reached through that `defer` as well.
        if put_off && !held.is_empty() {
            let again = Around {
                times: None,
                deferred: true,
            };
            held.push(Held::Group(number, again));
        }
        let few = few(&held, number, &all, most);
        all.push(few.unwrap_or(held));
    }
    (numbers, all)
}

/// What a walk from one root after another notes. Each note says of which root it is,
/// by the number of the root from 1 on, so none is taken back before the next.
struct Gathered<'h> {
    held: &'h [Vec<Held>],
    /// For each use that was found the number of its place in the text.
    places: Vec<u32>,
    /// For each group, outside a `defer` and in one, the last root that came to it, and
    /// how often one run of that root does.
    come: Vec<[(u32, Option<u64>); 2]>,
    /// For each place, outside a `defer` and in one, the last root that has it in its
    /// list, and where in the list.
    listed: Vec<[(u32, u32); 2]>,
}

impl Gathered<'_> {
    /// The uses that a root reaches, each once and with its times, in the order in which
    /// the text comes to them. `None` where they are more than `most`.
    fn of(&mut self, root: u32, groups: &[u32], most: usize) -> Option<Vec<Entry>> {
        let mut once: Vec<Entry> = Vec::new();
        // The groups that were come to, each behind all that it reaches, and those that
        // are gone through, with how far. A file may have thousands in a row.
        let mut done: Vec<(u32, bool)> = Vec::new();
        let mut open: Vec<(u32, bool, usize)> = Vec::new();
        for &group in groups {
            let mut next = Some((group, false));
            loop {
                if let Some((group, deferred)) = next.take() {
                    let come = &mut self.come[group as usize][usize::from(deferred)];
                    if come.0 != root {
                        *come = (root, Some(0));
                        open.push((group, deferred, 0));
                    }
                }
                let Some((group, deferred, at)) = open.last_mut() else {
                    break;
                };
                let Some(held) = self.held[*group as usize].get(*at) else {
                    done.push((*group, *deferred));
                    open.pop();
                    continue;
                };
                *at += 1;
                match *held {
                    Held::Group(used, around) => next = Some((used, *deferred || around.deferred)),
                    Held::Use(entry) => {
                        let deferred = *deferred || entry.deferred;
                        let place = self.places[entry.at as usize] as usize;
                        let listed = &mut self.listed[place][usize::from(deferred)];
                        if listed.0 != root {
                            if once.len() == most {
                                return None;
                            }
                            *listed = (root, once.len() as u32);
                            once.push(Entry {
                                at: entry.at,
                                times: Some(0),
                                deferred,
                            });
                        }
                    }
                }
            }
        }
        // The times go from each group to those that it uses, once all that use it have
        // given it theirs.
        for &group in groups {
            let times = &mut self.come[group as usize][0].1;
            *times = more(*times, Some(1));
        }
        for (group, deferred) in done.into_iter().rev() {
            let come = Around {
                times: self.come[group as usize][usize::from(deferred)].1,
                deferred,
            };
            for held in &self.held[group as usize] {
                let (times, one) = match *held {
                    Held::Use(entry) => {
                        let place = self.places[entry.at as usize] as usize;
                        let at = self.listed[place][usize::from(deferred || entry.deferred)].1;
                        (&mut once[at as usize].times, entry.times)
                    }
                    Held::Group(used, around) => {
                        let deferred = usize::from(deferred || around.deferred);
                        (&mut self.come[used as usize][deferred].1, around.times)
                    }
                };
                *times = more(*times, come.times(one).times);
            }
        }
        Some(once)
    }
}

/// The uses with an effect of each action that the last of the files gives and of
/// each of its rules, in the order of the text of each. Where they are more than
/// [`LISTED`], what the file has in the place of a list.
///
/// Each root is gone through by itself, and the times are given from what uses to what
/// is used. So what is held on the way is as long as the text: a list of its uses for
/// each that is reached would be the text times its uses, also where the file gives one
/// action alone.
pub(crate) fn of(form: &Form, reach: &Reach<'_>) -> Result<Vec<Vec<Effect>>, Box<Finding>> {
    gathered(form, reach, FEW)
}

/// The same, with how many uses of a group are put together for all that use it: the
/// list is the same with any number.
fn gathered(form: &Form, reach: &Reach<'_>, few: usize) -> Result<Vec<Vec<Effect>>, Box<Finding>> {
    let (numbers, held) = held(reach, few);
    // A use is one by where it stands in the text. The condition of a rule stands in
    // the form for the event, and again for `held` and for `every`, and what a rule
    // uses in its condition and in what follows is reached from both: each is listed
    // once, with the times added up.
    let mut known: HashMap<(u32, u32), u32> = HashMap::default();
    let places = reach.found.iter().map(|effect| {
        let next = known.len() as u32;
        *known.entry(effect.place).or_insert(next)
    });
    let places: Vec<u32> = places.collect();
    let mut gathered = Gathered {
        come: vec![[(0, None); 2]; held.len()],
        listed: vec![[(0, 0); 2]; known.len()],
        held: &held,
        places,
    };
    let mut left = LISTED;
    let mut all = Vec::with_capacity(reach.roots.len());
    for (at, root) in reach.roots.iter().enumerate() {
        let groups: Vec<u32> = root.units.iter().map(|unit| numbers[unit]).collect();
        let once = gathered.of(at as u32 + 1, &groups, left);
        let once = once.ok_or_else(|| Head::new(form, root).passes("65,536 uses"))?;
        left -= once.len();
        let within: Arc<str> = root.name.into();
        let once = once.into_iter().map(|entry| Effect {
            within: within.clone(),
            times: entry.times,
            deferred: entry.deferred,
            ..reach.found[entry.at as usize].clone()
        });
        all.push(once.collect());
    }
    Ok(all)
}

/// The actions that the last of the files gives, and after them every action,
/// function and `let` that they reach, each once and with what stands in it alone.
/// The list is as long as the text: what an action does in all is not put together
/// here, which takes the text times its uses. What a rule does is not among them.
pub(crate) fn pieces(forms: &[Form], host: &Host) -> Vec<Piece> {
    let own = forms.len() as u32 - 1;
    let form = &forms[own as usize];
    let mut units: Vec<Unit> = Vec::new();
    let mut numbers: HashMap<Unit, u32> = HashMap::default();
    let mut number_of = |unit: Unit, units: &mut Vec<Unit>| {
        *numbers.entry(unit).or_insert_with(|| {
            units.push(unit);
            units.len() as u32 - 1
        })
    };
    for (at, action) in form.actions.iter().enumerate() {
        if !action.name.starts_with('_') {
            number_of(Unit::Action(own, at as u32), &mut units);
        }
    }
    let names = Names::new(forms);
    let mut pieces = Vec::new();
    while let Some(&unit) = units.get(pieces.len()) {
        let mut uses = Vec::new();
        let mut walk = Walk {
            forms,
            host,
            names: &names,
            found: &mut uses,
            every: true,
            items: Vec::new(),
        };
        walk.unit(unit);
        let mut seen: HashSet<u32> = HashSet::default();
        let mut used = Vec::new();
        for item in &walk.items {
            if let Item::Unit(other, _) = item {
                let number = number_of(*other, &mut units);
                if seen.insert(number) {
                    used.push(number);
                }
            }
        }
        let action = match unit {
            Unit::Action(of, at) => Some(&*forms[of as usize].actions[at as usize].name),
            Unit::Function(..) | Unit::Let(..) => None,
        };
        pieces.push(Piece {
            action: action.map(str::to_owned),
            given: matches!(unit, Unit::Action(of, _) if of == own)
                && action.is_some_and(|name| !name.starts_with('_')),
            uses,
            pieces: used,
        });
    }
    pieces
}

#[cfg(test)]
mod tests;

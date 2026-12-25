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
//! the uses that it has, however its parts use one another.

use crate::tables::{HashMap, HashSet};
use std::rc::Rc;

use crate::failure::Work;
use crate::form::{At, BlockAt, Body, Callee, Else, FieldKey, Form, Node, Param, Part, Step};
use crate::functions::FUNCTIONS;
use crate::host::{Host, Mounted};
use crate::pack::{Limits, Schema};
use crate::shape::{Names, Shape};
use crate::time::Ahead;
use crate::value::{Record, Value};

/// A use of a name that has an effect.
#[derive(Clone, Debug)]
pub struct Effect {
    /// The file in which the use stands.
    pub file: Rc<str>,
    /// Its line.
    pub line: u32,
    /// The action of the file whose run reaches the use.
    pub within: String,
    /// The name that is used: an action or a fact of a pack.
    pub name: String,
    /// What it does, as its pack writes it: `starts`, `writes`, `reads`.
    pub effect: Vec<String>,
    /// For an action of a pack whose program the host starts, the command of that
    /// program, as the file of the pack writes it. Empty for every other use.
    pub program: Vec<String>,
    /// The arguments that are written, by their names.
    pub with: Record,
    /// The names of the arguments that are computed.
    pub computed: Vec<String>,
    /// Of those, the ones of which the text says something, with what it says: in
    /// `["git", "tag", name]` all but the last element is written.
    pub shapes: Vec<(String, Shape)>,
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
}

/// An action, a function or a `let` of a file or of a file that it uses, with what
/// stands in it and not in what it uses: what [`crate::Loaded::pieces`] lists.
#[derive(Clone, Debug)]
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

/// The uses that something reaches, each once: one that is reached again, in a
/// `defer` or outside one as before, has its times added to.
#[derive(Default)]
struct Reached {
    entries: Vec<Entry>,
    place: HashMap<(u32, bool), usize>,
}

impl Reached {
    fn add(&mut self, entry: Entry) {
        match self.place.get(&(entry.at, entry.deferred)) {
            Some(&at) => {
                let known = &mut self.entries[at];
                known.times = known
                    .times
                    .zip(entry.times)
                    .map(|(a, b)| a.saturating_add(b));
            }
            None => {
                self.place
                    .insert((entry.at, entry.deferred), self.entries.len());
                self.entries.push(entry);
            }
        }
    }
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
            times: self.times.zip(more).map(|(a, b)| a.saturating_mul(b)),
            ..self
        }
    }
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
    params: Option<&Vec<(String, Schema)>>,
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
            .map_or_else(|| (number + 1).to_string(), |(name, _)| name.clone());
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
                        Callee::OfPack { action, args } => {
                            for (_, at) in args {
                                self.value(form_at, *at, each);
                            }
                            let name = &*form.pack_actions[*action as usize].name;
                            // An action that the host does not have is not listed,
                            // and neither is one without an effect where only
                            // those with one are asked for. What stands in the
                            // `else` of the step is gone through all the same.
                            let listed = match self.host.action(name) {
                                Mounted::Here(of) => {
                                    let given = args.iter().map(|(name, _)| name.as_str());
                                    Some(of.effect.of_use(Some(&of.params), given))
                                }
                                _ => None,
                            };
                            let listed = listed.filter(|effect| self.every || !effect.is_empty());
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
                                let program = self.host.from_program(name);
                                self.add(Effect {
                                    file: form.name.clone(),
                                    line,
                                    within: String::new(),
                                    name: name.to_owned(),
                                    effect,
                                    program: program.map_or(Vec::new(), |of| of.program.clone()),
                                    with,
                                    computed,
                                    shapes,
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
        let given = given.map(|((name, _), _)| name.as_str());
        let effect = of.effect.of_use(of.params.as_ref(), given);
        if effect.is_empty() {
            return;
        }
        let (with, computed, shapes) = given_to_fact(self.names, form, form_at, names, args);
        self.add(Effect {
            file: form.name.clone(),
            line,
            within: String::new(),
            name: name.to_owned(),
            effect,
            program: Vec::new(),
            with,
            computed,
            shapes,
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
                    text, new, each, ..
                } => {
                    then(each.as_ref().map(|each| each.value).as_slice(), unknown);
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
                group.sort_unstable();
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

/// The uses with an effect of each action that the last of the files gives and of
/// each of its rules, in the order of the text of each.
pub(crate) fn of(reach: &Reach<'_>) -> Vec<Vec<Effect>> {
    let Reach { items, found, .. } = reach;
    // What each reaches in all, from what it uses upwards.
    let mut reached: HashMap<Unit, Rc<Vec<Entry>>> = HashMap::default();
    for group in &reach.groups {
        let inside: HashSet<Unit> = group.units.iter().copied().collect();
        let alone = group.is_alone;
        let mut all = Reached::default();
        // Whether one of a group that reaches itself uses another of it in a `defer`.
        let mut put_off = false;
        for unit in &group.units {
            for item in &items[unit] {
                match item {
                    Item::Use(entry) if alone => all.add(*entry),
                    // Inside what reaches itself no number of times is known.
                    Item::Use(entry) => all.add(Entry {
                        times: None,
                        ..*entry
                    }),
                    Item::Unit(used, around) if inside.contains(used) => {
                        put_off |= around.deferred;
                    }
                    Item::Unit(used, around) => {
                        for entry in reached[used].iter() {
                            let times = around
                                .times
                                .zip(entry.times)
                                .map(|(a, b)| a.saturating_mul(b));
                            all.add(Entry {
                                at: entry.at,
                                times: if alone { times } else { None },
                                deferred: entry.deferred || around.deferred,
                            });
                        }
                    }
                }
            }
        }
        // What such a group reaches may be reached through that `defer` as well.
        if put_off {
            for entry in all.entries.clone() {
                all.add(Entry {
                    deferred: true,
                    ..entry
                });
            }
        }
        let all = Rc::new(all.entries);
        for unit in &group.units {
            reached.insert(*unit, all.clone());
        }
    }
    let listed = reach.roots.iter().map(|root| {
        // A use is one by where it stands in the text. The condition of a rule
        // stands in the form for the event, and again for `held` and for `every`,
        // and what a rule uses in its condition and in what follows is reached from
        // both: each is listed once, with the times added up.
        let mut once: Vec<Entry> = Vec::new();
        let mut known: HashMap<((u32, u32), bool), usize> = HashMap::default();
        for unit in &root.units {
            for entry in reached[unit].iter() {
                let place = found[entry.at as usize].place;
                match known.get(&(place, entry.deferred)) {
                    Some(&at) => {
                        once[at].times = once[at]
                            .times
                            .zip(entry.times)
                            .map(|(a, b)| a.saturating_add(b));
                    }
                    None => {
                        known.insert((place, entry.deferred), once.len());
                        once.push(*entry);
                    }
                }
            }
        }
        let once = once.into_iter().map(|entry| {
            let mut effect = found[entry.at as usize].clone();
            effect.within = root.name.to_owned();
            effect.times = entry.times;
            effect.deferred = entry.deferred;
            effect
        });
        once.collect()
    });
    listed.collect()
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

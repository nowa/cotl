//! The elements of the commands of a file that begin with a value from outside it:
//! what a host warns of where others give the actions of a file their arguments
//! (RFC 0016, "A person's action").
//!
//! A program reads an element of its command that begins with `-` as an option. A
//! file that writes `["git", "log", what]` hands the program whatever `what` is: who
//! gives `--output=FILE` has `git` write that file. A value from outside the file
//! is a parameter of an action that the file gives, which its user gives, and a
//! fact that the host names, as text that a program gave.
//!
//! The file is read as it is written, and nothing is computed. A value begins with
//! one from outside where it is that value, a part of it (`a.name`, `a[k]`), an
//! item of a list or a value of a record that is written, the one or the other of
//! `??`, of `or` and of `if … else`, the second of `and`, the halves of a sum in
//! the order of the text, up to the first that begins with a text that the file
//! writes, or a text with values that begins with it. A name has such a value where a `let`
//! or a `set` gives it one, where a `for` or an `each` takes it of one, and where
//! it is a parameter of an action of the file that the file gives such a value. A
//! `+=` gives its name one unless the `let` of the name begins with a text that
//! the file writes. A `let` of the file is a name as well, and so is a `let` at
//! the head of a value.
//!
//! What a function or an action gives, a kept value, a list that is computed and
//! a `let` of a file that is used are not followed. Neither is what a file that
//! is used does with its arguments: that file is asked for itself.
//!
//! The commands of a call are those that the checker reads (RFC 0018, "A text for a
//! shell with a value inside it"): what is written as a list for `command`, and
//! each command of what is written for `pipe`, of an action of a pack. The first
//! element is the program. No element after a written `"--"` is an option, and
//! none behind the code of a shell, which the shell gives to that code.
//!
//! Each action is gone through once, and each name is reached once: the time grows
//! with the text. No more elements are listed than a file has warnings.

use crate::finding::MOST;
use crate::form::{At, Callee, Else, Form, Node, Part, Step};
use crate::head::ParamType;
use crate::shell::shell_code;
use crate::span::{Lines, Position, Span};
use crate::tree::Operator;
use crate::value::Value;

/// A value from outside a file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Outside {
    /// A parameter of an action that the file gives: who uses the action gives it.
    Param {
        /// The name of the action.
        action: String,
        /// The name of its parameter.
        param: String,
    },
    /// A fact that the host named, by its name.
    Fact(String),
}

/// An element of a written command that begins with a value from outside the file,
/// and that no written `"--"` stands before: what [`crate::Loaded::open_elements`]
/// lists.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenElement {
    /// Where the element begins in the text.
    pub start: Position,
    /// Where it ends.
    pub end: Position,
    /// The value from outside that the element begins with: the first of them in
    /// the text of the element, where it may begin with one of several.
    pub begins_with: Outside,
}

/// Where a name has its value from: nothing from outside, a parameter of an action
/// that the file gives, by the numbers of the two, or a fact, by its number among
/// those that the file reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum From {
    Inside,
    Param(u32, u32),
    Fact(u32),
}

/// What a value may begin with: a name, by its number among those of the file, or
/// a fact that the host named.
#[derive(Clone, Copy, Debug)]
enum Lead {
    Name(u32),
    Fact(u32),
}

/// What takes a value: a name, or an element of a command, by its number among
/// those that were found.
#[derive(Clone, Copy, Debug)]
enum Sink {
    Name(u32),
    Element(u32),
}

/// An element of a written command that is not written as a plain text.
struct Element {
    span: Span,
    /// What it may begin with, in the order of its text.
    leads: Vec<Lead>,
}

struct Finder<'a> {
    form: &'a Form,
    /// The number of the file among those that were loaded with it.
    own: u32,
    /// Whether the host named each fact that the file reads.
    named: Vec<bool>,
    /// The number of the first name of each action: a name of an action is the
    /// number of its slot after it.
    first: Vec<u32>,
    /// The number of the name of the first `let` of the file: the others follow.
    lets: u32,
    /// For each name, the names that may take their value from it.
    gives: Vec<Vec<u32>>,
    from: Vec<From>,
    /// Whether the `let` of each name begins with a text that the file writes.
    written: Vec<bool>,
    /// The names that have a value from outside, in the order in which they were
    /// found to have one: their takers are gone to in that order.
    open: Vec<u32>,
    elements: Vec<Element>,
}

impl Finder<'_> {
    /// Notes that a value may begin with `lead`, for what takes the value.
    fn lead(&mut self, lead: Lead, sink: Sink) {
        match (lead, sink) {
            (Lead::Name(name), Sink::Name(taker)) => {
                if let Some(takers) = self.gives.get_mut(name as usize) {
                    takers.push(taker);
                }
            }
            (Lead::Fact(fact), Sink::Name(taker)) => self.reach(taker, From::Fact(fact)),
            (lead, Sink::Element(at)) => {
                if let Some(element) = self.elements.get_mut(at as usize) {
                    element.leads.push(lead);
                }
            }
        }
    }

    /// A name has a value from outside: the first that reaches it is kept.
    fn reach(&mut self, name: u32, from: From) {
        if let Some(known) = self.from.get_mut(name as usize)
            && *known == From::Inside
        {
            *known = from;
            self.open.push(name);
        }
    }

    /// Whether a value begins with a text that the file writes, which is not empty:
    /// such a value begins with nothing from outside, whatever follows in it.
    fn begins_written(&self, mut value: At) -> bool {
        loop {
            match self.form.nodes.get(value as usize) {
                Some(Node::Constant(Value::Text(text))) => return !text.is_empty(),
                Some(Node::TextWith(parts)) => {
                    let first = parts
                        .iter()
                        .find(|part| !matches!(part, Part::Text(text) if text.is_empty()));
                    return matches!(first, Some(Part::Text(_)));
                }
                Some(Node::Arithmetic {
                    operator: Operator::Add,
                    left,
                    ..
                }) => value = *left,
                _ => return false,
            }
        }
    }

    /// What a value may begin with, for what takes it. `first` is the number of the
    /// first name of the action, or of the `let` of the file, that the value stands
    /// in. The parts are gone through with a list of what is still open, since a
    /// value may be as deep as a file writes it: what is put on the list last is
    /// looked at first, so the parts of a value are put on it from the last.
    fn leads(&mut self, first: u32, value: At, sink: Sink) {
        let form = self.form;
        let mut open = vec![(value, sink)];
        while let Some((at, sink)) = open.pop() {
            let Some(node) = form.nodes.get(at as usize) else {
                continue;
            };
            match node {
                Node::Slot(slot) => self.lead(Lead::Name(first + slot), sink),
                Node::FileLet { form, number } if *form == self.own => {
                    self.lead(Lead::Name(self.lets + number), sink);
                }
                Node::Fact { fact, .. } => {
                    if self.named.get(*fact as usize) == Some(&true) {
                        self.lead(Lead::Fact(*fact), sink);
                    }
                }
                Node::TextWith(parts) => {
                    // The values before any text of the file's own: the text begins
                    // with the first of them that is not empty.
                    let before = parts
                        .iter()
                        .position(|part| matches!(part, Part::Text(text) if !text.is_empty()));
                    let leading = &parts[..before.unwrap_or(parts.len())];
                    for part in leading.iter().rev() {
                        if let Some(value) = part.value() {
                            open.push((value, sink));
                        }
                    }
                }
                Node::Default { first, second, .. } | Node::Or { first, second } => {
                    open.push((*second, sink));
                    open.push((*first, sink));
                }
                // The first of `and` is given only where it does not hold, and a
                // text that does not hold is empty.
                Node::And { second, .. } => open.push((*second, sink)),
                Node::If {
                    then, otherwise, ..
                } => {
                    open.push((*otherwise, sink));
                    open.push((*then, sink));
                }
                Node::Arithmetic {
                    operator: Operator::Add,
                    ..
                } => {
                    // A sum of many values is a row of sums, each the first half
                    // of the next, as long as a file writes it: the row is gone
                    // down once, to the value that the sum begins with.
                    let mut halves = Vec::new();
                    let mut first_of = at;
                    while let Some(Node::Arithmetic {
                        operator: Operator::Add,
                        left,
                        right,
                    }) = form.nodes.get(first_of as usize)
                    {
                        halves.push(*right);
                        first_of = *left;
                    }
                    // A text begins with its next half where all before it are
                    // empty, and a list has the items of all: the halves count in
                    // the order of the text, up to the first that begins with a
                    // text that the file writes.
                    let mut begin = vec![first_of];
                    let mut written = self.begins_written(first_of);
                    for half in halves.into_iter().rev() {
                        if written {
                            break;
                        }
                        begin.push(half);
                        written = self.begins_written(half);
                    }
                    open.extend(begin.into_iter().rev().map(|half| (half, sink)));
                }
                Node::Index { base, .. } => open.push((*base, sink)),
                Node::List(items) => open.extend(items.iter().rev().map(|item| (*item, sink))),
                Node::Record(fields) => {
                    open.extend(fields.iter().rev().map(|(_, value)| (*value, sink)));
                }
                Node::Let { slot, value, then } => {
                    open.push((*then, sink));
                    open.push((*value, Sink::Name(first + slot)));
                }
                _ => {}
            }
        }
    }

    /// A command of a call: each element that the program may read as an option,
    /// and that is not written as a plain text, with what it may begin with.
    fn command(&mut self, first: u32, command: At) {
        let form = self.form;
        let Some(Node::List(elements)) = form.nodes.get(command as usize) else {
            return;
        };
        let written = elements
            .iter()
            .map(|element| match form.nodes.get(*element as usize) {
                Some(Node::Constant(Value::Text(text))) => Some(text.as_str()),
                _ => None,
            });
        let written: Vec<Option<&str>> = written.collect();
        // What stands behind the code of a shell is given to the code as `$0`, `$1`
        // and so on: the shell reads no option there.
        let read = shell_code(&written).map_or(elements.len(), |found| found.code + 1);
        for (place, element) in elements.iter().enumerate().take(read).skip(1) {
            match written[place] {
                Some("--") => break,
                Some(_) => continue,
                None => {}
            }
            let Some(span) = form.spans.get(*element as usize) else {
                continue;
            };
            let at = self.elements.len() as u32;
            self.elements.push(Element {
                span: *span,
                leads: Vec::new(),
            });
            self.leads(first, *element, Sink::Element(at));
        }
    }

    /// The steps of an action: what gives each name its value, and the commands. The
    /// blocks are gone through with a list of what is still open, since they may
    /// stand as deep as a file writes them.
    fn action(&mut self, action: usize) {
        let form = self.form;
        let first = self.first[action];
        let mut open = vec![form.actions[action].block];
        while let Some(block) = open.pop() {
            let Some(block) = form.blocks.get(block as usize) else {
                continue;
            };
            for step in &block.steps {
                match step {
                    Step::Let { slot, value } => {
                        let begins = self.begins_written(*value);
                        if let Some(written) = self.written.get_mut((first + slot) as usize) {
                            *written = begins;
                        }
                        self.leads(first, *value, Sink::Name(first + slot));
                    }
                    Step::Set {
                        slot, value, add, ..
                    } => {
                        // What a `+=` adds stands behind what the name has. Its
                        // `let` stands before it in the text, and was gone through.
                        let behind =
                            *add && self.written.get((first + slot) as usize) == Some(&true);
                        if !behind {
                            self.leads(first, *value, Sink::Name(first + slot));
                        }
                    }
                    Step::For {
                        slot, list, block, ..
                    } => {
                        self.leads(first, *list, Sink::Name(first + slot));
                        open.push(*block);
                    }
                    Step::Call(call) => {
                        if let Some(each) = &call.each {
                            self.leads(first, each.list, Sink::Name(first + each.slot));
                        }
                        match &call.action {
                            Callee::OfFile { form, action, args } if *form == self.own => {
                                self.given(first, *action, args);
                            }
                            Callee::OfFile { .. } => {}
                            Callee::OfPack { args, .. } => {
                                for (name, value) in args {
                                    match (name.as_str(), form.nodes.get(*value as usize)) {
                                        ("command", _) => self.command(first, *value),
                                        ("pipe", Some(Node::List(each))) => {
                                            for command in each {
                                                self.command(first, *command);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        if let Some(Else::Steps { block, .. }) = call.otherwise {
                            open.push(block);
                        }
                    }
                    Step::If { arms, otherwise } => {
                        open.extend(arms.iter().map(|(_, block)| *block));
                        open.extend(*otherwise);
                    }
                    Step::ForStream { block, .. }
                    | Step::While { block, .. }
                    | Step::Defer(block) => {
                        open.push(*block);
                    }
                    Step::WaitUntil {
                        otherwise: Some(Else::Steps { block, .. }),
                        ..
                    } => open.push(*block),
                    Step::Keep { .. }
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

    /// An action of the file is given its arguments by a step of the file: each
    /// parameter whose type lets a value begin with `-` takes what it is given.
    /// The parameters of an action have its first names.
    fn given(&mut self, first: u32, action: u32, args: &[Option<At>]) {
        let form = self.form;
        let (Some(of_used), Some(used)) = (
            self.first.get(action as usize).copied(),
            form.actions.get(action as usize),
        ) else {
            return;
        };
        for (param, arg) in args.iter().enumerate() {
            let kind = used.head.params.get(param).map(|head| &head.kind);
            if let (Some(arg), true) = (arg, kind.is_none_or(may_open)) {
                self.leads(first, *arg, Sink::Name(of_used + param as u32));
            }
        }
    }
}

/// Whether a value of a parameter may begin an option, by the type that its head
/// writes: a truth never does, and one of the texts that are written only where
/// one of them begins with `-`. A number does not either: one below zero begins
/// with `-`, but no `"--"` before it mends a program that takes it for more than a
/// number, so the warning would send its reader the wrong way.
fn may_open(kind: &ParamType) -> bool {
    match kind {
        ParamType::Bool
        | ParamType::Int
        | ParamType::Num
        | ParamType::Duration
        | ParamType::Time
        | ParamType::Bytes => false,
        ParamType::OneOf(texts) => texts.iter().any(|text| text.starts_with('-')),
        ParamType::ListOf(of) => may_open(of),
        ParamType::NamedList(_, of) => may_open(of),
        ParamType::Any
        | ParamType::Named(_)
        | ParamType::Text
        | ParamType::List
        | ParamType::Words
        | ParamType::Record => true,
    }
}

/// The elements of the written commands of a file that begin with a value from
/// outside it, in the order of the text, and [`MOST`] of them at the most. `own`
/// is the number of the file among those that were loaded with it, and `named`
/// says of a fact, by its name, whether it is such a value.
pub(crate) fn of(
    form: &Form,
    own: u32,
    source: &str,
    named: &dyn Fn(&str) -> bool,
) -> Vec<OpenElement> {
    // The names of the file: those of each action, then one for each `let` of the
    // file, then those that the value of each such `let` has of its own.
    let mut first = Vec::with_capacity(form.actions.len());
    let mut names = 0u32;
    for action in &form.actions {
        first.push(names);
        names = names.saturating_add(action.slots);
    }
    let lets = names;
    names = names.saturating_add(form.lets.len() as u32);
    let mut of_lets = Vec::with_capacity(form.lets.len());
    for (_, row) in &form.lets {
        of_lets.push(names);
        names = names.saturating_add(row.slots);
    }
    let mut finder = Finder {
        form,
        own,
        named: form.facts.iter().map(|fact| named(fact)).collect(),
        first,
        lets,
        gives: vec![Vec::new(); names as usize],
        from: vec![From::Inside; names as usize],
        written: vec![false; names as usize],
        open: Vec::new(),
        elements: Vec::new(),
    };
    // The action of a rule is none that the file gives, and neither is one whose
    // name begins with `_`: the name of a rule's action does.
    for (at, action) in form.actions.iter().enumerate() {
        if action.name.starts_with('_') {
            continue;
        }
        for (param, head) in action.head.params.iter().enumerate() {
            if may_open(&head.kind) {
                let name = finder.first[at] + param as u32;
                finder.reach(name, From::Param(at as u32, param as u32));
            }
        }
    }
    for at in 0..form.actions.len() {
        finder.action(at);
    }
    for (number, (_, row)) in form.lets.iter().enumerate() {
        let name = lets + number as u32;
        finder.leads(of_lets[number], row.value, Sink::Name(name));
    }
    // Each name that has a value from outside gives it to those that take theirs
    // from it: each name is reached once, and from the first that reaches it, so
    // a name that two parameters reach is told with the first of them.
    let mut gone = 0;
    while let Some(&name) = finder.open.get(gone) {
        gone += 1;
        let from = finder.from[name as usize];
        for taker in std::mem::take(&mut finder.gives[name as usize]) {
            finder.reach(taker, from);
        }
    }
    let lines = Lines::new(source);
    let mut elements = std::mem::take(&mut finder.elements);
    elements.sort_by_key(|element| element.span.start);
    let mut found = Vec::new();
    for element in elements {
        let from = element.leads.iter().find_map(|lead| {
            let from = match lead {
                Lead::Name(name) => finder.from.get(*name as usize).copied()?,
                Lead::Fact(fact) => From::Fact(*fact),
            };
            (from != From::Inside).then_some(from)
        });
        let begins_with = match from {
            Some(From::Param(action, param)) => {
                let head = &form.actions[action as usize].head;
                Outside::Param {
                    action: head.name.clone(),
                    param: head.params[param as usize].name.clone(),
                }
            }
            Some(From::Fact(fact)) => Outside::Fact(form.facts[fact as usize].to_string()),
            Some(From::Inside) | None => continue,
        };
        // A place is counted from the start of its line, so no more places are
        // worked out than are told.
        if found.len() == MOST {
            break;
        }
        found.push(OpenElement {
            start: lines.position(element.span.start),
            end: lines.position(element.span.end),
            begins_with,
        });
    }
    found
}

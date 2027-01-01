//! A `match` as what runs: the tests of an `if`, one behind the other, on a value that is
//! computed once.
//!
//! What a record is told by is a field of the declaration that has read the value, and which
//! one that is, is known where the kinds are worked out. So the test of a part with records
//! is left open here, and [`crate::form::Form::settle`] writes it.

use super::super::{Lookup, steps};
use super::Lower;
use std::rc::Rc;

use crate::effects;
use crate::form::{At, BlockAt, CaseOf, Matched, MatchedPart, NO_PART, Node, OPEN, Step};
use crate::reads::Declaration;
use crate::span::Span;
use crate::tree::{self, Case, Cases, Else, Name, StepKind, ValueKind};
use crate::value::Value;

/// Where a value lies that the parts of a `match` may read by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Root {
    /// A name of the value or of the steps, by its slot.
    Slot(u32),
    /// A `let` of a file, by the file and its number.
    Let(u32, u32),
}

/// A value that is known to be what a part fits, for as long as the part is read.
pub(super) struct Narrowed<'a> {
    root: Root,
    /// The fields behind the root, by their names.
    fields: Rc<[&'a str]>,
    /// The slot that has the value, where it is not read from its place.
    slot: Option<u32>,
    /// The number of the `match` in the form, and that of its part.
    of: (u32, u32),
    /// Whether a step of the part gives the name of the root another value.
    is_changed: bool,
    /// Whether such a step may have been done where the text is read now.
    is_lost: bool,
}

/// Several blocks of which one is done at most: whether each value that is known at their
/// beginning is known no longer, there and behind them.
pub(super) struct Ways {
    before: Vec<bool>,
    after: Vec<bool>,
}

impl Narrowed<'_> {
    fn is_at(&self, root: Root, fields: &[tree::Word]) -> bool {
        // How many there are says it of most: a name is asked for with each of its beginnings.
        let is_it = !self.is_lost && self.root == root && self.fields.len() == fields.len();
        let mut names = fields.iter().zip(&*self.fields);
        is_it && names.all(|(word, name)| *word.text == **name)
    }
}

/// What a `match` begins with: the values that are computed once, each with its slot, and what
/// its tests read.
struct Head<'a> {
    values: Vec<(u32, At)>,
    /// The slot of the value, or nothing where its place is read.
    slot: Option<u32>,
    of: &'a tree::Value,
    number: u32,
    /// Where the value lies, as far as a part is to know more of it.
    place: Option<(Root, Rc<[&'a str]>)>,
    /// The name that it lies in, where a step may give that another value.
    name: Option<&'a str>,
}

impl<'a> Lower<'a> {
    /// A `match` that is a value.
    pub(super) fn match_value(&mut self, of: &'a tree::Match<tree::Value>, span: Span) -> At {
        let head = self.head(of, span, false);
        let mut arms = Vec::with_capacity(of.parts.len());
        let mut last = None;
        for (number, part) in of.parts.iter().enumerate() {
            let test = self.test(&head, part);
            let known = self.is_known(&head, number, false);
            let then = self.value(&part.then);
            self.known.truncate(known);
            match test {
                Some(test) => arms.push((test, then, part.head)),
                None => last = Some(then),
            }
        }
        let mut at = last.unwrap_or_else(|| self.form.node(Node::Unbuilt(NO_PART), span));
        for (test, then, head) in arms.into_iter().rev() {
            let node = Node::If {
                test,
                then,
                otherwise: at,
            };
            at = self.form.node(node, head.to(span));
        }
        for (slot, value) in head.values.into_iter().rev() {
            let node = Node::Let {
                slot,
                value,
                then: at,
            };
            at = self.form.node(node, span);
        }
        at
    }

    /// A `match` among steps. What it computes once is `let`s before it, in `before`.
    pub(super) fn match_step(
        &mut self,
        of: &'a tree::Match<Else>,
        span: Span,
        before: &mut Vec<(Step, Span)>,
    ) -> Step {
        let sets = |part: &'a Else, root: &str| match part {
            Else::Pass(_) => false,
            Else::Steps(block) => steps::has(
                block,
                &|kind| matches!(kind, StepKind::Set { name, .. } if *name.text == *root),
            ),
        };
        let head = self.head(of, span, true);
        if let (Some(slot), Some((Root::Let(..), _))) = (head.slot, &head.place) {
            // A part reads it there, also behind a wait: what a host writes down of the run has
            // it under a name that no `let` can give at this place.
            self.finder.named.push((slot, "match", of.of.span));
        }
        let mut arms = Vec::with_capacity(of.parts.len());
        let mut otherwise = None;
        let mut ways = self.ways();
        for (number, part) in of.parts.iter().enumerate() {
            let test = self.test(&head, part);
            let is_changed = head.name.is_some_and(|name| sets(&part.then, name));
            let known = self.is_known(&head, number, is_changed);
            let block = match &part.then {
                Else::Pass(_) => self.steps(Vec::new()),
                Else::Steps(block) => self.way(&mut ways, block),
            };
            self.known.truncate(known);
            if let Some(slot) = head.slot.filter(|_| is_changed) {
                self.form.blocks[block as usize].begin_with(Step::Free(slot), part.head);
            }
            match test {
                Some(test) => arms.push((test, block)),
                None => otherwise = Some(block),
            }
        }
        self.behind(ways);
        let otherwise = otherwise.unwrap_or_else(|| self.no_part(span));
        if arms.is_empty() {
            // Of a `match` that has an `else` alone.
            let never = self.made(Node::Constant(Value::bool(false)), span);
            arms.push((never, self.no_part(span)));
        }
        let values = head.values.into_iter();
        before.extend(values.map(|(slot, value)| (Step::Let { slot, value }, span)));
        Step::If {
            arms,
            otherwise: Some(otherwise),
        }
    }

    fn no_part(&mut self, span: Span) -> BlockAt {
        self.steps(vec![(Step::Unbuilt(NO_PART), span)])
    }

    /// Computes what the tests read, once. What a name has is read there, which counts nothing.
    fn head<T>(&mut self, of: &'a tree::Match<T>, span: Span, among_steps: bool) -> Head<'a> {
        let named = |case: &Case| matches!(case, Case::Record(_));
        let has_records = of.cases().any(named);
        let is_none = |case: &Case| matches!(case, Case::Written(value) if matches!(value.kind, ValueKind::None));
        let knows_more = has_records || of.cases().any(is_none);
        let place = match &of.of.kind {
            ValueKind::Name(name) => self.place(name),
            _ => None,
        };
        let (name, has_fields) = match (&place, &of.of.kind) {
            (Some((Root::Slot(_), fields)), ValueKind::Name(name)) => {
                (Some(&*name.words[0].text), !fields.is_empty())
            }
            _ => (None, true),
        };
        // Of a value that no part fits it is told what parts it needs, so it is computed.
        let is_read_there = !has_fields && !of.parts.is_empty();
        let mut head = Head {
            values: Vec::new(),
            slot: None,
            of: &of.of,
            number: self.form.matches_mut().all.len() as u32,
            place: place.filter(|_| knows_more),
            name,
        };
        let mut value = None;
        if !is_read_there {
            let at = self.value(&of.of);
            let slot = self.slot();
            head.values.push((slot, at));
            head.slot = Some(slot);
            value = Some(at);
        }
        let mut tag = None;
        if has_records {
            let at = of.of.span;
            let (base, key) = (self.read(&head), self.made(Node::Unbuilt(OPEN), at));
            value.get_or_insert(base);
            let read = self.made(Node::Index { base, key }, at);
            // Of what is `none` no field is read: a part may have it.
            let (left, right) = (self.read(&head), self.none(at));
            let test = Node::Equal {
                left,
                right,
                negated: false,
            };
            let (test, then) = (self.made(test, at), self.none(at));
            let node = Node::If {
                test,
                then,
                otherwise: read,
            };
            let node = self.made(node, at);
            let slot = self.slot();
            head.values.push((slot, node));
            tag = Some((slot, node));
        }
        self.form.matches_mut().all.push(Matched {
            of: value,
            head: Span {
                start: span.start,
                end: of.of.span.end,
            },
            among_steps,
            tag,
            parts: Vec::with_capacity(of.parts.len()),
            none: None,
        });
        head
    }

    /// Writes down what the file calls each declared record, and which of them the files that it
    /// uses have, so that a value is known by the declarations of those too. Where none of them
    /// is one of several records nothing asks for that.
    pub(super) fn names_of_records(&mut self) {
        let records = self.finder.records;
        let several = |of: &Rc<Declaration>| of.several_of().is_some();
        let used = self
            .finder
            .used
            .iter()
            .filter_map(|(_, used)| used.as_ref());
        let mut used = used.flat_map(|exports| exports.records.values());
        if !records.all().any(|(_, of)| several(of)) && !used.any(several) {
            return;
        }
        for (name, of) in records.all() {
            self.form
                .matches_mut()
                .called
                .insert(Rc::as_ptr(of), name.into());
        }
        for (file, exports) in self.finder.used {
            let Some(exports) = exports else { continue };
            for (name, of) in exports.records_in_order() {
                let called = self.form.matches_mut().called.entry(Rc::as_ptr(of));
                called.or_insert_with(|| format!("{file}.{name}").into());
                self.record(of.clone());
            }
        }
    }

    /// A node that a `match` makes, which is told of as a part of it and not as what is written.
    fn made(&mut self, node: Node, span: Span) -> At {
        let at = self.form.node(node, span);
        self.form.matches_mut().nodes.insert(at);
        at
    }

    /// The value of a `match`, as its tests read it.
    fn read(&mut self, head: &Head<'a>) -> At {
        match head.slot {
            Some(slot) => self.form.node(Node::Slot(slot), head.of.span),
            None => self.value(head.of),
        }
    }

    /// The test of a part, or nothing for an `else`. What the part fits is written down with
    /// the `match`.
    fn test<T>(&mut self, head: &Head<'a>, part: &'a tree::MatchPart<T>) -> Option<At> {
        let mut cases = Vec::new();
        let mut written = Vec::new();
        let mut open = None;
        let all: &[Case] = match &part.cases {
            Cases::Else(_) => &[],
            Cases::These(all) => all,
        };
        for case in all {
            match case {
                Case::Record(name) => {
                    let (records, used) = (self.finder.records, self.finder.used);
                    let Some(record) = records.named(name, used) else {
                        continue;
                    };
                    cases.push((name.span(), CaseOf::Record(record)));
                    if open.is_none() {
                        open = Some(self.made(Node::Unbuilt(OPEN), part.head));
                    }
                }
                Case::Written(value) => {
                    let at = self.value(value);
                    let Some(value_of) = effects::written(&self.form, at) else {
                        continue;
                    };
                    cases.push((value.span, CaseOf::Written(value_of.clone())));
                    written.push((at, value_of));
                }
            }
        }
        let by_value = (!written.is_empty()).then(|| {
            let left = self.read(head);
            let matched = &mut self.form.matches_mut().all[head.number as usize];
            matched.of.get_or_insert(left);
            let test = if let [(right, _)] = *written {
                Node::Equal {
                    left,
                    right,
                    negated: false,
                }
            } else {
                let all = written.into_iter().map(|(_, value)| value).collect();
                Node::In {
                    left,
                    right: self.made(Node::Constant(Value::list(all)), part.head),
                    negated: false,
                }
            };
            self.made(test, part.head)
        });
        let is_else = matches!(part.cases, Cases::Else(_));
        let matched = &mut self.form.matches_mut().all[head.number as usize];
        let mut cases_of = cases.iter();
        if is_else || cases_of.any(|(_, case)| matches!(case, CaseOf::Written(Value::None))) {
            matched.none.get_or_insert(matched.parts.len() as u32);
        }
        matched.parts.push(MatchedPart {
            cases,
            is_else,
            head: part.head,
            by_tag: open,
        });
        match (open, by_value) {
            _ if is_else => None,
            (Some(first), Some(second)) => Some(self.made(Node::Or { first, second }, part.head)),
            (Some(test), None) | (None, Some(test)) => Some(test),
            // Of a record that is not there it was told.
            (None, None) => Some(self.made(Node::Constant(Value::bool(false)), part.head)),
        }
    }

    /// The place of a name, as far as what lies there stays while a part is read.
    fn place(&self, name: &'a Name) -> Option<(Root, Rc<[&'a str]>)> {
        let words: Vec<&'a str> = name.words.iter().map(|word| &*word.text).collect();
        let (root, taken) = self.root(&words)?;
        Some((root, words[taken..].into()))
    }

    /// What the first words of a name are the place of, and how many these are.
    pub(super) fn root(&self, words: &[&str]) -> Option<(Root, usize)> {
        Some(match self.finder.lookup(words) {
            Lookup::Local(slot) => (Root::Slot(slot), 1),
            Lookup::Event => (Root::Slot(0), 1),
            Lookup::EventName => (Root::Slot(1), 1),
            Lookup::Failed => (Root::Slot(*self.failed.last()?), 1),
            Lookup::Let(name) => (Root::Let(self.own, *self.let_at.get(name)?), 1),
            Lookup::Used => {
                let exports = self.finder.given_by(words[0])?;
                let number = *exports.let_at.get(*words.get(1)?)?;
                (Root::Let(exports.form?, number), 2)
            }
            _ => return None,
        })
    }

    /// While a part is read, its value is known to be what the part fits. It gives how many
    /// such values were known before.
    fn is_known(&mut self, head: &Head<'a>, part: usize, is_changed: bool) -> usize {
        let before = self.known.len();
        if let Some((root, fields)) = &head.place {
            self.known.push(Narrowed {
                root: *root,
                fields: fields.clone(),
                // What a `let` of a file gives may be another value when it is read again.
                slot: head.slot.filter(|_| matches!(root, Root::Let(..))),
                of: (head.number, part as u32),
                is_changed,
                is_lost: false,
            });
        }
        before
    }

    /// A name has another value from here on.
    pub(super) fn is_set(&mut self, slot: u32) {
        for known in &mut self.known {
            known.is_lost |= known.root == Root::Slot(slot);
        }
    }

    pub(super) fn ways(&self) -> Ways {
        let before: Vec<bool> = self.known.iter().map(|known| known.is_lost).collect();
        Ways {
            after: before.clone(),
            before,
        }
    }

    /// One of several blocks. What it sets is behind it as well, unless nothing is: a block
    /// whose last step leaves it.
    pub(super) fn way(&mut self, ways: &mut Ways, block: &'a tree::Block) -> BlockAt {
        let at = self.block(block);
        let goes_on = !matches!(
            block.steps.last().map(|step| &step.kind),
            Some(
                StepKind::Return(_)
                    | StepKind::Stop
                    | StepKind::Break
                    | StepKind::Continue
                    | StepKind::Fail(_)
            )
        );
        for ((known, before), after) in self.known.iter_mut().zip(&ways.before).zip(&mut ways.after)
        {
            *after |= goes_on && known.is_lost;
            known.is_lost = *before;
        }
        at
    }

    /// What is known behind all of them.
    pub(super) fn behind(&mut self, ways: Ways) {
        for (known, after) in self.known.iter_mut().zip(ways.after) {
            known.is_lost = after;
        }
    }

    /// The block of a loop is done again when what it sets has another value.
    pub(super) fn is_done_again(&mut self, block: &'a tree::Block) {
        if self.known.is_empty() {
            return;
        }
        let finder = &self.finder;
        let known = std::cell::RefCell::new(&mut self.known);
        steps::has(block, &|kind| {
            if let StepKind::Set { name, .. } = kind
                && let Some(slot) = finder.slot_of(&name.text)
            {
                for known in known.borrow_mut().iter_mut() {
                    known.is_lost |= known.root == Root::Slot(slot);
                }
            }
            false
        });
    }

    /// The block of a `defer` is done when that around it is left: any `set` of the part may
    /// have been done by then, and none of its own when the steps behind it are done.
    pub(super) fn deferred(&mut self, block: &'a tree::Block) -> BlockAt {
        let ways = self.ways();
        for known in &mut self.known {
            known.is_lost |= known.is_changed;
        }
        let at = self.block(block);
        self.behind(ways);
        at
    }

    /// The slot of a value that a part of a `match` has, where a name with so many of its
    /// fields is it.
    pub(super) fn slot_of_part(
        &self,
        root: Root,
        fields: &[tree::Word],
    ) -> Option<(u32, (u32, u32))> {
        let known = self.known.iter().rev();
        let mut known = known.filter(|known| known.is_at(root, fields));
        known.find_map(|known| Some((known.slot?, known.of)))
    }

    /// Writes down of a node that reads a place that it is what a part of a `match` fits.
    pub(super) fn is_of_part(&mut self, at: At, root: Root, fields: &[tree::Word]) {
        let known = self.known.iter().rev();
        if let Some(known) = known.into_iter().find(|known| known.is_at(root, fields)) {
            self.form.matches_mut().in_part.insert(at, known.of);
        }
    }
}

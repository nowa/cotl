//! What is written into each name of a file, and how what is known of a value goes on
//! from there: the one walk under both of the parts that say something of a value before
//! anything runs. [`crate::kinds`] says what the engine may count on, and [`crate::ahead`]
//! what a person is told.
//!
//! A name is written in more than one place, and a function may use itself, so what is
//! known is worked out until nothing changes. It only grows: from nothing that was
//! written yet to more and more that a value may be. What is asked again is what reads
//! something that has changed, and nothing else, so the work is in proportion to the
//! file, however long a chain of its functions is and in whatever order they stand.

use std::cell::OnceCell;
use std::collections::VecDeque;

use crate::form::{At, BlockAt, Body, Call, Callee, Each, Else, FieldKey, Form, Node, Param};
use crate::form::{Part, Row, Step, Tries};
use crate::span::Span;

/// Something of which something is known: a node, a name of a unit, what a function of
/// the file gives, or what an action of the file gives.
pub(crate) type Var = u32;

/// What is written into a name, or given by a function or by an action.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Write<'a> {
    /// The value of a node.
    Value(At),
    /// An element of the list that a node gives.
    Element(At),
    /// What a function of the language gives to a function that is written for it: an element
    /// of the list that a node gives.
    Handed(At),
    /// An element of the stream that a fact is, by its number in the form.
    Stream(u32),
    /// What the head of a function or of an action lets through.
    Param(&'a Param),
    /// `+=`: what the name holds, and a value.
    Add { held: Var, value: At },
    /// A `set` of a place inside what the name holds, which stays a list or a record.
    Inside,
    /// What a call gave.
    Gave(&'a Call),
    /// The record `failed`.
    Failed,
    /// The end of steps that return nothing there.
    End,
    /// Any value.
    Any,
}

/// One writing, with the variable that takes it and where its step stands in the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Written<'a> {
    pub(crate) to: Var,
    pub(crate) write: Write<'a>,
    pub(crate) span: Option<Span>,
}

/// What may be known of a value, and how it follows from what is known of others.
pub(crate) trait Domain {
    /// What is known of one value. More is known of it by fewer.
    type Of: Copy + PartialEq;
    /// Nothing was written yet.
    const NOTHING: Self::Of;
    /// What is known of a value that is one or the other. It must hold no less than
    /// each of the two, and grow in few steps.
    fn either(&self, one: Self::Of, other: Self::Of) -> Self::Of;
    /// What is known of a node, from what is known of its parts.
    fn node(&self, flow: &Flow<'_>, of: &[Self::Of], at: At) -> Self::Of;
    /// What is known of something that is written.
    fn write(&self, flow: &Flow<'_>, of: &[Self::Of], write: Write<'_>) -> Self::Of;
}

/// No unit has the node: nothing computes it.
const NO_UNIT: Var = Var::MAX;

/// What has names of its own: a `let` of the file, the value after `=` of a parameter,
/// a function, or an action.
struct Unit<'a> {
    /// The value that it gives, or its steps.
    body: Body,
    /// The parameters of its head, which have its first slots.
    params: &'a [Param],
    /// The function or the action whose `return`s these are.
    gives: Option<Var>,
    slots: u32,
}

/// The writings of a file.
pub(crate) struct Flow<'a> {
    pub(crate) form: &'a Form,
    /// The first name of the unit that each node stands in.
    names_of: Vec<Var>,
    /// The same for each block.
    names_of_block: Vec<Var>,
    /// The first name of each unit, in the order of [`units`], and past the last.
    begins: Vec<Var>,
    pub(crate) written: Vec<Written<'a>>,
    /// Where the writings of each unit begin, in the same order, and past the last.
    writes: Vec<u32>,
    functions: Var,
    actions: Var,
    /// How many variables there are.
    pub(crate) count: usize,
    readers: OnceCell<Readers>,
}

/// The `let`s of a form, the values after `=`, its functions and its actions, in a fixed
/// order: that in which [`Flow::slots`] gives their names.
fn units(form: &Form) -> Vec<Unit<'_>> {
    let mut units = Vec::new();
    let row = |row: &Row| Unit {
        body: Body::Value(row.value),
        params: &[],
        gives: None,
        slots: row.slots,
    };
    units.extend(form.lets.iter().map(|(_, of)| row(of)));
    for (at, function) in form.functions.iter().enumerate() {
        let defaults = function.params.iter();
        units.extend(defaults.filter_map(|param| param.default.as_ref().map(row)));
        units.push(Unit {
            body: function.body,
            params: &function.params,
            gives: Some(at as Var),
            slots: function.slots,
        });
    }
    let functions = form.functions.len();
    for (at, action) in form.actions.iter().enumerate() {
        let defaults = action.params.iter();
        units.extend(defaults.filter_map(|param| param.default.as_ref().map(row)));
        units.push(Unit {
            body: Body::Steps(action.block),
            params: &action.params,
            gives: Some((functions + at) as Var),
            slots: action.slots,
        });
    }
    units
}

impl<'a> Flow<'a> {
    pub(crate) fn of(form: &'a Form) -> Self {
        let units = units(form);
        let mut next = form.nodes.len() as Var;
        let mut begins = Vec::with_capacity(units.len() + 1);
        for unit in &units {
            begins.push(next);
            next += unit.slots;
        }
        begins.push(next);
        let functions = next;
        let actions = functions + form.functions.len() as Var;
        let mut flow = Self {
            form,
            names_of: vec![NO_UNIT; form.nodes.len()],
            names_of_block: vec![NO_UNIT; form.blocks.len()],
            begins,
            written: Vec::new(),
            writes: Vec::with_capacity(units.len() + 1),
            functions,
            actions,
            count: actions as usize + form.actions.len(),
            readers: OnceCell::new(),
        };
        for (at, unit) in units.iter().enumerate() {
            flow.writes.push(flow.written.len() as u32);
            flow.unit(flow.begins[at], unit);
        }
        flow.writes.push(flow.written.len() as u32);
        flow
    }

    /// The names of each unit, in the order of [`units`].
    pub(crate) fn slots<'s, T>(&'s self, of: &'s [T]) -> impl Iterator<Item = &'s [T]> {
        let ends = self.begins.windows(2);
        ends.map(|pair| &of[pair[0] as usize..pair[1] as usize])
    }

    /// Whether a unit has the node, so that something may compute it.
    pub(crate) fn is_used(&self, at: At) -> bool {
        self.names_of[at as usize] != NO_UNIT
    }

    /// Whether a unit has the block, so that something may do it.
    pub(crate) fn has(&self, block: BlockAt) -> bool {
        self.names_of_block[block as usize] != NO_UNIT
    }

    /// The variable of a name that a node reads.
    pub(crate) fn name(&self, at: At, slot: u32) -> Option<Var> {
        let begins = self.names_of[at as usize];
        (begins != NO_UNIT).then(|| begins + slot)
    }

    /// The variable of a name that a step of a block names.
    pub(crate) fn name_in(&self, block: BlockAt, slot: u32) -> Option<Var> {
        let begins = self.names_of_block[block as usize];
        (begins != NO_UNIT).then(|| begins + slot)
    }

    /// What a function of the file gives.
    pub(crate) const fn function(&self, number: u32) -> Var {
        self.functions + number
    }

    /// What an action of the file gives.
    pub(crate) const fn action(&self, number: u32) -> Var {
        self.actions + number
    }

    fn put(&mut self, to: Var, write: Write<'a>, span: Option<Span>) {
        self.written.push(Written { to, write, span });
    }

    /// Goes through what a unit reaches: whose names each node reads, and what is
    /// written into them.
    fn unit(&mut self, names: Var, unit: &Unit<'a>) {
        for (slot, param) in unit.params.iter().enumerate() {
            if (slot as u32) < unit.slots {
                self.put(names + slot as Var, Write::Param(param), None);
            }
        }
        // The functions come first among what gives, and the actions after them.
        let gives = unit.gives.map(|at| self.functions + at);
        let mut values = Vec::new();
        match unit.body {
            Body::Value(value) => {
                if let Some(gives) = gives {
                    self.put(gives, Write::Value(value), None);
                }
                values.push(value);
            }
            Body::Steps(block) => {
                if let Some(gives) = gives
                    && !self.never_ends(block)
                {
                    self.put(gives, Write::End, None);
                }
                let mut blocks = vec![block];
                while let Some(block) = blocks.pop() {
                    self.names_of_block[block as usize] = names;
                    self.block(names, gives, block, &mut blocks, &mut values);
                }
            }
        }
        while let Some(at) = values.pop() {
            self.names_of[at as usize] = names;
            let node = &self.form.nodes[at as usize];
            self.names_of_node(names, node);
            parts(node, &mut values);
        }
    }

    /// What a node writes into a name of its own.
    fn names_of_node(&mut self, names: Var, node: &'a Node) {
        match node {
            Node::Let { slot, value, .. } => self.put(names + slot, Write::Value(*value), None),
            Node::Search { slot, list, .. } | Node::Build { slot, list, .. } => {
                self.put(names + slot, Write::Element(*list), None);
            }
            // Each function that takes one goes through the list that it is given first.
            Node::Call {
                by: Some(given),
                args,
                ..
            } => {
                let list = args.first().map_or(Write::Any, |list| Write::Handed(*list));
                self.put(names + given.slot, list, None);
            }
            Node::Pattern {
                each: Some(given), ..
            } => self.put(names + given.slot, Write::Any, None),
            _ => {}
        }
    }

    /// What the steps of a block write, with the blocks inside it and the values that
    /// its steps compute.
    fn block(
        &mut self,
        names: Var,
        gives: Option<Var>,
        block: BlockAt,
        blocks: &mut Vec<BlockAt>,
        values: &mut Vec<At>,
    ) {
        let block = &self.form.blocks[block as usize];
        for (step, span) in block.steps.iter().zip(&block.spans) {
            let span = Some(*span);
            values_of(step, values);
            match step {
                Step::Let { slot, value } => self.put(names + slot, Write::Value(*value), span),
                Step::Set {
                    slot,
                    places,
                    add,
                    value,
                } => {
                    let held = names + slot;
                    let write = match (places.is_empty(), add) {
                        (true, false) => Write::Value(*value),
                        (true, true) => Write::Add {
                            held,
                            value: *value,
                        },
                        (false, _) => Write::Inside,
                    };
                    self.put(held, write, span);
                }
                Step::If { arms, otherwise } => {
                    blocks.extend(arms.iter().map(|(_, block)| *block));
                    blocks.extend(*otherwise);
                }
                Step::For {
                    slot, list, block, ..
                } => {
                    self.put(names + slot, Write::Element(*list), span);
                    blocks.push(*block);
                }
                Step::ForStream {
                    slot, fact, block, ..
                } => {
                    self.put(names + slot, Write::Stream(*fact), span);
                    blocks.push(*block);
                }
                Step::While { block, .. } | Step::Defer(block) => blocks.push(*block),
                Step::WaitUntil { otherwise, .. } => {
                    self.otherwise(names, *otherwise, span, blocks);
                }
                Step::Call(call) => {
                    if let Some(Each { slot, list, .. }) = &call.each {
                        self.put(names + slot, Write::Element(*list), span);
                    }
                    if let Some(slot) = call.result {
                        self.put(names + slot, Write::Gave(call), span);
                    }
                    self.otherwise(names, call.otherwise, span, blocks);
                }
                Step::Return(value) => {
                    if let Some(gives) = gives {
                        self.put(gives, Write::Value(*value), span);
                    }
                }
                Step::Keep { .. }
                | Step::Wait(_)
                | Step::Every(_)
                | Step::Stop
                | Step::Break
                | Step::Continue
                | Step::Fail(_)
                | Step::Free(_)
                | Step::Unbuilt(_) => {}
            }
        }
    }

    fn otherwise(
        &mut self,
        names: Var,
        otherwise: Option<Else>,
        span: Option<Span>,
        blocks: &mut Vec<BlockAt>,
    ) {
        if let Some(Else::Steps { block, failed }) = otherwise {
            self.put(names + failed, Write::Failed, span);
            blocks.push(block);
        }
    }

    /// Whether the steps of a block never come to its end, so that nothing after it is
    /// done: its last step leaves it or fails, or is an `if` with an `else` whose blocks all
    /// do.
    pub(crate) fn never_ends(&self, block: BlockAt) -> bool {
        let mut open = vec![block];
        while let Some(block) = open.pop() {
            match self.form.blocks[block as usize].steps.last() {
                Some(
                    Step::Return(_)
                    | Step::Fail(_)
                    | Step::Stop
                    | Step::Break
                    | Step::Continue
                    | Step::Unbuilt(_),
                ) => {}
                Some(Step::If {
                    arms,
                    otherwise: Some(otherwise),
                }) => {
                    open.extend(arms.iter().map(|(_, block)| *block));
                    open.push(*otherwise);
                }
                _ => return false,
            }
        }
        true
    }

    /// What a node reads beside its parts, and its parts.
    fn read_by(&self, at: At, into: &mut Vec<Var>) {
        let node = &self.form.nodes[at as usize];
        parts(node, into);
        match node {
            Node::Slot(slot) => into.extend(self.name(at, *slot)),
            // A `let` and a function of another file are known already.
            Node::FileLet { number, .. } => {
                let own = self.form.lets.get(*number as usize);
                into.extend(own.map(|(_, row)| row.value));
            }
            Node::CallFile { function, args, .. } => {
                if let Some(head) = self.form.functions.get(*function as usize) {
                    into.push(self.function(*function));
                    if crate::kinds::has_versions(head) {
                        // The value after `=` of a parameter that the use leaves out.
                        let left_out = |at: usize| args.get(at).copied().flatten().is_none();
                        let params = head.params.iter().enumerate();
                        let rows = params.filter_map(|(at, param)| {
                            param.default.as_ref().filter(|_| left_out(at))
                        });
                        into.extend(rows.map(|row| row.value));
                    }
                }
            }
            _ => {}
        }
    }

    /// What a writing reads.
    fn read_by_write(&self, write: Write<'_>, into: &mut Vec<Var>) {
        match write {
            Write::Value(value) => into.push(value),
            Write::Handed(list) => into.push(list),
            Write::Element(list) => {
                into.push(list);
                // The elements of a list that is written are read one by one.
                if let Node::List(elements) = &self.form.nodes[list as usize] {
                    into.extend(elements);
                }
            }
            Write::Add { held, value } => into.extend([held, value]),
            Write::Gave(call) => {
                if let Callee::OfFile { action, .. } = &call.action
                    && (*action as usize) < self.form.actions.len()
                {
                    into.push(self.action(*action));
                }
            }
            Write::Stream(_)
            | Write::Param(_)
            | Write::Inside
            | Write::Failed
            | Write::End
            | Write::Any => {}
        }
    }

    /// Adds the nodes that a function reaches to a list, each once.
    pub(crate) fn nodes_of(&self, body: Body, nodes: &mut Vec<At>) {
        let first = nodes.len();
        match body {
            Body::Value(value) => nodes.push(value),
            Body::Steps(block) => self.form.each_step(block, |step, _| values_of(step, nodes)),
        }
        let mut next = first;
        while let Some(at) = nodes.get(next) {
            parts(&self.form.nodes[*at as usize], nodes);
            next += 1;
        }
        // A part stands before what it is a part of, and is a part of nothing else.
        let nodes = &mut nodes[first..];
        nodes.sort_unstable();
        debug_assert!(nodes.is_sorted_by(|one, next| one < next));
    }

    /// The names of a unit, by its number in the order of [`units`].
    pub(crate) fn names(&self, unit: u32) -> std::ops::Range<Var> {
        self.begins[unit as usize]..self.begins[unit as usize + 1]
    }

    /// The writings of a unit, by its number in the same order.
    pub(crate) fn writes(&self, unit: u32) -> std::ops::Range<u32> {
        self.writes[unit as usize]..self.writes[unit as usize + 1]
    }

    /// What a rule says: of which variable, and what is known of it. The rules are the nodes,
    /// by their numbers, and after them the writings.
    pub(crate) fn rule<D: Domain>(&self, domain: &D, of: &[D::Of], rule: u32) -> (Var, D::Of) {
        match (rule as usize).checked_sub(self.form.nodes.len()) {
            None => (rule, domain.node(self, of, rule)),
            Some(at) => {
                let Written { to, write, .. } = self.written[at];
                (to, domain.write(self, of, write))
            }
        }
    }

    /// The rules that read each variable.
    pub(crate) fn readers(&self) -> &Readers {
        self.readers.get_or_init(|| Readers::of(self))
    }

    /// Works out what is known of every variable.
    pub(crate) fn work_out<D: Domain>(&self, domain: &D) -> Vec<D::Of> {
        let readers = self.readers();
        let mut of = vec![D::NOTHING; self.count];
        let mut waits = vec![true; readers.rules];
        // Each has its turn once, in their order, and then those of which something changed.
        let mut open: VecDeque<u32> = VecDeque::new();
        let mut first = 0..readers.rules as u32;
        while let Some(rule) = first.next().or_else(|| open.pop_front()) {
            waits[rule as usize] = false;
            let (to, found) = self.rule(domain, &of, rule);
            let now = domain.either(of[to as usize], found);
            if now == of[to as usize] {
                continue;
            }
            of[to as usize] = now;
            for reader in readers.of_var(to) {
                if !std::mem::replace(&mut waits[*reader as usize], true) {
                    open.push_back(*reader);
                }
            }
        }
        of
    }
}

/// The rules that read each variable: one list for all, and where that of each begins.
pub(crate) struct Readers {
    /// How many rules there are.
    pub(crate) rules: usize,
    begins: Vec<u32>,
    readers: Vec<u32>,
}

impl Readers {
    fn of(flow: &Flow<'_>) -> Self {
        let nodes = flow.form.nodes.len();
        let rules = nodes + flow.written.len();
        let mut reads: Vec<Var> = Vec::new();
        let mut ends = Vec::with_capacity(rules);
        for rule in 0..rules {
            match rule.checked_sub(nodes) {
                None => flow.read_by(rule as At, &mut reads),
                Some(at) => flow.read_by_write(flow.written[at].write, &mut reads),
            }
            ends.push(reads.len());
        }
        let mut begins = vec![0u32; flow.count + 1];
        for read in &reads {
            begins[*read as usize + 1] += 1;
        }
        for at in 0..flow.count {
            begins[at + 1] += begins[at];
        }
        let mut filled = begins.clone();
        let mut readers = vec![0u32; reads.len()];
        let mut from = 0;
        for (rule, end) in ends.iter().enumerate() {
            for read in &reads[from..*end] {
                let place = &mut filled[*read as usize];
                readers[*place as usize] = rule as u32;
                *place += 1;
            }
            from = *end;
        }
        Self {
            rules,
            begins,
            readers,
        }
    }

    /// The rules that read a variable.
    pub(crate) fn of_var(&self, of: Var) -> &[u32] {
        let (from, end) = (self.begins[of as usize], self.begins[of as usize + 1]);
        &self.readers[from as usize..end as usize]
    }
}

/// The value nodes that a step computes itself, without those of the blocks inside it.
pub(crate) fn values_of(step: &Step, into: &mut Vec<At>) {
    match step {
        Step::Let { value, .. }
        | Step::Wait(value)
        | Step::Every(value)
        | Step::Return(value)
        | Step::Fail(value) => into.push(*value),
        Step::Set { places, value, .. } | Step::Keep { places, value, .. } => {
            into.extend(places);
            into.push(*value);
        }
        Step::If { arms, .. } => into.extend(arms.iter().map(|(test, _)| *test)),
        Step::For {
            list, filter, take, ..
        } => {
            into.push(*list);
            into.extend(filter);
            into.extend(take);
        }
        Step::ForStream {
            args, filter, take, ..
        } => {
            into.extend(args);
            into.extend(filter);
            into.extend(take);
        }
        Step::While { test, .. } => into.push(*test),
        Step::WaitUntil { test, limit, .. } => into.extend([*test, *limit]),
        Step::Call(call) => {
            match &call.action {
                Callee::OfPack { args, .. } => into.extend(args.iter().map(|(_, value)| *value)),
                Callee::OfFile { args, .. } => into.extend(args.iter().flatten()),
            }
            if let Some(retry) = &call.retry {
                if let Tries::Value(times) = retry.times {
                    into.push(times);
                }
                into.extend(retry.wait);
            }
            if let Some(each) = &call.each {
                into.push(each.list);
                into.extend(each.filter);
                into.extend(each.take);
                into.extend(each.most);
            }
        }
        Step::Defer(_)
        | Step::Stop
        | Step::Break
        | Step::Continue
        | Step::Free(_)
        | Step::Unbuilt(_) => {}
    }
}

/// The value nodes that a node holds.
pub(crate) fn parts(node: &Node, into: &mut Vec<At>) {
    match node {
        Node::Constant(_) | Node::Slot(_) | Node::FileLet { .. } | Node::Unbuilt(_) => {}
        Node::Fact { args, .. } => into.extend(args),
        Node::Kept { begins, .. } => into.push(*begins),
        Node::Index {
            base: one,
            key: other,
        }
        | Node::Default {
            first: one,
            second: other,
            ..
        }
        | Node::And {
            first: one,
            second: other,
        }
        | Node::Or {
            first: one,
            second: other,
        }
        | Node::Equal {
            left: one,
            right: other,
            ..
        }
        | Node::Order {
            left: one,
            right: other,
            ..
        }
        | Node::In {
            left: one,
            right: other,
            ..
        }
        | Node::Starts {
            left: one,
            right: other,
            ..
        }
        | Node::StarsOf {
            left: one,
            right: other,
        }
        | Node::Arithmetic {
            left: one,
            right: other,
            ..
        } => into.extend([*one, *other]),
        Node::Not { value: one, .. }
        | Node::Stars { left: one, .. }
        | Node::Matches { left: one, .. }
        | Node::Negative(one) => into.push(*one),
        Node::If {
            test,
            then,
            otherwise,
        } => into.extend([*test, *then, *otherwise]),
        Node::List(elements) => into.extend(elements),
        Node::Record(fields) => {
            for (key, value) in fields {
                if let FieldKey::Computed(key) = key {
                    into.push(*key);
                }
                into.push(*value);
            }
        }
        Node::TextWith(parts) => {
            for part in parts {
                if let Part::Value(value) = part {
                    into.push(*value);
                }
            }
        }
        Node::Search { list, filter, .. } => {
            into.push(*list);
            into.extend(filter);
        }
        Node::Build {
            key,
            value,
            list,
            filter,
            take,
            ..
        } => {
            into.extend(key);
            into.extend([*value, *list]);
            into.extend(filter);
            into.extend(take);
        }
        Node::Let { value, then, .. } => into.extend([*value, *then]),
        Node::Call { args, by, .. } => {
            into.extend(args);
            into.extend(by.map(|given| given.value));
        }
        Node::CallFile { args, .. } => into.extend(args.iter().flatten()),
        Node::Read { value, .. } => into.push(*value),
        Node::Pattern {
            text,
            new,
            exactly,
            each,
            ..
        } => {
            into.push(*text);
            into.extend(new);
            into.extend(exactly);
            into.extend(each.map(|given| given.value));
        }
    }
}

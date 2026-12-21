//! The kinds of a file: what is known of each value before anything runs.
//!
//! Of a value it is known that it is an `int`, a `bool` or a `num`, or nothing is known
//! of it. That follows from what the text writes into a name, from the head of a
//! function or an action of the file, whose arguments are held to it at each use, and
//! from what an operation and a function of the language give. It says what a value is where it is one: an operation of ints may
//! fail, and gives no other kind of value.
//!
//! A name is written in more than one place, and a function may use itself, so the
//! kinds are worked out by going through the file until nothing changes. What is known
//! only grows less: from nothing written yet, to one kind, to any value. The nodes are
//! gone through in the order of their numbers, in which a part stands before the node
//! that holds it, so nothing here calls itself for as long as a chain of a file is.

use crate::form::{At, BlockAt, Body, Else, FieldKey, Form, Node, Param, Part, Step};
use crate::functions::FUNCTIONS;
use crate::pack::Kinds as Types;
use crate::tree::{Operator, Quantity};
use crate::value::Value;

/// What is known of a value before anything runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Known {
    /// Nothing: it may be any value.
    #[default]
    Any,
    Int,
    Bool,
    Num,
}

impl Known {
    fn of(value: &Value) -> Self {
        match value {
            Value::Int(_) => Self::Int,
            Value::Bool(_) => Self::Bool,
            Value::Num(_) => Self::Num,
            _ => Self::Any,
        }
    }

    /// Whether a value is of this kind.
    pub(crate) fn admits(self, value: &Value) -> bool {
        self == Self::Any || self == Self::of(value)
    }
}

/// What is known so far, while the kinds are worked out: `None` where nothing was
/// written yet.
type SoFar = Option<Known>;

/// What is known of a value that is one or the other.
fn either(one: SoFar, other: SoFar) -> SoFar {
    match (one, other) {
        (None, known) | (known, None) => known,
        (Some(one), Some(other)) if one == other => Some(one),
        _ => Some(Known::Any),
    }
}

/// What an operation of arithmetic gives, where it gives a value.
fn arithmetic(operator: Operator, left: SoFar, right: SoFar) -> SoFar {
    use Known::{Any, Int, Num};
    Some(match (operator, left?, right?) {
        // A division gives a `num`, of two ints as well.
        (Operator::Divide, Int | Num, Int | Num) => Num,
        (_, Int, Int) => Int,
        (_, Int | Num, Int | Num) => Num,
        _ => Any,
    })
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
            value,
            list,
            filter,
            take,
            ..
        } => {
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
        Node::Pattern {
            text, new, each, ..
        } => {
            into.push(*text);
            into.extend(new);
            into.extend(each.map(|given| given.value));
        }
    }
}

/// What has names of its own: a `let` of the file, the value after `=` of a parameter,
/// a function, or an action.
struct Unit<'a> {
    /// The value that it gives, or its steps.
    body: Body,
    /// The parameters of its head, which have its first slots.
    params: &'a [Param],
    /// The function whose `return`s these are, where it is one with steps.
    function: Option<usize>,
    slots: u32,
}

/// The units of a file, in a fixed order.
fn units(form: &Form) -> Vec<Unit<'_>> {
    let mut units = Vec::new();
    let row = |row: &crate::form::Row| Unit {
        body: Body::Value(row.value),
        params: &[],
        function: None,
        slots: row.slots,
    };
    for (_, of) in &form.lets {
        units.push(row(of));
    }
    for (at, function) in form.functions.iter().enumerate() {
        units.extend(
            function
                .params
                .iter()
                .filter_map(|param| param.default.as_ref().map(row)),
        );
        units.push(Unit {
            body: function.body,
            params: &function.params,
            function: Some(at),
            slots: function.slots,
        });
    }
    for action in &form.actions {
        units.extend(
            action
                .params
                .iter()
                .filter_map(|param| param.default.as_ref().map(row)),
        );
        units.push(Unit {
            body: Body::Steps(action.block),
            params: &action.params,
            function: None,
            slots: action.slots,
        });
    }
    units
}

struct Pass<'a> {
    /// The files that this one uses, whose kinds are worked out.
    earlier: &'a [Form],
    form: &'a Form,
    /// The unit that each node stands in, whose slots its names are.
    unit_of: Vec<u32>,
    nodes: Vec<SoFar>,
    /// The slots of each unit.
    slots: Vec<Vec<SoFar>>,
    /// What each function of the file gives.
    gives: Vec<SoFar>,
    /// The number of `range` among the functions of the language.
    range: Option<u32>,
    changed: bool,
}

impl<'a> Pass<'a> {
    /// Something is written into a slot.
    fn write(&mut self, unit: usize, slot: u32, known: SoFar) {
        let Some(held) = self.slots[unit].get_mut(slot as usize) else {
            return;
        };
        let now = either(*held, known);
        if now != *held {
            *held = now;
            self.changed = true;
        }
    }

    /// What is known of each element of a list that a `for` or a search goes through.
    fn element(&self, list: At) -> SoFar {
        match &self.form.nodes[list as usize] {
            Node::Constant(Value::List(list)) => list.iter().fold(None, |known, element| {
                either(known, Some(Known::of(element)))
            }),
            Node::List(elements) => elements
                .iter()
                .fold(None, |known, at| either(known, self.nodes[*at as usize])),
            Node::Call { function, .. } if Some(*function) == self.range => Some(Known::Int),
            _ => Some(Known::Any),
        }
    }

    /// What is known of a `let` or of what a function gives, in this file or in one
    /// that it uses.
    fn of_file(&self, form: u32, own: SoFar, of: impl Fn(&Form) -> Known) -> SoFar {
        match self.earlier.get(form as usize) {
            Some(earlier) => Some(of(earlier)),
            None => own,
        }
    }

    /// What is known of a node, from what is known of its parts.
    fn node(&self, at: At) -> SoFar {
        let known = |at: &At| self.nodes[*at as usize];
        let unit = self.unit_of[at as usize] as usize;
        match &self.form.nodes[at as usize] {
            Node::Constant(value) => Some(Known::of(value)),
            Node::Slot(slot) => self.slots[unit].get(*slot as usize).copied().flatten(),
            Node::FileLet { form, number } => {
                let own = self.form.lets.get(*number as usize);
                let own = own.and_then(|(_, row)| self.nodes[row.value as usize]);
                self.of_file(*form, own, |earlier| {
                    let row = &earlier.lets[*number as usize].1;
                    earlier
                        .kinds
                        .get(row.value as usize)
                        .copied()
                        .unwrap_or_default()
                })
            }
            Node::Default { first, second, .. }
            | Node::And { first, second }
            | Node::Or { first, second } => either(known(first), known(second)),
            Node::If {
                then, otherwise, ..
            } => either(known(then), known(otherwise)),
            Node::Let { then, .. } => known(then),
            Node::Not { .. }
            | Node::Equal { .. }
            | Node::Order { .. }
            | Node::In { .. }
            | Node::Starts { .. }
            | Node::Stars { .. }
            | Node::StarsOf { .. }
            | Node::Matches { .. } => Some(Known::Bool),
            Node::Arithmetic {
                operator,
                left,
                right,
            } => arithmetic(*operator, known(left), known(right)),
            Node::Negative(value) => match known(value)? {
                plain @ (Known::Int | Known::Num) => Some(plain),
                _ => Some(Known::Any),
            },
            Node::Search { quantity, .. } => Some(match quantity {
                Quantity::Any | Quantity::All => Known::Bool,
                Quantity::Count => Known::Int,
                Quantity::First => Known::Any,
            }),
            // The table says what a function of the language gives.
            Node::Call { function, .. } => Some(match FUNCTIONS[*function as usize].gives {
                "int" => Known::Int,
                "bool" => Known::Bool,
                "num" => Known::Num,
                _ => Known::Any,
            }),
            Node::CallFile { form, function, .. } => {
                let own = self.gives.get(*function as usize).copied().flatten();
                self.of_file(*form, own, |earlier| {
                    earlier.functions[*function as usize].gives
                })
            }
            // A kept value is what a run set, of whatever kind.
            Node::Kept { .. } => Some(Known::Any),
            Node::Fact { .. }
            | Node::Index { .. }
            | Node::List(_)
            | Node::Record(_)
            | Node::TextWith(_)
            | Node::Build { .. }
            | Node::Pattern { .. }
            | Node::Unbuilt(_) => Some(Known::Any),
        }
    }

    /// What a node writes into a name of its own.
    fn names_of_node(&mut self, at: At) {
        let unit = self.unit_of[at as usize] as usize;
        let any = Some(Known::Any);
        match &self.form.nodes[at as usize] {
            Node::Let { slot, value, .. } => self.write(unit, *slot, self.nodes[*value as usize]),
            Node::Search { slot, list, .. } | Node::Build { slot, list, .. } => {
                self.write(unit, *slot, self.element(*list));
            }
            // What a function that is written is given is not followed.
            Node::Call {
                by: Some(given), ..
            }
            | Node::Pattern {
                each: Some(given), ..
            } => self.write(unit, given.slot, any),
            _ => {}
        }
    }

    /// What the steps of a block write into the names of their unit, and what they
    /// return where they are those of a function.
    fn block(&mut self, unit: usize, function: Option<usize>, block: BlockAt) {
        let form = self.form;
        let any = Some(Known::Any);
        for step in &form.blocks[block as usize].steps {
            match step {
                Step::Let { slot, value } => self.write(unit, *slot, self.nodes[*value as usize]),
                Step::Set {
                    slot,
                    places,
                    add,
                    value,
                } => {
                    // A `set` of a place leaves the name a list or a record, which
                    // it was.
                    if places.is_empty() {
                        let value = self.nodes[*value as usize];
                        let held = self.slots[unit].get(*slot as usize).copied().flatten();
                        let now = if *add {
                            arithmetic(Operator::Add, held, value)
                        } else {
                            value
                        };
                        self.write(unit, *slot, now);
                    }
                }
                Step::If { arms, otherwise } => {
                    for (_, block) in arms {
                        self.block(unit, function, *block);
                    }
                    if let Some(block) = otherwise {
                        self.block(unit, function, *block);
                    }
                }
                Step::For {
                    slot, list, block, ..
                } => {
                    self.write(unit, *slot, self.element(*list));
                    self.block(unit, function, *block);
                }
                Step::ForStream { slot, block, .. } => {
                    self.write(unit, *slot, any);
                    self.block(unit, function, *block);
                }
                Step::While { block, .. } | Step::Defer(block) => {
                    self.block(unit, function, *block);
                }
                Step::WaitUntil { otherwise, .. } => self.otherwise(unit, function, *otherwise),
                Step::Call(call) => {
                    if let Some(each) = &call.each {
                        self.write(unit, each.slot, self.element(each.list));
                    }
                    if let Some(slot) = call.result {
                        self.write(unit, slot, any);
                    }
                    self.otherwise(unit, function, call.otherwise);
                }
                Step::Return(value) => {
                    if let Some(function) = function {
                        let now = either(self.gives[function], self.nodes[*value as usize]);
                        if now != self.gives[function] {
                            self.gives[function] = now;
                            self.changed = true;
                        }
                    }
                }
                Step::Keep { .. }
                | Step::Wait(_)
                | Step::Every(_)
                | Step::Stop
                | Step::Break
                | Step::Continue
                | Step::Fail(_)
                | Step::Unbuilt(_) => {}
            }
        }
    }

    fn otherwise(&mut self, unit: usize, function: Option<usize>, otherwise: Option<Else>) {
        if let Some(Else::Steps { block, failed }) = otherwise {
            self.write(unit, failed, Some(Known::Any));
            self.block(unit, function, block);
        }
    }

    /// Whether the steps of a block never come to its end: its last step returns or
    /// fails, or is an `if` with an `else` whose blocks all do.
    fn never_ends(&self, block: BlockAt) -> bool {
        match self.form.blocks[block as usize].steps.last() {
            Some(Step::Return(_) | Step::Fail(_)) => true,
            Some(Step::If {
                arms,
                otherwise: Some(otherwise),
            }) => {
                arms.iter().all(|(_, block)| self.never_ends(*block)) && self.never_ends(*otherwise)
            }
            _ => false,
        }
    }

    /// The value nodes of the steps of a block, and of the blocks inside it.
    fn values_of(&self, block: BlockAt, into: &mut Vec<At>) {
        let form = self.form;
        let otherwise = |otherwise: &Option<Else>, into: &mut Vec<At>| {
            if let Some(Else::Steps { block, .. }) = otherwise {
                self.values_of(*block, into);
            }
        };
        for step in &form.blocks[block as usize].steps {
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
                Step::If { arms, otherwise } => {
                    for (test, block) in arms {
                        into.push(*test);
                        self.values_of(*block, into);
                    }
                    if let Some(block) = otherwise {
                        self.values_of(*block, into);
                    }
                }
                Step::For {
                    list,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    into.push(*list);
                    into.extend(filter);
                    into.extend(take);
                    self.values_of(*block, into);
                }
                Step::ForStream {
                    args,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    into.extend(args);
                    into.extend(filter);
                    into.extend(take);
                    self.values_of(*block, into);
                }
                Step::While { test, block } => {
                    into.push(*test);
                    self.values_of(*block, into);
                }
                Step::WaitUntil {
                    test,
                    limit,
                    otherwise: after,
                } => {
                    into.extend([*test, *limit]);
                    otherwise(after, into);
                }
                Step::Defer(block) => self.values_of(*block, into),
                Step::Call(call) => {
                    match &call.action {
                        crate::form::Callee::OfPack { args, .. } => {
                            into.extend(args.iter().map(|(_, value)| *value));
                        }
                        crate::form::Callee::OfFile { args, .. } => {
                            into.extend(args.iter().flatten());
                        }
                    }
                    if let Some(retry) = &call.retry {
                        if let crate::form::Tries::Value(times) = retry.times {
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
                    otherwise(&call.otherwise, into);
                }
                Step::Stop | Step::Break | Step::Continue | Step::Unbuilt(_) => {}
            }
        }
    }

    /// Notes the unit of every node that a unit reaches.
    fn claim(&mut self, unit: usize, body: Body) {
        let mut open = Vec::new();
        match body {
            Body::Value(value) => open.push(value),
            Body::Steps(block) => self.values_of(block, &mut open),
        }
        while let Some(at) = open.pop() {
            self.unit_of[at as usize] = unit as u32;
            parts(&self.form.nodes[at as usize], &mut open);
        }
    }
}

/// What a parameter holds, by its head: a value of the type that the head writes. The
/// value after its `=` is held to that type where it is used, as an argument is.
fn of_param(param: &Param) -> Known {
    match &param.schema {
        Some(schema) if schema.kinds == Types::INTEGER => Known::Int,
        Some(schema) if schema.kinds == Types::BOOLEAN => Known::Bool,
        _ => Known::Any,
    }
}

/// Works out the kinds of a file, with those of the files that it uses, which stand
/// before it among those that are loaded together.
pub(crate) fn work_out(form: &mut Form, earlier: &[Form]) {
    let (nodes, gives, slots) = {
        let form = &*form;
        let units = units(form);
        let range = FUNCTIONS
            .iter()
            .position(|function| function.name == "range");
        let mut pass = Pass {
            earlier,
            form,
            unit_of: vec![0; form.nodes.len()],
            nodes: vec![None; form.nodes.len()],
            slots: units
                .iter()
                .map(|unit| vec![None; unit.slots as usize])
                .collect(),
            gives: vec![None; form.functions.len()],
            range: range.map(|at| at as u32),
            changed: true,
        };
        for (at, unit) in units.iter().enumerate() {
            pass.claim(at, unit.body);
        }
        // A function with steps that may come to its end gives `none` there.
        for unit in &units {
            if let (Some(function), Body::Steps(block)) = (unit.function, unit.body)
                && !pass.never_ends(block)
            {
                pass.gives[function] = Some(Known::Any);
            }
        }
        while std::mem::take(&mut pass.changed) {
            for (at, unit) in units.iter().enumerate() {
                for (slot, param) in unit.params.iter().enumerate() {
                    pass.write(at, slot as u32, Some(of_param(param)));
                }
            }
            for at in 0..form.nodes.len() as At {
                let now = either(pass.nodes[at as usize], pass.node(at));
                if now != pass.nodes[at as usize] {
                    pass.nodes[at as usize] = now;
                    pass.changed = true;
                }
                pass.names_of_node(at);
            }
            for (at, unit) in units.iter().enumerate() {
                match (unit.body, unit.function) {
                    (Body::Steps(block), function) => pass.block(at, function, block),
                    (Body::Value(value), Some(function)) => {
                        let now = either(pass.gives[function], pass.nodes[value as usize]);
                        if now != pass.gives[function] {
                            pass.gives[function] = now;
                            pass.changed = true;
                        }
                    }
                    (Body::Value(_), None) => {}
                }
            }
        }
        let nodes: Vec<Known> = pass
            .nodes
            .iter()
            .map(|known| known.unwrap_or_default())
            .collect();
        let gives: Vec<Known> = pass
            .gives
            .iter()
            .map(|known| known.unwrap_or_default())
            .collect();
        let slots: Vec<Vec<Known>> = pass
            .slots
            .iter()
            .map(|unit| unit.iter().map(|known| known.unwrap_or_default()).collect())
            .collect();
        (nodes, gives, slots)
    };
    form.kinds = nodes;
    for (function, gives) in form.functions.iter_mut().zip(gives) {
        function.gives = gives;
    }
    // The slots of each unit, in the order in which the units were gone through.
    let mut slots = slots.into_iter();
    let mut next = || slots.next().unwrap_or_default();
    for (_, row) in &mut form.lets {
        row.kinds = next();
    }
    for function in &mut form.functions {
        for param in &mut function.params {
            if let Some(row) = &mut param.default {
                row.kinds = next();
            }
        }
        function.kinds = next();
    }
    for action in &mut form.actions {
        for param in &mut action.params {
            if let Some(row) = &mut param.default {
                row.kinds = next();
            }
        }
        action.kinds = next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uses::Reader;
    use crate::{Files, Host, Pack, Place, Used};

    const LIB: &str =
        "let limit = 3\nlet name = \"lib\"\nfn double(n: int) = n * 2\nfn half(n: int) = n / 2\n";

    struct Folder;

    impl Files for Folder {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, String> {
            match path {
                "lib.cotl" => Ok(Used {
                    name: path.to_owned(),
                    text: LIB.to_owned(),
                }),
                _ => Err(format!("no file `{path}`")),
            }
        }
    }

    /// A place of level 3 with one fact.
    fn host() -> Host {
        let pack = r#"{"pack": "p", "facts": [{"name": "ticks", "type": {"type": "integer"}}]}"#;
        let place = r#"{"place": "run", "level": 3, "packs": ["p"]}"#;
        let packs = vec![Pack::from_json(pack).expect("the pack")];
        Host::new(Place::from_json(place).expect("the place"), packs).expect("the host")
    }

    /// The file itself, as it is loaded at that place.
    fn form(source: &str) -> Form {
        let host = host();
        let (found, forms) = Reader::new(&host, Some(&mut Folder)).load("kinds.cotl", source);
        let mut forms = forms.unwrap_or_else(|| panic!("{source}\n{found:#?}"));
        forms.pop().expect("the file itself")
    }

    /// What is known of each `let` and of what each function gives, by their names.
    fn known(source: &str) -> Vec<(String, Known)> {
        let form = form(source);
        let lets = form.lets.iter();
        let lets = lets.map(|(name, row)| (name.to_string(), form.kinds[row.value as usize]));
        let functions = form.functions.iter();
        let functions = functions.map(|function| (function.name.to_string(), function.gives));
        lets.chain(functions).collect()
    }

    #[track_caller]
    fn holds(source: &str, expected: &[(&str, Known)]) {
        let found = known(source);
        let found: Vec<(&str, Known)> = found
            .iter()
            .map(|(name, known)| (&**name, *known))
            .collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn what_an_operation_gives() {
        use Known::{Any, Bool, Int, Num};
        holds(
            r#"
let sum = 1 + 2
let part = 1 / 2
let mixed = 1 + 2.5
let rest = 7 % 2
let less = 1 < 2
let both = less and sum == 3
let joined = "x" + "y"
let size = len("abc") + 1
let whole = int("12") * 2
let chosen = if less then 1 else 2
let either_way = if less then 1 else "x"
let with_default = none ?? 3
let from_lets = sum + size
let other_sign = -sum
let none_of = -joined
let counted = count x in [1, 2] where x > 1
let found = any x in [1, 2] where x > 1
let first_of = first x in [1, 2] where x > 1
let made = [x * 2 for x in [1, 2]]
let read = ticks + 1
"#,
            &[
                ("sum", Int),
                ("part", Num),
                ("mixed", Num),
                ("rest", Int),
                ("less", Bool),
                // `and` gives one of its two values.
                ("both", Bool),
                ("joined", Any),
                ("size", Int),
                ("whole", Int),
                ("chosen", Int),
                ("either_way", Any),
                ("with_default", Any),
                ("from_lets", Int),
                ("other_sign", Int),
                ("none_of", Any),
                ("counted", Int),
                ("found", Bool),
                ("first_of", Any),
                ("made", Any),
                // What a host gives for a fact is not held to the type of its pack.
                ("read", Any),
            ],
        );
    }

    #[test]
    fn what_a_function_of_the_file_gives() {
        use Known::{Any, Bool, Int, Num};
        holds(
            r#"
fn factorial(n: int) = if n <= 1 then 1 else n * factorial(n - 1)
fn half(n: int) = n / 2
fn same(x) = x
fn is_set(flag: bool = false) = flag
fn or_none(n: int = none) = n
fn with_text(n: int = 2, t = "x") = n
fn even(n: int) = if n == 0 then true else odd(n - 1)
fn odd(n: int) = if n == 0 then false else even(n - 1)
fn up_to(n: int) {
  let total = 0
  for i in range(n) { set total += i }
  return total
}
fn sum_of(xs) {
  let total = 0
  for x in xs { set total += x }
  return total
}
fn sign(n: int) {
  if n > 0 { return 1 } else if n < 0 { return -1 } else { return 0 }
}
fn some(n: int) {
  if n > 0 { return 1 }
}
fn changes(n: int) {
  let held = 1
  if n > 0 { set held = "one" }
  return held
}
fn grows(n: int) {
  let held = 1
  set held += 0.5
  return held
}
fn squares(n: int) {
  let most = 0
  for x in [1, 2, 3] where x < n { set most = x * x }
  return most
}
"#,
            &[
                ("factorial", Int),
                ("half", Num),
                ("same", Any),
                ("is_set", Bool),
                ("or_none", Any),
                ("with_text", Int),
                // Two functions that use one another are worked out together.
                ("even", Bool),
                ("odd", Bool),
                ("up_to", Int),
                // An element of a list that is given may be any value.
                ("sum_of", Any),
                ("sign", Int),
                // Steps that may come to their end give `none` there.
                ("some", Any),
                // A name that is set to another kind of value holds any.
                ("changes", Any),
                ("grows", Any),
                ("squares", Int),
            ],
        );
    }

    #[test]
    fn what_a_used_file_gives_has_its_kind() {
        use Known::{Any, Int, Num};
        holds(
            "use \"lib.cotl\" as lib\nlet more = lib.limit + 1\nlet named = lib.name\nlet twice = lib.double(2) + 1\nlet part = lib.half(3)\n",
            &[("more", Int), ("named", Any), ("twice", Int), ("part", Num)],
        );
    }

    /// A host whose one fact is a text, whatever its pack says.
    struct Texts;

    impl crate::Facts for Texts {
        fn fact(&mut self, _: &str, _: &[Value]) -> crate::Fallible<Value> {
            Ok(Value::text("a text"))
        }
    }

    #[test]
    fn a_value_that_is_computed_is_of_its_kind() {
        let source = r#"
fn factorial(n: int) = if n <= 1 then 1 else n * factorial(n - 1)
fn same(x) = x
fn or_none(n: int = none) = n ?? 0
fn sum_of(xs) {
  let total = 0
  for x in xs { set total += x }
  return total
}
fn some(n: int) {
  if n > 0 { return 1 }
}
fn changes(n: int) {
  let held = 1
  if n > 0 { set held = "one" }
  return held
}
let a = factorial(5) + same(1)
let b = same("x") + "y"
let c = or_none() + or_none(2)
let d = sum_of([1, 2.5]) + 1
let e = sum_of(["a", "b"])
let f = some(0) ?? some(1)
let g = changes(1) + changes(0)
let h = changes(0) + 1
let i = ticks
let j = [x for x in range(3) where x % 2 == 0][0] + 1
let k = (1 < 2 and 3) + 1
"#;
        let host = host();
        let loaded = crate::load("kinds.cotl", source, &host, &mut Folder).expect("the file");
        let form = form(source);
        let mut given = Vec::new();
        for (name, row) in &form.lets {
            let computed = loaded.compute(name, &mut Texts, &crate::Ahead(0));
            let value = computed.expect("the `let`").value;
            // The reference holds each node against its kind while it computes; this
            // holds what the whole value gave.
            if let Ok(value) = &value {
                assert!(form.kinds[row.value as usize].admits(value), "{name}");
            }
            given.push((&**name, value.is_ok()));
        }
        assert_eq!(
            given,
            [
                ("a", true),
                ("b", true),
                ("c", true),
                ("d", true),
                ("e", false),
                ("f", true),
                ("g", false),
                ("h", true),
                ("i", true),
                ("j", true),
                ("k", true),
            ]
        );
    }
}

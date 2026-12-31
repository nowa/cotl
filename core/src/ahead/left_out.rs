//! A parameter that may be left out, held against the place that reads it first
//! (RFC 0017, "The language: kinds known ahead").
//!
//! Where the value after `=` in a head is `none`, the parameter is `none` for every use
//! that leaves the argument out. The body is gone through in the order in which it is
//! computed, up to the first place that reads the parameter. Where `none` fails there,
//! that is told, once and as a warning; where it is taken, the file may have learned
//! that nothing was given, and what it does about that is not followed.
//!
//! A chain of operations is as long as a file is, so what is still to come lies in a
//! list, and nothing here calls itself for a value inside another.

use super::{Look, NONE, Pairs, elements_of};
use crate::about::{Spot, Why};
use crate::engine::WHATS;
use crate::finding::{Code, Found};
use crate::form::{
    At, BlockAt, Body, Call, Callee, Else, FieldKey, Node, Param, Part, PatternUse, Step, Tries,
};
use crate::functions::{FUNCTIONS, KindSet};
use crate::names::kinds_taken;
use crate::pack::{Kinds, Schema};
use crate::tree::Operator;
use crate::value::{Kind, Value};

/// What a value is held to that is given to something with a type.
#[derive(Clone, Copy)]
struct Held<'f> {
    schema: &'f Schema,
    /// What takes it, by its number among the links.
    taker: u32,
}

/// One link of what takes a value: `` an element of `command` of `proc.run` `` is three.
#[derive(Clone, Copy)]
enum Link<'f> {
    /// A function or an action of a file, which holds its arguments itself: what does
    /// not fit is `bad_arguments`, and no `??` takes that.
    OfFile(&'f str),
    /// An action or a fact of a pack. With what a fact fails that is given `none` is
    /// its host's to say.
    OfPack(&'f str),
    /// A parameter or a field of another link.
    Of(&'f str, u32),
    /// An element of another link.
    Element(u32),
}

/// What does not take `none` at a place.
#[derive(Clone, Copy)]
enum Refuses<'f> {
    /// The language, by a sentence that says what is taken.
    Says(&'static str),
    /// What goes through a list.
    Through(&'static str),
    /// A parameter of a function of the language: its name, and what it takes.
    Function(&'static str, &'static str, KindSet),
    /// Something with a type.
    Held(Held<'f>),
}

/// What holds the elements of a list and the fields of a record that are written at a
/// place.
#[derive(Clone, Copy)]
enum Inside<'f> {
    Nothing,
    /// A function of the language, by a sentence that says what it takes.
    Says(&'static str),
    Held(Held<'f>),
}

/// The place of a value.
#[derive(Clone, Copy)]
struct Place<'f> {
    refuses: Option<Refuses<'f>>,
    inside: Inside<'f>,
}

impl<'f> Place<'f> {
    /// A place that takes `none`, or of which nothing is known.
    const TAKES: Self = Self {
        refuses: None,
        inside: Inside::Nothing,
    };

    const fn says(sentence: &'static str) -> Self {
        Self {
            refuses: Some(Refuses::Says(sentence)),
            inside: Inside::Nothing,
        }
    }

    const fn through(what: &'static str) -> Self {
        Self {
            refuses: Some(Refuses::Through(what)),
            inside: Inside::Nothing,
        }
    }

    fn held(held: Held<'f>) -> Self {
        let takes = held.schema.kinds.has(Kinds::NULL);
        Self {
            refuses: (!takes).then_some(Refuses::Held(held)),
            inside: Inside::Held(held),
        }
    }
}

/// The failures at a place that what stands around it takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Taken {
    Nothing,
    /// A `??` takes what is not there.
    Absent,
    /// The `else` of a step takes all but a limit.
    All,
}

/// What is still to be gone through, the next one last.
enum Next<'f> {
    Value(At, Place<'f>, Taken),
    /// The steps of a block from one on, with the blocks that a `defer` put off until
    /// it ends.
    Steps(BlockAt, usize, Vec<BlockAt>),
}

/// One function or action of the file.
struct Walk<'f> {
    name: &'f str,
    params: &'f [Param],
    /// Whether it is a function that is one value, in which no `if { }` stands.
    is_value: bool,
    /// Which parameters are still to be met.
    waits: Vec<bool>,
    left: usize,
    next: Vec<Next<'f>>,
    links: Vec<Link<'f>>,
}

impl<'l> Look<'l, '_, '_> {
    /// Tells of each parameter with `= none` whose first place does not take that.
    pub(super) fn left_out(&mut self) {
        let form = self.form;
        for function in &form.functions {
            let (next, is_value) = match function.body {
                Body::Value(value) => (Next::Value(value, Place::TAKES, Taken::Nothing), true),
                Body::Steps(block) => (Next::Steps(block, 0, Vec::new()), false),
            };
            self.left_out_of(&function.name, &function.params, next, is_value);
        }
        for action in &form.actions {
            let next = Next::Steps(action.block, 0, Vec::new());
            self.left_out_of(&action.name, &action.params, next, false);
        }
    }

    fn left_out_of(&mut self, name: &'l str, params: &'l [Param], next: Next<'l>, is_value: bool) {
        let form = self.form;
        let is_none = |param: &Param| {
            let default = param.default.as_ref();
            default.is_some_and(|row| {
                matches!(form.nodes[row.value as usize], Node::Constant(Value::None))
            })
        };
        // Most have no such parameter, and a file of a thousand rules has two thousand of
        // these: nothing is made for one.
        if !params.iter().any(is_none) {
            return;
        }
        let waits: Vec<bool> = params.iter().map(is_none).collect();
        let left = waits.iter().filter(|waits| **waits).count();
        let mut walk = Walk {
            name,
            params,
            is_value,
            waits,
            left,
            next: vec![next],
            links: Vec::new(),
        };
        while walk.left > 0
            && let Some(next) = walk.next.pop()
        {
            // What a node or a step has inside is written down in the order in which it
            // is computed, and the first of it is the next.
            let from = walk.next.len();
            match next {
                Next::Value(at, place, taken) => self.value_left_out(&mut walk, at, place, taken),
                Next::Steps(block, step, put_off) => {
                    self.step_left_out(&mut walk, block, step, put_off);
                }
            }
            walk.next[from..].reverse();
        }
    }

    /// A value: a name that is met is judged, and of anything else the parts are next.
    fn value_left_out(&mut self, walk: &mut Walk<'l>, at: At, place: Place<'l>, taken: Taken) {
        let form = self.form;
        let mut then = |at: At, place: Place<'l>| walk.next.push(Next::Value(at, place, taken));
        let takes = Place::TAKES;
        match &form.nodes[at as usize] {
            Node::Slot(slot) => self.met(walk, *slot as usize, at, place, taken),
            Node::Constant(_) | Node::FileLet { .. } | Node::Kept { .. } | Node::Unbuilt(_) => {}
            Node::Index { base, key } => {
                then(*base, Place::says(Pairs::Part.says()));
                then(*key, Place::says(Pairs::Part.says()));
            }
            // A `??` takes `none`, and what is not there inside its first value. What its
            // second value gives is what it gives.
            Node::Default { first, second, .. } => {
                let of_first = if taken == Taken::All {
                    Taken::All
                } else {
                    Taken::Absent
                };
                walk.next.push(Next::Value(*first, takes, of_first));
                walk.next.push(Next::Value(*second, place, taken));
            }
            Node::And { first, second } | Node::Or { first, second } => {
                then(*first, takes);
                then(*second, place);
            }
            Node::Not { value, .. } => then(*value, takes),
            Node::Equal { left, right, .. } => {
                then(*left, takes);
                then(*right, takes);
            }
            Node::Order { left, right, .. } => {
                then(*left, Place::says(Pairs::Order.says()));
                then(*right, Place::says(Pairs::Order.says()));
            }
            Node::In { left, right, .. } => {
                // A list and a record are asked for any value, a text for a text and bytes for
                // bytes.
                let place = Place::says(Pairs::In.says());
                then(*left, if self.has_parts(*right) { place } else { takes });
                then(*right, place);
            }
            Node::Starts {
                left,
                right,
                at_end,
            } => {
                let does = if *at_end { Pairs::Ends } else { Pairs::Starts };
                then(*left, Place::says(does.says()));
                then(*right, Place::says(does.says()));
            }
            Node::Stars { left, .. } | Node::Matches { left, .. } => {
                then(*left, Place::says("`matches` takes a text on its left"));
            }
            Node::StarsOf { left, right } => {
                then(*left, Place::says("`matches` takes a text on its left"));
                let says = "`matches` takes a text with stars or a pattern on its right";
                then(*right, Place::says(says));
            }
            Node::Arithmetic {
                operator,
                left,
                right,
            } => {
                let mut side = Place::says(Pairs::Arithmetic(*operator).says());
                // The elements of two lists are those of the one that `+` gives.
                if *operator == Operator::Add {
                    side.inside = place.inside;
                }
                then(*left, side);
                then(*right, side);
            }
            Node::Negative(value) => {
                let says = "`-` before a value takes a number or a duration";
                then(*value, Place::says(says));
            }
            Node::If {
                test,
                then: holds,
                otherwise,
            } => {
                then(*test, takes);
                then(*holds, place);
                then(*otherwise, place);
            }
            Node::List(elements) => {
                let element = match place.inside {
                    Inside::Nothing => takes,
                    Inside::Says(sentence) => Place::says(sentence),
                    Inside::Held(held) => match &held.schema.items {
                        Some(items) => Place::held(Held {
                            schema: items,
                            taker: walk.link(Link::Element(held.taker)),
                        }),
                        None => takes,
                    },
                };
                let element = |at: &At| Next::Value(*at, element, taken);
                walk.next.extend(elements.iter().map(element));
            }
            Node::Record(fields) => {
                for (key, value) in fields {
                    let place = match (key, place.inside) {
                        (FieldKey::Name(name), Inside::Held(held)) => {
                            walk.part(held, name.as_str())
                        }
                        _ => takes,
                    };
                    if let FieldKey::Computed(key) = key {
                        walk.next.push(Next::Value(*key, KEY, taken));
                    }
                    walk.next.push(Next::Value(*value, place, taken));
                }
            }
            Node::TextWith(parts) => {
                let says = "a text with values takes none that is not written as text";
                for part in parts {
                    if let Part::Value(value) = part {
                        then(*value, Place::says(says));
                    }
                }
            }
            Node::Search { list, filter, .. } => {
                then(*list, Place::through(WHATS[1]));
                if let Some(filter) = filter {
                    then(*filter, takes);
                }
            }
            Node::Build {
                key,
                value,
                list,
                filter,
                take,
                ..
            } => {
                let what = if key.is_some() { WHATS[5] } else { WHATS[2] };
                then(*list, Place::through(what));
                if let Some(take) = take {
                    then(*take, TAKE);
                }
                if let Some(filter) = filter {
                    then(*filter, takes);
                }
                if let Some(key) = key {
                    then(*key, KEY);
                }
                then(*value, takes);
            }
            Node::Let {
                value, then: rest, ..
            } => {
                then(*value, takes);
                then(*rest, place);
            }
            Node::Call { function, args, by } => {
                let function = &FUNCTIONS[*function as usize];
                let kinds_at = |at: usize| args.get(at).map_or(NONE, |arg| self.kinds(*arg));
                let in_parts =
                    function.name == "find" && args.first().is_some_and(|of| self.has_parts(*of));
                for (at, (param, arg)) in function.params.iter().zip(args).enumerate() {
                    // `find` takes any value where it looks through a list, and a part where it
                    // looks through a text or bytes.
                    let kinds = match param.name {
                        "what" if in_parts => kinds_at(0).without(NONE),
                        _ => param.kinds,
                    };
                    // One that may be left out is, with `none`.
                    let refuses = !param.optional && !kinds.has(Kind::None);
                    let elements =
                        elements_of(function, kinds_at).filter(|(place, ..)| at == *place);
                    let refused = Refuses::Function(function.name, param.name, kinds);
                    let place = Place {
                        refuses: refuses.then_some(refused),
                        inside: elements.map_or(Inside::Nothing, |(.., says)| Inside::Says(says)),
                    };
                    then(*arg, place);
                }
                if let Some(by) = by {
                    then(by.value, takes);
                }
            }
            Node::CallFile {
                form: file,
                function,
                args,
            } => {
                let of = self.forms.get(*file as usize).unwrap_or(form);
                if let Some(function) = of.functions.get(*function as usize) {
                    walk.of_file(&function.name, &function.params, args, taken);
                }
            }
            // A field that is `none` is read as one that is not there.
            Node::Read { value, .. } => then(*value, takes),
            Node::Fact { fact, args } => self.fact_left_out(walk, *fact, args, taken),
            Node::Pattern {
                which,
                text,
                new,
                exactly,
                each,
                ..
            } => {
                let name = match which {
                    PatternUse::Find => "re.find",
                    PatternUse::All => "re.all",
                    PatternUse::Replace => "re.replace",
                };
                let text_of = |param| Place {
                    refuses: Some(Refuses::Function(name, param, KindSet::one(Kind::Text))),
                    inside: Inside::Nothing,
                };
                then(*text, text_of("t"));
                if let Some(new) = new {
                    then(*new, text_of("new"));
                }
                if let Some(exactly) = exactly {
                    then(*exactly, takes);
                }
                if let Some(each) = each {
                    then(each.value, takes);
                }
            }
        }
    }

    /// The arguments of a fact, in the order of its parameters. One that may be left out
    /// is, with `none`.
    fn fact_left_out(&self, walk: &mut Walk<'l>, fact: u32, args: &[At], taken: Taken) {
        let fact = self.ahead.facts[fact as usize];
        let params = fact.and_then(|fact| Some((&fact.name, fact.params.as_ref()?)));
        let Some((name, params)) = params else {
            let all = |at: &At| Next::Value(*at, Place::TAKES, taken);
            return walk.next.extend(args.iter().map(all));
        };
        let of = walk.link(Link::OfPack(name));
        for ((name, schema), at) in params.properties.iter().zip(args) {
            let taker = walk.link(Link::Of(name, of));
            let mut place = Place::held(Held { schema, taker });
            if !params.required.iter().any(|needed| needed == name) {
                place.refuses = None;
            }
            walk.next.push(Next::Value(*at, place, taken));
        }
    }

    /// One step of a block, and the rest of the block after it.
    fn step_left_out(
        &mut self,
        walk: &mut Walk<'l>,
        block: BlockAt,
        at: usize,
        mut put_off: Vec<BlockAt>,
    ) {
        let form = self.form;
        let Some(step) = form.blocks[block as usize].steps.get(at) else {
            // The last that was put off is done first.
            let steps = |block: BlockAt| Next::Steps(block, 0, Vec::new());
            return walk.next.extend(put_off.into_iter().rev().map(steps));
        };
        let takes = Place::TAKES;
        let value = |at: At, place: Place<'l>| Next::Value(at, place, Taken::Nothing);
        let steps = |block: BlockAt| Next::Steps(block, 0, Vec::new());
        match step {
            Step::Defer(block) => put_off.push(*block),
            Step::Call(call) => self.call_left_out(walk, call),
            Step::Let { value: of, .. } | Step::Return(of) => walk.next.push(value(*of, takes)),
            Step::Set {
                places,
                add,
                value: of,
                ..
            }
            | Step::Keep {
                places,
                add,
                value: of,
                ..
            } => {
                let of_place = Place::says(Pairs::Put.says());
                walk.next
                    .extend(places.iter().map(|at| value(*at, of_place)));
                let add = add.then(|| Place::says(Pairs::Arithmetic(Operator::Add).says()));
                walk.next.push(value(*of, add.unwrap_or(takes)));
            }
            Step::If { arms, otherwise } => {
                for (test, block) in arms {
                    walk.next.extend([value(*test, takes), steps(*block)]);
                }
                walk.next.extend(otherwise.map(steps));
            }
            Step::For {
                list,
                filter,
                take,
                block,
                ..
            } => {
                walk.next.push(value(*list, Place::through(WHATS[0])));
                walk.next.extend(take.map(|take| value(take, TAKE)));
                walk.next.extend(filter.map(|filter| value(filter, takes)));
                walk.next.push(steps(*block));
            }
            Step::ForStream {
                fact,
                args,
                filter,
                take,
                block,
                ..
            } => {
                self.fact_left_out(walk, *fact, args, Taken::Nothing);
                walk.next.extend(take.map(|take| value(take, TAKE)));
                walk.next.extend(filter.map(|filter| value(filter, takes)));
                walk.next.push(steps(*block));
            }
            Step::While { test, block } => {
                walk.next.extend([value(*test, takes), steps(*block)]);
            }
            Step::Wait(time) | Step::Every(time) => {
                walk.next
                    .push(value(*time, Place::says("`wait` takes a duration")));
            }
            Step::WaitUntil {
                test,
                limit,
                otherwise,
            } => {
                // Its `else` takes what its value fails with, and not a limit that is none.
                walk.next
                    .push(value(*limit, Place::says("`up to` takes a duration")));
                walk.next
                    .push(Next::Value(*test, takes, taken_by(*otherwise)));
                walk.next.extend(steps_of(*otherwise).map(steps));
            }
            Step::Fail(why) => {
                let says = "`fail` takes a text, or a record with `code` and `message`";
                walk.next.push(value(*why, Place::says(says)));
            }
            Step::Stop | Step::Break | Step::Continue | Step::Free(_) | Step::Unbuilt(_) => {}
        }
        walk.next.push(Next::Steps(block, at + 1, put_off));
    }

    /// A use of an action. Its `else` takes a failure of everything that is computed for
    /// it.
    fn call_left_out(&self, walk: &mut Walk<'l>, call: &'l Call) {
        let taken = taken_by(call.otherwise);
        let then = |at: At, says| Next::Value(at, Place::says(says), taken);
        if let Some(each) = &call.each {
            walk.next
                .push(Next::Value(each.list, Place::through(WHATS[4]), taken));
            let take = each.take.map(|take| Next::Value(take, TAKE, taken));
            walk.next.extend(take);
            let word = if each.apart {
                "`parallel` takes an int"
            } else {
                "`concurrent` takes an int"
            };
            walk.next.extend(each.most.map(|most| then(most, word)));
            let filter = |filter| Next::Value(filter, Place::TAKES, taken);
            walk.next.extend(each.filter.map(filter));
        }
        match &call.action {
            Callee::OfPack { action, args, .. } => {
                let action = self.ahead.actions[*action as usize];
                let of = action.map(|action| walk.link(Link::OfPack(&action.name)));
                for (name, at) in args {
                    let place = match (action, of) {
                        (Some(action), Some(taker)) => {
                            let schema = &action.params;
                            walk.part(Held { schema, taker }, name.as_str())
                        }
                        _ => Place::TAKES,
                    };
                    walk.next.push(Next::Value(*at, place, taken));
                }
            }
            Callee::OfFile { form, action, args } => {
                let form = self.forms.get(*form as usize).unwrap_or(self.form);
                if let Some(action) = form.actions.get(*action as usize) {
                    walk.of_file(&action.name, &action.params, args, taken);
                }
            }
        }
        if let Some(retry) = &call.retry {
            if let Tries::Value(times) = retry.times {
                walk.next.push(then(times, "`retry` takes an int"));
            }
            let says = "`wait` after `retry` takes a duration";
            walk.next.extend(retry.wait.map(|wait| then(wait, says)));
        }
        let steps = |block: BlockAt| Next::Steps(block, 0, Vec::new());
        walk.next.extend(steps_of(call.otherwise).map(steps));
    }

    /// A name that is read. The first place of a parameter decides for all of it.
    fn met(&mut self, walk: &mut Walk<'l>, slot: usize, at: At, place: Place<'l>, taken: Taken) {
        if !walk.waits.get(slot).is_some_and(|waits| *waits) {
            return;
        }
        walk.waits[slot] = false;
        walk.left -= 1;
        let Some(refuses) = place.refuses else { return };
        let of_file = match refuses {
            Refuses::Held(held) => walk.callee(held.taker),
            _ => None,
        };
        let is_taken = match taken {
            Taken::Nothing => false,
            // What a file holds its own arguments to fails with `bad_arguments`.
            Taken::Absent => of_file.is_none(),
            Taken::All => true,
        };
        let span = self.span(at);
        // A value of a kind that is not taken there either has its error.
        if is_taken || self.found.has_error_at(span) {
            return;
        }
        let name = walk.params[slot].name.as_str();
        let mut takes = None;
        let why = match refuses {
            Refuses::Says(sentence) => sentence.to_owned(),
            Refuses::Through(what) => format!("{what} goes through a list"),
            Refuses::Function(function, param, kinds) => {
                takes = Some(kinds);
                format!("`{param}` of `{function}` takes {kinds}")
            }
            Refuses::Held(held) => {
                takes = Some(kinds_taken(held.schema.kinds));
                let kinds = crate::names::taken(held.schema.kinds);
                let mut said = String::new();
                walk.spot(held.taker, &mut |taker| {
                    said = format!("{taker} takes {kinds}");
                });
                said
            }
        };
        let asks = if walk.is_value {
            format!("`if {name} != none then … else …`")
        } else {
            format!("`if {name} != none {{ … }}`")
        };
        let asks = format!("{asks} asks first, and `{name} ?? VALUE` gives a value in its place");
        let hint = match of_file {
            Some((callee, Some(param))) => format!(
                "`{param}` may be left out as well with `= none` in the head of `{callee}`; {asks}"
            ),
            _ => asks,
        };
        let message = format!("`{name}` is `none` where a use leaves it out, and {why}");
        let of = Spot::Named(walk.name);
        let of = Spot::Of(name, &of);
        let about = match takes {
            Some(takes) => of.takes(takes, NONE),
            None => of.is(Why::Kind).with_given(NONE),
        };
        self.found.keep(
            Found::warning(Code::MayBeNone, span, message)
                .hint(hint)
                .about(about),
        );
    }
}

/// The number after `take`.
const TAKE: Place<'static> = Place::says("`take` takes an int");
/// A key in round brackets.
const KEY: Place<'static> = Place::says("a key in round brackets is a text");

/// What the `else` of a step takes of the failures inside it.
const fn taken_by(otherwise: Option<Else>) -> Taken {
    match otherwise {
        Some(_) => Taken::All,
        None => Taken::Nothing,
    }
}

/// The steps of an `else`.
const fn steps_of(otherwise: Option<Else>) -> Option<BlockAt> {
    match otherwise {
        Some(Else::Steps { block, .. }) => Some(block),
        _ => None,
    }
}

impl<'f> Walk<'f> {
    fn link(&mut self, link: Link<'f>) -> u32 {
        self.links.push(link);
        (self.links.len() - 1) as u32
    }

    /// The place of a parameter or a field of what is held to a schema.
    fn part(&mut self, of: Held<'f>, name: &'f str) -> Place<'f> {
        match of.schema.property(name) {
            Some(schema) => {
                let taker = self.link(Link::Of(name, of.taker));
                Place::held(Held { schema, taker })
            }
            None => Place::TAKES,
        }
    }

    /// The arguments of a function or an action of a file, in the order of its
    /// parameters. One that is left out has the value after its `=`.
    fn of_file(&mut self, name: &'f str, params: &'f [Param], args: &[Option<At>], taken: Taken) {
        let of = self.link(Link::OfFile(name));
        for (param, at) in params.iter().zip(args) {
            let Some(at) = at else { continue };
            let place = match &param.schema {
                Some(schema) => {
                    let taker = self.link(Link::Of(param.name.as_str(), of));
                    Place::held(Held { schema, taker })
                }
                None => Place::TAKES,
            };
            self.next.push(Next::Value(*at, place, taken));
        }
    }

    /// The function or the action of a file that takes a value, and its parameter where
    /// the value is the whole of that.
    fn callee(&self, taker: u32) -> Option<(&'f str, Option<&'f str>)> {
        let (mut at, mut param) = (taker, None);
        loop {
            match self.links[at as usize] {
                Link::OfFile(name) => return Some((name, param)),
                Link::OfPack(_) => return None,
                Link::Of(name, of) => {
                    param = (at == taker).then_some(name);
                    at = of;
                }
                Link::Element(of) => at = of,
            }
        }
    }

    /// What takes a value, as a message names it. The links go as deep as values stand
    /// inside one another in a text, which the reader bounds.
    fn spot(&self, taker: u32, then: &mut dyn FnMut(&Spot<'_>)) {
        match self.links[taker as usize] {
            Link::OfFile(name) | Link::OfPack(name) => then(&Spot::Named(name)),
            Link::Of(name, of) => self.spot(of, &mut |of| then(&Spot::Of(name, of))),
            Link::Element(of) => self.spot(of, &mut |of| then(&Spot::Element(of))),
        }
    }
}

#[cfg(test)]
mod tests;

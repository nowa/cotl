//! Goes through what stands in an action, a function or a `let` of a file, and says of
//! each use in it what it comes from.
//!
//! Each of the three is gone through once, with its parameters as sources of their own.
//! A use of it puts the arguments where the parameters stand.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::effects::{Effect, Unit};
use crate::form::Tries;
use crate::form::{At, BlockAt, Body, Call, Callee, Else, FieldKey, Form, Node, Part, Row, Step};
use crate::functions::FUNCTIONS;
use crate::host::{Host, Mounted};
use crate::kinds::Known;
use crate::pack::{Kinds, Schema};
use crate::tables::HashMap;
use crate::tree::{Operator, Quantity};
use crate::value::Value;

use super::known::{Base, Inner, Of, Set, Stands, Table};
use super::{Way, holds};

/// Where a use stands: the number of its file, and the byte at which it begins.
pub(super) type Place = (u32, u32);

/// An argument of a use: its name, what it is computed from, and what decides which
/// value it has.
type Argument = (Rc<str>, Set, Set);

/// What is known of a use that is listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) args: BTreeMap<Rc<str>, (Set, Set)>,
    /// What decides whether it is made, and how often.
    pub(super) by: Set,
    /// What a step before it may fail on that nothing takes here: an `else` around may
    /// take it, and then it decides as well.
    fails: Set,
}

impl Asked {
    /// A use of which nothing is known: it comes from anything.
    pub(super) fn any(of: &Effect) -> Self {
        let computed = of.computed.iter();
        let args = computed.map(|name| (name.as_str().into(), (Set::any(), Set::default())));
        Self {
            args: args.collect(),
            by: Set::any(),
            fails: Set::any(),
        }
    }
}

/// What a use of an action, of a function or of a `let` does and gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub(super) gives: Of,
    /// The uses that it reaches and that are listed.
    pub(super) asked: BTreeMap<Place, Asked>,
    /// What it sets the kept values to, by their file and their number.
    pub(super) keeps: BTreeMap<(u32, u32), (Set, Set)>,
    /// What decides whether a `stop` ends the run in it: `None` where none stands there.
    stops: Option<Set>,
    /// The same of a `fail`, which an `else` may take.
    raises: Option<Set>,
    /// What its steps may fail on.
    fails: Set,
    /// What the message of its failure may be computed from.
    pub(super) said: Set,
}

/// One of the three, with the values after the `=` of its parameters: a use that leaves
/// an argument out computes the one, and the file that it stands in is the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Whole {
    pub(super) own: Summary,
    pub(super) defaults: Vec<Option<Summary>>,
}

/// Adds to what decides something, where the other says that it may be.
fn either(one: &mut Option<Set>, other: Option<&Set>) {
    if let Some(other) = other {
        one.get_or_insert_default().add(other);
    }
}

/// What a name holds, and the byte of the step that wrote it last: two values of which
/// the same is known are two values all the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Named {
    of: Of,
    wrote: u32,
}

impl Named {
    /// One of the two, where these decided which. `at` is the place where they meet.
    fn or(&self, other: &Self, by: &Set, at: u32) -> Self {
        if self == other || (!holds(Way::Wrote) && self.of == other.of) {
            return self.clone();
        }
        Self {
            of: if holds(Way::Met) {
                self.of.or(&other.of).decided(by)
            } else {
                self.of.or(&other.of)
            },
            wrote: at,
        }
    }
}

/// What the names hold, by their slots.
type Names = Rc<Vec<Named>>;

fn meet(one: &Names, other: &Names, by: &Set, at: u32) -> Names {
    if Rc::ptr_eq(one, other) {
        return one.clone();
    }
    let both = one.iter().zip(other.iter());
    Rc::new(both.map(|(a, b)| a.or(b, by, at)).collect())
}

/// What holds at a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Now {
    names: Names,
    /// What decided that a `return`, a `stop` or a `fail` did not end the steps before.
    after: Set,
    /// What decided the same of a `break` or a `continue` of the loop around it.
    inside: Set,
    /// What a step before may have failed on.
    fails: Set,
    /// What decided whether a `fail` of a function or of an action of a file did.
    raised: Option<Set>,
    /// What decided whether the call or the value was come to whose failures are looked
    /// at by themselves: it says nothing of whether that fails.
    come: Set,
}

impl Now {
    fn with_slots(slots: u32) -> Self {
        Self {
            names: Rc::new(vec![Named::default(); slots as usize]),
            ..Self::default()
        }
    }

    /// One of the two, where `by` decided which: the names that differ are of it.
    fn or(&self, other: &Self, by: &Set, at: u32) -> Self {
        let mut raised = self.raised.clone();
        either(&mut raised, other.raised.as_ref());
        Self {
            names: meet(&self.names, &other.names, by, at),
            after: self.after.clone().with(&other.after),
            inside: self.inside.clone().with(&other.inside),
            fails: self.fails.clone().with(&other.fails),
            raised,
            come: self.come.clone(),
        }
    }

    fn name(&mut self, slot: u32, of: Of, wrote: u32) {
        Rc::make_mut(&mut self.names)[slot as usize] = Named { of, wrote };
    }

    /// What decides whether a step is come to, in a block that these decide of.
    fn here(&self, by: &Set) -> Set {
        let mut all = by.clone();
        if holds(Way::After) {
            all.add(&self.after);
        }
        if holds(Way::Inside) {
            all.add(&self.inside);
        }
        all
    }

    /// Something here may fail on these.
    fn risk(&mut self, of: &Set, by: &Set) {
        self.fails.add(of);
        self.fails.add(&self.here(by).without(&self.come));
    }

    /// What was looked at by itself may fail for all that is around it: where it does,
    /// what decided that it was come to decides as well, and the steps before it may have
    /// failed on these.
    fn come_to(&mut self, here: &Set, before: &Set) {
        if !self.fails.is_empty() {
            self.fails.add(here);
        }
        if let Some(raised) = &mut self.raised {
            raised.add(here);
        }
        self.fails.add(before);
    }

    /// What may have ended the steps before with a failure.
    pub(super) fn failed(&self) -> Set {
        let mut all = self.fails.clone();
        if let Some(raised) = &self.raised {
            all.add(raised);
        }
        all
    }
}

/// How many values one may stand in. The reader lets brackets stand 64 deep, and a chain
/// of one operator is gone along and not into. So only a text that is written for it has
/// as many, and past them nothing more is worked out: every use comes from anything.
const DEEPEST: usize = 512;

/// Which failures are taken where one is looked at by itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    None,
    /// `??` takes a failure that says that something is not there, and no other. Which of
    /// the two it is that a value fails with, nothing here tells: so what it may fail on
    /// decides what comes behind it, and is what all of it may fail on as well.
    Absent,
    All,
}

/// What stands around a step or a value, where a failure in it is looked at by itself.
struct Around {
    /// What was before it may have failed on.
    fails: Set,
    takes: Takes,
}

/// Steps that were put off, with the names as they may be when their block is left.
struct Later {
    block: BlockAt,
    decided: Set,
    failed: Set,
    names: Names,
    /// The names as they were looked at last.
    met: Names,
    at: u32,
}

impl Later {
    fn meet(&mut self, names: &Names, by: &Set) {
        if !Rc::ptr_eq(&self.met, names) {
            self.names = meet(&self.names, names, by, self.at);
            self.met = names.clone();
        }
    }
}

/// What a use of an action gave.
struct Gave {
    of: Of,
    /// What decides whether it failed.
    failed: Set,
    /// What it was asked with, which the message of its failure may say.
    asked: Set,
}

pub(super) struct Walk<'t, 'a> {
    pub(super) form: u32,
    pub(super) table: &'t mut Table<'a>,
    pub(super) host: &'a Host,
    /// What is known of the others that it uses. One that is not there yet is one that
    /// reaches this one, and is gone through again until no more is known.
    pub(super) known: &'t HashMap<Unit, Rc<Whole>>,
    pub(super) found: Summary,
    around: Vec<Around>,
    /// How many values stand around the one that is looked at.
    depth: usize,
    /// The places of the uses that were found, in the order in which they were.
    asks: Vec<Place>,
    /// What was put off so far by the blocks around.
    later: Vec<Later>,
    /// For each loop around, what the names held where a `break` or a `continue` left its
    /// steps.
    left: Vec<Option<Names>>,
}

/// Works out one of the three from what is known of those that it uses.
pub(super) fn whole<'a>(
    unit: Unit,
    table: &mut Table<'a>,
    host: &'a Host,
    known: &HashMap<Unit, Rc<Whole>>,
) -> Whole {
    let forms = table.forms;
    let row = |row: &Row| (row.slots, Body::Value(row.value));
    let (slots, body) = match unit {
        Unit::Action(form, at) => {
            let action = &forms[form as usize].actions[at as usize];
            (action.slots, Body::Steps(action.block))
        }
        Unit::Function(form, at) => {
            let function = &forms[form as usize].functions[at as usize];
            (function.slots, function.body)
        }
        Unit::Let(form, at) => row(&forms[form as usize].lets[at as usize].1),
    };
    let params = unit.params(forms);
    let mut one = |slots: u32, body: Body, params: usize| {
        let mut walk = Walk::new(unit.file(), table, host, known);
        let mut now = Now::with_slots(slots);
        for at in 0..params as u32 {
            let of = walk.table.source(Base::Param(at));
            now.name(at, of, 0);
        }
        let by = Set::default();
        match body {
            Body::Value(value) => walk.found.gives = walk.value(value, &by, &mut now),
            Body::Steps(block) => walk.block(block, &by, &mut now),
        }
        let mut found = walk.found;
        found.fails.add(&now.fails);
        either(&mut found.raises, now.raised.as_ref());
        found
    };
    let own = one(slots, body, params.len());
    let defaults = params.iter().map(|param| {
        let (slots, body) = row(param.default.as_ref()?);
        Some(one(slots, body, 0))
    });
    let defaults = defaults.collect();
    Whole { own, defaults }
}

impl<'t, 'a> Walk<'t, 'a> {
    pub(super) fn new(
        form: u32,
        table: &'t mut Table<'a>,
        host: &'a Host,
        known: &'t HashMap<Unit, Rc<Whole>>,
    ) -> Self {
        Self {
            form,
            table,
            host,
            known,
            found: Summary::default(),
            around: Vec::new(),
            depth: 0,
            asks: Vec::new(),
            later: Vec::new(),
            left: Vec::new(),
        }
    }

    fn form(&self) -> &'a Form {
        &self.table.forms[self.form as usize]
    }

    /// What a step before may have failed on, whoever takes it.
    fn failed_before(&self, now: &Now) -> Set {
        let mut all = now.fails.clone();
        for around in &self.around {
            all.add(&around.fails);
        }
        all
    }

    /// Uses the condition of a rule, and gives what decides whether it holds. One that
    /// fails does not hold, and ends no run.
    pub(super) fn condition(&mut self, when: &Summary, args: &[Of]) -> Set {
        let (mut now, by) = (Now::default(), Set::default());
        let (holds, failed) = self.apart(Takes::All, &by, &mut now, |walk, now| {
            walk.enter(when, args, &by, now).0
        });
        holds.all().with(&failed)
    }

    /// Goes through something whose failures are looked at by themselves, and gives what
    /// those are of as well. One that is not taken is one of what stands around it.
    fn apart<T>(
        &mut self,
        takes: Takes,
        by: &Set,
        now: &mut Now,
        through: impl FnOnce(&mut Self, &mut Now) -> T,
    ) -> (T, Set) {
        let here = now.here(by);
        let come = std::mem::replace(&mut now.come, here.clone());
        let before = now.failed();
        let (fails, raised) = (std::mem::take(&mut now.fails), now.raised.take());
        self.around.push(Around {
            fails: before,
            takes,
        });
        let of = through(self, now);
        self.around.pop();
        now.come = come;
        let failed = now.failed();
        if takes == Takes::All {
            (now.fails, now.raised) = (fails, raised);
        } else {
            now.come_to(&here.without(&now.come), &fails);
            either(&mut now.raised, raised.as_ref());
        }
        (of, failed)
    }

    /// Notes a use that is listed. `fails` is what may fail before it in what is used
    /// here and stands at none of the steps of this one.
    fn ask(&mut self, place: Place, args: Vec<Argument>, by: &Set, fails: &Set, now: &Now) {
        let mut by = now.here(by);
        // An argument before it may have ended in the `fail` of a function as well.
        let mut fails = fails.clone().with(&now.failed());
        for around in self.around.iter().rev() {
            if around.takes == Takes::None {
                fails.add(&around.fails);
                continue;
            }
            // The run goes on behind a failure that is taken, without this use.
            if holds(Way::Taken) {
                by.add(&fails);
            }
            fails.clone_from(&around.fails);
        }
        let asked = self.found.asked.entry(place).or_default();
        for (name, from, decided) in args {
            let known = asked.args.entry(name).or_default();
            known.0.add(&from);
            known.1.add(&decided);
        }
        asked.by.add(&by);
        asked.fails.add(&fails);
        self.asks.push(place);
        self.table.spend(1);
    }

    /// The uses that were found since then may be made again, where these decide it: for
    /// the next element of a list, or once more after a failure.
    fn again(&mut self, since: usize, by: &Set, fails: &Set, now: &Now) {
        if !holds(Way::Again) {
            return;
        }
        let mut places = self.asks.split_off(since);
        places.sort();
        places.dedup();
        for place in places {
            self.ask(place, Vec::new(), by, fails, now);
        }
    }

    /// Uses another of the three with these arguments. Gives what it gives, and what
    /// decides whether it fails.
    pub(super) fn enter(
        &mut self,
        of: &Summary,
        args: &[Of],
        by: &Set,
        now: &mut Now,
    ) -> (Of, Set) {
        for (place, asked) in &of.asked {
            let mut given = Vec::new();
            for (name, (from, decided)) in &asked.args {
                let (from, decided) = self.table.put(from, decided, args);
                given.push((name.clone(), from, decided));
            }
            let decided = self.table.put_by(&asked.by, args).with(by);
            let fails = self.table.put_by(&asked.fails, args);
            self.ask(*place, given, &decided, &fails, now);
        }
        let here = now.here(by);
        for (keep, (from, decided)) in &of.keeps {
            let (from, decided) = self.table.put(from, decided, args);
            let decided = decided.with(&here).with(&self.failed_before(now));
            self.kept(*keep, &from, &decided);
        }
        let mut failed = self.table.put_by(&of.fails, args);
        now.risk(&failed, by);
        if let Some(raises) = &of.raises {
            let raises = self
                .table
                .put_by(raises, args)
                .with(&here.without(&now.come));
            failed.add(&raises);
            either(&mut now.raised, Some(&raises));
        }
        if let Some(stops) = &of.stops {
            let stops = self.table.put_by(stops, args).with(&here);
            now.after.add(&stops);
            either(&mut self.found.stops, Some(&stops));
        }
        let said = self.table.put_by(&of.said, args);
        self.found.said.add(&said);
        (self.table.put_of(&of.gives, args), failed)
    }

    fn kept(&mut self, keep: (u32, u32), from: &Set, by: &Set) {
        let known = self.found.keeps.entry(keep).or_default();
        known.0.add(from);
        known.1.add(by);
    }

    /// Whether the text says of a value that it fits what a parameter takes. One that
    /// does not is a failure.
    fn always_fits(&self, at: At, schema: Option<&Schema>) -> bool {
        let Some(schema) = schema.filter(|schema| !schema.takes_all()) else {
            return true;
        };
        let form = self.form();
        let of_kind = |kind| schema.takes_all_of(kind);
        match &form.nodes[at as usize] {
            // The reader holds a value that is written against what is taken.
            Node::Constant(_) => true,
            Node::TextWith(_) => of_kind(Kinds::TEXT),
            Node::List(items) => {
                let element = schema.items.as_deref();
                let mut items = items.iter();
                schema.kinds.has(Kinds::ARRAY)
                    && schema.one_of.is_none()
                    && items.all(|item| self.always_fits(*item, element))
            }
            _ => match form.kinds[at as usize] {
                Known::Int => of_kind(Kinds::INTEGER),
                Known::Bool => of_kind(Kinds::BOOLEAN),
                Known::Num => of_kind(Kinds::NUM),
                Known::Any => false,
            },
        }
    }

    /// A use of a function or of a `let` of a file.
    fn unit(&mut self, unit: Unit, args: &[Option<At>], by: &Set, now: &mut Now) -> Of {
        let used = self.known.get(&unit).cloned().unwrap_or_default();
        let (given, _) = self.arguments(unit, &used, args, by, now);
        self.enter(&used.own, &given, by, now).0
    }

    /// The arguments of a use of one of the three, and all that they come from. One that
    /// is left out has the value after the `=` of its parameter.
    fn arguments(
        &mut self,
        unit: Unit,
        used: &Whole,
        args: &[Option<At>],
        by: &Set,
        now: &mut Now,
    ) -> (Vec<Of>, Set) {
        let params = unit.params(self.table.forms);
        let mut given = Vec::new();
        let mut asked = Set::default();
        for (at, arg) in args.iter().enumerate() {
            let of = match arg {
                Some(value) => self.value(*value, by, now),
                None => match used.defaults.get(at) {
                    Some(Some(default)) if holds(Way::Default) => {
                        self.enter(default, &[], by, now).0
                    }
                    _ => Of::default(),
                },
            };
            asked.add(&of.all());
            let schema = params.get(at).and_then(|param| param.schema.as_ref());
            if arg.is_some_and(|arg| !self.always_fits(arg, schema)) {
                now.risk(&of.all(), by);
            }
            given.push(of);
        }
        (given, asked)
    }

    /// A fact that is read, and what it gives.
    fn fact(&mut self, fact: u32, args: &'a [At], start: u32, by: &Set, now: &mut Now) -> Of {
        let form = self.form();
        let name = &*form.facts[fact as usize];
        let of = match self.host.fact(name) {
            Mounted::Here(of) => Some(of),
            _ => None,
        };
        let params = of.and_then(|of| of.params.as_ref());
        let mut given = Vec::new();
        for (number, at) in args.iter().enumerate() {
            let value = self.value(*at, by, now);
            if form.leaves_out(*at) {
                continue;
            }
            let param = params.and_then(|params| params.properties.get(number));
            if !self.always_fits(*at, param.map(|(_, schema)| schema)) {
                now.risk(&value.all(), by);
            }
            let name = param.map_or_else(|| (number + 1).to_string(), |(name, _)| name.to_string());
            given.push((Rc::from(name), value.all_from(), value.all_by()));
        }
        let names = given.iter().map(|(name, ..)| &**name);
        let is_listed = of.is_some_and(|of| !of.effect.of_use(params, names).is_empty());
        let place = (self.table.first(self.form), start);
        self.table.stand.insert(place, Stands::Fact(fact, args));
        let source = self.table.source(Base::Fact(place.0, start));
        self.asked((self.form, start), is_listed, given, source, by, now)
    }

    /// Notes a use of the host, and gives what it gives. A use that is not listed has no
    /// line at which it stands what it was asked with, so that goes with its answer.
    fn asked(
        &mut self,
        place: Place,
        is_listed: bool,
        given: Vec<Argument>,
        mut gives: Of,
        by: &Set,
        now: &mut Now,
    ) -> Of {
        if is_listed {
            self.ask(place, given, by, &Set::default(), now);
        } else if holds(Way::Asked) {
            for (_, from, decided) in &given {
                gives.from.add(from);
                gives.by.add(decided);
            }
        }
        // Whether it goes well is part of what the host answers.
        now.risk(&gives.itself(), by);
        gives
    }

    fn all_of(&mut self, nodes: &[At], by: &Set, now: &mut Now) -> Of {
        let mut all = Of::default();
        for node in nodes {
            let of = self.value(*node, by, now);
            all.take_in(&of);
        }
        all
    }

    /// What an operation computes from these, on which it may fail.
    fn computed(&mut self, nodes: &[At], by: &Set, now: &mut Now) -> Of {
        let all = self.all_of(nodes, by, now);
        now.risk(&all.all(), by);
        all
    }

    /// `a + b`: of two lists, the elements of both.
    fn joined(first: &Of, second: &Of) -> Of {
        if matches!(first.inner, Inner::List(_)) || matches!(second.inner, Inner::List(_)) {
            let element = Table::element(first).or(&Table::element(second));
            let from = first.whole().with(&second.whole());
            let by = first.by.clone().with(&second.by);
            return Of::plain(from, by).holding(Inner::List(Rc::new(element)));
        }
        let mut both = first.folded();
        both.take_in(second);
        both
    }

    pub(super) fn value(&mut self, at: At, by: &Set, now: &mut Now) -> Of {
        self.table.spend(1);
        if self.depth == DEEPEST {
            self.table.spend_all();
        }
        if self.table.is_spent() {
            return Of::any();
        }
        self.depth += 1;
        let of = self.computed_by(at, by, now);
        self.depth -= 1;
        self.table.spend(of.weight());
        of
    }

    /// The left ends of a chain, `a + b + c` or `a ?? b ?? c`, which goes on for as long
    /// as a file is: what the first of all is, and after it the right side of each link.
    fn chain(&self, at: At, link: impl Fn(&'a Node) -> Option<(At, At)>) -> (At, Vec<At>) {
        let form = self.form();
        let (mut first, mut rest) = (at, Vec::new());
        while let Some((left, right)) = link(&form.nodes[first as usize]) {
            first = left;
            rest.push(right);
        }
        rest.reverse();
        (first, rest)
    }

    fn computed_by(&mut self, at: At, by: &Set, now: &mut Now) -> Of {
        let form = self.form();
        match &form.nodes[at as usize] {
            Node::Constant(_) | Node::Unbuilt(_) => Of::default(),
            Node::Slot(slot) => now.names[*slot as usize].of.clone(),
            Node::FileLet { form, number } => self.unit(Unit::Let(*form, *number), &[], by, now),
            Node::Kept { keep, .. } => {
                let file = self.table.first(self.form);
                self.table.source(Base::Keep(file, *keep))
            }
            Node::Fact { fact, args } => {
                self.fact(*fact, args, form.spans[at as usize].start, by, now)
            }
            Node::Index { .. } => {
                let (first, keys) = self.chain(at, |node| match node {
                    Node::Index { base, key } => Some((*base, *key)),
                    _ => None,
                });
                let mut of = self.value(first, by, now);
                for key in keys {
                    of = match &form.nodes[key as usize] {
                        Node::Constant(Value::Text(name)) => self.table.field(&of, name.as_str()),
                        Node::Constant(_) => Table::element(&of),
                        _ => {
                            let key = self.value(key, by, now);
                            // Which field it is, no text says: it is one of them.
                            let mut part = Table::element(&of);
                            part.take_in(&key);
                            part
                        }
                    };
                    // Whether it is there is what the part says as well.
                    now.risk(&of.itself(), by);
                }
                of
            }
            Node::Default { .. } => {
                let (first, rest) = self.chain(at, |node| match node {
                    Node::Default { first, second, .. } => Some((*first, *second)),
                    _ => None,
                });
                let Some((last, rest)) = rest.split_last() else {
                    return self.value(first, by, now);
                };
                let (one, failed) = self.apart(Takes::Absent, by, now, |walk, now| {
                    let mut one = walk.value(first, by, now);
                    for second in rest {
                        let failed = now.failed();
                        let (other, decided) = walk.behind(&one, &failed, *second, by, now);
                        one = one.or(&other).decided(&decided);
                    }
                    one
                });
                let (other, decided) = self.behind(&one, &failed, *last, by, now);
                one.or(&other).decided(&decided)
            }
            Node::And { .. } | Node::Or { .. } => {
                let is_and = matches!(form.nodes[at as usize], Node::And { .. });
                let (first, rest) = self.chain(at, |node| match node {
                    Node::And { first, second } if is_and => Some((*first, *second)),
                    Node::Or { first, second } if !is_and => Some((*first, *second)),
                    _ => None,
                });
                let mut one = self.truth(first, by, now);
                for second in rest {
                    let decided = one.all();
                    let other = self.truth(second, &by.clone().with(&decided), now);
                    one = one.or(&other).decided(&decided);
                }
                one
            }
            Node::Equal { left, right, .. } => self.all_of(&[*left, *right], by, now),
            Node::Order { left, right, .. }
            | Node::In { left, right, .. }
            | Node::Starts { left, right, .. }
            | Node::StarsOf { left, right } => self.computed(&[*left, *right], by, now),
            Node::Not { value, .. } => self.truth(*value, by, now).folded(),
            Node::Stars { left, .. } | Node::Matches { left, .. } | Node::Negative(left) => {
                self.computed(&[*left], by, now)
            }
            Node::Arithmetic { .. } => {
                let mut operators = Vec::new();
                let (first, rest) = {
                    let form = self.form();
                    let (mut first, mut rest) = (at, Vec::new());
                    while let Node::Arithmetic {
                        operator,
                        left,
                        right,
                    } = &form.nodes[first as usize]
                    {
                        first = *left;
                        operators.push(*operator);
                        rest.push(*right);
                    }
                    (first, rest)
                };
                let mut one = self.value(first, by, now);
                for (right, operator) in rest.into_iter().zip(operators).rev() {
                    let other = self.value(right, by, now);
                    now.risk(&one.itself().with(&other.itself()), by);
                    one = if matches!(operator, Operator::Add) {
                        Self::joined(&one, &other)
                    } else {
                        let mut both = one.folded();
                        both.take_in(&other);
                        both
                    };
                }
                one
            }
            Node::If { .. } => {
                // An `else if` goes on for as long as a file is as well.
                let mut inside = by.clone();
                let mut arms = Vec::new();
                let mut last = at;
                while let Node::If {
                    test,
                    then,
                    otherwise,
                } = &form.nodes[last as usize]
                {
                    let test = self.tested(*test, &inside, now);
                    inside.add(&test);
                    arms.push((self.value(*then, &inside, now), test));
                    last = *otherwise;
                }
                let mut one = self.value(last, &inside, now);
                for (then, test) in arms.into_iter().rev() {
                    one = then.or(&one).decided(&test);
                }
                one
            }
            Node::List(items) => {
                let mut items = items.iter();
                let first = items.next().map(|item| self.value(*item, by, now));
                let mut element = first.unwrap_or_default();
                for item in items {
                    let item = self.value(*item, by, now);
                    element = element.or(&item);
                }
                Of::list(element)
            }
            Node::Record(fields) => {
                let mut known: BTreeMap<Rc<str>, Of> = BTreeMap::new();
                let mut whole = Of::default();
                for (key, value) in fields {
                    match key {
                        FieldKey::Name(name) => {
                            let value = self.value(*value, by, now);
                            known.insert(name.as_str().into(), value);
                        }
                        FieldKey::Computed(key) => {
                            let key = self.value(*key, by, now);
                            now.risk(&key.all(), by);
                            whole.take_in(&key);
                            let value = self.value(*value, by, now);
                            whole.take_in(&value);
                        }
                    }
                }
                whole.or(&Of::record(known))
            }
            Node::TextWith(parts) => {
                let values = parts.iter().filter_map(|part| match part {
                    Part::Value(value) => Some(*value),
                    Part::Text(_) => None,
                });
                let values: Vec<At> = values.collect();
                self.computed(&values, by, now)
            }
            Node::Search {
                quantity,
                slot,
                list,
                filter,
            } => {
                let list = self.value(*list, by, now);
                now.risk(&list.itself(), by);
                let element = Table::element(&list);
                now.name(*slot, element.clone(), 0);
                let mut decided = list.itself();
                let ends = *quantity != Quantity::Count;
                let test = self.filtered(*filter, ends, &mut decided, by, now);
                match quantity {
                    Quantity::First => {
                        // It fails where it finds none.
                        now.risk(&decided, by);
                        element.decided(&decided)
                    }
                    Quantity::Any | Quantity::All | Quantity::Count => {
                        let mut found = Of::plain(list.itself(), list.by.clone());
                        found.take_in(&test);
                        found
                    }
                }
            }
            Node::Build {
                key,
                value,
                slot,
                list,
                filter,
                take,
            } => {
                let list = self.value(*list, by, now);
                now.risk(&list.itself(), by);
                let mut decided = list.itself();
                if let Some(take) = take {
                    let inside = by.clone().with(&decided);
                    let take = self.value(*take, &inside, now).all();
                    now.risk(&take, &inside);
                    decided.add(&take);
                }
                now.name(*slot, Table::element(&list), 0);
                let since = self.asks.len();
                self.filtered(*filter, take.is_some(), &mut decided, by, now);
                let inside = by.clone().with(&decided);
                let key = key.map(|key| self.value(key, &inside, now));
                if let Some(key) = &key {
                    now.risk(&key.all(), &inside);
                }
                let value = self.value(*value, &inside, now);
                // An element before may have failed, and then the next has no turn.
                self.again(since, &inside, &Set::default(), now);
                match key {
                    None => Of::list(value),
                    Some(key) => {
                        let mut whole = key.folded();
                        whole.take_in(&value);
                        whole
                    }
                }
                .decided(&decided)
            }
            Node::Let { .. } => {
                let mut last = at;
                while let Node::Let { slot, value, then } = &form.nodes[last as usize] {
                    let of = self.value(*value, by, now);
                    now.name(*slot, of, 0);
                    last = *then;
                }
                self.value(last, by, now)
            }
            Node::Call {
                function,
                args,
                by: given,
            } => {
                let values: Vec<Of> = args.iter().map(|at| self.value(*at, by, now)).collect();
                let given = given.map(|given| (given.slot, given.value));
                let key = args.get(1).map(|key| &form.nodes[*key as usize]);
                self.function(*function, &values, given, key, by, now)
            }
            Node::CallFile {
                form,
                function,
                args,
            } => self.unit(Unit::Function(*form, *function), args, by, now),
            // What it gives has all of it from the value, and fails where that does not fit.
            Node::Read { value, .. } => {
                let whole = self.all_of(&[*value], by, now);
                now.risk(&whole.all(), by);
                whole
            }
            Node::Pattern {
                text,
                new,
                exactly,
                each,
                ..
            } => {
                let mut whole = self.all_of(&[*text], by, now);
                for given in [new, exactly].into_iter().flatten() {
                    let given = self.value(*given, by, now);
                    whole.take_in(&given);
                }
                if let Some(each) = each {
                    now.name(each.slot, whole.clone(), 0);
                    let given = self.given(each.value, &whole.all(), by, now);
                    whole.take_in(&given);
                }
                now.risk(&whole.all(), by);
                whole
            }
        }
    }

    /// The right side of a `??`, and what decides whether it is come to: what the left
    /// side is, and what that failed on.
    fn behind(&mut self, one: &Of, failed: &Set, second: At, by: &Set, now: &mut Now) -> (Of, Set) {
        let decided = failed.clone().with(&one.all());
        let other = self.value(second, &by.clone().with(&decided), now);
        (other, decided)
    }

    /// What a test decides. One that is no `true` and no `false` is a failure.
    fn tested(&mut self, test: At, by: &Set, now: &mut Now) -> Set {
        self.truth(test, by, now).all()
    }

    fn truth(&mut self, test: At, by: &Set, now: &mut Now) -> Of {
        let of = self.value(test, by, now);
        if self.form().kinds[test as usize] != Known::Bool {
            now.risk(&of.all(), by);
        }
        of
    }

    /// A function that was written for the elements of a list, where these decide how
    /// many there are.
    fn given(&mut self, value: At, decided: &Set, by: &Set, now: &mut Now) -> Of {
        let inside = by.clone().with(decided);
        let since = self.asks.len();
        let of = self.value(value, &inside, now);
        self.again(since, &inside, &Set::default(), now);
        of
    }

    /// A use of a function of the language.
    fn function(
        &mut self,
        function: u32,
        values: &[Of],
        given: Option<(u32, At)>,
        key: Option<&Node>,
        by: &Set,
        now: &mut Now,
    ) -> Of {
        let mut whole = Of::default();
        for value in values {
            whole.take_in(value);
        }
        // What two elements are compared by, where that is a part of them.
        let mut compared = None;
        if let (Some((slot, value)), Some(first)) = (given, values.first()) {
            now.name(slot, Table::element(first), 0);
            let of = self.given(value, &first.itself(), by, now);
            whole.take_in(&of);
            compared = Some(of.all());
        } else if let (Some(first), Some(Node::Constant(Value::Text(key)))) = (values.first(), key)
        {
            let element = Table::element(first);
            let part = key
                .as_str()
                .split('.')
                .fold(element, |of, name| self.table.field(&of, name));
            compared = Some(part.all());
        }
        now.risk(&whole.all(), by);
        let name = FUNCTIONS[function as usize].name;
        // How many elements a list has is a value here: what decided it is what the
        // number is computed from.
        if name == "len" {
            let decided = std::mem::take(&mut whole.by);
            whole.from.add(&decided);
        }
        // What gives the elements that it is given keeps their parts apart.
        let gives_elements = matches!(
            name,
            "sort" | "unique" | "slice" | "reverse" | "random.order"
        );
        let first = values.first().filter(|_| gives_elements);
        let Some(first) = first.filter(|first| first.inner != Inner::Plain) else {
            return whole;
        };
        let mut rest = Of::default();
        for value in &values[1..] {
            rest.take_in(value);
        }
        let mut kept = first.clone();
        match name {
            // What is compared decides which element stands where, and of two that are
            // equal which is kept.
            "sort" | "unique" => {
                kept.by.add(&rest.all());
                kept.by.add(&compared.unwrap_or_else(|| whole.all()));
            }
            // So does the seed.
            "random.order" => kept.by.add(&rest.all()),
            _ => kept.take_in(&rest),
        }
        kept
    }

    /// Does the steps of a block, which `by` decides of.
    pub(super) fn block(&mut self, at: BlockAt, by: &Set, now: &mut Now) {
        let block = &self.form().blocks[at as usize];
        let open = self.later.len();
        for (step, span) in block.steps.iter().zip(&block.spans) {
            self.table.spend(1);
            if self.table.is_spent() {
                break;
            }
            if let Step::Defer(block) = step {
                self.later.push(Later {
                    block: *block,
                    decided: now.here(by),
                    failed: self.failed_before(now),
                    names: now.names.clone(),
                    met: now.names.clone(),
                    at: span.start,
                });
                continue;
            }
            self.step(step, span.start, by, now);
            if self.later.is_empty() {
                continue;
            }
            // A failure or a `return` of a block inside leaves this one as well.
            let left = now.here(by).with(&self.failed_before(now));
            self.table.spend(self.later.len() * now.names.len());
            for later in &mut self.later {
                later.meet(&now.names, &left);
            }
        }
        while self.later.len() > open {
            let later = self.later.pop().expect("one that was put off");
            if !self.table.is_spent() {
                self.put_off(later, now);
            }
        }
    }

    /// Does what was put off, at the end of its block.
    fn put_off(&mut self, later: Later, now: &mut Now) {
        let reached = later.decided.clone().with(&later.failed);
        let mut end = Now {
            names: later.names,
            fails: later.failed,
            ..Now::default()
        };
        self.block(later.block, &later.decided, &mut end);
        now.risk(&end.fails, &reached);
        // The one that was reached before it is done after it.
        self.table.spend((1 + self.later.len()) * end.names.len());
        for later in &mut self.later {
            later.meet(&end.names, &reached);
        }
        // It is done as well where a `break` or a `continue` left the block.
        if let Some(Some(left)) = self.left.last_mut() {
            *left = meet(left, &end.names, &reached, later.at);
        }
        let names = Now {
            names: end.names,
            ..Now::default()
        };
        *now = now.or(&names, &reached, later.at);
    }

    /// What a test says that is read again and again until it is met or `limit` ends it:
    /// what it says once decides whether it is read once more.
    fn read_again(&mut self, test: At, limit: &Set, by: &Set, now: &mut Now) -> Set {
        let since = self.asks.len();
        let says = self.tested(test, by, now);
        let next = by.clone().with(&says).with(limit);
        self.again(since, &next, &Set::default(), now);
        says
    }

    /// A block that may be done or not, as these decide, and which leaves the names as
    /// they were where it is not.
    fn maybe(&mut self, block: BlockAt, by: &Set, decided: &Set, at: u32, now: &mut Now) {
        let mut inside = now.clone();
        self.block(block, &by.clone().with(decided), &mut inside);
        self.table.spend(now.names.len());
        *now = now.or(&inside, decided, at);
    }

    /// What a `where` says, which decides beside what decides already. Where it ends the
    /// list, what it says of one element decides whether the next has its turn.
    fn filtered(
        &mut self,
        filter: Option<At>,
        ends: bool,
        decided: &mut Set,
        by: &Set,
        now: &mut Now,
    ) -> Of {
        let Some(filter) = filter else {
            return Of::default();
        };
        let inside = by.clone().with(decided);
        let since = self.asks.len();
        let test = self.truth(filter, &inside, now);
        let says = test.all();
        let next = if ends { inside.with(&says) } else { inside };
        self.again(since, &next, &Set::default(), now);
        decided.add(&says);
        test
    }

    /// Does a block again and again until nothing more is known of the names. `begin`
    /// says what decides that it is done once more, and gives the element its name.
    fn looped(
        &mut self,
        block: BlockAt,
        by: &Set,
        at: u32,
        now: &mut Now,
        mut begin: impl FnMut(&mut Self, &mut Now, &Set) -> Set,
    ) {
        let around = std::mem::take(&mut now.inside);
        let outer = by.clone().with(&around);
        while !self.table.is_spent() {
            let mut each = now.clone();
            let mut decided = begin(self, &mut each, &outer);
            self.raised(&mut each);
            self.left.push(None);
            self.block(block, &outer.clone().with(&decided), &mut each);
            if let Some(names) = self.left.pop().flatten() {
                // A name holds what it held where the steps were left.
                self.table.spend(names.len());
                each.names = meet(&each.names, &names, &each.inside, at);
            }
            decided.add(&each.inside);
            self.table.spend(1 + now.names.len());
            let next = now.or(&each, &decided, at);
            if next == *now {
                break;
            }
            *now = next;
        }
        now.inside = around;
    }

    /// A loop over the elements of a list, or over those that a fact gives.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is a part of the loop's head"
    )]
    fn elements(
        &mut self,
        list: &Of,
        slot: u32,
        filter: Option<At>,
        take: Option<Set>,
        block: BlockAt,
        start: u32,
        by: &Set,
        now: &mut Now,
    ) {
        let mut first = list.itself();
        if let Some(take) = &take {
            first.add(take);
        }
        let element = Table::element(list);
        self.looped(block, by, start, now, |walk, each, outer| {
            each.name(slot, element.clone(), start);
            let mut decided = first.clone();
            walk.filtered(filter, take.is_some(), &mut decided, outer, each);
            decided
        });
    }

    fn step(&mut self, step: &'a Step, start: u32, by: &Set, now: &mut Now) {
        match step {
            Step::Call(call) => self.call(call, start, by, now),
            Step::Let { slot, value } => {
                let of = self.taken(*value, by, now);
                now.name(*slot, of, start);
            }
            Step::Set {
                slot,
                places,
                add,
                value,
            } => {
                let keys = self.computed(places, by, now);
                let of = self.taken(*value, by, now).decided(&now.inside);
                let held = now.names[*slot as usize].of.clone();
                let place = match places.as_slice() {
                    [place] => match &self.form().nodes[*place as usize] {
                        Node::Constant(Value::Text(name)) => Some(name.as_str()),
                        _ => None,
                    },
                    _ => None,
                };
                let of = match (places.is_empty(), add, place, &held.inner) {
                    (true, false, ..) => of,
                    (true, true, ..) => {
                        now.risk(&held.itself().with(&of.itself()), by);
                        Self::joined(&held, &of)
                    }
                    (_, false, Some(name), Inner::Record(fields)) => {
                        let mut fields = (**fields).clone();
                        fields.insert(name.into(), of);
                        held.clone().holding(Inner::Record(Rc::new(fields)))
                    }
                    _ => {
                        now.risk(&held.itself(), by);
                        let mut whole = held.folded();
                        whole.take_in(&keys);
                        whole.take_in(&of);
                        whole
                    }
                };
                now.name(*slot, of, start);
            }
            Step::Keep {
                keep,
                places,
                value,
                ..
            } => {
                let mut of = self.computed(places, by, now);
                let value = self.taken(*value, by, now);
                of.take_in(&value);
                // A value that is longer than a place keeps is a failure.
                now.risk(&of.from.clone().with(&of.by), by);
                let decided = now.here(by).with(&self.failed_before(now)).with(&of.by);
                let file = self.table.first(self.form);
                self.kept((file, *keep), &of.from, &decided);
            }
            Step::If { arms, otherwise } => {
                let mut decided = Set::default();
                let mut ends: Vec<Now> = Vec::new();
                for (test, block) in arms {
                    let inside = by.clone().with(&decided);
                    decided.add(&self.tested(*test, &inside, now));
                    self.raised(now);
                    let mut inside = now.clone();
                    self.block(*block, &by.clone().with(&decided), &mut inside);
                    ends.push(inside);
                }
                if let Some(block) = otherwise {
                    self.block(*block, &by.clone().with(&decided), now);
                }
                self.table.spend(ends.len() * now.names.len());
                for end in ends {
                    *now = now.or(&end, &decided, start);
                }
            }
            Step::For {
                slot,
                list,
                filter,
                take,
                block,
            } => {
                let list = self.taken(*list, by, now);
                now.risk(&list.itself(), by);
                let inside = by.clone().with(&list.itself());
                let take = take.map(|take| self.bound(take, &inside, now));
                self.elements(&list, *slot, *filter, take, *block, start, by, now);
            }
            Step::ForStream {
                slot,
                fact,
                args,
                filter,
                take,
                block,
            } => {
                let since = self.asks.len();
                let list = self.fact(*fact, args, start, by, now);
                self.raised(now);
                let take = take.map(|take| self.bound(take, by, now));
                if let Some(take) = &take {
                    // Of a stream of which nothing is taken nothing is asked.
                    self.again(since, &by.clone().with(take), &Set::default(), now);
                }
                self.elements(&list, *slot, *filter, take, *block, start, by, now);
            }
            Step::While { test, block } => {
                self.looped(*block, by, start, now, |walk, each, outer| {
                    walk.read_again(*test, &Set::default(), outer, each)
                });
            }
            Step::Wait(time) | Step::Every(time) => {
                let time = self.taken(*time, by, now);
                now.risk(&time.all(), by);
            }
            Step::WaitUntil {
                test,
                limit,
                otherwise,
            } => {
                // The limit is computed first, and no `else` takes a failure of it.
                let limit = self.taken(*limit, by, now).all();
                now.risk(&limit, by);
                let takes = if otherwise.is_some() {
                    Takes::All
                } else {
                    Takes::None
                };
                let ((), failed) = self.apart(takes, by, now, |walk, now| {
                    let decided = walk.read_again(*test, &limit, by, now).with(&limit);
                    // At its limit it fails.
                    now.risk(&decided, by);
                });
                self.raised(now);
                if let Some(Else::Steps {
                    block,
                    failed: slot,
                }) = otherwise
                {
                    now.name(*slot, Of::plain(failed.clone(), Set::default()), start);
                    self.maybe(*block, by, &failed, start, now);
                }
            }
            Step::Defer(_) | Step::Free(_) | Step::Unbuilt(_) => {}
            Step::Return(value) => {
                let of = self.taken(*value, by, now);
                let here = now.here(by);
                self.found.gives = self.found.gives.or(&of.decided(&here));
                now.after.add(&here);
            }
            Step::Stop => {
                let here = now.here(by);
                either(&mut self.found.stops, Some(&here));
                now.after.add(&here);
            }
            Step::Fail(value) => {
                let message = self.taken(*value, by, now).all();
                if !message.is_empty() {
                    // One that is no text is a failure of another kind.
                    now.risk(&message, by);
                }
                self.found.said.add(&message);
                let here = now.here(by);
                either(&mut self.found.raises, Some(&here));
                now.after.add(&here);
            }
            Step::Break | Step::Continue => {
                let here = now.here(by);
                now.inside.add(&here);
                if let Some(left) = self.left.last_mut().filter(|_| holds(Way::Left)) {
                    let names = match left.take() {
                        Some(left) => meet(&left, &now.names, &here, start),
                        None => now.names.clone(),
                    };
                    self.table.spend(names.len());
                    *left = Some(names);
                }
            }
        }
    }

    /// What a number decides that a step has: how many elements it takes.
    fn bound(&mut self, value: At, by: &Set, now: &mut Now) -> Set {
        let bound = self.taken(value, by, now).all();
        now.risk(&bound, by);
        bound
    }

    /// The value of a step. A `fail` of a function that it uses ends the steps.
    fn taken(&mut self, value: At, by: &Set, now: &mut Now) -> Of {
        let of = self.value(value, by, now);
        self.raised(now);
        of
    }

    fn raised(&mut self, now: &mut Now) {
        if let Some(raised) = now.raised.take()
            && holds(Way::Raised)
        {
            now.after.add(&raised);
            either(&mut self.found.raises, Some(&raised));
        }
    }

    /// Makes the uses of a call, one for each element where it has an `each`. Gives what
    /// they give, and what they were asked with.
    fn called(&mut self, call: &'a Call, start: u32, by: &Set, now: &mut Now) -> (Of, Set) {
        let mut inside = by.clone();
        let mut many = None;
        if let Some(each) = &call.each {
            let list = self.value(each.list, by, now);
            now.risk(&list.itself(), by);
            let mut decided = list.itself();
            for node in [each.take, each.most].into_iter().flatten() {
                let inside = by.clone().with(&decided);
                let bound = self.value(node, &inside, now).all();
                now.risk(&bound, &inside);
                decided.add(&bound);
            }
            now.name(each.slot, Table::element(&list), start);
            many = Some(decided);
        }
        let since = self.asks.len();
        if let (Some(each), Some(decided)) = (&call.each, &mut many) {
            self.filtered(each.filter, each.take.is_some(), decided, by, now);
            inside.add(decided);
        }
        let Gave { mut of, asked, .. } = self.used(call, start, &inside, now);
        if let Some(decided) = &many {
            // The next element has its turn after the uses for those before it.
            let raised = now.raised.clone().unwrap_or_default();
            self.again(since, &inside, &raised, now);
            self.kept_again(call, &inside.clone().with(&raised), now);
            of = Of::list(of).decided(decided);
        }
        (of, asked)
    }

    fn call(&mut self, call: &'a Call, start: u32, by: &Set, now: &mut Now) {
        let takes = if call.otherwise.is_some() {
            Takes::All
        } else {
            Takes::None
        };
        let said = std::mem::take(&mut self.found.said);
        // What the call may fail on is looked at by itself.
        let ((of, asked), failed) = self.apart(takes, by, now, |walk, now| {
            walk.called(call, start, by, now)
        });
        let said = std::mem::replace(&mut self.found.said, said);
        if takes == Takes::None {
            self.found.said.add(&said);
            self.raised(now);
            if let Some(slot) = call.result {
                now.name(slot, of, start);
            }
            return;
        }
        // A failure that is taken here kept the action from a `stop` behind it.
        if let Callee::OfFile { form, action, .. } = &call.action
            && let Some(used) = self.known.get(&Unit::Action(*form, *action))
            && used.own.stops.is_some()
        {
            now.after.add(&failed);
            either(&mut self.found.stops, Some(&failed));
        }
        if let Some(slot) = call.result {
            // With an `else`, it is `none` after a failure that was taken.
            now.name(slot, of.decided(&failed), start);
        }
        if let Some(Else::Steps {
            block,
            failed: slot,
        }) = call.otherwise
        {
            let message = asked.with(&failed).with(&said);
            now.name(slot, Of::plain(message, Set::default()), start);
            let failed = if holds(Way::Behind) {
                failed
            } else {
                Set::default()
            };
            self.maybe(block, by, &failed, start, now);
        }
    }

    /// The use of the action of a call, for one element where the call has a list.
    fn used(&mut self, call: &'a Call, start: u32, by: &Set, now: &mut Now) -> Gave {
        // The arguments are computed once, and so is how often it is tried.
        let (since, tries);
        let gave = match &call.action {
            Callee::OfPack { action, args, .. } => {
                let name = &*self.form().pack_actions[*action as usize].name;
                let known = match self.host.action(name) {
                    Mounted::Here(of) => Some(of),
                    _ => None,
                };
                let mut given: Vec<Argument> = Vec::new();
                let mut asked = Set::default();
                for (name, at) in args {
                    let of = self.value(*at, by, now);
                    asked.add(&of.all());
                    let mut params = known.iter().flat_map(|of| &of.params.properties);
                    let schema = params.find(|(param, _)| param == name.as_str());
                    if !self.always_fits(*at, schema.map(|(_, schema)| schema)) {
                        now.risk(&of.all(), by);
                    }
                    given.push((name.as_str().into(), of.all_from(), of.all_by()));
                }
                (since, tries) = self.tries(call, by, now);
                let is_listed = known.is_some_and(|of| {
                    let given = args.iter().map(|(name, _)| name.as_str());
                    crate::effects::is_listed(&of.does(given))
                });
                let file = self.table.first(self.form);
                self.table.stand.insert((file, start), Stands::Action(name));
                let source = self.table.source(Base::Call(file, start));
                let by = by.clone().with(&tries);
                let of = self.asked((self.form, start), is_listed, given, source, &by, now);
                Gave {
                    failed: of.itself(),
                    of,
                    asked,
                }
            }
            Callee::OfFile { form, action, args } => {
                let unit = Unit::Action(*form, *action);
                let used = self.known.get(&unit).cloned().unwrap_or_default();
                let (given, asked) = self.arguments(unit, &used, args, by, now);
                (since, tries) = self.tries(call, by, now);
                let by = by.clone().with(&tries);
                let (of, failed) = self.enter(&used.own, &given, &by, now);
                Gave { of, failed, asked }
            }
        };
        if let Some(retry) = &call.retry {
            // It is used again where it failed, after the wait.
            let next = by.clone().with(&tries).with(&gave.failed);
            if let Some(wait) = retry.wait {
                let wait = self.value(wait, &next, now);
                now.risk(&wait.all(), &next);
            }
            let raised = now.raised.clone().unwrap_or_default();
            self.again(since, &next, &raised, now);
            self.kept_again(call, &next.with(&raised), now);
        }
        gave
    }

    /// What the action of a call does to the values that a file keeps, it does again with
    /// the next use: how often is decided by whether the uses before go well.
    fn kept_again(&mut self, call: &Call, by: &Set, now: &Now) {
        let Callee::OfFile { form, action, .. } = &call.action else {
            return;
        };
        let used = self.known.get(&Unit::Action(*form, *action)).cloned();
        let Some(used) = used.filter(|_| holds(Way::Again)) else {
            return;
        };
        let decided = now.here(by).with(&self.failed_before(now));
        self.table.spend(used.own.keeps.len());
        for keep in used.own.keeps.keys() {
            self.kept(*keep, &Set::default(), &decided);
        }
    }

    /// How often a call tries again, and where the uses begin that it may make again.
    fn tries(&mut self, call: &Call, by: &Set, now: &mut Now) -> (usize, Set) {
        let mut tries = Set::default();
        if let Some(retry) = &call.retry
            && let Tries::Value(times) = &retry.times
        {
            tries = self.value(*times, by, now).all();
            now.risk(&tries, by);
        }
        (self.asks.len(), tries)
    }
}

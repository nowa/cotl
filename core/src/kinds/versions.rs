//! What is known in a function where more is known of what a use gives it than its head
//! says.
//!
//! Most heads name no type. Then a function that is given ints by every use would compute
//! with values of any kind, though each use knows better. So a use that gives an `int` or a
//! `bool` to a parameter that takes any value asks for a version of the function: what is
//! known of each value in it, with that. Uses that give the same share one, and a function has
//! [`MOST_VERSIONS`] of them at the most, beside what is known for any use.
//!
//! What a version gives says more of the values in the unit that uses it, and those may say
//! more of what other uses give. So the versions are worked out together with the file:
//! [`Together`] goes on with one after the other until nothing changes. Each is the rules of
//! one function, which are the only ones that write what is known of its nodes and of its
//! names. While they are gone through, those of the version lie where those of the file lay.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ops::Range;

use super::{Counted, Known, SoFar, either, of_param};
use crate::flow::{Flow, Readers, Write};
use crate::form::{At, Function, Param};
use crate::pack::Kinds as Types;
use crate::tables::HashMap;

/// How many versions of a function there are at the most. A use that would need one more
/// has what is known for any use.
pub(crate) const MOST_VERSIONS: usize = 4;

/// How many parameters a function with versions has at the most. What a use costs while a
/// file is read does not grow further with the head of its function.
const WIDEST: usize = 16;

/// How much the turns of the versions take at the most, for each rule of the file. A turn takes
/// one, and one for each eight values that it puts in their place.
const TURNS: usize = 8;

/// The file itself, among what is worked out, beside the versions by their numbers.
const FILE: u32 = u32::MAX;

/// What is known of what each parameter of a function holds. Behind the last it says nothing.
pub(crate) type OfParams = [Known; WIDEST];

/// What is known in a function that is given so much.
#[derive(Debug)]
pub(crate) struct Version {
    /// What is known of what each parameter holds.
    pub(crate) given: OfParams,
    /// The nodes of the function of which something else is known than for any use.
    pub(crate) nodes: Vec<(At, Known)>,
    /// What is known of each slot.
    pub(crate) slots: Vec<Known>,
    /// What is known of the value that it gives.
    pub(crate) gives: Known,
}

/// The versions of a function. Most functions have none, and a file may have many functions: one
/// without a version keeps a word for them, and nothing on the heap.
#[derive(Debug, Default)]
pub(crate) struct Versions(#[expect(clippy::box_collection)] Option<Box<Vec<Version>>>);

impl Versions {
    /// One more, behind the others.
    pub(crate) fn push(&mut self, version: Version) {
        let of = self.0.get_or_insert_default();
        // Most functions that have one have no other.
        of.reserve_exact(1);
        of.push(version);
    }
}

impl std::ops::Deref for Versions {
    type Target = [Version];

    fn deref(&self) -> &[Version] {
        self.0.as_ref().map_or(&[], |of| of)
    }
}

/// What a use of a function gives it.
pub(crate) enum OfUse {
    /// Nothing is known yet of one of the values.
    NotYet,
    /// No more than its head says.
    AsAny,
    More(OfParams),
}

/// Whether a use of a function may ask for a version of it: more may be known of one of its
/// parameters in one use than in any.
pub(crate) fn has_versions(function: &Function) -> bool {
    let params = &function.params;
    params.len() <= WIDEST
        && params
            .iter()
            .any(|it| takes(it, Types::INTEGER) || takes(it, Types::BOOLEAN))
}

/// Whether a parameter takes values of a kind as they are, and values of another too.
fn takes(param: &Param, kind: Types) -> bool {
    // One whose value is read as a record or as a list of a type takes no int and no bool.
    of_param(param) == Known::Any && param.schema.as_ref().is_none_or(|it| it.takes_all_of(kind))
}

/// What a use gives a function, by what is known of its arguments. For one that is left out
/// the value after `=` is known.
pub(crate) fn of_use(
    function: &Function,
    args: &[Option<At>],
    known: impl Fn(At) -> SoFar,
    of_default: impl Fn(At) -> SoFar,
) -> OfUse {
    if !has_versions(function) {
        return OfUse::AsAny;
    }
    let held = |at: usize, param: &Param| -> SoFar {
        if of_param(param) != Known::Any {
            return Some(of_param(param));
        }
        let given = match (args.get(at).copied().flatten(), &param.default) {
            (Some(arg), _) => known(arg)?,
            (None, Some(row)) => of_default(row.value)?,
            (None, None) => Known::Any,
        };
        let kind = match given {
            Known::Int => Types::INTEGER,
            Known::Bool => Types::BOOLEAN,
            Known::Num | Known::Any => return Some(Known::Any),
        };
        Some(if takes(param, kind) {
            given
        } else {
            Known::Any
        })
    };
    let mut given = [Known::Any; WIDEST];
    let mut more = false;
    for (at, param) in function.params.iter().enumerate() {
        match held(at, param) {
            None => return OfUse::NotYet,
            Some(known) => {
                more |= known != of_param(param);
                given[at] = known;
            }
        }
    }
    if more {
        OfUse::More(given)
    } else {
        OfUse::AsAny
    }
}

/// A version that is being worked out.
struct Open {
    form: u32,
    function: u32,
    given: OfParams,
    /// Where the nodes of the function are, once its turn has come.
    nodes: Range<u32>,
    /// Where it begins what is known so far of those, and of each slot behind them.
    held: u32,
    gives: SoFar,
    /// The rules that have a turn to come after its first.
    open: Vec<u32>,
    is_ready: bool,
    /// The last of the uses that ask what it gives.
    asked: u32,
}

/// The versions that the uses of a file ask for.
#[derive(Default)]
pub(super) struct Asked {
    all: Vec<Open>,
    /// Those of each function, by its file and its number: so many, and their numbers. A file
    /// of which none is asked for has no table.
    of: Vec<Vec<(u32, [u32; MOST_VERSIONS])>>,
    /// The versions that have a turn to come.
    ready: VecDeque<u32>,
    /// The nodes of versions that read something outside their function, which the file has
    /// the turn of.
    outside: HashMap<At, Vec<u32>>,
    /// The nodes of all of them, and what is known so far in them.
    nodes: Vec<At>,
    held: Vec<SoFar>,
    /// The uses that ask what one gives: the node of each, in the file or in a version, and the
    /// use before it that asks the same.
    askers: Vec<(u32, At, u32)>,
}

/// No use asks before this one.
const FIRST: u32 = u32::MAX;

impl Asked {
    /// A rule of a version, or of the file, has a turn to come: that of the file is given back.
    fn again(&mut self, who: u32, rule: u32) -> Option<u32> {
        if who == FILE {
            return Some(rule);
        }
        let version = &mut self.all[who as usize];
        version.open.push(rule);
        if !std::mem::replace(&mut version.is_ready, true) {
            self.ready.push_back(who);
        }
        None
    }
}

/// Who asks, and what was asked for so far.
#[derive(Default)]
pub(super) struct Asks {
    /// Whether versions are asked for at all.
    pub(super) are_made: bool,
    who: Cell<u32>,
    /// Whether a version reads something outside its function.
    outside: Cell<bool>,
    asked: RefCell<Asked>,
}

impl Counted<'_> {
    /// What a use of a function of a file gives, which stands at a node.
    pub(super) fn used(
        &self,
        flow: &Flow<'_>,
        of: &[SoFar],
        (at, file, function): (At, u32, u32),
        args: &[Option<At>],
    ) -> SoFar {
        let earlier = self.earlier.get(file as usize);
        let form = earlier.unwrap_or(flow.form);
        let Some(head) = form.functions.get(function as usize) else {
            return Some(Known::Any);
        };
        let for_any = match earlier {
            Some(_) => Some(head.gives),
            None => of[flow.function(function) as usize],
        };
        if !self.asks.are_made {
            return for_any;
        }
        let who = self.asks.who.get();
        // What is known of the function for any use, and of the values after `=` in its head,
        // is the file's.
        let is_outside = who != FILE && earlier.is_none();
        let for_any = || {
            if is_outside {
                self.reads_outside(who, at);
            }
            for_any
        };
        if !has_versions(head) {
            return for_any();
        }
        let is_left_out = |at: usize| args.get(at).copied().flatten().is_none();
        if is_outside && (0..head.params.len()).any(is_left_out) {
            self.reads_outside(who, at);
        }
        let of_default = |at: At| match earlier {
            Some(form) => Some(form.kinds.get(at as usize).copied().unwrap_or_default()),
            None => of[at as usize],
        };
        let given = match of_use(head, args, |at| of[at as usize], of_default) {
            OfUse::NotYet => return None,
            OfUse::AsAny => return for_any(),
            OfUse::More(given) => given,
        };
        // Those that an earlier file asked for are worked out.
        let made = head.versions.iter().find(|made| made.given == given);
        if let Some(made) = made {
            return Some(made.gives);
        }
        let mut borrowed = self.asks.asked.borrow_mut();
        let asked = &mut *borrowed;
        if asked.of.len() <= file as usize {
            asked.of.resize_with(file as usize + 1, Vec::new);
        }
        let of_file = &mut asked.of[file as usize];
        if of_file.is_empty() {
            of_file.resize(form.functions.len(), (0, [0; MOST_VERSIONS]));
        }
        let (count, versions) = &mut of_file[function as usize];
        let found = versions[..*count as usize].iter().copied();
        let mut found = found.filter(|id| asked.all[*id as usize].given == given);
        let id = match found.next() {
            Some(id) => id,
            None if *count as usize + head.versions.len() >= MOST_VERSIONS => {
                drop(borrowed);
                return for_any();
            }
            None => {
                let id = asked.all.len() as u32;
                versions[*count as usize] = id;
                *count += 1;
                asked.ready.push_back(id);
                asked.all.push(Open {
                    form: file,
                    function,
                    given,
                    nodes: 0..0,
                    held: 0,
                    gives: None,
                    open: Vec::new(),
                    is_ready: true,
                    asked: FIRST,
                });
                id
            }
        };
        let version = &mut asked.all[id as usize];
        let last = asked.askers.get(version.asked as usize);
        if last.is_none_or(|(by, node, _)| (*by, *node) != (who, at)) {
            asked.askers.push((who, at, version.asked));
            version.asked = asked.askers.len() as u32 - 1;
        }
        version.gives
    }

    /// A node of a version reads what the file knows of something else: where that changes, the
    /// node has a turn there, and then here.
    pub(super) fn reads_outside(&self, who: u32, at: At) {
        self.asks.outside.set(true);
        let mut asked = self.asks.asked.borrow_mut();
        let versions = asked.outside.entry(at).or_default();
        if !versions.contains(&who) {
            versions.push(who);
        }
    }

    /// The version whose rules are gone through.
    pub(super) fn version(&self) -> Option<u32> {
        let who = self.asks.who.get();
        (who != FILE && self.asks.are_made).then_some(who)
    }
}

/// The rules of a file, and what is known so far by them.
struct Rules<'a> {
    flow: &'a Flow<'a>,
    readers: &'a Readers,
    of: Vec<SoFar>,
    /// Whether each has a turn to come.
    waits: Vec<bool>,
    /// The unit of each function, once a version of one is worked out.
    units: Vec<u32>,
}

impl<'a> Rules<'a> {
    fn new(flow: &'a Flow<'a>) -> Self {
        let readers = flow.readers();
        Self {
            of: vec![None; flow.count],
            waits: vec![false; readers.rules],
            units: Vec::new(),
            flow,
            readers,
        }
    }
}

/// A version, with its file and its function.
pub(crate) type Made = (u32, u32, Version);

/// Works out what is known in a file and in the versions that its uses ask for: each of these
/// comes with its file and its function. `None` where that takes too much: a file may use a
/// function in one after the other, each of which has to be looked at again.
pub(super) fn together(flow: &Flow<'_>, counted: &Counted<'_>) -> Option<(Vec<SoFar>, Vec<Made>)> {
    // The files that this one uses, from the first version of a function of each.
    let mut flows: Vec<OnceCell<Flow<'_>>> = Vec::new();
    flows.resize_with(counted.earlier.len(), OnceCell::new);
    let mut files: Vec<Option<Rules<'_>>> = Vec::new();
    files.resize_with(flows.len(), || None);
    let mut file = Rules::new(flow);
    let mut left = TURNS * file.readers.rules + 10_000;
    // Each rule has its turn once, in their order, and then those of which something changed.
    let mut first = 0..file.readers.rules as u32;
    file.waits.fill(true);
    let mut open = VecDeque::new();
    loop {
        counted.asks.who.set(FILE);
        go_on(&mut file, counted, &mut first, &mut open);
        let Some(id) = counted.asks.asked.borrow_mut().ready.pop_front() else {
            break;
        };
        let of = counted.asks.asked.borrow().all[id as usize].form as usize;
        let rules = match files.get_mut(of) {
            None => &mut file,
            Some(earlier) => earlier.get_or_insert_with(|| {
                let rules = Rules::new(flows[of].get_or_init(|| Flow::of(&counted.earlier[of])));
                left += TURNS * rules.readers.rules;
                rules
            }),
        };
        a_turn(rules, counted, id, &mut open, &mut left)?;
    }
    let asked = counted.asks.asked.take();
    let versions = asked.all.iter().map(|version| {
        let of = counted.earlier.get(version.form as usize);
        let for_any = |at: At| match of {
            Some(form) => form.kinds.get(at as usize).copied().unwrap_or_default(),
            None => file.of[at as usize].unwrap_or_default(),
        };
        let form = of.unwrap_or(flow.form);
        let slots = form.functions[version.function as usize].slots as usize;
        let nodes = &asked.nodes[version.nodes.start as usize..version.nodes.end as usize];
        let (of_nodes, rest) = asked.held[version.held as usize..].split_at(nodes.len());
        let of_nodes = of_nodes.iter().map(|known| known.unwrap_or_default());
        let nodes = nodes.iter().copied().zip(of_nodes);
        let slots = rest[..slots].iter().map(|known| known.unwrap_or_default());
        let made = Version {
            nodes: nodes.filter(|(at, known)| for_any(*at) != *known).collect(),
            slots: slots.collect(),
            gives: version.gives.unwrap_or_default(),
            given: version.given,
        };
        (version.form, version.function, made)
    });
    let versions = versions.collect();
    Some((file.of, versions))
}

/// Goes on with the rules of the file until none of them has a turn to come.
fn go_on(
    file: &mut Rules<'_>,
    counted: &Counted<'_>,
    first: &mut Range<u32>,
    open: &mut VecDeque<u32>,
) {
    let nodes = file.flow.form.nodes.len();
    while let Some(rule) = first.next().or_else(|| open.pop_front()) {
        file.waits[rule as usize] = false;
        let (to, found) = file.flow.rule(counted, &file.of, rule);
        if counted.asks.outside.get() && (rule as usize) < nodes {
            let mut asked = counted.asks.asked.borrow_mut();
            for who in asked.outside.get(&rule).cloned().unwrap_or_default() {
                asked.again(who, rule);
            }
        }
        let now = either(file.of[to as usize], found);
        if now == file.of[to as usize] {
            continue;
        }
        file.of[to as usize] = now;
        for reader in file.readers.of_var(to) {
            if !std::mem::replace(&mut file.waits[*reader as usize], true) {
                open.push_back(*reader);
            }
        }
    }
}

/// Goes on with the rules of a version until none of them has a turn to come. Those of the file
/// that ask what it gives have one again where that changes.
fn a_turn(
    rules: &mut Rules<'_>,
    counted: &Counted<'_>,
    id: u32,
    of_file: &mut VecDeque<u32>,
    left: &mut usize,
) -> Option<()> {
    let form = rules.flow.form;
    if rules.units.is_empty() {
        let mut next = form.lets.len() as u32;
        rules.units.extend(form.functions.iter().map(|function| {
            next += function
                .params
                .iter()
                .filter(|it| it.default.is_some())
                .count() as u32;
            next += 1;
            next - 1
        }));
    }
    let mut asked = counted.asks.asked.borrow_mut();
    let asks = &mut *asked;
    let version = &mut asks.all[id as usize];
    version.is_ready = false;
    let unit = rules.units[version.function as usize];
    let names = rules.flow.names(unit);
    let gives = rules.flow.function(version.function);
    let first_write = form.nodes.len() as u32;
    let mut open = VecDeque::new();
    if version.nodes.is_empty() {
        let first = asks.nodes.len();
        let body = form.functions[version.function as usize].body;
        rules.flow.nodes_of(body, &mut asks.nodes);
        version.nodes = first as u32..asks.nodes.len() as u32;
        version.held = asks.held.len() as u32;
        let nodes = &asks.nodes[first..];
        asks.held.resize(asks.held.len() + nodes.len(), None);
        let params = form.functions[version.function as usize].params.len();
        // What its parameters hold is known, and is not written again.
        asks.held.extend(
            names
                .clone()
                .enumerate()
                .map(|(at, _)| (at < params).then(|| version.given[at])),
        );
        let writes = rules.flow.writes(unit);
        open.reserve(nodes.len() + writes.len());
        open.extend(nodes.iter().copied());
        open.extend(
            writes
                .filter(|at| !matches!(rules.flow.written[*at as usize].write, Write::Param(_)))
                .map(|at| first_write + at),
        );
    } else {
        open.extend(version.open.drain(..));
    }
    let of_nodes = version.nodes.clone();
    let held = version.held as usize..version.held as usize + of_nodes.len() + names.len();
    // What a version knows is put in its place before a turn and taken back after it, which
    // is less work than its rules are.
    *left = left.checked_sub(held.len() / 8 + 1)?;
    // Nothing is added to these while the rules are gone through: another version has its
    // first turn after this one.
    let nodes = std::mem::take(&mut asks.nodes);
    let mut all_held = std::mem::take(&mut asks.held);
    drop(asked);
    let mut swap = |of: &mut [SoFar]| {
        let nodes = &nodes[of_nodes.start as usize..of_nodes.end as usize];
        let vars = nodes.iter().copied().chain(names.clone());
        for (var, held) in vars.zip(&mut all_held[held.clone()]) {
            std::mem::swap(&mut of[var as usize], held);
        }
    };
    swap(&mut rules.of);
    for rule in &open {
        rules.waits[*rule as usize] = true;
    }
    counted.asks.who.set(id);
    while let Some(rule) = open.pop_front() {
        if !std::mem::replace(&mut rules.waits[rule as usize], false) {
            continue;
        }
        let (to, found) = rules.flow.rule(counted, &rules.of, rule);
        if to == gives {
            let mut asked = counted.asks.asked.borrow_mut();
            let version = &mut asked.all[id as usize];
            let now = either(version.gives, found);
            if now == version.gives {
                continue;
            }
            version.gives = now;
            let mut next = version.asked;
            while let Some((who, at, before)) = asked.askers.get(next as usize).copied() {
                next = before;
                if who == id {
                    if !std::mem::replace(&mut rules.waits[at as usize], true) {
                        open.push_back(at);
                    }
                } else if let Some(at) = asked.again(who, at) {
                    of_file.push_back(at);
                }
            }
            continue;
        }
        let now = either(rules.of[to as usize], found);
        if now == rules.of[to as usize] {
            continue;
        }
        rules.of[to as usize] = now;
        for reader in rules.readers.of_var(to) {
            if !std::mem::replace(&mut rules.waits[*reader as usize], true) {
                open.push_back(*reader);
            }
        }
    }
    swap(&mut rules.of);
    let mut asked = counted.asks.asked.borrow_mut();
    (asked.nodes, asked.held) = (nodes, all_held);
    Some(())
}

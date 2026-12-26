//! What a file reaches through the files that it uses (RFC 0017, "The language: a file
//! that uses another"). `use "PATH" as NAME only [ … ]` holds what is taken behind
//! `NAME` to a list of facts and actions, with all that it reaches.
//!
//! Each file keeps who uses what as a graph ([`Reach`]), which is as long as its text.
//! The lists of a file are held against the graphs of the files that it uses, sixty-four
//! lists in one pass, so that neither a long chain nor a great number of names makes
//! more of it than the passes over those graphs.

use std::collections::VecDeque;
use std::rc::Rc;

use super::{Exports, Finder, Unit};
use crate::finding::{Code, Found};
use crate::host::{Mounted, nearest_within};
use crate::span::{Lines, Span};
use crate::tables::{HashMap, HashSet};
use crate::token::is_word;
use crate::tree::Only;

/// How many names a hint lists one by one. Past it, those of one beginning are put
/// together as `BEGINNING.*`.
const LISTED: usize = 32;

/// The three kinds of what a file gives, each with numbers of its own.
#[derive(Clone, Copy, Debug)]
pub(super) enum Of {
    Let,
    Function,
    Action,
}

/// What one unit of a file uses: a `let`, a function or an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Uses {
    /// A name of the place, by its number among those of the file, on a line.
    Place { line: u32, name: u32 },
    /// Another unit of the file.
    Own(u32),
    /// A unit of a file that this one uses, by the number of its `use`.
    Other { file: u32, unit: u32 },
}

/// Who uses what in a file, for the files that use it.
#[derive(Debug, Default)]
pub(crate) struct Reach {
    /// The last part of the name of the file, for a message.
    pub(crate) file: String,
    /// The names of the place that its units use, each once, and whether it is an action.
    names: Vec<(String, bool)>,
    /// The files that it uses, one for each `use`.
    files: Vec<Option<Rc<Exports>>>,
    /// What each unit uses, those of one unit together in the order of the units.
    uses: Vec<(u32, Uses)>,
    /// The units that reach one another, together, each after those that it reaches.
    parts: Vec<Vec<usize>>,
    /// The number of each unit, by its number among those of its kind.
    units: [Vec<u32>; 3],
}

impl Reach {
    fn of_unit(&self, unit: u32) -> impl Iterator<Item = Uses> + '_ {
        let from = self.uses.partition_point(|(of, _)| *of < unit);
        let uses = self.uses[from..].iter();
        uses.take_while(move |(of, _)| *of == unit)
            .map(|(_, uses)| *uses)
    }

    fn unit(&self, of: Of, number: Option<&u32>) -> Option<u32> {
        self.units[of as usize].get(*number? as usize).copied()
    }
}

/// What the reader of a file notes for [`Reach`] and for the lists of the file.
#[derive(Default)]
pub(super) struct Noted<'a> {
    /// The list after each `use`, in the order of the text.
    lists: Vec<Option<&'a Only>>,
    /// The number of the `use` that gives each name.
    at: HashMap<&'a str, usize>,
    names: Vec<(String, bool)>,
    /// The number of each name of the place: of a fact, and of an action.
    numbers: [HashMap<String, u32>; 2],
    /// The names of the place that each unit uses, and where.
    place: Vec<(Unit<'a>, u32, u32)>,
    /// What each unit takes from a used file.
    others: Vec<(Unit<'a>, u32, u32)>,
    taken: Vec<Taken>,
}

/// A name that the file takes from one with a list after its `use`.
struct Taken {
    span: Span,
    file: usize,
    unit: u32,
}

impl<'a> Noted<'a> {
    pub(super) fn used(&mut self, name: &'a str, only: Option<&'a Only>) {
        self.at.entry(name).or_insert(self.lists.len());
        self.lists.push(only);
    }

    pub(super) fn number(&self, name: &str) -> Option<usize> {
        self.at.get(name).copied()
    }
}

/// The lists of up to sixty-four `use`s, each with its bit.
struct Lists<'a> {
    whole: HashMap<&'a str, u64>,
    /// What stands before a `*`, in order, with the lists that allow it and the number
    /// of the longest other one that it begins with, whose lists it has as well.
    beginnings: Vec<(&'a str, u64, Option<usize>)>,
}

impl<'a> Lists<'a> {
    fn of(lists: &[(usize, &'a Only)]) -> Self {
        let mut whole: HashMap<&'a str, u64> = HashMap::default();
        let mut starred: Vec<(&'a str, u64)> = Vec::new();
        for (bit, (_, only)) in lists.iter().enumerate() {
            for (name, _) in &only.names {
                match name.strip_suffix('*') {
                    Some(beginning) => starred.push((beginning, 1 << bit)),
                    None => *whole.entry(name).or_default() |= 1 << bit,
                }
            }
        }
        crate::order::all(&mut starred);
        let mut beginnings: Vec<(&'a str, u64, Option<usize>)> = Vec::new();
        for (text, bits) in starred {
            if let Some(last) = beginnings.last_mut().filter(|last| last.0 == text) {
                last.1 |= bits;
                continue;
            }
            let mut before = beginnings.len().checked_sub(1);
            while let Some(at) = before.filter(|&at| !text.starts_with(beginnings[at].0)) {
                before = beginnings[at].2;
            }
            beginnings.push((text, bits, before));
        }
        for at in 0..beginnings.len() {
            if let Some(before) = beginnings[at].2 {
                beginnings[at].1 |= beginnings[before].1;
            }
        }
        Self { whole, beginnings }
    }

    /// The lists that allow a name.
    fn allow(&self, name: &str) -> u64 {
        let whole = self.whole.get(name).copied().unwrap_or(0);
        // The longest beginning of the name is the one before it in the order, or one
        // that this one begins with.
        let after = self.beginnings.partition_point(|(text, ..)| *text <= name);
        let mut at = after.checked_sub(1);
        while let Some(this) = at {
            let (text, bits, before) = self.beginnings[this];
            if name.starts_with(text) {
                return whole | bits;
            }
            at = before;
        }
        whole
    }
}

/// The files that a file reaches, each once and after those that it uses.
#[derive(Default)]
struct Files<'e> {
    all: Vec<(&'e Reach, Vec<Option<usize>>)>,
    number: HashMap<*const Exports, usize>,
}

impl<'e> Files<'e> {
    /// A row of files that use one another has its bound, and so has this.
    fn add(&mut self, exports: &'e Rc<Exports>) -> usize {
        if let Some(&number) = self.number.get(&Rc::as_ptr(exports)) {
            return number;
        }
        let reach = &exports.reach;
        let files = reach.files.iter();
        let files = files.map(|file| file.as_ref().map(|file| self.add(file)));
        let files = files.collect();
        self.all.push((reach, files));
        self.number.insert(Rc::as_ptr(exports), self.all.len() - 1);
        self.all.len() - 1
    }
}

/// The lists that do not allow all that each unit reaches, and those that do not allow
/// each name of the place, file by file.
struct Outside {
    units: Vec<Vec<u64>>,
    names: Vec<Vec<u64>>,
}

impl Outside {
    fn of(files: &Files<'_>, lists: &Lists<'_>) -> Self {
        let mut outside = Self {
            units: Vec::with_capacity(files.all.len()),
            names: Vec::with_capacity(files.all.len()),
        };
        for (reach, others) in &files.all {
            let names = reach.names.iter().map(|(name, _)| !lists.allow(name));
            let names: Vec<u64> = names.collect();
            let count = reach.parts.iter().map(Vec::len).sum();
            let mut units = vec![0_u64; count];
            for part in &reach.parts {
                let mut bits = 0;
                for &unit in part {
                    for uses in reach.of_unit(unit as u32) {
                        bits |= match uses {
                            Uses::Place { name, .. } => names[name as usize],
                            Uses::Own(unit) => units[unit as usize],
                            Uses::Other { file, unit } => others[file as usize]
                                .map_or(0, |file| outside.units[file][unit as usize]),
                        };
                    }
                }
                for &unit in part {
                    units[unit] = bits;
                }
            }
            outside.names.push(names);
            outside.units.push(units);
        }
        outside
    }
}

/// A name of the place that a list does not allow, and where it stands.
struct Missing<'e> {
    name: &'e str,
    is_action: bool,
    file: &'e str,
    line: u32,
}

/// The names that a unit reaches and that the list of a bit does not allow, each once,
/// the nearest first.
fn missing<'e>(
    files: &Files<'e>,
    outside: &Outside,
    bit: u64,
    from: (usize, u32),
) -> Vec<Missing<'e>> {
    let mut found: Vec<Missing<'e>> = Vec::new();
    let mut told: HashSet<&str> = HashSet::default();
    let mut seen: HashSet<(usize, u32)> = HashSet::default();
    let mut pending = VecDeque::from([from]);
    seen.insert(from);
    while let Some((at, unit)) = pending.pop_front() {
        let (reach, others) = &files.all[at];
        for uses in reach.of_unit(unit) {
            let next = match uses {
                Uses::Place { line, name } => {
                    let (text, is_action) = &reach.names[name as usize];
                    if outside.names[at][name as usize] & bit != 0 && told.insert(text) {
                        found.push(Missing {
                            name: text,
                            is_action: *is_action,
                            file: &reach.file,
                            line,
                        });
                    }
                    continue;
                }
                Uses::Own(unit) => (at, unit),
                Uses::Other { file, unit } => match others[file as usize] {
                    Some(file) => (file, unit),
                    None => continue,
                },
            };
            if outside.units[next.0][next.1 as usize] & bit != 0 && seen.insert(next) {
                pending.push_back(next);
            }
        }
    }
    found
}

/// The list that allows what is missing as well, as a hint says it.
fn wider(only: &Only, source: &str, missing: &[Missing<'_>]) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut known: HashSet<String> = HashSet::default();
    let together = missing.len() > LISTED;
    for missing in missing {
        let name = match missing.name.split_once('.') {
            Some((beginning, _)) if together => format!("\"{beginning}.*\""),
            _ => format!("\"{}\"", missing.name),
        };
        if known.insert(name.clone()) {
            names.push(name);
        }
    }
    if only.names.len() > LISTED {
        return format!("the list needs {} as well", names.join(", "));
    }
    let written = only
        .names
        .iter()
        .map(|(_, span)| span.of(source).to_owned());
    let all: Vec<String> = written.chain(names).collect();
    format!("`only [{}]` allows all that it reaches", all.join(", "))
}

impl<'a> Finder<'a> {
    /// The unit that is being read uses a fact or an action of the place.
    pub(super) fn touches(&mut self, name: &str, is_action: bool, span: Span) {
        let Some(unit) = self.unit else { return };
        let noted = &mut self.noted;
        let numbers = &mut noted.numbers[usize::from(is_action)];
        let number = match numbers.get(name) {
            Some(&number) => number,
            None => {
                let number = noted.names.len() as u32;
                numbers.insert(name.to_owned(), number);
                noted.names.push((name.to_owned(), is_action));
                number
            }
        };
        noted.place.push((unit, span.start, number));
    }

    /// The file takes a name that a used file gives.
    pub(super) fn takes(&mut self, file: &str, of: Of, given: &str, span: Span) {
        let Some(at) = self.noted.number(file) else {
            return;
        };
        let Some((_, Some(exports))) = self.used.get(at) else {
            return;
        };
        let number = match of {
            Of::Let => exports.let_at.get(given),
            Of::Function => exports.function_at.get(given),
            Of::Action => exports.action_at.get(given),
        };
        let Some(number) = exports.reach.unit(of, number) else {
            return;
        };
        if let Some(unit) = self.unit {
            self.noted.others.push((unit, at as u32, number));
        }
        if self.noted.lists[at].is_some() {
            self.noted.taken.push(Taken {
                span,
                file: at,
                unit: number,
            });
        }
    }

    /// Holds what is taken from each used file to the list after its `use`.
    pub(super) fn hold(&mut self) {
        let lists = self.noted.lists.iter().enumerate();
        let lists: Vec<(usize, &'a Only)> = lists
            .filter_map(|(at, only)| only.map(|only| (at, only)))
            .collect();
        if lists.is_empty() {
            return;
        }
        self.fit(&lists);
        let mut taken = std::mem::take(&mut self.noted.taken);
        crate::order::by_key(&mut taken, |taken| taken.file);
        let used = self.used;
        let mut files = Files::default();
        let mut numbers: HashMap<usize, usize> = HashMap::default();
        for (at, _) in &lists {
            if let Some((_, Some(exports))) = used.get(*at) {
                numbers.insert(*at, files.add(exports));
            }
        }
        for some in lists.chunks(64) {
            let from = taken.partition_point(|taken| taken.file < some[0].0);
            let to = taken.partition_point(|taken| taken.file <= some[some.len() - 1].0);
            if from == to || self.full() {
                continue;
            }
            let outside = Outside::of(&files, &Lists::of(some));
            let mut told: HashMap<(usize, u32), (String, String)> = HashMap::default();
            for taken in &taken[from..to] {
                if self.full() {
                    break;
                }
                let (Some(&file), Ok(bit)) = (
                    numbers.get(&taken.file),
                    some.binary_search_by_key(&taken.file, |(at, _)| *at),
                ) else {
                    continue;
                };
                if outside.units[file][taken.unit as usize] & (1 << bit) == 0 {
                    continue;
                }
                let source = self.source;
                let (what, hint) = told.entry((taken.file, taken.unit)).or_insert_with(|| {
                    let missing = missing(&files, &outside, 1 << bit, (file, taken.unit));
                    let hint = wider(some[bit].1, source, &missing);
                    let first = missing.first().map_or_else(String::new, |first| {
                        let kind = if first.is_action { "action" } else { "fact" };
                        let Missing {
                            name, file, line, ..
                        } = first;
                        format!("the {kind} `{name}`, at {file}:{line}")
                    });
                    (first, hint)
                });
                let message = format!(
                    "`{}` reaches {what}, which the `only` of its file does not allow",
                    taken.span.of(source)
                );
                let hint = hint.clone();
                self.report(Found::error(Code::NotHere, taken.span, message).hint(hint));
            }
        }
    }

    /// Whether each element of the lists is something at the place.
    fn fit(&mut self, lists: &[(usize, &'a Only)]) {
        let host = self.host;
        let facts = host.facts().map(|fact| &*fact.name);
        let mut names: Vec<&str> = facts
            .chain(host.actions().map(|action| &*action.name))
            .collect();
        crate::order::all(&mut names);
        let begins = |beginning: &str| {
            let at = names.partition_point(|name| *name < beginning);
            let family = beginning.rsplit_once('.').filter(|(_, last)| is_word(last));
            names
                .get(at)
                .is_some_and(|name| name.starts_with(beginning))
                || family.is_some_and(|(family, _)| {
                    names.binary_search(&format!("{family}.*").as_str()).is_ok()
                })
        };
        for (name, span) in lists.iter().flat_map(|(_, only)| &only.names) {
            if self.full() {
                return;
            }
            let found = match name.strip_suffix('*') {
                Some(beginning) if begins(beginning) => continue,
                Some(_) => {
                    let mut packs: Vec<String> = names
                        .iter()
                        .filter_map(|name| Some(format!("{}.*", name.split_once('.')?.0)))
                        .collect();
                    packs.dedup();
                    let near = packs.iter().map(String::as_str);
                    let near = nearest_within(name, near, &mut self.near);
                    let message = format!("no fact and no action of the place fits `{name}`");
                    Found::error(Code::NotHere, *span, message).nearest(near)
                }
                None => match (host.fact(name), host.action(name)) {
                    (Mounted::Here(_), _) | (_, Mounted::Here(_)) => continue,
                    (Mounted::NotHere, _) | (_, Mounted::NotHere) => {
                        let place = self.place();
                        let message = format!("the place `{place}` does not mount `{name}`");
                        self.not_mounted(name, *span, message);
                        continue;
                    }
                    _ if !matches!(host.event(name), Mounted::Nothing) => {
                        let message =
                            format!("`{name}` is an event, and `only` names facts and actions");
                        let hint = "a used file gives no rule, so nothing is reached through it by an event";
                        Found::error(Code::NotHere, *span, message).hint(hint)
                    }
                    _ => {
                        let near = nearest_within(name, names.iter().copied(), &mut self.near);
                        let message = format!("no fact and no action of the place is `{name}`");
                        Found::error(Code::NotHere, *span, message).nearest(near)
                    }
                },
            };
            self.report(found);
        }
    }

    /// Who uses what in the file, for a file that uses this one.
    pub(super) fn reach_of(&mut self) -> Reach {
        let noted = std::mem::take(&mut self.noted);
        let mut units: [Vec<u32>; 3] = Default::default();
        let mut index: HashMap<Unit<'a>, u32> = HashMap::default();
        for (at, (unit, _)) in self.units.iter().enumerate() {
            let of = match unit {
                Unit::Let(_) => Of::Let,
                Unit::Function(_) => Of::Function,
                Unit::Action(_) => Of::Action,
            };
            units[of as usize].push(at as u32);
            index.insert(*unit, at as u32);
        }
        let lines = Lines::new(self.source);
        let mut uses = Vec::new();
        for (unit, start, name) in noted.place {
            let line = lines.position(start).line;
            uses.push((index.get(&unit), Uses::Place { line, name }));
        }
        for (unit, file, number) in noted.others {
            let unit_of = Uses::Other { file, unit: number };
            uses.push((index.get(&unit), unit_of));
        }
        for (from, to) in &self.edges {
            if let Some(&to) = index.get(to) {
                uses.push((index.get(from), Uses::Own(to)));
            }
        }
        let mut uses: Vec<(u32, Uses)> = uses
            .into_iter()
            .filter_map(|(unit, uses)| Some((*unit?, uses)))
            .collect();
        crate::order::all(&mut uses);
        uses.dedup();
        Reach {
            file: String::new(),
            names: noted.names,
            files: self
                .used
                .iter()
                .map(|(_, exports)| exports.clone())
                .collect(),
            uses,
            parts: std::mem::take(&mut self.parts),
            units,
        }
    }
}

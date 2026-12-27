//! Two lists beside each other, in whatever form they come: as the lines that
//! `cotl effects --json` printed, or as [`Loaded::listed`](crate::Loaded::listed) gives
//! them. What makes two uses or two sources the same stands here once, for both forms.
//!
//! A list is read into numbers first: two texts are the same where their numbers are.

use std::collections::VecDeque;
use std::hash::Hash;

use super::Since;
use super::classes::{By, Class, Classes, Thing};
use crate::functions::json_line;
use crate::tables::{HashMap, HashSet};
use crate::value::Value;

/// Numbers for things of one kind, from 0 in the order in which each is met first: two are
/// the same where their numbers are.
#[derive(Debug)]
struct Numbered<K>(HashMap<K, u32>);

impl<K: Eq + Hash> Numbered<K> {
    fn new() -> Self {
        Self(HashMap::default())
    }

    fn of(&mut self, key: K) -> u32 {
        let next = self.0.len() as u32;
        *self.0.entry(key).or_insert(next)
    }

    fn count(&self) -> u32 {
        self.0.len() as u32
    }
}

/// A text of one of the lists, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Word(u32);

/// The numbers of the texts. Both lists have theirs from one of these.
#[derive(Debug)]
pub struct Words(Numbered<String>);

impl Default for Words {
    fn default() -> Self {
        Self(Numbered::new())
    }
}

impl Words {
    fn of(&mut self, text: String) -> Word {
        Word(self.0.of(text))
    }

    /// The action or the rule in which something is listed.
    pub fn within(&mut self, within: &str) -> Word {
        self.of(within.to_owned())
    }

    /// The way by which a source comes to a use: to an argument of it, or to the use
    /// itself, whose argument has no name, and as what its value is computed `from` or is
    /// decided `by`.
    pub fn way(&mut self, argument: &str, word: &str) -> Word {
        self.of(format!("{argument}\0{word}"))
    }

    /// Everything that is said of a use but its place and its sources. The fields and the
    /// arguments are known by their names, in whatever order they stand.
    pub fn said<'v>(&mut self, fields: impl Iterator<Item = (&'v str, &'v Value)>) -> Word {
        let mut said: Vec<String> = Vec::new();
        for (name, value) in fields {
            match value {
                Value::Record(under) => said.extend(
                    under
                        .iter()
                        .map(|(of, value)| format!("{name}.{}: {}", of.as_str(), json_line(value))),
                ),
                Value::List(all) if name == "computed" => {
                    said.extend(all.iter().map(|of| format!("{name}: {}", json_line(of))));
                }
                _ => said.push(format!("{name}: {}", json_line(value))),
            }
        }
        said.sort_unstable();
        self.of(said.join("\0"))
    }

    /// The place of a use, by which a source names it. Two uses of an action that is
    /// reached in two ways may have the same.
    pub fn stands(&mut self, within: &str, place: At<'_>) -> Word {
        let At { file, line, nth } = place;
        self.of(format!("{within}\0{file}\0{line}\0{nth}"))
    }

    /// A source that comes to a use by a way.
    pub fn given(&mut self, way: Word, within: &str, told: &Told<'_>) -> Given {
        let mut what = format!("{}\0{}", told.kind, told.name);
        for field in &told.fields {
            what.push('\0');
            what.push_str(&json_line(&Value::text(field.as_str())));
        }
        let mut stands = None;
        match told.from {
            From::Use(place) => {
                // The words round the name of an action are those of the version that made
                // the list. A fact is written as the file writes it.
                if told.kind == "fact" {
                    what.push_str("\0\0");
                    what.push_str(&without_place(told.said, place));
                }
                stands = Some(self.stands(within, place));
            }
            From::File(path) => {
                what.push_str("\0\0");
                what.push_str(path);
            }
            From::Caller => {}
            From::Unknown => {
                what.push_str("\0\0");
                what.push_str(told.said);
            }
        }
        Given {
            way,
            what: self.of(what),
            stands,
            is_answer: told.kind == "answer",
        }
    }
}

/// Where something stands in a file: its line, and what tells it from the others of that
/// line, as a column does.
#[derive(Clone, Copy, Debug)]
pub struct At<'a> {
    /// The file.
    pub file: &'a str,
    /// The line in it.
    pub line: i64,
    /// The column, or the byte of the file.
    pub nth: i64,
}

/// What a source is, as a list says it.
#[derive(Debug)]
pub struct Told<'a> {
    /// The word for its kind: `fact`, `answer`.
    pub kind: &'a str,
    /// Its name, which `any` has not.
    pub name: &'a str,
    /// The field of it that is meant, and the field of that one.
    pub fields: Vec<String>,
    /// How the list writes it.
    pub said: &'a str,
    /// What stands behind it.
    pub from: From<'a>,
}

/// What stands behind a source.
#[derive(Clone, Copy, Debug)]
pub enum From<'a> {
    /// A use, which gives a fact or an answer.
    Use(At<'a>),
    /// The file of a kept value: its path from the folder of the file that is listed, and
    /// nothing for that one.
    File(&'a str),
    /// Whoever begins the run, or nothing that has a name.
    Caller,
    /// What a later version writes: its words tell it from others.
    Unknown,
}

/// What is said of a source without its place, which stands behind the words and before the
/// fields: `the answer of proc.read (line 4).out`.
fn without_place(said: &str, place: At<'_>) -> String {
    let At { file, line, .. } = place;
    for place in [format!(" (line {line})"), format!(" ({file}:{line})")] {
        if let Some((before, after)) = said.rsplit_once(&place)
            && (after.is_empty() || after.starts_with(['.', '[']))
        {
            return format!("{before}{after}");
        }
    }
    said.to_owned()
}

/// A list.
#[derive(Debug, Default)]
pub struct List {
    /// Its uses, in its order.
    pub uses: Vec<Use>,
    /// What makes its actions and rules fail, in its order.
    pub fails: Vec<Fails>,
}

/// A use with an effect.
#[derive(Debug)]
pub struct Use {
    /// The action or the rule in which it is listed.
    pub within: Word,
    /// [`Words::said`].
    pub said: Word,
    /// [`Words::stands`].
    pub stands: Word,
    /// What it comes from.
    pub sources: Vec<Given>,
}

/// What decides whether an action or a rule fails.
#[derive(Debug)]
pub struct Fails {
    /// The action or the rule.
    pub within: Word,
    /// What decides it.
    pub sources: Vec<Given>,
}

/// A source, of a use or of a failure.
#[derive(Clone, Copy, Debug)]
pub struct Given {
    way: Word,
    /// What it is, by all that a list says of it but its place: two that are written the
    /// same have one number.
    what: Word,
    /// The place of the use that would give it.
    stands: Option<Word>,
    /// Whether it is an answer, and says that the step of it may fail.
    is_answer: bool,
}

/// What differs between two lists.
#[derive(Debug)]
pub struct Differs {
    /// By action and rule in the order of the list as it is now, with one that only the
    /// kept list has behind the one that it stood behind. Of each first the uses that are
    /// gone, then those that are added or have other answers, and then the failures.
    pub parts: Vec<Part>,
    /// How many uses are the same.
    pub same: usize,
}

/// One thing that differs, by its number in the list that has it: the kept one where it is
/// gone, and the one of now otherwise.
#[derive(Debug)]
pub enum Part {
    /// A use.
    Use {
        /// How it stands to the other list.
        since: Since,
        /// Its number.
        at: usize,
        /// Of a use with other answers the ways by which such an answer comes to it, each
        /// once and in the order of their numbers: a use may have thousands.
        others: Vec<Word>,
    },
    /// What makes an action or a rule fail.
    Fails {
        /// How it stands to the other list.
        since: Since,
        /// Its number.
        at: usize,
        /// The sources that only this list has, by their numbers.
        sources: Vec<usize>,
    },
}

/// A source by what it is, and by the class of the use that gives it, where one that is
/// listed does.
type Source = (Word, Option<Class>);

/// How a use stands to the other list: nothing where that one has it too.
type Stands = Option<Since>;

/// The two lists beside each other: the kept one is the first.
struct Compared<'a> {
    lists: [&'a List; 2],
    /// Of each use of either list how it stands to the other, and the use of the kept
    /// list with which one of the other makes a pair.
    since: [Vec<Stands>; 2],
    pair: HashMap<usize, usize>,
    /// The class of the place at which a use of either list stands.
    places: [HashMap<Word, Class>; 2],
    /// Of each action and rule of either list the numbers of its objects among those that
    /// say what makes one fail.
    fails: [HashMap<Word, Vec<usize>>; 2],
}

/// What is put into classes: the uses of the kept list, those of the list as it is now, and
/// then the places at which they stand. A source comes from a place, and a place from the
/// uses that stand there.
struct Things<'a> {
    lists: [&'a List; 2],
    /// The places of either list.
    places: [HashMap<Word, Thing>; 2],
    /// How many uses stand at each place, in the order of the places.
    held: Vec<u32>,
    /// What comes from each thing, and by which way.
    into: Vec<Vec<(By, Thing)>>,
}

impl<'a> Things<'a> {
    /// The uses and their places, with the ways from the uses to these.
    fn of(lists: [&'a List; 2]) -> Self {
        let count = lists[0].uses.len() + lists[1].uses.len();
        let mut things = Self {
            lists,
            places: Default::default(),
            held: Vec::new(),
            into: vec![Vec::new(); count],
        };
        for (thing, (side, one)) in uses_of(lists).enumerate() {
            let next = Thing(things.into.len() as u32);
            let place = *things.places[side].entry(one.stands).or_insert(next);
            if place == next {
                things.held.push(0);
                things.into.push(Vec::new());
            }
            things.held[place.at() - count] += 1;
            things.into[thing].push((By(0), place));
        }
        things
    }

    /// The class of each thing by what is said of it alone, with the ways from the places to
    /// the uses. By a use its words and its sources are said, and by a place how many uses
    /// stand there.
    fn classes_alone(&mut self) -> Vec<Class> {
        // A way is what a source is and for what, and whether a use that is listed gives it.
        let mut ways: Numbered<(Word, Word, bool)> = Numbered::new();
        let mut of_uses: Numbered<(Word, Vec<By>)> = Numbered::new();
        let mut classes = Vec::with_capacity(self.into.len());
        for (thing, (side, one)) in uses_of(self.lists).enumerate() {
            let mut all = Vec::with_capacity(one.sources.len());
            for source in &one.sources {
                let place = source
                    .stands
                    .and_then(|stands| self.places[side].get(&stands));
                let way = By(ways.of((source.way, source.what, place.is_some())));
                all.push(way);
                if let Some(place) = place {
                    self.into[place.at()].push((way, Thing(thing as u32)));
                }
            }
            all.sort_unstable();
            classes.push(Class(of_uses.of((one.said, all))));
        }
        let mut of_places: Numbered<u32> = Numbered::new();
        let held = self.held.iter();
        classes.extend(held.map(|count| Class(of_uses.count() + of_places.of(*count))));
        classes
    }
}

/// The uses of both lists, with the side on which each stands.
fn uses_of(lists: [&List; 2]) -> impl Iterator<Item = (usize, &Use)> {
    let of = |side: usize| lists[side].uses.iter().map(move |one| (side, one));
    of(0).chain(of(1))
}

/// The places in a list of the uses that it has more of than the other list, by their
/// classes: of each class as many are the same as both lists have, the first of each.
fn more_of(own: &[Class], other: &[Class]) -> Vec<usize> {
    let mut left: HashMap<Class, usize> = HashMap::default();
    for class in other {
        *left.entry(*class).or_default() += 1;
    }
    let mut is_more = |class: &Class| match left.get_mut(class) {
        Some(left) if *left > 0 => {
            *left -= 1;
            false
        }
        _ => true,
    };
    let all = own.iter().enumerate();
    all.filter(|(_, class)| is_more(class))
        .map(|(at, _)| at)
        .collect()
}

impl<'a> Compared<'a> {
    fn new(lists: [&'a List; 2]) -> Self {
        let mut things = Things::of(lists);
        let alone = things.classes_alone();
        let classes = Classes::new(alone.clone(), &things.into).of;
        let (since, pair) = Self::pairs(lists, &alone, &classes);
        let places = things.places.map(|places| {
            let of_place = |(stands, place): (Word, Thing)| (stands, classes[place.at()]);
            places.into_iter().map(of_place).collect()
        });
        let fails = lists.map(|list| {
            let mut of_within: HashMap<Word, Vec<usize>> = HashMap::default();
            for (nth, fails) in list.fails.iter().enumerate() {
                of_within.entry(fails.within).or_default().push(nth);
            }
            of_within
        });
        Self {
            lists,
            since,
            pair,
            places,
            fails,
        }
    }

    /// How each use stands to the other list. Of those that only one list has, two that are
    /// written the same, `alone`, are a pair.
    fn pairs(
        lists: [&List; 2],
        alone: &[Class],
        classes: &[Class],
    ) -> ([Vec<Stands>; 2], HashMap<usize, usize>) {
        let [kept, now] = lists.map(|list| list.uses.len());
        let (of_kept, of_now) = classes[..kept + now].split_at(kept);
        let mut since = [vec![None; kept], vec![None; now]];
        let mut lone: HashMap<Class, VecDeque<usize>> = HashMap::default();
        for at in more_of(of_kept, of_now) {
            since[0][at] = Some(Since::Gone);
            lone.entry(alone[at]).or_default().push_back(at);
        }
        let mut pair = HashMap::default();
        for at in more_of(of_now, of_kept) {
            let other = lone.get_mut(&alone[kept + at]);
            since[1][at] = match other.and_then(VecDeque::pop_front) {
                None => Some(Since::Added),
                Some(other) => {
                    since[0][other] = Some(Since::Other);
                    pair.insert(at, other);
                    Some(Since::Other)
                }
            };
        }
        (since, pair)
    }

    fn source(&self, side: usize, of: &Given) -> Source {
        let class = of.stands.and_then(|stands| self.places[side].get(&stands));
        (of.what, class.copied())
    }

    /// The ways of a use whose sources are others than those of its pair.
    fn other_ways(&self, new: usize) -> Vec<Word> {
        let mut counts: HashMap<(Word, Source), i64> = HashMap::default();
        for (side, at, by) in [(0, self.pair[&new], -1), (1, new, 1)] {
            for of in &self.lists[side].uses[at].sources {
                *counts.entry((of.way, self.source(side, of))).or_default() += by;
            }
        }
        let others = counts.into_iter().filter(|(_, count)| *count != 0);
        let mut ways: Vec<Word> = others.map(|((way, _), _)| way).collect();
        crate::order::all(&mut ways);
        ways.dedup();
        ways
    }

    /// The sources that only one of the lists has of what makes the actions and the rules
    /// named `within` fail: the number of the object in the list, and that of the source in
    /// it. The answer of a use that is itself printed is left out: that it decides is said with
    /// the use.
    fn fails(
        &self,
        side: usize,
        within: Word,
        printed: &[HashSet<Word>; 2],
    ) -> Vec<(usize, usize)> {
        let all = |side: usize| {
            let of_within = self.fails[side].get(&within).into_iter().flatten();
            of_within.flat_map(move |&nth| {
                let sources = self.lists[side].fails[nth].sources.iter().enumerate();
                sources.map(move |(at, of)| ((nth, at), of))
            })
        };
        let mut others: HashMap<Source, usize> = HashMap::default();
        for (_, of) in all(1 - side) {
            *others.entry(self.source(1 - side, of)).or_default() += 1;
        }
        let is_printed = |of: &Given| {
            let stands = of.stands;
            of.is_answer && stands.is_some_and(|stands| printed[side].contains(&stands))
        };
        let mut only = Vec::new();
        for (at, of) in all(side).filter(|(_, of)| !is_printed(of)) {
            match others.get_mut(&self.source(side, of)) {
                Some(left) if *left > 0 => *left -= 1,
                _ => only.push(at),
            }
        }
        only
    }

    /// The actions and the rules of both lists, in the order of the file as it is now: one
    /// that only the kept list has stands behind the one that it stood behind.
    fn withins(&self) -> Vec<Word> {
        let order = |list: &List| {
            let mut seen = HashSet::default();
            let uses = list.uses.iter().map(|one| one.within);
            let fails = list.fails.iter().map(|one| one.within);
            let all = uses.chain(fails);
            all.filter(|within| seen.insert(*within))
                .collect::<Vec<_>>()
        };
        let [kept, now] = self.lists.map(order);
        let is_now: HashSet<Word> = now.iter().copied().collect();
        let mut behind: HashMap<Option<Word>, Vec<Word>> = HashMap::default();
        let mut last = None;
        for within in kept {
            if is_now.contains(&within) {
                last = Some(within);
            } else {
                behind.entry(last).or_default().push(within);
            }
        }
        let mut all = behind.remove(&None).unwrap_or_default();
        for within in now {
            all.push(within);
            all.extend(behind.remove(&Some(within)).unwrap_or_default());
        }
        all
    }
}

/// What differs between the list that was kept and the one of now.
pub fn compare(kept: &List, now: &List) -> Differs {
    let compared = Compared::new([kept, now]);
    // The uses of each action and of each rule, and the places of those that are named.
    // Of a pair the one of now is.
    let mut of_within: [HashMap<Word, Vec<(usize, Since)>>; 2] = Default::default();
    let mut named: [HashSet<Word>; 2] = Default::default();
    for (side, list) in compared.lists.into_iter().enumerate() {
        for (at, (one, since)) in list.uses.iter().zip(&compared.since[side]).enumerate() {
            let Some(since) = *since else { continue };
            named[side].insert(one.stands);
            if side == 1 || since == Since::Gone {
                let all = of_within[side].entry(one.within).or_default();
                all.push((at, since));
            }
        }
    }
    let mut parts = Vec::new();
    for within in compared.withins() {
        for uses in &mut of_within {
            for (at, since) in uses.remove(&within).unwrap_or_default() {
                let others = match since {
                    Since::Other => compared.other_ways(at),
                    _ => Vec::new(),
                };
                parts.push(Part::Use { since, at, others });
            }
        }
        for (side, since) in [(0, Since::Gone), (1, Since::Added)] {
            let only = compared.fails(side, within, &named);
            parts.extend(only.chunk_by(|a, b| a.0 == b.0).map(|of_one| Part::Fails {
                since,
                at: of_one[0].0,
                sources: of_one.iter().map(|(_, at)| *at).collect(),
            }));
        }
    }
    let same = compared.since[1].iter().filter(|since| since.is_none());
    Differs {
        parts,
        same: same.count(),
    }
}

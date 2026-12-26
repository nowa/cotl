//! `cotl effects --since LIST FILE`: what differs between the list of a file and one
//! that was kept (RFC 0017, "A list that was approved").
//!
//! Both are read from the lines of `cotl effects --json`, also the one of the file as it
//! is now: so what is compared is what a list says, and the two are read in one way.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::{self, Write as _};
use std::hash::Hash;
use std::sync::LazyLock;

use cotl_core::{Ahead, Function, LIST_WRITTEN, Limits, Record, Value, Work, function_named};

use crate::classes::{By, Class, Classes, Thing};
use crate::texts::Role;
use crate::{UseLine, as_json, fails_line, texts_as_json};

/// The most bytes of a list that is read: those of the longest one that the tool
/// writes, with its last line.
pub(crate) const LIST_READ: u64 = LIST_WRITTEN as u64 + 1024;

/// Numbers for things of one kind, from 0 in the order in which each is met first: two are
/// the same where their numbers are.
struct Numbered<K>(HashMap<K, u32>);

impl<K: Eq + Hash> Numbered<K> {
    fn new() -> Self {
        Self(HashMap::new())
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Word(u32);

/// The numbers of the texts. Both lists have theirs from one of these.
struct Words(Numbered<String>);

impl Words {
    fn of(&mut self, text: String) -> Word {
        Word(self.0.of(text))
    }
}

/// A list, as its lines have it.
#[derive(Default)]
struct List<'t> {
    texts: Vec<Text<'t>>,
    uses: Vec<Use<'t>>,
    fails: Vec<Fails<'t>>,
}

/// A file that the list was made from.
struct Text<'t> {
    line: &'t str,
    role: Role,
    file: String,
    /// The path to it from the folder of the file that is listed: empty for that one.
    path: String,
    sha256: String,
}

/// A use with an effect.
struct Use<'t> {
    line: &'t str,
    /// The action or the rule in which it is listed.
    within: Word,
    /// Everything that is said of it but its place and its sources.
    said: Word,
    /// The place of it, by which a source names it.
    stands: Word,
    sources: Vec<Given>,
}

/// What decides whether an action or a rule fails.
struct Fails<'t> {
    line: &'t str,
    within: Word,
    sources: Vec<Given>,
}

/// A source, of a use or of a failure.
#[derive(Clone, Copy)]
struct Given {
    /// The argument whose source it is, and whether its value is computed from it or
    /// decided by it.
    way: Word,
    /// What it is, by all that a list says of it but its place: two that are written the
    /// same have one number.
    what: Word,
    /// The place of the use that would give it.
    stands: Option<Word>,
    /// Whether it is an answer, and says that the step of it may fail.
    is_answer: bool,
}

/// The sources of an argument, or of a use itself, whose argument has no name.
struct Way {
    argument: String,
    /// `from` or `by`.
    word: &'static str,
    sources: Vec<Fields>,
}

impl Way {
    /// What tells it from the others of a use, to be numbered.
    fn key(&self) -> String {
        format!("{}\0{}", self.argument, self.word)
    }
}

/// An object of a list: its fields, each asked for by its name and as what it is.
struct Fields(Record);

static PARSE: LazyLock<&'static Function> =
    LazyLock::new(|| function_named("json.parse").expect("a function of the language"));

impl Fields {
    /// Reads a line of a list, or says why it is none.
    fn of_line(line: &str) -> Result<Self, String> {
        let limits = Limits {
            text: LIST_READ,
            list: u64::MAX,
            ..Limits::default()
        };
        let mut work = Work::new(None, limits);
        match PARSE.call(&[Value::text(line)], None, &Ahead(0), &mut work) {
            Ok(Value::Record(fields)) => Ok(Self(fields)),
            Ok(_) => Err("it is no object".to_owned()),
            Err(failure) => Err(failure.message.clone()),
        }
    }

    fn text(&self, name: &str) -> Result<&str, String> {
        match self.0.get_str(name) {
            Some(Value::Text(text)) => Ok(text.as_str()),
            _ => Err(format!("its `{name}` is no text")),
        }
    }

    fn number(&self, name: &str) -> Result<i64, String> {
        match self.0.get_str(name) {
            Some(Value::Int(number)) => Ok(*number),
            _ => Err(format!("its `{name}` is no whole number")),
        }
    }

    /// A list of texts, which is empty where the field is left out.
    fn texts(&self, name: &str) -> Result<Vec<String>, String> {
        let none = || format!("its `{name}` is no list of texts");
        match self.0.get_str(name) {
            None => Ok(Vec::new()),
            Some(Value::List(all)) => all
                .iter()
                .map(|one| match one {
                    Value::Text(text) => Ok(text.as_str().to_owned()),
                    _ => Err(none()),
                })
                .collect(),
            Some(_) => Err(none()),
        }
    }

    /// A record, which is empty where the field is left out.
    fn record(&self, name: &str) -> Result<Record, String> {
        match self.0.get_str(name) {
            None => Ok(Record::default()),
            Some(Value::Record(of)) => Ok(of.clone()),
            Some(_) => Err(format!("its `{name}` is no object")),
        }
    }

    /// A list of sources, which is empty where the field is left out.
    fn sources(&self, name: &str) -> Result<Vec<Self>, String> {
        let none = || format!("its `{name}` is no list of sources");
        match self.0.get_str(name) {
            None => Ok(Vec::new()),
            Some(Value::List(all)) => all
                .iter()
                .map(|one| match one {
                    Value::Record(of) => Ok(Self(of.clone())),
                    _ => Err(none()),
                })
                .collect(),
            Some(_) => Err(none()),
        }
    }

    /// The sources of the arguments and those of the use itself, in the order in which a
    /// list writes them.
    fn ways(&self) -> Result<Vec<Way>, String> {
        let mut ways = Vec::new();
        for (argument, of) in self.record("sources")?.iter() {
            let Value::Record(of) = of else {
                return Err("its `sources` has what is no object".to_owned());
            };
            let of = Self(of.clone());
            for word in ["from", "by"] {
                ways.push(Way {
                    argument: argument.as_str().to_owned(),
                    word,
                    sources: of.sources(word)?,
                });
            }
        }
        ways.push(Way {
            argument: String::new(),
            word: "by",
            sources: self.sources("by")?,
        });
        Ok(ways)
    }
}

/// The place of a use in a list: the action or the rule, the file, the line and the
/// column. Two uses of an action that is reached in two ways may have the same.
fn stands(within: &str, of: &Fields) -> Result<String, String> {
    let (file, line, column) = (of.text("file")?, of.number("line")?, of.number("column")?);
    Ok(format!("{within}\0{file}\0{line}\0{column}"))
}

/// What is said of a source without its place, which stands behind the words and before the
/// fields: `the answer of proc.read (line 4).out`.
fn without_place(said: &str, file: &str, line: i64) -> String {
    for place in [format!(" (line {line})"), format!(" ({file}:{line})")] {
        if let Some((before, after)) = said.rsplit_once(&place)
            && (after.is_empty() || after.starts_with(['.', '[']))
        {
            return format!("{before}{after}");
        }
    }
    said.to_owned()
}

impl<'t> List<'t> {
    /// Reads the lines that `cotl effects --json` prints for one file: all of them, and
    /// nothing else. The error says which line is none of such a list, and why.
    fn read(text: &'t str, words: &mut Words) -> Result<Self, String> {
        let mut list = Self::default();
        let mut ended = false;
        for (at, line) in text.lines().enumerate() {
            let read = if ended {
                Err("it stands behind the `summary`".to_owned())
            } else {
                list.line(line, words)
            };
            ended = read.map_err(|why| format!("line {}: {why}", at + 1))?;
        }
        if !ended {
            return Err("it does not end with a `summary`".to_owned());
        }
        Ok(list)
    }

    /// Reads one line, and tells whether it is the last.
    fn line(&mut self, line: &'t str, words: &mut Words) -> Result<bool, String> {
        let of = Fields::of_line(line)?;
        match of.text("kind")? {
            "file" => self.texts.push(Text::read(line, &of)?),
            "effect" => {
                let read = self.one_use(line, &of, words)?;
                self.uses.push(read);
            }
            "fails" => {
                let within = of.text("in")?;
                let sources = of.sources("from")?;
                // All of them come in one way, so that its text says nothing.
                let way = words.of(String::new());
                let sources = sources
                    .iter()
                    .map(|source| self.source(source, within, way, words))
                    .collect::<Result<_, _>>()?;
                self.fails.push(Fails {
                    line,
                    within: words.of(within.to_owned()),
                    sources,
                });
            }
            "summary" => {
                if of.number("errors")? > 0 {
                    return Err("the file had an error, and has no list".to_owned());
                }
                if of.number("files")? != 1 {
                    return Err("it is of more than one file".to_owned());
                }
                if of.number("effects")? != self.uses.len() as i64 {
                    return Err("its `effects` is not the count of the uses before it".to_owned());
                }
                let named = |role| self.texts.iter().filter(|text| text.role == role).count();
                if named(Role::Named) != 1 || named(Role::Place) > 1 {
                    return Err(
                        "the objects `file` with the hashes of the files are not there: the list \
                         was made by a version of cotl before 0.1.0-alpha.42, or it is not whole"
                            .to_owned(),
                    );
                }
                return Ok(true);
            }
            other => return Err(format!("a list has no object `{other}`")),
        }
        Ok(false)
    }

    fn one_use(&self, line: &'t str, of: &Fields, words: &mut Words) -> Result<Use<'t>, String> {
        let within = of.text("in")?;
        // What a list for a person writes of it is there, so that it can be written.
        of.texts("effect")?;
        of.text("said")?;
        let mut sources = Vec::new();
        for way in of.ways()? {
            let number = words.of(way.key());
            for source in &way.sources {
                sources.push(self.source(source, within, number, words)?);
            }
        }
        // The fields and the arguments are known by their names, in whatever order they
        // stand. A field that this version does not know is compared as any other.
        let mut said: Vec<String> = Vec::new();
        for (name, value) in of.0.iter() {
            let name = name.as_str();
            match value {
                _ if ["kind", "file", "line", "column", "said", "sources", "by"]
                    .contains(&name) => {}
                Value::Record(under) => said.extend(
                    under
                        .iter()
                        .map(|(of, value)| format!("{name}.{}: {}", of.as_str(), as_json(value))),
                ),
                Value::List(all) if name == "computed" => {
                    said.extend(all.iter().map(|of| format!("{name}: {}", as_json(of))));
                }
                _ => said.push(format!("{name}: {}", as_json(value))),
            }
        }
        said.sort_unstable();
        Ok(Use {
            line,
            within: words.of(within.to_owned()),
            said: words.of(said.join("\0")),
            stands: words.of(stands(within, of)?),
            sources,
        })
    }

    fn source(
        &self,
        of: &Fields,
        within: &str,
        way: Word,
        words: &mut Words,
    ) -> Result<Given, String> {
        // What a list for a person writes of it is there, so that it can be written.
        let (said, kind) = (of.text("said")?, of.text("kind")?);
        let name = match kind {
            "any" => "",
            _ => of.text("name")?,
        };
        let fields = texts_as_json(&of.texts("fields")?);
        let mut what = format!("{kind}\0{name}\0{fields}");
        let mut stood = None;
        match kind {
            "fact" | "answer" => {
                // The words round the name of an action are those of the version that made
                // the list. A fact is written as the file writes it.
                if kind == "fact" {
                    what.push('\0');
                    what.push_str(&without_place(said, of.text("file")?, of.number("line")?));
                }
                stood = Some(words.of(stands(within, of)?));
            }
            "kept" => {
                let file = of.text("file")?;
                let of_file = self.texts.iter().find(|text| text.file == file);
                let path = of_file.ok_or("a source is of a file that the list does not have")?;
                what = format!("{what}\0{}", path.path);
            }
            "argument" | "event" | "any" => {}
            // One of a later version.
            _ => {
                what.push('\0');
                what.push_str(said);
            }
        }
        Ok(Given {
            way,
            what: words.of(what),
            stands: stood,
            is_answer: kind == "answer",
        })
    }
}

impl<'t> Text<'t> {
    fn read(line: &'t str, of: &Fields) -> Result<Self, String> {
        let role = of.text("role")?;
        let role = Role::of_name(role).ok_or_else(|| format!("a file has no role `{role}`"))?;
        let path = match role {
            Role::Named => String::new(),
            _ => of.text("path")?.to_owned(),
        };
        Ok(Self {
            line,
            role,
            file: of.text("file")?.to_owned(),
            path,
            sha256: of.text("sha256")?.to_owned(),
        })
    }
}

/// How something in one of the lists stands to the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Since {
    Same,
    /// Only the kept list has it.
    Gone,
    /// Only the list of the file as it is now has it.
    Added,
    /// Both have it, and of a use another use gives one of its sources; a text is another.
    Other,
}

impl Since {
    const fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Gone => "gone",
            Self::Added => "added",
            Self::Other => "other",
        }
    }

    const fn mark(self) -> char {
        match self {
            Self::Same => ' ',
            Self::Gone => '-',
            Self::Added => '+',
            Self::Other => '~',
        }
    }

    /// The object of a list with the field that says it.
    fn line(self, line: &str) -> String {
        let line = line.strip_suffix('}').unwrap_or(line);
        format!("{line}, \"since\": \"{}\"}}", self.name())
    }
}

/// A source by what it is, and by the class of the use that gives it, where one that is
/// listed does.
type Source = (Word, Option<Class>);

/// The two lists beside each other: the kept one is the first.
struct Compared<'a, 't> {
    lists: [&'a List<'t>; 2],
    /// Of each use of either list how it stands to the other, and the use of the kept
    /// list with which one of the other makes a pair.
    since: [Vec<Since>; 2],
    pair: HashMap<usize, usize>,
    /// The class of the place at which a use of either list stands.
    places: [HashMap<Word, Class>; 2],
}

/// What is put into classes: the uses of the kept list, those of the list as it is now, and
/// then the places at which they stand. A source comes from a place, and a place from the
/// uses that stand there.
struct Things<'a, 't> {
    lists: [&'a List<'t>; 2],
    /// The places of either list.
    places: [HashMap<Word, Thing>; 2],
    /// How many uses stand at each place, in the order of the places.
    held: Vec<u32>,
    /// What comes from each thing, and by which way.
    into: Vec<Vec<(By, Thing)>>,
}

impl<'a, 't> Things<'a, 't> {
    /// The uses and their places, with the ways from the uses to these.
    fn of(lists: [&'a List<'t>; 2]) -> Self {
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
fn uses_of<'a, 't>(lists: [&'a List<'t>; 2]) -> impl Iterator<Item = (usize, &'a Use<'t>)> {
    let of = |side: usize| lists[side].uses.iter().map(move |one| (side, one));
    of(0).chain(of(1))
}

/// The places in a list of the uses that it has more of than the other list, by their
/// classes: of each class as many are the same as both lists have, the first of each.
fn more_of(own: &[Class], other: &[Class]) -> Vec<usize> {
    let mut left: HashMap<Class, usize> = HashMap::new();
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

impl<'a, 't> Compared<'a, 't> {
    fn new(lists: [&'a List<'t>; 2]) -> Self {
        let mut things = Things::of(lists);
        let alone = things.classes_alone();
        let classes = Classes::new(alone.clone(), &things.into).of;
        let (since, pair) = Self::pairs(lists, &alone, &classes);
        let places = things.places.map(|places| {
            let of_place = |(stands, place): (Word, Thing)| (stands, classes[place.at()]);
            places.into_iter().map(of_place).collect()
        });
        Self {
            lists,
            since,
            pair,
            places,
        }
    }

    /// How each use stands to the other list. Of those that only one list has, two that are
    /// written the same, `alone`, are a pair.
    fn pairs(
        lists: [&List<'_>; 2],
        alone: &[Class],
        classes: &[Class],
    ) -> ([Vec<Since>; 2], HashMap<usize, usize>) {
        let [kept, now] = lists.map(|list| list.uses.len());
        let (of_kept, of_now) = classes[..kept + now].split_at(kept);
        let mut since = [vec![Since::Same; kept], vec![Since::Same; now]];
        let mut lone: HashMap<Class, VecDeque<usize>> = HashMap::new();
        for at in more_of(of_kept, of_now) {
            since[0][at] = Since::Gone;
            lone.entry(alone[at]).or_default().push_back(at);
        }
        let mut pair = HashMap::new();
        for at in more_of(of_now, of_kept) {
            let other = lone.get_mut(&alone[kept + at]);
            since[1][at] = match other.and_then(VecDeque::pop_front) {
                None => Since::Added,
                Some(other) => {
                    since[0][other] = Since::Other;
                    pair.insert(at, other);
                    Since::Other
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
        let mut counts: HashMap<(Word, Source), i64> = HashMap::new();
        for (side, at, by) in [(0, self.pair[&new], -1), (1, new, 1)] {
            for of in &self.lists[side].uses[at].sources {
                *counts.entry((of.way, self.source(side, of))).or_default() += by;
            }
        }
        let others = counts.into_iter().filter(|(_, count)| *count != 0);
        others.map(|((way, _), _)| way).collect()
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
            let of = self.lists[side].fails.iter().enumerate();
            of.filter(move |(_, fails)| fails.within == within)
                .flat_map(|(nth, fails)| {
                    let sources = fails.sources.iter().enumerate();
                    sources.map(move |(at, of)| ((nth, at), of))
                })
        };
        let mut others: HashMap<Source, usize> = HashMap::new();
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

    /// The texts that are others: those of the list as it is now in its order, and then
    /// those that only the kept one has.
    fn texts(&self) -> Vec<(Since, &'a Text<'t>)> {
        // There is one file that is listed and one place at the most, whatever they are
        // called. The others are known by their paths.
        let key = |text: &'a Text<'t>| match text.role {
            Role::Named | Role::Place => (text.role, ""),
            Role::Used | Role::Pack => (text.role, text.path.as_str()),
        };
        let [kept, now] = self.lists;
        let mut had: HashMap<_, _> = kept.texts.iter().map(|text| (key(text), text)).collect();
        let mut others = Vec::new();
        for text in &now.texts {
            match had.remove(&key(text)) {
                None => others.push((Since::Added, text)),
                Some(old) if old.sha256 != text.sha256 => others.push((Since::Other, text)),
                Some(_) => {}
            }
        }
        let gone = kept
            .texts
            .iter()
            .filter(|text| had.contains_key(&key(text)));
        others.extend(gone.map(|text| (Since::Gone, text)));
        others
    }

    /// The actions and the rules of both lists, in the order of the file as it is now: one
    /// that only the kept list has stands behind the one that it stood behind.
    fn withins(&self) -> Vec<Word> {
        let order = |list: &List<'_>| {
            let mut seen = HashSet::new();
            let uses = list.uses.iter().map(|one| one.within);
            let fails = list.fails.iter().map(|one| one.within);
            let all = uses.chain(fails);
            all.filter(|within| seen.insert(*within))
                .collect::<Vec<_>>()
        };
        let [kept, now] = self.lists.map(order);
        let is_now: HashSet<Word> = now.iter().copied().collect();
        let mut behind: HashMap<Option<Word>, Vec<Word>> = HashMap::new();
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

/// What the comparison prints, and whether the list and every text are the same.
pub(crate) struct Answer {
    pub(crate) lines: String,
    pub(crate) is_same: bool,
}

/// Why two lists were not compared.
pub(crate) enum Unread {
    /// The kept one is none.
    Kept(String),
    /// That of the file as it is now cannot be read again.
    Now(String),
}

/// Compares the list of a file with the one that was kept, both as `cotl effects --json`
/// prints them.
pub(crate) fn compare(kept: &str, now: &str, json: bool) -> Result<Answer, Unread> {
    let mut words = Words(Numbered::new());
    let kept = List::read(kept, &mut words).map_err(Unread::Kept)?;
    let now = List::read(now, &mut words).map_err(Unread::Now)?;
    let compared = Compared::new([&kept, &now]);
    let mut out = Out {
        compared: &compared,
        words: &mut words,
        json,
        lines: String::new(),
    };
    let counts = out.all()?;
    Ok(Answer {
        is_same: counts.is_same_list() && counts.texts == 0,
        lines: out.lines,
    })
}

/// How many uses there are of each kind, of the other sources of failures, and of the
/// texts that are others.
struct Counts {
    added: usize,
    gone: usize,
    other: usize,
    same: usize,
    fails: usize,
    texts: usize,
}

impl Counts {
    const fn is_same_list(&self) -> bool {
        self.added + self.gone + self.other + self.fails == 0
    }
}

/// The lines, as they are made.
struct Out<'c, 'a, 't> {
    compared: &'c Compared<'a, 't>,
    words: &'c mut Words,
    json: bool,
    lines: String,
}

impl Out<'_, '_, '_> {
    fn line(&mut self, line: fmt::Arguments<'_>) {
        // A text takes what is written to it.
        let _ = writeln!(self.lines, "{line}");
    }

    fn all(&mut self) -> Result<Counts, Unread> {
        let compared = self.compared;
        // The uses of each action and of each rule, and the places of those that are printed.
        // Of a pair the one of the file as it is now is.
        let mut of_within: [HashMap<Word, Vec<usize>>; 2] = Default::default();
        let mut printed: [HashSet<Word>; 2] = Default::default();
        for side in [0, 1] {
            let uses = compared.lists[side].uses.iter();
            for (at, (one, since)) in uses.zip(&compared.since[side]).enumerate() {
                if *since == Since::Same {
                    continue;
                }
                printed[side].insert(one.stands);
                if side == 1 || *since == Since::Gone {
                    of_within[side].entry(one.within).or_default().push(at);
                }
            }
        }
        let texts = compared.texts();
        let of = |side: usize, since| {
            let all = compared.since[side].iter();
            all.filter(|of| **of == since).count()
        };
        let mut counts = Counts {
            added: of(1, Since::Added),
            gone: of(0, Since::Gone),
            other: of(1, Since::Other),
            same: of(1, Since::Same),
            fails: 0,
            texts: texts.len(),
        };
        if self.json {
            for (since, text) in &texts {
                self.line(format_args!("{}", since.line(text.line)));
            }
        }
        for within in compared.withins() {
            for side in [0, 1] {
                for at in of_within[side].remove(&within).unwrap_or_default() {
                    self.one_use(side, at).map_err(|why| match side {
                        0 => Unread::Kept(why),
                        _ => Unread::Now(why),
                    })?;
                }
            }
            for (side, since) in [(0, Since::Gone), (1, Since::Added)] {
                let only = compared.fails(side, within, &printed);
                counts.fails += only.len();
                for of_one in only.chunk_by(|a, b| a.0 == b.0) {
                    let fails = &compared.lists[side].fails[of_one[0].0];
                    let at: Vec<usize> = of_one.iter().map(|(_, at)| *at).collect();
                    self.fails(since, fails.line, &at).map_err(Unread::Now)?;
                }
            }
        }
        self.last(&counts, &texts);
        Ok(counts)
    }

    /// A use that is gone, added or of other answers.
    fn one_use(&mut self, side: usize, at: usize) -> Result<(), String> {
        let compared = self.compared;
        let (one, since) = (&compared.lists[side].uses[at], compared.since[side][at]);
        if self.json {
            self.line(format_args!("{}", since.line(one.line)));
            return Ok(());
        }
        let of = Fields::of_line(one.line)?;
        let is_deferred = matches!(of.0.get_str("deferred"), Some(deferred) if deferred.holds());
        let line = UseLine {
            file: of.text("file")?,
            line: of.number("line")?,
            effect: &of.texts("effect")?,
            used: of.text("said")?,
            within: of.text("in")?,
            times: of.number("times").ok(),
            is_deferred,
            program: &of.texts("program")?,
        };
        self.line(format_args!("{} {line}", since.mark()));
        // Of a use whose answers are others the lines that say so.
        let others = (since == Since::Other).then(|| compared.other_ways(at));
        for way in of.ways()? {
            let number = self.words.of(way.key());
            let is_said = others
                .as_ref()
                .is_none_or(|others| others.contains(&number));
            if is_said && !way.sources.is_empty() {
                let said = said_once(&way.sources)?;
                let words = [way.argument.as_str(), way.word, said.as_str()];
                let words = &words[usize::from(way.argument.is_empty())..];
                self.line(format_args!("    {}", words.join(" ")));
            }
        }
        Ok(())
    }

    /// The sources of what makes an action or a rule fail that only one of the lists has:
    /// `at` are their numbers in the object.
    fn fails(&mut self, since: Since, line: &str, at: &[usize]) -> Result<(), String> {
        let of = Fields::of_line(line)?;
        let (file, number, within) = (of.text("file")?, of.number("line")?, of.text("in")?);
        let all = of.sources("from")?.into_iter().enumerate();
        let only = all.filter(|(nth, _)| at.binary_search(nth).is_ok());
        let only: Vec<Fields> = only.map(|(_, of)| of).collect();
        if self.json {
            let from = Value::list(only.into_iter().map(|of| Value::Record(of.0)).collect());
            let line = fails_line(file, number, within, &from);
            self.line(format_args!("{}", since.line(&line)));
        } else {
            let said = said_once(&only)?;
            self.line(format_args!(
                "{} {file}:{number}: fails: {within}",
                since.mark()
            ));
            self.line(format_args!("    by {said}"));
        }
        Ok(())
    }

    /// The counts, and what is said where only the list or only a text is another.
    fn last(&mut self, counts: &Counts, texts: &[(Since, &Text<'_>)]) {
        let &Counts {
            added,
            gone,
            other,
            same,
            ..
        } = counts;
        if self.json {
            self.line(format_args!(
                "{{\"kind\": \"summary\", \"files\": 1, \"added\": {added}, \"gone\": {gone}, \
                 \"other\": {other}, \"same\": {same}, \"texts\": {}, \"errors\": 0}}",
                counts.texts
            ));
            return;
        }
        match (counts.is_same_list(), texts.is_empty()) {
            (true, false) => self.line(format_args!(
                "the list is the same, and the text is not: a condition, a number or the order \
                 of the steps may be another"
            )),
            (false, true) => self.line(format_args!(
                "every text is the same, and the list is not: it was made by another version of \
                 cotl, or with other options"
            )),
            _ => {}
        }
        let names: Vec<&str> = texts.iter().map(|(_, text)| text.file.as_str()).collect();
        let names = if names.is_empty() {
            String::new()
        } else {
            format!("; other text: {}", names.join(", "))
        };
        self.line(format_args!(
            "{added} added, {gone} gone, {other} with other answers, {same} the same{names}"
        ));
    }
}

/// Several sources as a list for a person writes them: each that is written the same once.
fn said_once(all: &[Fields]) -> Result<String, String> {
    let mut seen = HashSet::new();
    let mut said = Vec::with_capacity(all.len());
    for of in all {
        let one = of.text("said")?;
        if seen.insert(one) {
            said.push(one);
        }
    }
    Ok(said.join(", "))
}

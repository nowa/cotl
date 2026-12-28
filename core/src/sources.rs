//! What each use of a list comes from: what `cotl effects` says of it below its line
//! (RFC 0017, "Sources of a use").
//!
//! What a file computes, it computes from what its run is given: from what a fact gives
//! at one place of the text, from what an action of a pack gives at one step, from an
//! argument of the action, from the event of a rule, and from a kept value. Each of
//! these is a source, and two things are said of a use, each a set of sources:
//!
//! - **from** of an argument: its value is computed from these. **by** of an argument:
//!   these decide which of several values it has.
//! - **by** of the use: these decide whether it is made, and how often.
//!
//! Of an action as a whole the sources are said that decide whether a run of it ends
//! with a failure, and those that the message of that failure is computed from.
//!
//! All of it is worked out from the text. It may name a source that changes nothing, and
//! leaves out none that does: what two runs are given that differ in no source of a use
//! has no way into that use. So wherever this does not know, it says more.
//!
//! What stands in an action, a function or a `let` is gone through once, or a few times
//! where it reaches itself, and what is known of it is taken to each place that uses it.
//! What is known has a bound, and so has the work: past it every use comes from
//! anything. A file cannot be written to make the list slow.

mod known;
mod walk;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::CHECKS;
use crate::effects::{self, Effect, Group, Head, Reach, Root};
use crate::finding::Finding;
use crate::form::Form;
use crate::host::Host;
use crate::ops;
use crate::shape::Names;
use crate::tables::{HashMap, HashSet};
use crate::value::{Record, Value};

use known::{Atom, Base, Set, Stands, Table};
use walk::{Asked, Now, Place, Walk};

/// The most sources that are named in one place.
const NAMED: usize = 64;

/// The work that a file may ask for: so much, and so much more for each value that
/// stands in the text. A file that people write asks for a small part of it.
const WORK: u64 = 1_000_000;
const WORK_OF_A_VALUE: u64 = 16;

/// The most sources that a list names in all.
const TOLD: usize = 1 << 18;

/// The ways by which a source comes to a use otherwise than through the value that is
/// computed from it. Each is one that a list could lack, and a test shows that it finds
/// a list without it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// What decides about a `return`, a `stop` or a `fail` decides about the steps
    /// behind it.
    After,
    /// What decides about a `break` or a `continue` decides about the rest of the loop.
    Inside,
    /// What decides which of two ways was gone decides about a name that they left with
    /// other values.
    Met,
    /// A name holds behind a loop, and in its next turn, what it held where a `break` or a
    /// `continue` left the steps, also where the steps behind that set it anew.
    Left,
    /// Two ways may leave a name with other values of the same sources.
    Wrote,
    /// A `fail` in a function or in an action of a file is one of what uses it.
    Raised,
    /// What a call may fail on decides about the steps behind its `else`.
    Behind,
    /// What a step may fail on decides about the steps behind it, where an `else` around
    /// them takes the failure.
    Taken,
    /// A use for one element, or one before a `retry`, decides about the next.
    Again,
    /// A kept value comes from what it is set to.
    Kept,
    /// An argument that is left out comes from the value after its `=`.
    Default,
    /// The answer of what is not listed comes from what it was asked with.
    Asked,
}

impl Way {
    /// All of them.
    pub const ALL: [Self; 12] = [
        Self::After,
        Self::Inside,
        Self::Met,
        Self::Left,
        Self::Wrote,
        Self::Raised,
        Self::Behind,
        Self::Taken,
        Self::Again,
        Self::Kept,
        Self::Default,
        Self::Asked,
    ];
}

thread_local! {
    static LEFT_OUT: Cell<Option<Way>> = const { Cell::new(None) };
}

/// Leaves out a way in this thread. A test needs it, and a build for people has it not.
#[doc(hidden)]
pub fn leave_out(way: Option<Way>) {
    LEFT_OUT.set(way);
}

/// Whether a list follows this way.
fn holds(way: Way) -> bool {
    !CHECKS || LEFT_OUT.get() != Some(way)
}

/// What kind of thing a source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SourceKind {
    /// What a fact gives at one place of the text.
    Fact,
    /// What an action of a pack gives at one step, or that it fails.
    Answer,
    /// An argument of the action that is listed.
    Argument,
    /// The event that sets a rule off, or its name.
    Event,
    /// A kept value, as the run finds it.
    Kept,
    /// All that the run is given: more sources than are named.
    Any,
}

impl SourceKind {
    /// The word for it in the lines of `--json`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Answer => "answer",
            Self::Argument => "argument",
            Self::Event => "event",
            Self::Kept => "kept",
            Self::Any => "any",
        }
    }
}

/// Where a source stands.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SourcePlace {
    /// The file.
    pub file: Arc<str>,
    /// The line in it.
    pub line: u32,
    /// The byte of the file at which it begins.
    pub at: u32,
}

/// Something that a run is given and does not compute.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Source {
    /// How a list writes it: `env("HOME")`, `the answer of proc.read (line 4)`.
    pub said: String,
    /// What it is.
    pub kind: SourceKind,
    /// The name of the fact, of the action, of the argument or of the kept value.
    pub name: String,
    /// Where it stands, which an argument and an event do not.
    pub place: Option<SourcePlace>,
    /// The field of it that is meant, and the field of that one. Empty where it is meant
    /// as a whole.
    pub fields: Vec<String>,
}

impl Source {
    /// The same as a value, for a program that reads the list. `column` says of a place the
    /// column that it has in the text of its file, which the host has at hand: with it a
    /// place tells one use from another on its line.
    #[must_use]
    pub(crate) fn as_value(&self, column: &dyn Fn(&SourcePlace) -> u32) -> Value {
        let mut of = Record::default();
        of.set("said".into(), Value::text(self.said.clone()));
        of.set("kind".into(), Value::text(self.kind.as_str()));
        if self.kind != SourceKind::Any {
            of.set("name".into(), Value::text(self.name.clone()));
        }
        if let Some(place) = &self.place {
            of.set("file".into(), Value::text(&*place.file));
            of.set("line".into(), Value::Int(i64::from(place.line)));
            of.set("column".into(), Value::Int(i64::from(column(place))));
        }
        if !self.fields.is_empty() {
            let fields = self.fields.iter().map(|name| Value::text(name.clone()));
            of.set("fields".into(), Value::list(fields.collect()));
        }
        Value::Record(of)
    }

    /// The same of several.
    #[must_use]
    pub(crate) fn all_as_value(all: &[Self], column: &dyn Fn(&SourcePlace) -> u32) -> Value {
        Value::list(all.iter().map(|source| source.as_value(column)).collect())
    }

    /// Several as a list for a person writes them. Of those that are written the same the
    /// first is named: another may stand between two uses of one line.
    fn all_said(all: &[Self]) -> String {
        let mut named = HashSet::default();
        let said = all.iter().map(|source| &*source.said);
        let said: Vec<&str> = said.filter(|said| named.insert(*said)).collect();
        said.join(", ")
    }
}

/// What an argument of a use comes from.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ArgumentSources {
    /// The name of the argument.
    pub name: String,
    /// What its value is computed from.
    pub from: Vec<Source>,
    /// What decides which of several values it has.
    pub by: Vec<Source>,
}

/// A use with an effect, and what it comes from.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ListedUse {
    /// The use.
    pub effect: Effect,
    /// The byte of its file at which it begins.
    pub at: u32,
    /// Its arguments, in the order of the parameters: those that have a source.
    pub args: Vec<ArgumentSources>,
    /// What decides whether it is made, and how often.
    pub by: Vec<Source>,
}

impl ListedUse {
    /// The lines that stand below the use in a list for a person.
    pub fn lines(&self) -> impl Iterator<Item = String> {
        let line = |name: &str, word: &str, all: &[Source]| {
            let said = Source::all_said(all);
            (!all.is_empty()).then(|| format!("{name}{word} {said}"))
        };
        let args = self.args.iter().flat_map(move |arg| {
            let name = format!("{} ", arg.name);
            [line(&name, "from", &arg.from), line(&name, "by", &arg.by)]
        });
        args.chain([line("", "by", &self.by)]).flatten()
    }

    /// What its arguments come from, under their names, and `None` where none has a
    /// source. `column` says of a place the column that it has in the text of its file,
    /// which the host has at hand.
    #[must_use]
    pub fn sources(&self, column: &dyn Fn(&SourcePlace) -> u32) -> Option<Value> {
        let mut all = Record::default();
        for arg in &self.args {
            let mut of = Record::default();
            for (word, sources) in [("from", &arg.from), ("by", &arg.by)] {
                if !sources.is_empty() {
                    of.set(word.into(), Source::all_as_value(sources, column));
                }
            }
            all.set(arg.name.as_str().into(), Value::Record(of));
        }
        (!self.args.is_empty()).then_some(Value::Record(all))
    }
}

/// What is listed of an action that a file gives, or of a rule of it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Listed {
    /// The name under which the list shows the file.
    pub file: Arc<str>,
    /// The name of the action, or the head of the rule on one line.
    pub within: Arc<str>,
    /// The line at which it stands in the file.
    pub line: u32,
    /// Its uses with an effect, in the order of the text.
    pub uses: Vec<ListedUse>,
    /// What decides whether a run of it ends with a failure, and what the message of
    /// that failure is computed from.
    pub fails: Vec<Source>,
    /// Where it begins.
    head: Head,
}

impl Listed {
    /// What the file has in the place of its list, where the list passes
    /// [`LIST_WRITTEN`](effects::LIST_WRITTEN) with what is listed here.
    #[must_use]
    pub fn passes(&self) -> Box<Finding> {
        self.head.passes("64 MiB")
    }
}

/// What is known of the uses of one root.
#[derive(Default)]
struct Traced {
    asked: BTreeMap<Place, Asked>,
    fails: Set,
}

/// What the kept values are set to, by their file and their number.
type Keeps = BTreeMap<(u32, u32), (Set, Set)>;

fn line_of(form: &Form, start: u32) -> u32 {
    form.line_starts.partition_point(|&begins| begins <= start) as u32
}

/// The list of the last of the files, which it shows under this name.
pub(crate) fn of(forms: &[Form], host: &Host, shown: &str) -> Result<Vec<Listed>, Box<Finding>> {
    let own = forms.len() as u32 - 1;
    let form = &forms[own as usize];
    let names = Names::new(forms);
    let reach = effects::reach(forms, host, &names);
    let all = effects::of(form, &reach)?;
    let values: usize = forms.iter().map(|form| form.nodes.len()).sum();
    let mut table = Table::new(forms, WORK + WORK_OF_A_VALUE * values as u64);
    let mut keeps = Keeps::new();
    let mut traced = trace(&reach, host, &mut table, &mut keeps);
    let is_spent = table.is_spent();
    if is_spent {
        // Nothing was worked out to its end, so nothing of it is said.
        traced.fill_with(|| Traced {
            fails: Set::any(),
            ..Traced::default()
        });
    }
    let shown: Arc<str> = shown.into();
    let teller = Teller::new(&table, host, &names, &keeps, own, shown.clone());
    let listed = all.into_iter().zip(&reach.roots).zip(traced);
    let listed = listed.map(|((uses, root), traced)| {
        let head = Head::new(form, root);
        let uses = uses.into_iter().map(|mut effect| {
            let file = teller.shown_name(effect.place.0);
            let asked = match traced.asked.get(&effect.place) {
                Some(asked) => asked,
                None if is_spent => &Asked::any(&effect),
                // It stands in the value after the `=` of a parameter that every use
                // gives an argument for. No run makes it, so nothing decides about it.
                None => &Asked::default(),
            };
            let (args, by) = teller.used(&effect, asked, &file);
            effect.file = file;
            let at = effect.place.1;
            let listed = ListedUse {
                effect,
                at,
                args,
                by,
            };
            teller.fits().then_some(listed)
        });
        let listed = Listed {
            file: shown.clone(),
            within: root.name.into(),
            line: head.start.line,
            uses: uses.collect::<Option<_>>().unwrap_or_default(),
            fails: teller.tell(&teller.all(&traced.fails), &shown),
            head,
        };
        if teller.fits() {
            Ok(listed)
        } else {
            Err(listed.passes())
        }
    });
    listed.collect()
}

/// Works out what the uses of each root come from.
fn trace<'a>(
    reach: &Reach<'a>,
    host: &'a Host,
    table: &mut Table<'a>,
    keeps: &mut Keeps,
) -> Vec<Traced> {
    let mut known = HashMap::default();
    for Group { units, is_alone } in &reach.groups {
        // What is known of those that reach one another grows until it holds of all.
        loop {
            let mut grew = false;
            for unit in units {
                let whole = walk::whole(*unit, table, host, &known);
                if known
                    .get(unit)
                    .is_none_or(|before: &Rc<_>| **before != whole)
                {
                    known.insert(*unit, Rc::new(whole));
                    grew = true;
                }
            }
            if *is_alone || !grew || table.is_spent() {
                break;
            }
        }
    }
    let traced = reach.roots.iter().map(|root| {
        let mut walk = Walk::new(root.units[0].file(), table, host, &known);
        let fails = begun(&mut walk, root);
        for (keep, (from, by)) in &walk.found.keeps {
            let (all_from, all_by) = keeps.entry(*keep).or_default();
            all_from.add(from);
            all_by.add(by);
        }
        Traced {
            asked: walk.found.asked,
            fails,
        }
    });
    traced.collect()
}

/// A run of a root begins. Gives what decides whether it ends with a failure.
fn begun(walk: &mut Walk<'_, '_>, root: &Root<'_>) -> Set {
    let known = walk.known;
    let of = |at: usize| known.get(&root.units[at]).map(|whole| &**whole);
    let mut now = Now::default();
    let mut by = Set::default();
    if root.is_rule {
        let given = [
            walk.table.source(Base::Event),
            walk.table.source(Base::EventName),
        ];
        let last = root.units.len() - 1;
        if last > 0
            && let Some(when) = of(0)
        {
            // A condition that fails does not hold, and ends no run.
            by = walk.condition(&when.own, &given);
            walk.found.said = Set::default();
        }
        if let Some(then) = of(last) {
            walk.enter(&then.own, &given, &by, &mut now);
        }
    } else if let Some(whole) = of(0) {
        let params = root.units[0].params(walk.table.forms);
        let mut given = Vec::new();
        for (at, param) in params.iter().enumerate() {
            let base = Base::Argument(at as u32, param.name.as_str().into());
            let mut argument = walk.table.source(base);
            if let Some(default) = &whole.defaults[at]
                && holds(Way::Default)
            {
                // Whoever begins the action gives the argument, or leaves it out.
                let decided = argument.all();
                let (default, _) = walk.enter(default, &[], &decided, &mut now);
                argument = argument.or(&default);
            }
            given.push(argument);
        }
        walk.enter(&whole.own, &given, &by, &mut now);
    }
    now.failed().with(&walk.found.said)
}

/// Writes the sources of a set.
struct Teller<'t, 'a> {
    table: &'t Table<'a>,
    host: &'a Host,
    names: &'t Names<'a>,
    /// The number of the file that is listed, and the name under which it is shown.
    own: u32,
    shown: Arc<str>,
    /// What each kept value is set to, with what the kept values among that are set to.
    keeps: Keeps,
    /// How the use of a fact is written that stands there.
    facts: HashMap<Place, Arc<str>>,
    /// The uses of facts that stand at more than one place as they are written.
    alike: HashSet<Arc<str>>,
    /// The names of kept values that more than one file keeps.
    kept_alike: HashSet<&'a str>,
    /// How many sources may still be named.
    left: Cell<usize>,
    /// How many bytes their words may still have, and `None` once they had more. A fact
    /// that is written with a long argument has its words at each use that it reaches.
    words: Cell<Option<usize>>,
}

impl<'t, 'a> Teller<'t, 'a> {
    fn new(
        table: &'t Table<'a>,
        host: &'a Host,
        names: &'t Names<'a>,
        keeps: &Keeps,
        own: u32,
        shown: Arc<str>,
    ) -> Self {
        let mut teller = Self {
            table,
            host,
            names,
            own,
            shown,
            keeps: closed(table, keeps),
            facts: HashMap::default(),
            alike: HashSet::default(),
            kept_alike: HashSet::default(),
            left: Cell::new(TOLD),
            words: Cell::new(Some(effects::LIST_WRITTEN)),
        };
        let mut once = HashSet::default();
        for base in table.bases() {
            let Base::Fact(file, start) = *base else {
                continue;
            };
            if teller.facts.contains_key(&(file, start)) {
                continue;
            }
            let said: Arc<str> = teller.fact(file, start).into();
            if !once.insert(said.clone()) {
                teller.alike.insert(said.clone());
            }
            teller.facts.insert((file, start), said);
        }
        let mut once = HashSet::default();
        for (form, at) in table.forms.iter().zip(0..) {
            if table.first(at) != at {
                continue;
            }
            for keep in &form.keeps {
                if !once.insert(&*keep.name) {
                    teller.kept_alike.insert(&keep.name);
                }
            }
        }
        teller
    }

    /// Whether the words of all that was named so far are no longer than a list.
    fn fits(&self) -> bool {
        self.words.get().is_some()
    }

    /// The use of a fact as a file writes it.
    fn fact(&self, file: u32, start: u32) -> String {
        let Some(Stands::Fact(fact, args)) = self.table.stand.get(&(file, start)) else {
            return String::new();
        };
        effects::fact_as_written(self.table.forms, self.host, self.names, file, *fact, args)
    }

    /// The name under which a file is shown.
    fn shown_name(&self, file: u32) -> Arc<str> {
        let name = &self.table.forms[file as usize].name;
        if *name == self.table.forms[self.own as usize].name {
            self.shown.clone()
        } else {
            name.clone()
        }
    }

    /// With each kept value what the file sets it to, in this run or in one before it.
    fn with_kept(&self, from: &Set, by: &Set) -> (Set, Set) {
        let (mut all_from, mut all_by) = (from.clone(), by.clone());
        for (set, is_from) in [(from, true), (by, false)] {
            for keep in kept_in(self.table, set) {
                if let Some((from, by)) = self.keeps.get(&keep) {
                    if is_from { &mut all_from } else { &mut all_by }.add(from);
                    all_by.add(by);
                }
            }
        }
        (all_from, all_by)
    }

    /// The same of one set.
    fn all(&self, set: &Set) -> Set {
        self.with_kept(&Set::default(), set).1
    }

    /// The arguments of a use and what decides about it, for a list in which the use
    /// stands in that file.
    fn used(
        &self,
        effect: &Effect,
        asked: &Asked,
        file: &Arc<str>,
    ) -> (Vec<ArgumentSources>, Vec<Source>) {
        let mut args = Vec::new();
        for name in self.host.sorted_args(&effect.name, asked.args.keys()) {
            let (from, by) = &asked.args[&name];
            let (from, by) = self.with_kept(from, by);
            let from = self.reduced(&from);
            let mut by = self.reduced(&by);
            // What it is computed from is not named again as what decides about it.
            if let (Some(from), Some(by)) = (&from, &mut by) {
                by.retain(|atom| !from.iter().any(|whole| self.holds(*whole, *atom)));
            } else if from.is_none() {
                by = Some(Vec::new());
            }
            let from = self.written(from, file);
            let by = self.written(by, file);
            if !from.is_empty() || !by.is_empty() {
                let name = name.to_string();
                args.push(ArgumentSources { name, from, by });
            }
        }
        (args, self.tell(&self.all(&asked.by), file))
    }

    /// Whether the first is the second, or the whole of which it is a field.
    fn holds(&self, whole: Atom, part: Atom) -> bool {
        let ((one, path), (other, field)) = (self.table.atom(whole), self.table.atom(part));
        one == other && field.starts_with(path)
    }

    /// The sources of a set in the order in which they are named, without the fields of
    /// one that is there as a whole. `None` where they are more than are named.
    fn reduced(&self, set: &Set) -> Option<Vec<Atom>> {
        if set.is_any() {
            return None;
        }
        let mut all = set.atoms().to_vec();
        // Those that stand in the text come first, in its order, and those of the file
        // itself before those of the files that it uses. A whole stands before its
        // fields.
        let key = |atom: &Atom| {
            let (base, path) = self.table.atom(*atom);
            let (kind, file, at) = match base {
                Base::Fact(file, at) | Base::Call(file, at) => (0, *file, *at),
                Base::Argument(at, _) => (1, 0, *at),
                Base::Event => (2, 0, 0),
                Base::EventName => (3, 0, 0),
                Base::Keep(file, at) => (4, *file, *at),
                Base::Param(at) => (5, 0, *at),
            };
            let is_own = file == self.table.first(self.own);
            (kind, !is_own, file, at, path)
        };
        all.sort_by(|a, b| key(a).cmp(&key(b)));
        all.dedup_by(|part, whole| self.holds(*whole, *part));
        (all.len() <= NAMED).then_some(all)
    }

    fn tell(&self, set: &Set, file: &Arc<str>) -> Vec<Source> {
        self.written(self.reduced(set), file)
    }

    fn written(&self, all: Option<Vec<Atom>>, file: &Arc<str>) -> Vec<Source> {
        let left = all
            .as_ref()
            .and_then(|all| self.left.get().checked_sub(all.len()));
        let (Some(all), Some(left)) = (all, left) else {
            return vec![Source {
                said: "anything".to_owned(),
                kind: SourceKind::Any,
                name: String::new(),
                place: None,
                fields: Vec::new(),
            }];
        };
        self.left.set(left);
        if !self.fits() {
            return Vec::new();
        }
        let all: Vec<Source> = all
            .into_iter()
            .map(|atom| self.source(atom, file))
            .collect();
        let words = Source::all_said(&all).len();
        self.words
            .set(self.words.get().and_then(|left| left.checked_sub(words)));
        all
    }

    /// A source, as a list writes it below a use that stands in that file.
    fn source(&self, atom: Atom, beside: &Arc<str>) -> Source {
        let (base, path) = self.table.atom(atom);
        let forms = self.table.forms;
        let place = |file: u32, at: u32| SourcePlace {
            file: self.shown_name(file),
            line: line_of(&forms[file as usize], at),
            at,
        };
        // `(line 4)`, and `(lib.cotl:8)` for a place in another file.
        let stands = |place: &SourcePlace| {
            if place.file == *beside {
                format!(" (line {})", place.line)
            } else {
                format!(" ({}:{})", place.file, place.line)
            }
        };
        let (kind, name, place, mut said) = match base {
            Base::Fact(file, at) => {
                let place = place(*file, *at);
                let written = &self.facts[&(*file, *at)];
                let mut said = written.to_string();
                if self.alike.contains(written) {
                    said.push_str(&stands(&place));
                }
                let name = match self.table.stand.get(&(*file, *at)) {
                    Some(Stands::Fact(fact, _)) => &*forms[*file as usize].facts[*fact as usize],
                    _ => "",
                };
                (SourceKind::Fact, name, Some(place), said)
            }
            Base::Call(file, at) => {
                let place = place(*file, *at);
                let name = match self.table.stand.get(&(*file, *at)) {
                    Some(Stands::Action(name)) => *name,
                    _ => "",
                };
                let said = format!("the answer of {name}{}", stands(&place));
                (SourceKind::Answer, name, Some(place), said)
            }
            Base::Argument(_, name) => {
                let said = format!("the argument {name}");
                (SourceKind::Argument, &**name, None, said)
            }
            Base::Event => (SourceKind::Event, "event", None, "event".to_owned()),
            Base::EventName => {
                let name = "event_name";
                (SourceKind::Event, name, None, name.to_owned())
            }
            Base::Keep(file, number) => {
                let form = &forms[*file as usize];
                let keep = &form.keeps[*number as usize];
                let place = place(*file, form.spans[keep.begins as usize].start);
                let mut said = format!("the kept value {}", keep.name);
                if self.kept_alike.contains(&*keep.name) {
                    said.push_str(&stands(&place));
                }
                (SourceKind::Kept, &*keep.name, Some(place), said)
            }
            // A use puts an argument in the place of each before a list is written.
            Base::Param(_) => (SourceKind::Any, "", None, "anything".to_owned()),
        };
        for field in path {
            ops::write_field(field, &mut said);
        }
        Source {
            said,
            kind,
            name: name.to_owned(),
            place,
            fields: path.iter().map(|name| name.to_string()).collect(),
        }
    }
}

/// The kept values among the sources of a set.
fn kept_in(table: &Table<'_>, set: &Set) -> BTreeSet<(u32, u32)> {
    if set.is_any() || !holds(Way::Kept) {
        return BTreeSet::new();
    }
    let bases = set.atoms().iter().map(|atom| &table.atom(*atom).0);
    let kept = bases.filter_map(|base| match base {
        Base::Keep(file, number) => Some((*file, *number)),
        _ => None,
    });
    kept.collect()
}

/// What each kept value is set to, where the kept values that it is set to are followed.
fn closed(table: &Table<'_>, keeps: &Keeps) -> Keeps {
    let mut all = keeps.clone();
    loop {
        let mut grew = false;
        for keep in keeps.keys() {
            let (mut from, mut by) = all[keep].clone();
            for other in kept_in(table, &from) {
                if let Some((more, decided)) = all.get(&other) {
                    from.add(more);
                    by.add(decided);
                }
            }
            for other in kept_in(table, &by) {
                if let Some((more, decided)) = all.get(&other) {
                    by.add(more);
                    by.add(decided);
                }
            }
            if all[keep] != (from.clone(), by.clone()) {
                all.insert(*keep, (from, by));
                grew = true;
            }
        }
        if !grew {
            return all;
        }
    }
}

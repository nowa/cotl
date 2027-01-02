//! A host as the reader sees it: one place, and the packs that the host has.
//!
//! A file reads, uses and hears only what its place mounts. What a pack of the host has
//! and the place does not mount is told apart from what nothing has, so that the finding
//! can say which it is.

use crate::tables::HashMap;
use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use crate::effects::Effect;
use crate::failure::{Failure, FailureCode};
use crate::functions::KindSet;
use crate::head::ActionHead;
use crate::names::kinds_taken;
use crate::ops;
use crate::pack::{Action, DataError, Event, Fact, Kinds, Pack, Place, Schema, fits};
use crate::ready::Built;
use crate::shape::Shape;
use crate::token::is_word;
use crate::value::{Kind, Record, Value};
use names::{Entries, Entry, Given, Names};

pub(crate) mod names;

/// A place and the packs of its host, checked against one another.
#[derive(Clone, Debug)]
pub struct Host {
    place: Place,
    /// The packs, and where each name is among them.
    names: Names,
    /// What it says of the heads of a file's actions, where it begins them by those.
    head_rule: HeadRule,
}

/// The rule of a host that begins actions by their heads.
type OfHeads = dyn Fn(&[ActionHead]) -> Vec<UnfitHead> + Send + Sync;

/// The rule, where a host has one. It is held in one place, so that a copy of the host
/// is not another rule.
#[derive(Clone, Default)]
struct HeadRule(Option<Arc<OfHeads>>);

impl fmt::Debug for HeadRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "a rule" } else { "none" })
    }
}

/// An action that a host could not begin by its head.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnfitHead {
    /// The number of the action among those that the host was asked about.
    pub action: usize,
    /// The number of the parameter that stands in the way.
    pub param: usize,
    /// Why, in one line.
    pub message: String,
    /// What to write in its place.
    pub hint: String,
    /// Whether the file is in error by it, so that it is not begun at all. Without that it is
    /// a warning.
    pub is_error: bool,
}

impl UnfitHead {
    /// The parameter `param` of the action `action`, both by their numbers, why it stands
    /// in the way, and what to write in its place.
    pub fn new(
        action: usize,
        param: usize,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            action,
            param,
            message: message.into(),
            hint: hint.into(),
            is_error: false,
        }
    }

    /// The same as an error of the file: for an action that is begun by its head and by
    /// nothing else.
    #[must_use]
    pub fn as_error(mut self) -> Self {
        self.is_error = true;
        self
    }
}

/// The word of an effect that says that programs are started.
const STARTS: &str = "starts";

/// What a name is at a place.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Mounted<'a, T> {
    /// The place mounts it.
    Here(&'a T),
    /// A pack of the host has it, and the place does not mount it.
    NotHere,
    /// No pack of the host has it.
    Nothing,
}

impl Host {
    /// Puts a place together with the packs of its host. Every pack that the place
    /// names must be among them, and the names of two packs that it mounts must not meet.
    pub fn new(place: Place, mut packs: Vec<Pack>) -> Result<Self, DataError> {
        let fail = |message: String| {
            Err(DataError {
                at: String::new(),
                message,
            })
        };
        for (at, pack) in packs.iter().enumerate() {
            if packs[..at].iter().any(|earlier| earlier.name == pack.name) {
                return fail(format!("two packs are named `{}`", pack.name));
            }
        }
        for name in place.packs.iter() {
            if !packs.iter().any(|pack| pack.name == name) {
                return fail(format!(
                    "the place `{}` mounts the pack `{name}`, which was not given",
                    place.name
                ));
            }
        }
        // The program of a pack is of the run that it is started for, and so is each
        // action that it does.
        for pack in packs
            .iter_mut()
            .filter(|pack| place.has_program(&pack.name))
        {
            for action in &mut pack.actions {
                action.of_run = true;
                action.effect.every.retain(|word| word != STARTS);
                action.effect.every.insert(0, STARTS.to_owned());
                action.effect.is_said = true;
            }
            // So is each stream, whose first opening starts the program as an action does.
            for fact in pack.facts.iter_mut().filter(|fact| fact.stream) {
                fact.of_run = true;
                fact.effect.every.retain(|word| word != STARTS);
                fact.effect.every.insert(0, STARTS.to_owned());
                fact.effect.is_said = true;
            }
        }
        if let Some(hosts) = place.hosts() {
            for pack in &mut packs {
                let of_facts = pack
                    .facts
                    .iter_mut()
                    .filter_map(|fact| fact.params.as_mut());
                let of_actions = pack.actions.iter_mut().map(|action| &mut action.params);
                of_facts.chain(of_actions).for_each(|of| of.reaches(hosts));
            }
        }
        // What a program or a source does is asked for over a pipe, whatever its pack says.
        for pack in packs.iter_mut().filter(|pack| place.asks_for(&pack.name)) {
            for action in &mut pack.actions {
                action.waits = true;
                action.is_asked_for = true;
            }
            for fact in pack.facts.iter_mut().filter(|fact| fact.stream) {
                fact.is_asked_for = true;
            }
        }
        // Each name that is mounted, with the pack that has it.
        let mut mounted: HashMap<&str, &str> = HashMap::default();
        let names = |pack: &Pack| pack.facts.len() + pack.actions.len() + pack.events.len();
        mounted.reserve(packs.iter().map(names).sum());
        for pack in packs.iter().filter(|pack| place.packs.has(&pack.name)) {
            for name in mounted_names(&place, pack) {
                match mounted.insert(name, &pack.name) {
                    Some(earlier) if earlier != pack.name => {
                        return fail(format!(
                            "the packs `{earlier}` and `{}` both have `{name}`, and the place `{}` mounts both",
                            pack.name, place.name
                        ));
                    }
                    _ => {}
                }
            }
        }
        // A family has every name with one word in place of its `*`, so a name of
        // another pack that is one of them meets it. Few hosts have a family, and one
        // without is not asked name by name.
        let families: HashMap<&str, (&str, &str)> = mounted
            .iter()
            .filter_map(|(name, pack)| Some((name.strip_suffix(".*")?, (*name, *pack))))
            .collect();
        let of_place = || packs.iter().filter(|pack| place.packs.has(&pack.name));
        for pack in of_place().filter(|_| !families.is_empty()) {
            for name in mounted_names(&place, pack) {
                let family = name
                    .rsplit_once('.')
                    .and_then(|(beginning, _)| families.get(beginning));
                if let Some((family, other)) = family
                    && *other != pack.name
                {
                    return fail(format!(
                        "the pack `{other}` has the family `{family}` and the pack `{}` has `{name}`, a name of it, and the place `{}` mounts both",
                        pack.name, place.name
                    ));
                }
            }
        }
        // Before brackets a name is a fact with arguments or an answer, and one name
        // cannot be both.
        for pack in of_place() {
            let events = pack.events.iter();
            let events = events.filter(|event| place.mounts_event(&pack.name, &event.name));
            for answer in events.flat_map(|event| &event.answers) {
                let asked = of_place().find(|pack| {
                    pack.facts.iter().any(|fact| {
                        fact.params.is_some()
                            && fact.name == answer.name
                            && place.mounts_fact(&pack.name, &fact.name, fact.stream)
                    })
                });
                if let Some(other) = asked {
                    return fail(format!(
                        "the pack `{}` has the answer `{}` and the pack `{}` a fact with arguments of that name, and the place `{}` mounts both",
                        pack.name, answer.name, other.name, place.name
                    ));
                }
            }
        }
        // A family is mounted whole. A name of `only` that is one name of a family,
        // and fits nothing that is mounted, would mount nothing and tell no one.
        for pack in of_place()
            .filter(|pack| !place.sources.contains(&pack.name) && !place.has_program(&pack.name))
        {
            let Some(only) = &place.only else { break };
            let left_out = pack.facts.iter().filter(|fact| !place.mounts(&fact.name));
            for (fact, beginning) in left_out.filter_map(|fact| Some((fact, fact.family()?))) {
                let one = only.iter().find(|pattern| {
                    let of_it = pattern.rsplit_once('.');
                    of_it.is_some_and(|(before, _)| before == beginning)
                        && !mounted.keys().any(|name| fits(pattern, name))
                });
                if let Some(one) = one {
                    return fail(format!(
                        "`only` of the place `{}` has `{one}`, which is a name of the family `{}` and of nothing else: a family is mounted whole, by `{}`",
                        place.name, fact.name, fact.name
                    ));
                }
            }
        }
        drop(mounted);
        let names = Names::Given(Box::new(Given::of(&place, packs)));
        Ok(Self {
            place,
            names,
            head_rule: HeadRule::default(),
        })
    }

    /// The entries of all names, for the build script that writes them down.
    pub(crate) fn entries(&self) -> Entries {
        self.names.entries()
    }

    /// A name that the two hosts have otherwise, for the tests of one whose program was built
    /// with its packs.
    pub(crate) fn differs(&self, other: &Self) -> Option<String> {
        if self.place != other.place || self.packs() != other.packs() {
            return Some("the packs or the place".to_owned());
        }
        if self.longest_fact() != other.longest_fact() {
            return Some("the longest name".to_owned());
        }
        let (ours, theirs) = (self.entries(), other.entries());
        let sorted = |mut heads: Vec<String>| {
            heads.sort_unstable();
            heads
        };
        let heads = sorted(ours.heads);
        if heads != sorted(theirs.heads) || !heads.iter().all(|word| self.begins_a_name(word)) {
            return Some("the first words".to_owned());
        }
        let (ones, others) = (&self.names, &other.names);
        type Equal<'a> = &'a dyn Fn(Entry, Entry) -> bool;
        let same = |one: Option<Entry>, other: Option<Entry>, equal: Equal| {
            let (Some(one), Some(other)) = (one, other) else {
                return one.is_none() && other.is_none();
            };
            (one.pack, one.mounted) == (other.pack, other.mounted)
                && ones.pack_name(one) == others.pack_name(other)
                && equal(one, other)
        };
        let fact = |one, other| ones.fact_at(one) == others.fact_at(other);
        let action = |one, other| ones.action_at(one) == others.action_at(other);
        let event = |one, other| ones.event_at(one) == others.event_at(other);
        // Each name of either is looked for in both, in each of the tables.
        let all = [ours.facts, ours.families, ours.actions, ours.events];
        let all =
            all.into_iter()
                .chain([theirs.facts, theirs.families, theirs.actions, theirs.events]);
        let mut names = all.flatten().map(|(name, _)| name);
        names.find(|name| {
            !(same(ones.fact(name), others.fact(name), &fact)
                && same(ones.family(name), others.family(name), &fact)
                && same(ones.action(name), others.action(name), &action)
                && same(ones.event(name), others.event(name), &event))
        })
    }

    /// The host whose packs and place its program was built with.
    pub(crate) fn built(of: &'static Built) -> Self {
        Self {
            place: (of.place)(),
            names: Names::Built(of),
            head_rule: HeadRule::default(),
        }
    }

    /// The same host with a rule for the heads of a file's actions, for a host that begins
    /// actions by their heads. The rule is given the actions of a file in their order, and
    /// gives those that the host could not begin. Each is an `unfit_head` of the checker: a
    /// warning, or an error where the rule says so. A file is read in whichever thread the host is used, and so is the rule.
    #[must_use]
    pub fn with_head_rule(
        mut self,
        rule: impl Fn(&[ActionHead]) -> Vec<UnfitHead> + Send + Sync + 'static,
    ) -> Self {
        self.head_rule = HeadRule(Some(Arc::new(rule)));
        self
    }

    /// The rule for the heads of a file's actions, where the host has one.
    pub(crate) fn head_rule(&self) -> Option<&OfHeads> {
        self.head_rule.0.as_deref()
    }

    /// The place.
    pub fn place(&self) -> &Place {
        &self.place
    }

    /// The packs of the host, those that the place does not mount among them.
    pub fn packs(&self) -> &[Pack] {
        self.names.packs()
    }

    /// The same host for a run that is worked out and not done: where the place sets
    /// no `units` or no `calls`, such a run has 10,000,000 units and 10,000 calls
    /// (RFC 0017), so that what works a file out always ends.
    #[must_use]
    pub fn worked_out(mut self) -> Self {
        self.place.units.get_or_insert(10_000_000);
        self.place.calls.get_or_insert(10_000);
        self
    }

    /// Whether the place mounts a fact or an action of this name.
    pub fn has(&self, name: &str) -> bool {
        matches!(self.fact(name), Mounted::Here(_)) || matches!(self.action(name), Mounted::Here(_))
    }

    /// Whether the place mounts a fact or an action of this name that is of the run:
    /// one that no action of the file reaches which a call with `parallel` uses. A call
    /// with `parallel` of such an action of a pack itself is done in the run, as one
    /// with `concurrent` is.
    pub(crate) fn of_run(&self, name: &str) -> bool {
        matches!(self.fact(name), Mounted::Here(fact) if fact.of_run)
            || matches!(self.action(name), Mounted::Here(action) if action.of_run)
    }

    /// What this place has that another has not, each as a few words: a name that it
    /// mounts, a higher level, keeping, more uses side by side, a larger limit. A host
    /// that takes its place from a file holds the file to its own place with this:
    /// with nothing given back, a file that is read at this place does nothing that
    /// the other place would not let it do.
    pub(crate) fn more_than(&self, other: &Host) -> Vec<String> {
        let mut more = Vec::new();
        // The names that this place mounts and the other does not. A fact of this
        // place that is a name of a family of the other is there too.
        let [facts, actions, events] = self.names.mounted();
        let mut mounts = |mut names: Vec<&str>, there: &dyn Fn(&str) -> bool| {
            names.retain(|name| !there(name));
            names.sort_unstable();
            more.extend(names.iter().map(|name| format!("it mounts `{name}`")));
        };
        mounts(facts, &|name| matches!(other.fact(name), Mounted::Here(_)));
        mounts(actions, &|name| {
            matches!(other.action(name), Mounted::Here(_))
        });
        mounts(events, &|name| {
            matches!(other.event(name), Mounted::Here(_))
        });
        let (ours, theirs) = (&self.place, &other.place);
        if ours.level > theirs.level {
            more.push(format!("level {}, past {}", ours.level, theirs.level));
        }
        if ours.keeps && !theirs.keeps {
            more.push("it keeps".to_owned());
        }
        if ours.waits && !theirs.waits {
            more.push("its runs wait".to_owned());
        }
        // No limit is more than any limit.
        let past = |ours: Option<u64>, theirs: Option<u64>| match (ours, theirs) {
            (None, Some(theirs)) => Some(format!("no limit, past {theirs}")),
            (Some(ours), Some(theirs)) if ours > theirs => Some(format!("{ours}, past {theirs}")),
            _ => None,
        };
        let counts = [
            ("units", ours.units, theirs.units),
            ("calls", ours.calls, theirs.calls),
            (
                "parallel",
                Some(ours.parallel.into()),
                Some(theirs.parallel.into()),
            ),
            (
                "limits.text",
                Some(ours.limits.text),
                Some(theirs.limits.text),
            ),
            (
                "limits.file",
                Some(ours.limits.file),
                Some(theirs.limits.file),
            ),
            (
                "limits.list",
                Some(ours.limits.list),
                Some(theirs.limits.list),
            ),
            (
                "limits.depth",
                Some(ours.limits.depth.into()),
                Some(theirs.limits.depth.into()),
            ),
            // What a place keeps for a file is a limit of it whether it keeps or not:
            // a host that makes its place keep gives it no more room by that.
            (
                "limits.kept",
                Some(ours.limits.kept),
                Some(theirs.limits.kept),
            ),
        ];
        for (name, ours, theirs) in counts {
            more.extend(past(ours, theirs).map(|past| format!("`{name}` {past}")));
        }
        more
    }

    /// The packs that the place mounts.
    fn mounted(&self) -> impl Iterator<Item = &Pack> {
        self.packs()
            .iter()
            .filter(|pack| self.place.packs.has(&pack.name))
    }

    /// A use of an action as a file writes it: the name of the action, the argument
    /// that may stand first without its name, and the others as `NAME=VALUE`, in the
    /// order in which the run gives them. Each value is written by [`ops::write`].
    pub fn written(&self, action: &str, args: &Record) -> String {
        self.written_most(action, args, usize::MAX)
            .unwrap_or_default()
    }

    /// The same use, where it takes no more than so many bytes to write, and nothing
    /// where it takes more: an argument whose parts are held more than once may
    /// take more than any memory.
    pub fn written_most(&self, action: &str, args: &Record, most: usize) -> Option<String> {
        let main = match self.action(action) {
            Mounted::Here(found) => found.main.as_deref(),
            _ => None,
        };
        let mut out = action.to_owned();
        let one = |out: &mut String, value: &Value| {
            let left = most.saturating_sub(out.len());
            ops::write_most(value, out, left)
        };
        if let Some(value) = main.and_then(|main| args.get_str(main)) {
            out.push(' ');
            if !one(&mut out, value) {
                return None;
            }
        }
        for (name, value) in args.iter() {
            if Some(name.as_str()) != main {
                out.push(' ');
                out.push_str(name.as_str());
                out.push('=');
                if !one(&mut out, value) {
                    return None;
                }
            }
        }
        Some(out)
    }

    /// A use of an action or of a fact as a file writes it, where only some of its
    /// arguments are written: one that is computed is `…`. A fact has its arguments
    /// in brackets, in the order of its parameters: those after one that the use left out
    /// have their names.
    pub fn written_use(&self, name: &str, with: &Record, computed: &[String]) -> String {
        self.use_with(name, with, computed, &[])
    }

    /// The same of a use with an effect, where of an argument that is computed what the
    /// text says of it is written, with `…` for each part that is computed:
    /// `proc.run ["git", "tag", …]`.
    pub fn use_of(&self, effect: &Effect) -> String {
        self.use_with(&effect.name, &effect.with, &effect.computed, &effect.shapes)
    }

    pub(crate) fn use_with(
        &self,
        name: &str,
        with: &Record,
        computed: &[String],
        shapes: &[(String, Shape)],
    ) -> String {
        let one = |out: &mut String, argument: &str| match with.get_str(argument) {
            Some(value) => ops::write(value, out),
            None => match shapes.iter().find(|(name, _)| name == argument) {
                Some((_, shape)) => shape.write(out),
                None => out.push('…'),
            },
        };
        let mut out = name.to_owned();
        if let Mounted::Here(fact) = self.fact(name) {
            let Some(params) = &fact.params else {
                return out;
            };
            out.push('(');
            let mut first = true;
            let mut left_out = false;
            for (argument, _) in &params.properties {
                if with.get_str(argument).is_none() && !computed.iter().any(|of| *of == **argument)
                {
                    left_out = true;
                    continue;
                }
                if !std::mem::take(&mut first) {
                    out.push_str(", ");
                }
                if left_out {
                    out.push_str(argument);
                    out.push('=');
                }
                one(&mut out, argument);
            }
            // One that is given nothing is read by its name alone.
            if first && !fact.needs_arguments() {
                out.truncate(name.len());
                return out;
            }
            out.push(')');
            return out;
        }
        let main = match self.action(name) {
            Mounted::Here(found) => found.main.as_deref(),
            _ => None,
        };
        let is_given =
            |name: &str| with.get_str(name).is_some() || computed.iter().any(|of| of == name);
        if let Some(main) = main.filter(|main| is_given(main)) {
            out.push(' ');
            one(&mut out, main);
        }
        let written = with.iter().map(|(name, _)| name.as_str());
        for argument in written.chain(computed.iter().map(String::as_str)) {
            if Some(argument) != main {
                out.push(' ');
                out.push_str(argument);
                out.push('=');
                one(&mut out, argument);
            }
        }
        out
    }

    /// Names of arguments of a fact or of an action, in the order of its parameters.
    pub(crate) fn sorted_args<'n>(
        &self,
        name: &str,
        given: impl Iterator<Item = &'n Rc<str>>,
    ) -> Vec<Rc<str>> {
        let params = match (self.action(name), self.fact(name)) {
            (Mounted::Here(of), _) => Some(&of.params),
            (_, Mounted::Here(of)) => of.params.as_ref(),
            _ => None,
        };
        let place = |name: &str| {
            let mut names = params.iter().flat_map(|params| &params.properties);
            names.position(|(of, _)| of == name).unwrap_or(usize::MAX)
        };
        let mut given: Vec<_> = given.map(|name| (place(name), Rc::clone(name))).collect();
        given.sort_by_key(|(place, _)| *place);
        given.into_iter().map(|(_, name)| name).collect()
    }

    /// The failure of a use of an action that never gives: one that is mounted here
    /// and whose `gives` is the schema that no value fits (RFC 0017, "Packs"). Every
    /// use of it fails, for good, with the text of its main argument as the message,
    /// and with no message where it has no main argument or that is no text. An
    /// example and a run that is worked out end a use of it so, since nothing is
    /// done for it. `None` for every other name.
    pub(crate) fn never_gives(&self, name: &str, args: &Record) -> Option<Box<Failure>> {
        let Mounted::Here(action) = self.action(name) else {
            return None;
        };
        if !action.gives.fits_nothing() {
            return None;
        }
        let main = action.main.as_ref().and_then(|main| args.get_str(main));
        let message = match main {
            Some(Value::Text(text)) => text.as_str(),
            _ => "",
        };
        // It fails for good: no `retry` tries again what never gives.
        let mut failure = Failure::new(FailureCode::Failed, message);
        failure.is_final = true;
        Some(failure)
    }

    /// A fact by a name: the fact of that name, or the family that has the name,
    /// whose last word then stands in place of the `*`. Where one of the two is
    /// mounted, it is that one.
    pub(crate) fn fact(&self, name: &str) -> Mounted<'_, Fact> {
        let family = match name.rsplit_once('.') {
            Some((beginning, last)) if self.names.has_families() && is_word(last) => {
                self.names.family(beginning)
            }
            _ => None,
        };
        let both = [self.names.fact(name), family];
        let mounted = both.into_iter().flatten().find(|entry| entry.mounted);
        match mounted.or_else(|| both.into_iter().flatten().next()) {
            Some(entry) if entry.mounted => Mounted::Here(self.names.fact_at(entry)),
            Some(_) => Mounted::NotHere,
            None => Mounted::Nothing,
        }
    }

    pub(crate) fn action(&self, name: &str) -> Mounted<'_, Action> {
        match self.names.action(name) {
            Some(entry) if entry.mounted => Mounted::Here(self.names.action_at(entry)),
            Some(_) => Mounted::NotHere,
            None => Mounted::Nothing,
        }
    }

    /// The name of the pack that has a fact, by a name that [`Self::fact`] finds.
    pub(crate) fn pack_of_fact(&self, name: &str) -> Option<&str> {
        let family = || self.names.family(name.rsplit_once('.')?.0);
        let entry = self.names.fact(name).filter(|entry| entry.mounted);
        let entry = entry.or_else(family)?;
        Some(self.names.pack_name(entry))
    }

    /// The name of the pack that has an event.
    pub(crate) fn pack_of_event(&self, name: &str) -> Option<&str> {
        let entry = self.names.event(name)?;
        Some(self.names.pack_name(entry))
    }

    /// The name of the pack that has an action which the place mounts.
    pub(crate) fn pack_of_action(&self, name: &str) -> Option<&str> {
        let entry = self.names.action(name).filter(|entry| entry.mounted)?;
        Some(self.names.pack_name(entry))
    }

    /// What an action that the place mounts takes as its arguments: an object, whose
    /// members are the arguments.
    pub fn params(&self, action: &str) -> Option<&Schema> {
        match self.action(action) {
            Mounted::Here(action) => Some(&action.params),
            _ => None,
        }
    }

    /// What the value of a fact that the place mounts is, by the name of the fact or
    /// by a name of its family.
    pub fn fact_type(&self, fact: &str) -> Option<&Schema> {
        match self.fact(fact) {
            Mounted::Here(fact) => Some(&fact.kind),
            _ => None,
        }
    }

    /// Whether an action, an event or a stream of this name is of a pack that the place has
    /// as a source: the host of the place does not do such an action itself, it asks the
    /// source for it, and so for each element of the stream.
    pub(crate) fn of_source(&self, name: &str) -> bool {
        if self.place.sources.is_empty() {
            return false;
        }
        let of_source = |entry: Entry| {
            let pack = self.names.pack_name(entry);
            entry.mounted && self.place.sources.iter().any(|source| source == pack)
        };
        let entry = self.names.action(name).or_else(|| self.names.event(name));
        entry.is_some_and(of_source) || self.fact_entry(name).is_some_and(of_source)
    }

    /// The pack that has an action or a stream of this name, where a program does its actions
    /// which the host starts for a run: the host asks that program for it.
    pub(crate) fn pack_of_program(&self, name: &str) -> Option<&Pack> {
        let programs = &self.place.rare.as_ref()?.programs;
        if programs.is_empty() {
            return None;
        }
        let action = self.names.action(name).filter(|entry| entry.mounted);
        let fact = || self.fact_entry(name).filter(|entry| entry.mounted);
        let entry = action.or_else(fact)?;
        let pack = self.names.pack_name(entry);
        let has_program = programs.iter().any(|of| of == pack);
        has_program.then(|| &self.packs()[entry.pack])
    }

    /// Why a fact, an action or an event of this name is not mounted: what a finding
    /// says as its hint. A name need not begin with the name of its pack, as those of
    /// the pack `files` do not.
    pub(crate) fn left_out(&self, name: &str) -> Option<String> {
        if let Some(hint) = self.left_out_of_a_program(name) {
            return Some(hint.to_owned());
        }
        let entry = self
            .fact_or_event(name)
            .or_else(|| self.names.action(name))?;
        let pack = self.names.pack_name(entry);
        if entry.mounted {
            None
        } else if self.place.sources.iter().any(|of| of == pack) && self.is_a_fact(name) {
            let why = self.place.rare.as_ref();
            let why = why.and_then(|rare| rare.taken_for_source.as_deref());
            let why = why.unwrap_or_default();
            Some(format!(
                "it is of the pack `{pack}`, which is read as the source of `cotl serve`, and of its facts a source gives streams alone{why}"
            ))
        } else if self.place.packs.has(pack) {
            Some(format!(
                "it is of the pack `{pack}`, of which the place has only some names"
            ))
        } else {
            Some(format!(
                "it is of the pack `{pack}`, which the place does not have"
            ))
        }
    }

    /// Why a fact or an event of this name is not mounted, where its pack comes from a
    /// program.
    pub(crate) fn left_out_of_a_program(&self, name: &str) -> Option<&'static str> {
        let entry = self.fact_or_event(name)?;
        let is_left = !entry.mounted && self.place.has_program(self.names.pack_name(entry));
        is_left.then_some("a script takes the actions and the streams of a pack that comes from a program, and none of its other facts and its events: an action gives a value to `as`")
    }

    /// Where a fact of this name is, one of its family, or an event.
    fn fact_or_event(&self, name: &str) -> Option<Entry> {
        self.fact_entry(name).or_else(|| self.names.event(name))
    }

    /// Where a fact of this name is, or one of its family.
    fn fact_entry(&self, name: &str) -> Option<Entry> {
        let family = || self.names.family(name.rsplit_once('.')?.0);
        self.names.fact(name).or_else(family)
    }

    fn is_a_fact(&self, name: &str) -> bool {
        self.fact_entry(name).is_some()
    }

    /// Why an action of this name is not there, where the host left its pack out.
    pub(crate) fn gave_way(&self, action: &str) -> Option<&str> {
        let mut left = self.place.rare.as_ref()?.gave_way.iter();
        left.find(|(name, _)| name == action)
            .map(|(_, why)| why.as_str())
    }

    /// Takes what is said beside a missing fact of a source ([`Self::left_out`]).
    pub(crate) fn say_why_a_source(&mut self, why: String) {
        self.place.rare.get_or_insert_default().taken_for_source = Some(why);
    }

    /// The place keeps nothing from here on.
    pub(crate) fn keeps_nothing(&mut self) {
        self.place.keeps = false;
    }

    /// An event that the place mounts, by its name: what a host of rules reads of it
    /// when it joins the answers of the rules and holds them to their time.
    pub fn event_named(&self, name: &str) -> Option<&Event> {
        match self.event(name) {
            Mounted::Here(event) => Some(event),
            _ => None,
        }
    }

    pub(crate) fn event(&self, name: &str) -> Mounted<'_, Event> {
        match self.names.event(name) {
            Some(entry) if entry.mounted => Mounted::Here(self.names.event_at(entry)),
            Some(_) => Mounted::NotHere,
            None => Mounted::Nothing,
        }
    }

    /// The facts that the place mounts.
    pub(crate) fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.mounted().flat_map(|pack| {
            let mounted =
                |fact: &&Fact| self.place.mounts_fact(&pack.name, &fact.name, fact.stream);
            pack.facts.iter().filter(mounted)
        })
    }

    /// The actions that the place mounts.
    pub(crate) fn actions(&self) -> impl Iterator<Item = &Action> {
        self.mounted()
            .flat_map(|pack| &pack.actions)
            .filter(|action| self.place.mounts(&action.name))
    }

    /// What takes a value that a parameter of an action does not: the action whose name goes
    /// on from that of this one, or this one's from its, as `proc.stop_pid` from `proc.stop`.
    /// Where a text stands for an int, it is said how one is read from it.
    pub(crate) fn takes_instead(
        &self,
        action: &Action,
        param: &str,
        is: KindSet,
    ) -> Option<String> {
        let goes_on = |long: &Action, short: &Action| {
            let more = long.name.strip_prefix(&short.name);
            more.is_some_and(|more| more.starts_with('_'))
        };
        let is_main = action.main.as_deref() == Some(param);
        let other = self.actions().filter(|_| is_main).find_map(|other| {
            let main = other.main.as_deref()?;
            let takes = kinds_taken(other.params.property(main)?.kinds);
            let is_it = (goes_on(other, action) || goes_on(action, other)) && takes.meets(is);
            is_it.then(|| format!("`{}` takes {is} as `{main}`", other.name))
        });
        let is_int = |schema: &Schema| schema.kinds == Kinds::INTEGER;
        let reads =
            is == KindSet::one(Kind::Text) && action.params.property(param).is_some_and(is_int);
        other.or_else(|| reads.then(|| "`int(t)` reads an int from a text".to_owned()))
    }

    /// The events that the place mounts.
    pub(crate) fn events(&self) -> impl Iterator<Item = &Event> {
        self.mounted().flat_map(|pack| {
            let mounted = |event: &&Event| self.place.mounts_event(&pack.name, &event.name);
            pack.events.iter().filter(mounted)
        })
    }

    /// Whether the place mounts an event.
    pub(crate) fn hears(&self) -> bool {
        self.names.hears()
    }

    /// Whether a word begins a name of the place: `file` where it mounts `file.read`.
    pub fn begins_a_name(&self, word: &str) -> bool {
        self.names.begins(word)
    }

    /// The most words that the name of a fact of the host has: no longer beginning of a
    /// name with dots can be a fact.
    pub(crate) fn longest_fact(&self) -> usize {
        self.names.longest_fact()
    }
}

/// Every name of a pack that a place mounts.
fn mounted_names<'a>(place: &'a Place, pack: &'a Pack) -> impl Iterator<Item = &'a str> {
    let facts = pack.facts.iter();
    let actions = pack.actions.iter().map(|action| action.name.as_str());
    let events = pack.events.iter().map(|event| event.name.as_str());
    facts
        .filter(|fact| place.mounts_fact(&pack.name, &fact.name, fact.stream))
        .map(|fact| fact.name.as_str())
        .chain(actions.filter(|name| place.mounts(name)))
        .chain(events.filter(|name| place.mounts_event(&pack.name, name)))
}

/// The names of a list that are nearest to one that was not found, the nearest first:
/// three at most, and none that is far from it. A host tells a name of its own that
/// was not found with the same judgment as the reader tells one of a file.
///
/// A family of facts in the list, as `var.*`, stands for its names. It has one for
/// every word, so the last word of the name that was not found is not weighed: where
/// the words before it are near to those before the `*`, the name of the family with
/// that last word is near, as `var.file` for `vars.file`. A name that asks for a
/// family, as `vars.*`, is held against a family as against any other name.
pub(crate) fn nearest<'a>(wanted: &str, names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut left = u64::MAX;
    nearest_within(wanted, names, &mut left)
}

/// The line below a message that says which names are nearest, with the line end before
/// it: nothing where none is.
pub fn nearest_line<S: std::borrow::Borrow<str>>(near: &[S]) -> String {
    if near.is_empty() {
        return String::new();
    }
    format!("\n    nearest: {}", near.join(", "))
}

/// The nearest names as [`nearest`] gives them, within the work that is left: for a
/// reader that looks for the nearest names of many names that were not found, among
/// names that the text it reads gave. The work is counted in steps, and `left` is
/// lessened by what was done: looking at a name is a step and one more for each
/// byte of it and of the name that is wanted, and working out how near the two are
/// is a step for each pair of their characters. Where `left` does not reach, no
/// name is given, and it is 0 from then on: a finding past it has no nearest names,
/// looks at no name, and is a finding all the same.
pub(crate) fn nearest_within<'a>(
    wanted: &str,
    names: impl Iterator<Item = &'a str>,
    left: &mut u64,
) -> Vec<String> {
    if *left == 0 {
        return Vec::new();
    }
    let allowed = |text: &str| (text.chars().count() / 3).max(1);
    let most = allowed(wanted);
    let asks_family = wanted.ends_with(".*");
    let before_last = wanted
        .rsplit_once('.')
        .filter(|(_, last)| is_word(last))
        .map(|(beginning, last)| (beginning, last, allowed(beginning)));
    let mut near: Vec<(usize, Cow<'a, str>)> = Vec::new();
    for name in names {
        let look = wanted.len().min(LONGEST_NEAR) + name.len() + 1;
        let look = u64::try_from(look).unwrap_or(u64::MAX);
        if *left <= look {
            *left = 0;
            return Vec::new();
        }
        *left -= look;
        if let Some(family) = name.strip_suffix(".*").filter(|_| !asks_family) {
            if let Some((beginning, last, most)) = before_last
                && let Some(distance) = distance(beginning, family, most, left)
            {
                near.push((distance, Cow::Owned(format!("{family}.{last}"))));
            }
            continue;
        }
        // A name that only lacks its beginning, as `name` for `path.name`, is near.
        let ends_with_it = name.rsplit('.').next() == Some(wanted) && name != wanted;
        let distance = if ends_with_it {
            Some(0)
        } else {
            distance(wanted, name, most, left)
        };
        if let Some(distance) = distance {
            near.push((distance, Cow::Borrowed(name)));
        }
    }
    if *left == 0 {
        return Vec::new();
    }
    near.sort();
    near.dedup();
    near.into_iter()
        .take(3)
        .map(|(_, name)| name.into_owned())
        .collect()
}

/// The longest name that is looked at for how near it is. A longer one is no slip of
/// typing, and the work for one name stays small.
const LONGEST_NEAR: usize = 64;

/// How many characters must be put in, taken out, changed, or swapped with the one
/// beside them to make one text of another, or nothing where it is more than `most`.
/// Two letters in the wrong order are the commonest slip of typing, and count as one.
/// The work is a step for each character of the first text against each one of the
/// second, and is taken from `left`: where that does not reach, `left` is 0 and
/// nothing is worked out.
fn distance(a: &str, b: &str, most: usize, left: &mut u64) -> Option<usize> {
    if *left == 0 || a.len() > LONGEST_NEAR || b.len() > LONGEST_NEAR {
        return None;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let work = u64::try_from(a.len() * b.len()).unwrap_or(u64::MAX);
    if *left <= work {
        *left = 0;
        return None;
    }
    *left -= work;
    let mut two_before: Vec<usize> = Vec::new();
    let mut before: Vec<usize> = (0..=b.len()).collect();
    for i in 0..a.len() {
        let mut row = vec![i + 1; b.len() + 1];
        for j in 0..b.len() {
            let changed = before[j] + usize::from(a[i] != b[j]);
            row[j + 1] = changed.min(row[j] + 1).min(before[j + 1] + 1);
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                row[j + 1] = row[j + 1].min(two_before[j - 1] + 1);
            }
        }
        two_before = std::mem::replace(&mut before, row);
    }
    (before[b.len()] <= most).then_some(before[b.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(text: &str) -> Pack {
        Pack::from_json(text).unwrap()
    }

    fn place(text: &str) -> Place {
        Place::from_json(text).unwrap()
    }

    /// The events are found by the length of their names first: those of one length are told
    /// apart, and one that is not there is not taken for another.
    #[test]
    fn an_event_is_found_among_others_of_its_length() {
        let names = ["left", "came", "door.open", "door.shut", "a", "went"];
        let events: Vec<String> = names
            .iter()
            .map(|name| format!(r#"{{"name": "{name}"}}"#))
            .collect();
        let events = format!(r#"{{"pack": "a", "events": [{}]}}"#, events.join(", "));
        let host = Host::new(
            place(r#"{"place": "p", "level": 1, "units": 100, "packs": ["a"]}"#),
            vec![pack(&events)],
        )
        .unwrap();
        for name in names {
            assert!(
                matches!(host.event(name), Mounted::Here(event) if event.name == name),
                "{name}"
            );
        }
        for name in ["", "b", "gone", "door.lock", "door.opens"] {
            assert!(matches!(host.event(name), Mounted::Nothing), "{name}");
        }
    }

    #[test]
    fn a_name_is_here_or_not_here_or_nothing() {
        let host = Host::new(
            place(r#"{"place": "p", "level": 1, "units": 100, "packs": ["a"], "only": ["folder", "pane.*"]}"#),
            vec![
                pack(r#"{"pack": "a", "facts": [{"name": "folder", "type": {"type": "string"}}, {"name": "job"}], "actions": [{"name": "pane.zoom"}]}"#),
                pack(r#"{"pack": "clock", "facts": [{"name": "clock.now"}], "events": [{"name": "clock.tick"}]}"#),
            ],
        )
        .unwrap();
        assert!(matches!(host.fact("folder"), Mounted::Here(fact) if fact.name == "folder"));
        assert!(matches!(host.fact("job"), Mounted::NotHere));
        assert!(matches!(host.fact("clock.now"), Mounted::NotHere));
        assert!(matches!(host.fact("nothing"), Mounted::Nothing));
        assert!(matches!(host.action("pane.zoom"), Mounted::Here(_)));
        assert!(matches!(host.event("clock.tick"), Mounted::NotHere));
        assert_eq!(host.facts().count(), 1);
        // What a fact is, of a fact that the place mounts.
        let folder = host.fact_type("folder").expect("it is mounted");
        assert_eq!(folder.kinds(), crate::Kinds::STRING);
        for name in ["job", "clock.now", "nothing"] {
            assert!(host.fact_type(name).is_none(), "{name}");
        }
        assert!(host.begins_a_name("pane") && !host.begins_a_name("clock"));
        assert_eq!(host.longest_fact(), 2);
    }

    #[test]
    fn the_pack_of_a_source_gives_its_events_and_actions_and_none_of_its_facts() {
        // The names of a pack need not begin with the name of the pack, and a fact of
        // the source may be named as something of the place is.
        let packs = || {
            vec![
                pack(r#"{"pack": "env", "facts": [{"name": "env"}]}"#),
                pack(
                    r#"{"pack": "files", "facts": [{"name": "file.exists"}], "actions": [{"name": "file.write"}]}"#,
                ),
                pack(
                    r#"{"pack": "hooks", "facts": [{"name": "environment"}, {"name": "file.special"}],
                         "actions": [{"name": "http.send"}], "events": [{"name": "http.get"}]}"#,
                ),
            ]
        };
        let source = &packs()[2];
        let mounted = |host: &Host| {
            assert!(matches!(host.fact("env"), Mounted::Here(_)));
            assert!(matches!(host.fact("file.exists"), Mounted::Here(_)));
            assert!(matches!(host.action("file.write"), Mounted::Here(_)));
            assert!(matches!(host.action("http.send"), Mounted::Here(_)));
            assert!(matches!(host.event("http.get"), Mounted::Here(_)));
            assert!(matches!(host.fact("environment"), Mounted::NotHere));
            assert!(matches!(host.fact("file.special"), Mounted::NotHere));
            assert_eq!(host.facts().count(), 2);
            assert!(!host.has("environment") && host.has("http.send"));
        };
        // A place that mounts all of its packs.
        let all = place(r#"{"place": "p", "level": 3, "packs": ["env", "files"]}"#);
        mounted(&Host::new(all.with_source(source), packs()).unwrap());
        // A place that names what it mounts, with a beginning that a fact of the
        // source fits.
        let named = place(
            r#"{"place": "p", "level": 3, "packs": ["env", "files"], "only": ["env", "file.*"]}"#,
        );
        let host = Host::new(named.with_source(source), packs()).unwrap();
        mounted(&host);
        // What the host describes has none of those facts either.
        let told = host.described_json().join("\n");
        assert!(told.contains("\"name\": \"http.get\"") && told.contains("\"name\": \"env\""));
        assert!(
            !told.contains("environment") && !told.contains("file.special"),
            "{told}"
        );
        assert!(!host.described().join("\n").contains("file.special"));
        // Nor has the list of every fact of the place, and the lists of the
        // actions and of the events have those of the source.
        let count = |entry| host.written_entries(entry).len();
        assert_eq!(count(crate::Entry::Fact), 2);
        assert_eq!(count(crate::Entry::Action), 2);
        assert_eq!(count(crate::Entry::Event), 1);
        // Why such a fact is missing is said, with what the host adds.
        let says = "it is of the pack `hooks`, which is read as the source of `cotl serve`, and of its facts a source gives streams alone";
        assert_eq!(host.left_out("environment").as_deref(), Some(says));
        let mut added = host.clone();
        added.say_why_a_source(": so it is".to_owned());
        let says = format!("{says}: so it is");
        assert_eq!(added.left_out("environment"), Some(says));
        assert_eq!(added.left_out("http.send"), None);
        // A place that lists the pack of its source has it once.
        let lists = place(r#"{"place": "p", "level": 3, "packs": ["env", "files", "hooks"]}"#);
        let lists = Host::new(lists.with_source(source), packs()).unwrap();
        assert_eq!(
            lists.described()[2],
            "    packs: env 0, files 0, hooks 0",
            "{:?}",
            lists.described()
        );
        // A fact of the source that is named as a fact of the place meets nothing.
        let same = pack(
            r#"{"pack": "hooks", "facts": [{"name": "env"}], "events": [{"name": "http.get"}]}"#,
        );
        let all = place(r#"{"place": "p", "level": 3, "packs": ["env", "files"]}"#);
        let mut with = packs();
        with[2] = same.clone();
        let host = Host::new(all.with_source(&same), with).unwrap();
        assert!(matches!(host.fact("env"), Mounted::Here(fact) if fact.name == "env"));
        assert_eq!(host.facts().count(), 2);
    }

    #[test]
    fn the_pack_of_a_program_gives_its_actions_alone() {
        let packs = || {
            vec![
                pack(
                    r#"{"pack": "out", "actions": [{"name": "out.print", "effect": ["prints"]}]}"#,
                ),
                pack(
                    r#"{"pack": "db", "program": ["./db", ""], "facts": [{"name": "db.size"}, {"name": "db.of.*"}],
                         "actions": [{"name": "db.query", "effect": ["reads"]}, {"name": "db.open", "effect": ["writes", "starts"]}, {"name": "db.drop"}],
                         "events": [{"name": "db.changed"}]}"#,
                ),
            ]
        };
        let of_db = &packs()[1];
        assert_eq!(
            of_db.program(),
            Some(&["./db".to_owned(), String::new()][..])
        );
        assert_eq!(packs()[0].program(), None);
        for text in [
            r#"{"place": "p", "level": 3, "packs": ["out"], "parallel": 2}"#,
            r#"{"place": "p", "level": 3, "packs": ["out"], "only": ["out.*"], "parallel": 2}"#,
            // A place that lists the pack mounts it once, and no more of it.
            r#"{"place": "p", "level": 3, "packs": ["out", "db"], "parallel": 2}"#,
        ] {
            let host = Host::new(place(text).with_program(of_db), packs()).unwrap();
            assert!(matches!(host.action("out.print"), Mounted::Here(action) if !action.of_run));
            // Each is of the run, and starts a program before all that it does.
            for (name, effect) in [
                ("db.query", &["starts", "reads"][..]),
                ("db.open", &["starts", "writes"]),
                // What it does beside that the pack does not say.
                ("db.drop", &["starts"]),
            ] {
                let Mounted::Here(action) = host.action(name) else {
                    panic!("{name} is not mounted");
                };
                assert!(action.of_run, "{name}");
                assert_eq!(action.effect.every, effect, "{name}");
                assert!(action.effect.is_said, "{name}");
                assert_eq!(host.pack_of_program(name).map(Pack::name), Some("db"));
            }
            assert!(host.pack_of_program("out.print").is_none());
            assert!(host.pack_of_program("db.size").is_none());
            assert!(matches!(host.fact("db.size"), Mounted::NotHere));
            assert!(matches!(host.event("db.changed"), Mounted::NotHere));
            for name in ["db.size", "db.of.one", "db.changed"] {
                assert!(host.left_out(name).is_some(), "{name}");
            }
            for name in ["db.query", "out.print", "db.none", "none"] {
                assert!(host.left_out(name).is_none(), "{name}");
            }
            // What is described is what is there, with what the program adds to it.
            for told in [
                host.described_json().join("\n"),
                host.described().join("\n"),
            ] {
                assert!(told.contains("db.query"), "{told}");
                for name in ["db.size", "db.of", "db.changed"] {
                    assert!(!told.contains(name), "{told}");
                }
            }
            assert!(host.events().next().is_none() && host.facts().next().is_none());
            assert_eq!(host.written_entries(crate::Entry::Event).len(), 0);
            let told = host.told_json(crate::Entry::Action, Some("db.query"));
            assert_eq!(
                told,
                [
                    r#"{"kind": "action", "pack": "db", "name": "db.query", "effect": ["starts", "reads"], "of_run": true}"#
                ]
            );
            // A file that uses one in a call with `parallel` is not loaded, and the use
            // is listed with the program.
            let apart = "action _one(n) {\n  db.query\n}\naction main() {\n  _one it each it in [1, 2] parallel 2\n}\n";
            let found = crate::check(apart, &host);
            assert!(found.iter().any(crate::Finding::is_error), "{found:?}");
        }
        // Where the pack is one of the place as any other, nothing of that holds.
        let host = Host::new(
            place(r#"{"place": "p", "level": 3, "packs": ["db"]}"#),
            packs(),
        )
        .unwrap();
        assert!(matches!(host.action("db.query"), Mounted::Here(action) if !action.of_run));
        assert!(matches!(host.fact("db.size"), Mounted::Here(_)));
        assert!(host.pack_of_program("db.query").is_none() && host.left_out("db.size").is_none());
    }

    #[test]
    fn a_name_that_two_packs_have_is_the_one_that_is_mounted() {
        let a = pack(r#"{"pack": "a", "facts": [{"name": "folder", "description": "of a"}]}"#);
        let b = pack(r#"{"pack": "b", "facts": [{"name": "folder", "description": "of b"}]}"#);
        let host = Host::new(
            place(r#"{"place": "p", "level": 3, "packs": ["b"]}"#),
            vec![a, b],
        )
        .unwrap();
        assert!(matches!(host.fact("folder"), Mounted::Here(fact) if fact.description == "of b"));
    }

    #[test]
    fn a_family_has_each_name_with_one_word_for_its_star() {
        let term = || {
            pack(
                r#"{"pack": "term", "facts": [
                    {"name": "folder"},
                    {"name": "var", "description": "all of them"},
                    {"name": "var.*", "description": "one of them"},
                    {"name": "front.var.*"}]}"#,
            )
        };
        // A pack that is not mounted, with a name of the family and a family of its own.
        let other = || {
            pack(
                r#"{"pack": "other", "facts": [{"name": "var.file", "description": "of other"}, {"name": "net.*"}]}"#,
            )
        };
        let host = Host::new(
            place(r#"{"place": "p", "level": 1, "units": 100, "packs": ["term"]}"#),
            vec![other(), term()],
        )
        .unwrap();
        let is = |name: &str, described: &str| {
            assert!(
                matches!(host.fact(name), Mounted::Here(fact) if fact.description == described),
                "{name}"
            );
        };
        // The family that is mounted, and not the fact of that name which is not.
        is("var.file", "one of them");
        is("var.in_editor", "one of them");
        is("var", "all of them");
        // The family as its pack writes it: what a host asks an entry by.
        is("var.*", "one of them");
        let kind = |name: &str| {
            host.fact_type(name)
                .and_then(|kind| kind.description.as_deref())
        };
        assert_eq!(kind("var.file"), kind("var.*"));
        assert!(host.fact_type("var.file").is_some() && host.fact_type("var.a.b").is_none());
        assert!(
            matches!(host.fact("front.var.file"), Mounted::Here(fact) if fact.name == "front.var.*")
        );
        // One word stands for the star, and it is a word.
        for name in [
            "var.a.b",
            "front.var",
            "front.var.a.b",
            "var.a b",
            "var.",
            "var.1",
            "front",
        ] {
            assert!(matches!(host.fact(name), Mounted::Nothing), "{name}");
        }
        assert!(matches!(host.fact("net.up"), Mounted::NotHere));
        assert_eq!(host.longest_fact(), 3);
        assert!(host.begins_a_name("var") && host.begins_a_name("front"));
        assert!(!host.begins_a_name("net"));

        // A place mounts a family whole, by its name or by a beginning of it.
        let mounts = |only: &str| {
            let place = place(&format!(
                r#"{{"place": "p", "level": 1, "units": 100, "packs": ["term"], "only": [{only}]}}"#
            ));
            let host = Host::new(place, vec![term()]).map_err(|error| error.to_string())?;
            Ok::<_, String>(matches!(host.fact("var.file"), Mounted::Here(_)))
        };
        for only in [r#""var.*""#, r#""v*""#, r#""*""#, r#""var.*", "var.file""#] {
            assert_eq!(mounts(only), Ok(true), "{only}");
        }
        for only in [r#""var""#, r#""front.*""#, r#""folder""#] {
            assert_eq!(mounts(only), Ok(false), "{only}");
        }
        // One name of it is no entry, and would mount nothing: it is refused.
        for one in ["var.file", "var.f*"] {
            assert_eq!(
                mounts(&format!(r#""folder", "{one}""#)),
                Err(format!(
                    "`only` of the place `p` has `{one}`, which is a name of the family `var.*` and of nothing else: a family is mounted whole, by `var.*`"
                ))
            );
        }
        // A fact, an action, and what is of the run are asked of a name of a family as
        // of any other.
        assert!(host.has("var.file") && host.has("front.var.file") && host.has("folder"));
        assert!(!host.has("var.a.b") && !host.has("net.up") && !host.of_run("var.file"));
        let of_run = pack(r#"{"pack": "term", "facts": [{"name": "secret.*", "of_run": true}]}"#);
        let place = place(r#"{"place": "p", "level": 3, "packs": ["term"]}"#);
        let host = Host::new(place, vec![of_run]).unwrap();
        assert!(host.of_run("secret.api") && !host.of_run("secret") && !host.of_run("secret.a.b"));
    }

    #[test]
    fn a_name_of_only_that_fits_an_entry_beside_a_family_is_kept() {
        let mounts = |only: &str, source: bool| {
            let term = pack(
                r#"{"pack": "term", "facts": [{"name": "var.*"}],
                    "actions": [{"name": "var.set"}, {"name": "var.find"}]}"#,
            );
            let feed = pack(
                r#"{"pack": "feed", "facts": [{"name": "feed.*"}], "events": [{"name": "feed.came"}]}"#,
            );
            let place = place(&format!(
                r#"{{"place": "p", "level": 3, "packs": ["term"], "only": [{only}]}}"#
            ));
            let place = if source {
                place.with_source(&feed)
            } else {
                place
            };
            let host = Host::new(place, vec![term, feed]).map_err(|error| error.to_string())?;
            let fact = matches!(host.fact("var.file"), Mounted::Here(_));
            let action = matches!(host.action("var.set"), Mounted::Here(_));
            Ok::<_, String>((fact, action))
        };
        // An action of the family's beginning is an entry, and is mounted by its name
        // or by a beginning of it, without the family.
        assert_eq!(mounts(r#""var.set""#, false), Ok((false, true)));
        assert_eq!(mounts(r#""var.s*""#, false), Ok((false, true)));
        assert_eq!(mounts(r#""var.f*""#, false), Ok((false, false)));
        assert_eq!(mounts(r#""var.*""#, false), Ok((true, true)));
        // What fits nothing but names of the family is refused.
        for one in ["var.file", "var.g*"] {
            let error = mounts(&format!(r#""{one}""#), false).unwrap_err();
            assert!(
                error.starts_with(&format!("`only` of the place `p` has `{one}`")),
                "{error}"
            );
        }
        // The facts of a source are never mounted: no name is held against its family.
        assert_eq!(mounts(r#""var.*", "feed.other""#, true), Ok((true, true)));
    }

    #[test]
    fn a_place_whose_runs_wait_has_more_than_one_whose_runs_do_not() {
        let host = |waits: &str| {
            let of = format!(r#"{{"place": "p", "level": 1, "units": 1, "packs": []{waits}}}"#);
            Host::new(place(&of), Vec::new()).unwrap()
        };
        let (still, waiting) = (host(r#", "waits": false"#), host(r#", "waits": true"#));
        assert_eq!(waiting.more_than(&still), ["its runs wait"]);
        for (one, other) in [(&still, &waiting), (&still, &still), (&waiting, &host(""))] {
            assert_eq!(one.more_than(other), Vec::<String>::new());
        }
    }

    #[test]
    fn a_place_with_a_family_has_more_than_one_with_some_of_its_names() {
        let host = |facts: &str, only: &str| {
            let place = place(&format!(
                r#"{{"place": "p", "level": 1, "units": 100, "packs": ["term"]{only}}}"#
            ));
            let pack = pack(&format!(r#"{{"pack": "term", "facts": [{facts}]}}"#));
            Host::new(place, vec![pack]).unwrap()
        };
        let family = host(r#"{"name": "folder"}, {"name": "var.*"}"#, "");
        let named = host(r#"{"name": "folder"}, {"name": "var.file"}"#, "");
        let without = host(
            r#"{"name": "folder"}, {"name": "var.*"}"#,
            r#", "only": ["folder"]"#,
        );
        // A name of the family is nothing more, and the family is more than a name.
        assert_eq!(named.more_than(&family), Vec::<String>::new());
        assert_eq!(family.more_than(&named), ["it mounts `var.*`"]);
        assert_eq!(family.more_than(&family), Vec::<String>::new());
        // A family that the other place does not mount gives it nothing.
        assert_eq!(family.more_than(&without), ["it mounts `var.*`"]);
        assert_eq!(named.more_than(&without), ["it mounts `var.file`"]);
        assert_eq!(without.more_than(&family), Vec::<String>::new());
    }

    #[test]
    fn a_name_of_a_family_of_another_pack_meets_it() {
        let term = || pack(r#"{"pack": "term", "facts": [{"name": "var.*"}]}"#);
        let error = |other: &str, packs: &str| {
            let place = place(&format!(
                r#"{{"place": "p", "level": 3, "packs": [{packs}]}}"#
            ));
            Host::new(place, vec![term(), pack(other)])
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        let both = r#""term", "other""#;
        for (other, name) in [
            (
                r#"{"pack": "other", "facts": [{"name": "var.file"}]}"#,
                "var.file",
            ),
            (
                r#"{"pack": "other", "actions": [{"name": "var.set"}]}"#,
                "var.set",
            ),
            (
                r#"{"pack": "other", "events": [{"name": "var.changed"}]}"#,
                "var.changed",
            ),
        ] {
            assert_eq!(
                error(other, both),
                Err(format!(
                    "the pack `term` has the family `var.*` and the pack `other` has `{name}`, a name of it, and the place `p` mounts both"
                ))
            );
            // A pack that the place does not mount meets nothing.
            assert_eq!(error(other, r#""term""#), Ok(()));
        }
        assert_eq!(
            error(r#"{"pack": "other", "facts": [{"name": "var.*"}]}"#, both),
            Err(
                "the packs `term` and `other` both have `var.*`, and the place `p` mounts both"
                    .to_owned()
            )
        );
        // A name with more words, or with fewer, is none of the family's.
        assert_eq!(
            error(
                r#"{"pack": "other", "facts": [{"name": "var"}, {"name": "var.a.b"}, {"name": "front.var.*"}]}"#,
                both
            ),
            Ok(())
        );
    }

    #[test]
    fn packs_that_do_not_fit_a_place_are_refused() {
        let error = |place_text: &str, packs: Vec<Pack>| {
            Host::new(place(place_text), packs).unwrap_err().to_string()
        };
        assert_eq!(
            error(r#"{"place": "p", "level": 3, "packs": ["a"]}"#, Vec::new()),
            "the place `p` mounts the pack `a`, which was not given"
        );
        let a = || pack(r#"{"pack": "a", "facts": [{"name": "folder"}]}"#);
        let b = || pack(r#"{"pack": "b", "actions": [{"name": "folder"}]}"#);
        assert_eq!(
            error(
                r#"{"place": "p", "level": 3, "packs": ["a", "b"]}"#,
                vec![a(), b()]
            ),
            "the packs `a` and `b` both have `folder`, and the place `p` mounts both"
        );
        assert!(
            Host::new(
                place(r#"{"place": "p", "level": 3, "packs": ["a"]}"#),
                vec![a(), b()]
            )
            .is_ok()
        );
        assert_eq!(
            error(r#"{"place": "p", "level": 3}"#, vec![a(), a()]),
            "two packs are named `a`"
        );
        // One pack may give a fact and an event one name: they stand at different places.
        let both =
            pack(r#"{"pack": "c", "facts": [{"name": "mode"}], "events": [{"name": "mode"}]}"#);
        assert!(
            Host::new(
                place(r#"{"place": "p", "level": 3, "packs": ["c"]}"#),
                vec![both]
            )
            .is_ok()
        );
    }

    #[test]
    fn the_nearest_names() {
        let names = [
            "notice.show",
            "notify",
            "tab.new",
            "tab.rename",
            "path.name",
            "pane.zoom",
        ];
        let near = |wanted: &str| nearest(wanted, names.iter().copied());
        assert_eq!(near("notfy"), ["notify"]);
        assert_eq!(near("tab.renam"), ["tab.rename"]);
        assert_eq!(near("name"), ["path.name"]);
        assert_eq!(near("show"), ["notice.show"]);
        // Two letters in the wrong order are one change.
        assert_eq!(near("noitfy"), ["notify"]);
        assert!(near("something.else").is_empty());
    }

    #[test]
    fn a_family_is_near_by_the_words_before_the_last() {
        let names = [
            "pane.left",
            "tab.title",
            "var.*",
            "front.var.*",
            "front.folder",
            "selection.*",
            "v.*",
        ];
        let near = |wanted: &str| nearest(wanted, names.iter().copied());
        // The last word is kept as it was written, whatever it is.
        assert_eq!(near("vars.file"), ["var.file"]);
        assert_eq!(
            near("vra.a_long_name_of_a_variable"),
            ["var.a_long_name_of_a_variable"]
        );
        assert_eq!(near("frnt.var.x"), ["front.var.x"]);
        assert_eq!(near("front.vr.x"), ["front.var.x"]);
        // And gives no name the room of its length: these are far from `var`.
        for far in [
            "tab.title_of_window",
            "agent.status_line",
            "env.HOME_FOLDER",
            "pane.the_left_one",
            "tab.x",
        ] {
            assert_eq!(near(far), Vec::<String>::new(), "{far}");
        }
        assert_eq!(near("pane.leftt"), ["pane.left"]);
        // A word alone is the name of no family, and none is told as its pack writes
        // it, which no file can write.
        for alone in ["var", "vars", "file", "selection_x", "selection"] {
            assert_eq!(near(alone), Vec::<String>::new(), "{alone}");
        }
        // A name that asks for a family is held against one as against any name.
        assert_eq!(near("vars.*"), ["var.*"]);
        assert_eq!(near("front.vr.*"), ["front.var.*"]);
        assert_eq!(near("vars.fi-le"), Vec::<String>::new());
    }
    #[test]
    fn the_nearest_names_are_looked_for_within_the_work_that_is_left() {
        let names = ["folder", "holder", "program"];
        // Looking at a name is a step, and one for each byte of it and of the five
        // that were written: 12, 12 and 13. `folder` and `holder` are held against
        // the five, a step for each character of one against each of the other, 30
        // and 30, and `program` is too long to be near.
        let mut left = 1000;
        let near = nearest_within("foldr", names.iter().copied(), &mut left);
        assert_eq!((near, left), (vec!["folder".to_owned()], 903));
        let mut left = 98;
        let near = nearest_within("foldr", names.iter().copied(), &mut left);
        assert_eq!((near, left), (vec!["folder".to_owned()], 1));
        // Where the work does not reach, no name is given, and none from then on:
        // not at the last name that is looked at, and not at the first.
        for short in [97, 85, 12, 1] {
            let mut left = short;
            assert!(nearest_within("foldr", names.iter().copied(), &mut left).is_empty());
            assert_eq!(left, 0, "{short}");
        }
        // Past it no name is looked at, however many there are.
        let mut left = 0;
        let endless = std::iter::repeat("folder");
        assert!(nearest_within("foldr", endless, &mut left).is_empty());
        let mut left = 1 << 20;
        let endless = std::iter::repeat("folder");
        assert!(nearest_within("foldr", endless, &mut left).is_empty());
        assert_eq!(left, 0);
        // What is asked without it is not held to any.
        assert_eq!(nearest("foldr", names.iter().copied()), ["folder"]);
    }
}

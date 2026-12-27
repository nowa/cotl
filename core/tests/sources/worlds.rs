//! What a run is given, by numbers: each use of the host has a number as its argument
//! `id`, and a world answers it by that number. Two worlds differ in one answer, or in
//! one field of it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Listed, Loaded, Needs, Pack, Place,
    Record, Reply, Run, Source, SourceKind, UseError, Used, Value, load,
};
use cotl_made::flows::{PACK, PLACE, Program};

/// The numbers of what no use of the host gives: the arguments of `main`, or the fields
/// of the event and its name, and the kept values as the first run finds them.
pub(crate) const ARGUMENTS: usize = 10_000;
const KEPT: usize = 20_000;

const PARAMS: [(&str, &str); 4] = [("p", "text"), ("q", "int"), ("r", "list"), ("s", "record")];
const FIELDS: [&str; 3] = ["a", "b", "c"];
const KEEPS: [&str; 3] = ["kt", "ki", "kl"];
const FILES: [&str; 2] = ["a.cotl", "lib.cotl"];

/// How often a program is run in a world: a rule is set off more than once, so that a
/// run finds what the one before it kept.
const FIRINGS: usize = 3;

pub(crate) fn host() -> Host {
    let pack = Pack::from_json(PACK).expect("the pack");
    Host::new(Place::from_json(PLACE).expect("the place"), vec![pack]).expect("the host")
}

struct Lib<'a>(&'a str);

impl Files for Lib<'_> {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: self.0.to_owned(),
        })
    }
}

/// Loads a program, and gives the first of its errors where it has one.
pub(crate) fn loaded(program: &Program, host: &Host) -> Result<Loaded, String> {
    let loaded = load(FILES[0], &program.source, host, &mut Lib(&program.lib));
    loaded.map_err(|found| {
        found
            .first()
            .map(|of| of.message.to_string())
            .unwrap_or_default()
    })
}

/// Another answer than that of the first world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Change {
    /// What gives it.
    pub(crate) of: usize,
    /// The run in which it does.
    firing: usize,
    by: u64,
    /// The one field that is another: `None` for all of it, and whether it fails.
    field: Option<usize>,
}

#[derive(Clone, Copy)]
struct World {
    seed: u64,
    change: Option<Change>,
}

fn mixed(mut of: u64) -> u64 {
    of ^= of >> 31;
    of = of.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    of ^= of >> 29;
    of = of.wrapping_mul(0x94D0_49BB_1331_11EB);
    of ^ (of >> 32)
}

impl World {
    /// The number by which something is answered, of which `field` is asked: 3 for
    /// whether it fails.
    fn draw(&self, of: usize, firing: usize, field: usize) -> u64 {
        let mut seed = self.seed ^ (of as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if let Some(change) = self.change
            && (change.of, change.firing) == (of, firing)
            && change.field.is_none_or(|only| only == field)
        {
            seed ^= change.by.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        }
        mixed(mixed(seed) ^ field as u64)
    }

    fn text(of: usize, draw: u64) -> Value {
        Value::text(match draw % 6 {
            0 => String::new(),
            1 => "a".to_owned(),
            2 => "stop".to_owned(),
            3 => format!("m{of};,b"),
            _ => format!("m{of};"),
        })
    }

    fn int(draw: u64) -> Value {
        Value::Int([0, 1, 2, 3, 7][(draw % 5) as usize])
    }

    fn list(of: usize, draw: u64) -> Vec<Value> {
        let all = match draw % 6 {
            0 => vec![],
            1 => vec!["a".to_owned()],
            2 => vec![format!("m{of};")],
            3 => vec![format!("m{of};"), "a".to_owned(), "stop".to_owned()],
            4 => vec!["b".to_owned(), format!("m{of};x")],
            _ => vec![format!("m{of};y"), format!("m{of};x")],
        };
        all.into_iter().map(Value::text).collect()
    }

    fn of_kind(&self, kind: &str, of: usize, firing: usize, more: u64) -> Value {
        let draw = |field| mixed(self.draw(of, firing, field) ^ more);
        match kind {
            "text" => Self::text(of, draw(0)),
            "int" => Self::int(draw(0)),
            "list" => Value::list(Self::list(of, draw(0))),
            _ => {
                let mut record = Record::default();
                record.set("a".into(), Self::text(of, draw(0)));
                record.set("b".into(), Self::int(draw(1)));
                record.set("c".into(), Value::list(Self::list(of, draw(2))));
                Value::Record(record)
            }
        }
    }

    fn fails(&self, of: usize, firing: usize, more: u64, one_in: u64) -> bool {
        mixed(self.draw(of, firing, 3) ^ more).is_multiple_of(one_in)
    }

    /// The code with which it fails: a `??` takes the one of them.
    fn code(&self, of: usize, firing: usize, more: u64) -> FailureCode {
        match mixed(self.draw(of, firing, 3) ^ more) >> 32 & 1 {
            0 => FailureCode::NotThere,
            _ => FailureCode::Failed,
        }
    }
}

fn written(value: &Value) -> String {
    let mut out = String::new();
    cotl_core::tools::ops::write(value, &mut out);
    out
}

/// A number for what a use is asked with, where its answer depends on that.
fn asked_with(value: &Value) -> u64 {
    let bytes = written(value).into_bytes();
    let all = bytes
        .into_iter()
        .fold(0xCBF2_9CE4_8422_2325_u64, |all, byte| {
            (all ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        });
    mixed(all)
}

/// A value of each argument, as it is written.
type Given = BTreeMap<String, String>;

/// What a run did: the calls of each step, one after another, what each fact was asked
/// with, and how it ended.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    calls: BTreeMap<usize, Vec<Given>>,
    facts: BTreeMap<usize, Vec<String>>,
    failure: Option<String>,
}

struct Desk<'w> {
    world: &'w World,
    firing: usize,
    seen: Seen,
    kept: BTreeMap<(String, String), Value>,
}

impl Desk<'_> {
    /// The answer to a use of a fact. The list has no line for a use of `near`.
    fn answer(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let Some(Value::Int(id)) = args.first() else {
            panic!("a fact without its number");
        };
        let (id, x) = (*id as usize, args.get(1).unwrap_or(&Value::None));
        let mut more = 0;
        if name == "near" {
            more = asked_with(x);
        } else {
            let asked = self.seen.facts.entry(id).or_default();
            asked.push(match x {
                Value::None => String::new(),
                _ => written(x),
            });
        }
        if self.world.fails(id, self.firing, more, 16) {
            let code = self.world.code(id, self.firing, more);
            return Err(Failure::new(code, format!("m{id};f")));
        }
        let kind = match name {
            "nums" => "int",
            "many" | "flow" => "list",
            "rec" => "record",
            _ => "text",
        };
        Ok(self.world.of_kind(kind, id, self.firing, more))
    }
}

impl Facts for Desk<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        self.answer(name, args)
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        self.kept.get(&(file.to_owned(), name.to_owned())).cloned()
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, _: u64) -> Fallible<()> {
        self.kept.insert((file.to_owned(), name.to_owned()), value);
        Ok(())
    }
}

/// A program that is loaded, with what the list says of it.
pub(crate) struct Held<'a> {
    program: &'a Program,
    loaded: Loaded,
    said: BTreeMap<usize, Said>,
    /// What may make a run of it fail.
    fails: Named,
}

/// The sources that are named in one place: by their numbers, each with the field that is
/// meant, where only one is.
#[derive(Debug, Default)]
struct Named {
    known: BTreeSet<(usize, Option<String>)>,
    /// They are more than are named: all that the run is given.
    is_any: bool,
}

impl Named {
    /// Whether one is named, or so much of it that the field is in it.
    fn has(&self, of: usize, field: Option<usize>) -> bool {
        let mut known = self.known.iter();
        self.is_any
            || known.any(|(known, path)| {
                let path = path.as_deref();
                *known == of && (path.is_none() || field.is_none_or(|at| path == Some(FIELDS[at])))
            })
    }
}

/// What the list says of a use.
#[derive(Debug, Default)]
struct Said {
    args: BTreeMap<String, (Named, Named)>,
    by: Named,
}

/// The number of the use that begins there: `7` of `look(7`, and of `act "a" id=7`.
fn number_at(text: &str, at: u32) -> usize {
    let line = text[at as usize..].lines().next().unwrap_or_default();
    let is_call = line.starts_with("act ") || line.starts_with("calm ");
    let mark = if is_call { " id=" } else { "(" };
    let begins = line.find(mark).expect("the number of a use") + mark.len();
    let digits = line[begins..].split(|c: char| !c.is_ascii_digit()).next();
    digits
        .and_then(|digits| digits.parse().ok())
        .expect("a number")
}

impl Texts<'_> {
    fn text(&self, file: &str) -> &str {
        if file == FILES[1] {
            &self.0.lib
        } else {
            &self.0.source
        }
    }

    fn named(&self, all: &[Source], into: &mut Named) {
        for source in all {
            let mut field = source.fields.first().cloned();
            let number = match (source.kind, &source.place) {
                (SourceKind::Fact | SourceKind::Answer, Some(place)) => {
                    number_at(self.text(&place.file), place.at)
                }
                (SourceKind::Kept, Some(place)) => {
                    let file = FILES.iter().position(|file| *file == &*place.file);
                    let keep = KEEPS.iter().position(|name| *name == source.name);
                    KEPT + 10 * file.expect("a file") + keep.expect("a kept value")
                }
                (SourceKind::Argument, _) => {
                    let at = PARAMS.iter().position(|(name, _)| *name == source.name);
                    ARGUMENTS + at.expect("an argument of main")
                }
                (SourceKind::Event, _) if source.name == "event_name" => ARGUMENTS + 3,
                (SourceKind::Event, _) => match field.take() {
                    None => {
                        into.known
                            .extend((ARGUMENTS..ARGUMENTS + 3).map(|of| (of, None)));
                        continue;
                    }
                    Some(name) => {
                        let at = FIELDS.iter().position(|field| *field == name);
                        ARGUMENTS + at.expect("a field of the event")
                    }
                },
                (SourceKind::Any, _) => {
                    into.is_any = true;
                    continue;
                }
                _ => panic!("the source {source:?}"),
            };
            into.known.insert((number, field));
        }
    }
}

struct Texts<'a>(&'a Program);

/// A call that no source explains.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Miss {
    /// An argument has the mark of a source that is not named for it.
    Mark(String),
    /// A call is another, or a failure, and what differed is not named.
    Change(String),
}

/// How much of a program was held against runs.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counted {
    pub(crate) runs: usize,
    pub(crate) marks: usize,
    pub(crate) changes: usize,
    pub(crate) failures: usize,
}

impl<'a> Held<'a> {
    /// Loads a program, and `None` where a file has an error.
    pub(crate) fn new(program: &'a Program, host: &Host) -> Option<Self> {
        let loaded = loaded(program, host).ok()?;
        let of = Texts(program);
        let mut said: BTreeMap<usize, Said> = BTreeMap::new();
        let mut fails = Named::default();
        for Listed {
            uses, fails: may, ..
        } in loaded.listed(host, FILES[0]).expect("a list")
        {
            of.named(&may, &mut fails);
            for listed in uses {
                let number = number_at(of.text(&listed.effect.file), listed.at);
                let known = said.entry(number).or_default();
                of.named(&listed.by, &mut known.by);
                for arg in &listed.args {
                    let known = known.args.entry(arg.name.clone()).or_default();
                    of.named(&arg.from, &mut known.0);
                    of.named(&arg.by, &mut known.1);
                }
            }
        }
        Some(Self {
            program,
            loaded,
            said,
            fails,
        })
    }

    /// What a run is begun with, and `None` where the rule is not set off.
    fn begun(&self, desk: &mut Desk<'_>) -> Option<Result<Run, Box<Failure>>> {
        let (world, firing) = (desk.world, desk.firing);
        let of = |at: usize, kind: &str| world.of_kind(kind, ARGUMENTS + at, firing, 0);
        if self.program.is_rule {
            let mut event = Record::default();
            for (at, name) in FIELDS.into_iter().enumerate() {
                event.set(name.into(), of(at, PARAMS[at].1));
            }
            let by = ["tick", "tock"][(world.draw(ARGUMENTS + 3, firing, 0) % 2) as usize];
            // A condition that fails does not hold.
            match self.loaded.holds(0, Some(by), &event, desk, &Ahead(0))? {
                Ok(true) => {}
                Ok(false) => return None,
                Err(failure) if failure.code == FailureCode::Limit => return Some(Err(failure)),
                Err(_) => return None,
            }
            return self.loaded.set_off(0, Some(by), event).map(Ok);
        }
        let mut lines = self.program.source.lines();
        let head = lines.find(|line| line.starts_with("action main("));
        let head = head?;
        let mut given = Record::default();
        for (at, (name, kind)) in PARAMS.into_iter().enumerate() {
            // One with a value after its `=` may be left out.
            let has_default = head.contains(&format!("{name}: {kind} = "));
            if has_default && world.fails(ARGUMENTS + at, firing, 0, 3) {
                continue;
            }
            given.set(name.into(), of(at, kind));
        }
        self.loaded.start("main", given).map(Ok)
    }

    /// Runs it in a world. `None` where it comes to a limit.
    fn ran(&self, world: &World) -> Option<Vec<Seen>> {
        let mut kept = BTreeMap::new();
        for (file, name) in FILES.into_iter().zip(0..) {
            for (at, (keep, kind)) in KEEPS.into_iter().zip(["text", "int", "list"]).enumerate() {
                let of = KEPT + 10 * name + at;
                if !world.fails(of, 0, 0, 2) {
                    let value = world.of_kind(kind, of, 0, 0);
                    kept.insert((file.to_owned(), keep.to_owned()), value);
                }
            }
        }
        let mut desk = Desk {
            world,
            firing: 0,
            seen: Seen::default(),
            kept,
        };
        let mut all = Vec::new();
        for firing in 0..FIRINGS {
            desk.firing = firing;
            match self.begun(&mut desk) {
                None => {}
                Some(Err(_)) => return None,
                Some(Ok(run)) => self.done(run, &mut desk)?,
            }
            all.push(std::mem::take(&mut desk.seen));
        }
        Some(all)
    }

    /// Does a run to its end.
    fn done(&self, mut run: Run, desk: &mut Desk<'_>) -> Option<()> {
        let mut answer = None;
        let mut streams: BTreeMap<u32, VecDeque<Value>> = BTreeMap::new();
        for _ in 0..3_000 {
            answer = match run.go(answer.take(), desk, &Ahead(0)) {
                Needs::Call {
                    id, args, action, ..
                } => Some((id, self.called(&action, &args, desk))),
                Needs::Next {
                    id, stream, opens, ..
                } => {
                    let mut reply = None;
                    if let Some((name, args)) = opens {
                        match desk.answer(&name, &args) {
                            Ok(Value::List(list)) => {
                                streams.insert(stream, list.iter().cloned().collect());
                            }
                            Ok(other) => panic!("the stream {other:?}"),
                            Err(failure) => reply = Some(Reply::Failed(failure)),
                        }
                    }
                    let next = streams.get_mut(&stream).and_then(VecDeque::pop_front);
                    let next = next.map_or(Reply::Ended, Reply::Gave);
                    Some((id, reply.unwrap_or(next)))
                }
                Needs::Close { id, .. } | Needs::Wait { id, .. } => Some((id, Reply::Go)),
                Needs::Until { id, .. } => Some((id, Reply::AtLimit)),
                Needs::Done(_) => return Some(()),
                Needs::Failed(failure) => {
                    if failure.code == FailureCode::Limit {
                        return None;
                    }
                    desk.seen.failure = Some(failure.to_string());
                    return Some(());
                }
                other => panic!("the run asked for {other:?}"),
            };
        }
        None
    }

    /// The answer to a call. That of `calm`, of which the list has no line, depends on
    /// what it is asked with.
    fn called(&self, action: &str, args: &Record, desk: &mut Desk<'_>) -> Reply {
        let Some(Value::Int(id)) = args.get_str("id") else {
            panic!("a call without its number");
        };
        let id = *id as usize;
        let mut more = 0;
        let mut message = format!("m{id};f");
        if action == "calm" {
            let value = args.get_str("value").unwrap_or(&Value::None);
            more = asked_with(value);
            message.push_str(&written(value));
        } else {
            let given = args.iter();
            let given = given.map(|(name, value)| (name.as_str().to_owned(), written(value)));
            desk.seen.calls.entry(id).or_default().push(given.collect());
        }
        if desk.world.fails(id, desk.firing, more, 8) {
            let code = desk.world.code(id, desk.firing, more);
            return Reply::Failed(Failure::new(code, message));
        }
        Reply::Gave(desk.world.of_kind("record", id, desk.firing, more))
    }

    /// Whether some use of it has more sources than are named.
    pub(crate) fn has_any(&self) -> bool {
        self.said.values().any(|said| {
            let mut args = said.args.values();
            said.by.is_any || args.any(|(from, by)| from.is_any || by.is_any)
        })
    }

    /// Runs it in many worlds, and gives the calls that no named source explains.
    pub(crate) fn hold(&self, seed: u64, count: &mut Counted) -> BTreeSet<Miss> {
        let mut misses = BTreeSet::new();
        let first = World {
            seed: seed.wrapping_mul(0xA24B_AED4_963E_E407),
            change: None,
        };
        let Some(before) = self.ran(&first) else {
            return misses;
        };
        count.runs += 1;
        self.marked(&before, count, &mut misses);
        let kept = |file: usize| KEPT + 10 * file..KEPT + 10 * file + KEEPS.len();
        let uses = (1..=self.program.uses).chain(ARGUMENTS..ARGUMENTS + 4);
        for of in uses.chain(kept(0)).chain(kept(1)) {
            for by in 1..=6 {
                let change = Change {
                    of,
                    firing: if of >= KEPT { 0 } else { by as usize % FIRINGS },
                    by,
                    field: [None, None, None, Some(0), Some(1), Some(2)][by as usize - 1],
                };
                let world = World {
                    change: Some(change),
                    ..first
                };
                let Some(after) = self.ran(&world) else {
                    continue;
                };
                count.runs += 1;
                self.marked(&after, count, &mut misses);
                for (before, after) in before.iter().zip(&after) {
                    self.compared(before, after, change, count, &mut misses);
                }
            }
        }
        misses
    }

    /// Every mark in an argument is that of a source from which it is computed.
    fn marked(&self, runs: &[Seen], count: &mut Counted, misses: &mut BTreeSet<Miss>) {
        let mut look = |named: Option<&Named>, text: &str, of: &str| {
            for mark in marks(text) {
                count.marks += 1;
                if !named.is_some_and(|named| named.has(mark, None)) {
                    misses.insert(Miss::Mark(format!("{of} has the mark of {mark}")));
                }
            }
        };
        for seen in runs {
            for (id, calls) in &seen.calls {
                for (name, text) in calls.iter().flatten() {
                    let named = self.said.get(id).and_then(|said| said.args.get(name));
                    look(
                        named.map(|(from, _)| from),
                        text,
                        &format!("{name} of {id}"),
                    );
                }
            }
            for (id, asked) in &seen.facts {
                let named = self.said.get(id).and_then(|said| said.args.get("x"));
                for text in asked {
                    look(named.map(|(from, _)| from), text, &format!("x of {id}"));
                }
            }
            if let Some(text) = &seen.failure {
                look(Some(&self.fails), text, "the failure");
            }
        }
    }

    /// What two runs did that differ in one answer: each use that is another names that
    /// answer. Where one of them failed, it may be named as what the failure comes from.
    fn compared(
        &self,
        before: &Seen,
        after: &Seen,
        change: Change,
        count: &mut Counted,
        misses: &mut BTreeSet<Miss>,
    ) {
        if before == after {
            return;
        }
        let of = |named: &Named| named.has(change.of, change.field);
        let fails = of(&self.fails);
        if before.failure != after.failure {
            count.failures += 1;
            if !fails {
                misses.insert(Miss::Change(format!("the failure is of {change:?}")));
            }
        }
        let is_well = before.failure.is_none() && after.failure.is_none();
        let mut check = |use_: usize, is_named: bool| {
            count.changes += 1;
            if !is_named && (is_well || !fails) {
                misses.insert(Miss::Change(format!("the use {use_} is of {change:?}")));
            }
        };
        let nothing = Said::default();
        let ids: BTreeSet<&usize> = before.calls.keys().chain(after.calls.keys()).collect();
        for id in ids {
            let empty = Vec::new();
            let one = before.calls.get(id).unwrap_or(&empty);
            let other = after.calls.get(id).unwrap_or(&empty);
            let said = self.said.get(id).unwrap_or(&nothing);
            if one.len() != other.len() {
                check(*id, of(&said.by));
                continue;
            }
            for (one, other) in one.iter().zip(other) {
                let names: BTreeSet<&String> = one.keys().chain(other.keys()).collect();
                for name in names {
                    if one.get(name) != other.get(name) {
                        let arg = said.args.get(name);
                        let arg = arg.is_some_and(|(from, by)| of(from) || of(by));
                        check(*id, arg || of(&said.by));
                    }
                }
            }
        }
        let ids: BTreeSet<&usize> = before.facts.keys().chain(after.facts.keys()).collect();
        for id in ids {
            let (one, other) = (before.facts.get(id), after.facts.get(id));
            if one != other {
                let times = |of: Option<&Vec<String>>| of.map_or(0, Vec::len);
                let said = self.said.get(id).unwrap_or(&nothing);
                let arg = said.args.get("x");
                let arg = arg.is_some_and(|(from, by)| of(from) || of(by));
                // How often it is made is what `by` says, and not what it is asked with.
                let is_as_often = times(one) == times(other);
                check(*id, (arg && is_as_often) || of(&said.by));
            }
        }
    }
}

/// The numbers whose marks stand in a text: `m7;`.
fn marks(text: &str) -> BTreeSet<usize> {
    let marks = text.match_indices('m').filter_map(|(at, _)| {
        let digits = text[at + 1..].split_once(';')?.0;
        digits.parse().ok()
    });
    marks.collect()
}

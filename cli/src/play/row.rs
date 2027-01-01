//! The lines of `EVENTS` (RFC 0019, "Events played by their times"). Each is read and held to
//! what the place has before anything is played. The lines of a recording ("Recording") are
//! those of a real host: their values are taken as that host had them.

use std::collections::{BTreeMap, BTreeSet};

use cotl_core::tools;
use cotl_core::{
    Duration, Entry, Failure, Fallible, Host, Limits, Nearest, Record, Schema, Taker, Time, Value,
};
use cotl_rules::{End, State};

use crate::json_most;

/// The fields that a line may have, and beside which one of others each of them stands.
const FIELDS: [(&str, &[&str]); 37] = [
    ("at", &[]),
    ("late", &[]),
    ("start", &[]),
    ("event", &[]),
    ("fields", &["event"]),
    ("asked", &["event"]),
    ("asks", &["event"]),
    ("just", &["event"]),
    ("awaited", &["event"]),
    ("number", &["event"]),
    ("cancel", &[]),
    ("facts", &[]),
    ("told", &["facts"]),
    ("action", &[]),
    ("takes", &["action"]),
    ("gives", &["action", "ended"]),
    ("fails", &["action", "ended", "no_more"]),
    ("call", &[]),
    ("with", &["call", "ended", "stream"]),
    ("ended", &[]),
    ("given_up", &[]),
    ("stream", &[]),
    ("fact", &["stream"]),
    ("element", &[]),
    ("of", &["element"]),
    ("no_more", &[]),
    ("clock", &[]),
    ("zone", &[]),
    ("from", &["zone"]),
    ("end", &[]),
    ("recording", &[]),
    ("cotl", &["recording"]),
    ("files", &["recording"]),
    ("kept", &["recording"]),
    ("after", &[]),
    ("holds", &["ended"]),
    ("over", &[]),
];

/// The fields of which a line has one: each says what the line is about. `action` is not
/// among them, since it stands beside `call` as well, and neither is `zone`, which the first
/// line has beside anything.
const ABOUT: [&str; 13] = [
    "event", "cancel", "facts", "call", "ended", "given_up", "stream", "element", "no_more",
    "clock", "zone", "end", "over",
];

/// A line of the row.
pub(super) struct Step {
    /// Its number in the file.
    pub(super) line: u32,
    /// The microseconds from the beginning at which it counts.
    pub(super) at: i64,
    /// How long the host did nothing of what was due, where the line says so.
    pub(super) late: Option<i64>,
    /// How many things the rules had said since the line before when the host told them this
    /// one, where they had more to say.
    pub(super) after: Option<usize>,
    pub(super) what: What,
}

impl Step {
    /// Whether the line only says what the rules read, and tells them nothing.
    pub(super) const fn is_known(&self) -> bool {
        matches!(
            self.what,
            What::Facts { told: false, .. } | What::Zone { .. } | What::Clock(_)
        )
    }
}

/// What a line says.
pub(super) enum What {
    /// How long the play goes on.
    Nothing,
    /// A call or a stream that is named by a number, or what became of it: that is held with
    /// the call and the stream as well.
    Numbered(Numbered),
    Event {
        name: String,
        fields: Record,
        asked: Asked,
        awaited: bool,
    },
    /// The answer to the event of this line is not needed any more.
    Cancel(u32),
    /// Facts have other values, and the rules are told so, or are not.
    Facts {
        facts: Vec<Stated>,
        told: bool,
    },
    Action(String, Outcome),
    /// The first call of this action that goes on ends.
    Ended(Named),
    /// What comes next of the first stream of this fact that is open: an element, or its end.
    Comes {
        fact: String,
        next: Fallible<Option<Value>>,
    },
    /// The clock of the wall shows this time from now on.
    Clock(Time),
    /// The zone is so many seconds ahead of UTC, from now on or from a time.
    Zone {
        ahead: i32,
        from: Option<Time>,
    },
    End(End),
    /// The recording ends here, with its host or before it.
    Over(Over),
}

/// What a line with a number says. The numbers here are places among the calls and the
/// streams of the row.
#[derive(Clone, Copy)]
pub(super) enum Numbered {
    Call(usize),
    /// The call ended. `holds` says that the host held something for the run by then.
    Ended {
        call: usize,
        holds: bool,
    },
    GivenUp(usize),
    Stream(usize),
    /// What came of a stream, by its place among all that came of it.
    Came {
        stream: usize,
        at: usize,
    },
}

/// Why a recording has no more lines.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Over {
    /// Its host has ended.
    Host,
    /// It has reached the most that a recording may have.
    Limit,
    /// It does not say why.
    Unsaid,
}

/// What the first line of a recording says.
pub(super) struct Recording {
    /// The version of the tool that made it.
    pub(super) cotl: String,
    /// The files with which it was made, where they are said.
    pub(super) files: Option<Vec<OfFile>>,
    /// What the host kept of them at the beginning, by their places, where it kept at all.
    pub(super) kept: Option<Vec<(usize, State)>>,
}

/// A file with which a recording was made.
pub(super) struct OfFile {
    pub(super) role: String,
    pub(super) path: String,
    pub(super) sha256: String,
    /// The whole name by which the host knew it.
    pub(super) absolute: String,
}

/// Which rules an event is for, by what they ask it for.
pub(super) enum Asked {
    /// Those that ask for nothing.
    Nothing,
    /// Those that ask for this, and those that ask for nothing.
    For(Value),
    /// Those that ask for one of these, where `none` stands for those that ask for nothing.
    One(Vec<Value>),
    /// Those that ask for all of these and for nothing else.
    Just(Vec<Value>),
}

impl Asked {
    /// Whether the event is for a rule that asks it for these, one after the other.
    pub(super) fn takes<'a>(&self, asked: impl Iterator<Item = Option<&'a Value>>) -> bool {
        let Self::Just(all) = self else {
            let mut asked = asked;
            return asked.any(|asked| self.takes_one(asked));
        };
        let asked: Vec<&Value> = asked.map(|asked| asked.unwrap_or(&Value::None)).collect();
        all.iter()
            .all(|value| asked.iter().any(|asked| value.equals(asked)))
            && asked
                .iter()
                .all(|asked| all.iter().any(|value| value.equals(asked)))
    }

    fn takes_one(&self, asked: Option<&Value>) -> bool {
        match (self, asked) {
            (Self::Nothing | Self::For(_), None) => true,
            (Self::Nothing, Some(_)) => false,
            (Self::For(value), Some(asked)) => value.equals(asked),
            (Self::One(all) | Self::Just(all), None) => {
                all.iter().any(|value| matches!(value, Value::None))
            }
            (Self::One(all) | Self::Just(all), Some(asked)) => {
                all.iter().any(|value| value.equals(asked))
            }
        }
    }
}

/// The value that a fact has from a line on.
#[derive(Clone)]
pub(super) struct Stated {
    pub(super) name: String,
    /// The arguments for which it has the value, or `None` where it has it for all of which
    /// nothing else is said.
    pub(super) args: Option<Vec<Value>>,
    /// The value, or how it fails to be read.
    pub(super) value: Fallible<Value>,
}

impl Stated {
    /// Whether it is said of a use with these arguments. An argument that was left out is
    /// `none` to the host.
    pub(super) fn is_of(&self, name: &str, args: &[Value]) -> bool {
        self.name == name && self.args.as_deref().is_none_or(|own| same(own, args))
    }
}

/// Whether two values are one and the same in JSON. Of two that are too long to be written,
/// that is not known.
fn is_written_as(one: &Value, other: &Value) -> bool {
    json_most(one).is_some_and(|one| json_most(other).is_some_and(|other| one == other))
}

pub(super) fn same(some: &[Value], others: &[Value]) -> bool {
    let is_none = |value: Option<&Value>| matches!(value, None | Some(Value::None));
    (0..some.len().max(others.len())).all(|at| match (some.get(at), others.get(at)) {
        (Some(one), Some(other)) => one.equals(other),
        (one, other) => is_none(one) && is_none(other),
    })
}

/// How a call of an action ends, and the microseconds after which it does.
#[derive(Clone)]
pub(super) struct Outcome {
    pub(super) takes: i64,
    pub(super) how: Fallible<Value>,
}

/// The end of a call that is named by its action.
pub(super) struct Named {
    pub(super) action: String,
    /// The arguments that the call has, of which not all are said.
    with: Record,
    pub(super) how: Fallible<Value>,
}

impl Named {
    /// Whether it is said of a call with these arguments.
    pub(super) fn is_of(&self, action: &str, args: &Record) -> bool {
        self.action == action
            && self.with.iter().all(|(name, value)| {
                let own = args.get_str(name.as_str());
                own.is_some_and(|own| own.equals(value) || is_written_as(own, value))
            })
    }
}

/// What became of a call that a line names.
pub(super) enum Became {
    /// It ended after so long, with this.
    Ended(Outcome),
    /// Its run waited for it no longer after so long.
    GivenUp(i64),
    /// The row does not say.
    Open,
}

/// A call that a line with `call` names.
pub(super) struct Made {
    line: u32,
    pub(super) at: i64,
    pub(super) action: String,
    pub(super) args: Record,
    pub(super) became: Became,
}

/// A stream that a line with `stream` names, with what came of it, each so long after it was
/// opened.
pub(super) struct Opened {
    line: u32,
    pub(super) at: i64,
    pub(super) fact: String,
    pub(super) args: Vec<Value>,
    pub(super) came: Vec<(i64, Fallible<Option<Value>>)>,
    is_over: bool,
}

/// What a use of an action or of a fact is found by among those of the row: its name, and its
/// arguments as JSON has them, so that a line may write a duration as its seconds. `None`
/// where that is longer than the tool writes.
fn key<'v>(name: &str, args: impl Iterator<Item = (&'v str, &'v Value)>) -> Option<String> {
    let mut all = Vec::new();
    for (name, value) in args {
        all.push(format!("{name}={}", json_most(value)?));
    }
    all.sort_unstable();
    Some(format!("{name} {}", all.join("\n")))
}

fn key_of_call(action: &str, args: &Record) -> Option<String> {
    key(
        action,
        args.iter().map(|(name, value)| (name.as_str(), value)),
    )
}

fn key_of_stream(fact: &str, args: &[Value]) -> Option<String> {
    let given = args.iter().rposition(|arg| !matches!(arg, Value::None));
    let args = &args[..given.map_or(0, |last| last + 1)];
    let names: Vec<String> = (0..args.len()).map(|at| at.to_string()).collect();
    key(fact, names.iter().map(String::as_str).zip(args))
}

/// What a row says of uses, found by their names and arguments: the places of those that are
/// alike, in the order of their moments.
#[derive(Default)]
struct Found(BTreeMap<String, Vec<usize>>);

impl Found {
    fn add(&mut self, key: Option<String>, at: usize) {
        if let Some(key) = key {
            self.0.entry(key).or_default().push(at);
        }
    }

    /// The one that a use at this moment is: the first one of this moment that no other use
    /// was, or else the last one before it, or else the first one after it.
    fn at(
        &self,
        key: Option<String>,
        now: i64,
        moment: impl Fn(usize) -> i64,
        is_taken: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let alike = self.0.get(&key?)?;
        let from = alike.partition_point(|at| moment(*at) < now);
        let until = alike.partition_point(|at| moment(*at) <= now);
        let mut of_now = alike[from..until].iter();
        let own = of_now.find(|at| !is_taken(**at));
        own.or(alike.get(until.saturating_sub(1))).copied()
    }
}

/// What is wrong with a line of the row.
pub(super) struct Wrong {
    pub(super) line: u32,
    pub(super) message: String,
    pub(super) nearest: Vec<String>,
}

/// The row as it was read: when it begins and in which zone, and its lines.
#[derive(Default)]
pub(super) struct Row {
    pub(super) start: Option<Time>,
    pub(super) zone: i32,
    /// What it says of itself, where it is a recording.
    pub(super) recording: Option<Recording>,
    pub(super) steps: Vec<Step>,
    pub(super) wrong: Vec<Wrong>,
    pub(super) calls: Vec<Made>,
    pub(super) streams: Vec<Opened>,
    calls_by: Found,
    streams_by: Found,
    /// The lines on streams that are named by their fact, by the fact: the place of each
    /// among the steps, and of how many streams it and those behind it speak.
    named: BTreeMap<String, Vec<(usize, usize)>>,
    /// The places among the steps of the lines that end a call by the name of its action, by
    /// that name.
    ends: BTreeMap<String, Vec<usize>>,
}

impl Row {
    /// The place of the call of the row that one of the play is, where those with `taken`
    /// were calls of the play already.
    pub(super) fn call(
        &self,
        action: &str,
        args: &Record,
        now: i64,
        taken: &BTreeSet<usize>,
    ) -> Option<usize> {
        if self.calls.is_empty() {
            return None;
        }
        let key = key_of_call(action, args);
        let moment = |at: usize| self.calls[at].at;
        self.calls_by.at(key, now, moment, |at| taken.contains(&at))
    }

    /// The place of the stream of the row that one of the play is, as with a call.
    pub(super) fn stream(
        &self,
        fact: &str,
        args: &[Value],
        now: i64,
        taken: &BTreeSet<usize>,
    ) -> Option<usize> {
        if self.streams.is_empty() {
            return None;
        }
        let key = key_of_stream(fact, args);
        let moment = |at: usize| self.streams[at].at;
        self.streams_by
            .at(key, now, moment, |at| taken.contains(&at))
    }

    /// Of how many streams of this fact the lines from this step on speak by its name.
    pub(super) fn streams_named(&self, fact: &str, from: usize) -> usize {
        let Some(lines) = self.named.get(fact) else {
            return 0;
        };
        let from = lines.partition_point(|(at, _)| *at < from);
        lines.get(from).map_or(0, |(_, streams)| *streams)
    }

    /// The lines from this step on that end a call by the name of this action.
    pub(super) fn ends_named(&self, action: &str, from: usize) -> impl Iterator<Item = &Named> {
        let lines = self.ends.get(action).map_or(&[][..], Vec::as_slice);
        let from = lines.partition_point(|at| *at < from);
        lines[from..]
            .iter()
            .filter_map(|at| match &self.steps[*at].what {
                What::Ended(named) => Some(named),
                _ => None,
            })
    }

    /// Finds the lines that name an action or a fact. The streams of a fact are counted from
    /// the last line to the first: an end is the last thing that is said of its stream.
    fn finds_the_named(&mut self) {
        for (at, step) in self.steps.iter().enumerate() {
            if let What::Ended(named) = &step.what {
                self.ends.entry(named.action.clone()).or_default().push(at);
            }
        }
        for (at, step) in self.steps.iter().enumerate().rev() {
            let What::Comes { fact, next } = &step.what else {
                continue;
            };
            if !self.named.contains_key(fact) {
                self.named.insert(fact.clone(), Vec::new());
            }
            if let Some(lines) = self.named.get_mut(fact) {
                let behind = lines.last().map_or(0, |(_, streams)| *streams);
                let is_end = !matches!(next, Ok(Some(_)));
                let streams = if is_end { behind + 1 } else { behind.max(1) };
                lines.push((at, streams));
            }
        }
        for lines in self.named.values_mut() {
            lines.reverse();
        }
    }
}

/// Why a line is none, with the names that are nearest to one that is wrong.
pub(super) struct Bad(pub(super) String, pub(super) Vec<String>);

impl From<String> for Bad {
    fn from(message: String) -> Self {
        Self(message, Vec::new())
    }
}

impl From<&str> for Bad {
    fn from(message: &str) -> Self {
        Self(message.to_owned(), Vec::new())
    }
}

/// Reads the row, and holds each line to what the place has.
pub(super) fn row_of(text: &str, host: &Host) -> Row {
    let mut reader = Reader {
        host,
        row: Row::default(),
        before: 0,
        clock: (0, first_moment()),
        is_first: true,
        is_recorded: false,
        line: 0,
        calls: BTreeMap::new(),
        streams: BTreeMap::new(),
        events: BTreeMap::new(),
    };
    let first = text.lines().find(|line| !line.trim().is_empty());
    let first = first.and_then(cotl_run::recorded);
    reader.is_recorded = first.is_some_and(|first| has(&first, "recording"));
    let mut lines = (1..).zip(text.lines()).peekable();
    while let Some((number, line)) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }
        // The host was ended while it wrote this line.
        let is_cut = reader.is_recorded && lines.peek().is_none() && !text.ends_with('\n');
        if is_cut && cotl_run::recorded(line).is_none() {
            break;
        }
        reader.line = number;
        let read = reader.step(line);
        reader.is_first = false;
        match read {
            Ok(step) => reader.row.steps.push(step),
            Err(Bad(message, nearest)) => reader.row.wrong.push(Wrong {
                line: number,
                message,
                nearest,
            }),
        }
    }
    let mut row = reader.row;
    row.finds_the_named();
    row
}

/// 2026-01-01 at 00:00 in UTC, when a play begins of which nothing else is said.
pub(super) fn first_moment() -> Time {
    Time::parse("2026-01-01T00:00:00Z").unwrap_or(Time::FIRST)
}

/// The moment so many microseconds after another, where the language holds it.
pub(super) fn moment(start: Time, at: i64) -> Option<Time> {
    start.micros().checked_add(at).and_then(Time::at)
}

/// What is known of the lines above the one that is read.
struct Reader<'h> {
    host: &'h Host,
    row: Row,
    /// The moment of the last line.
    before: i64,
    /// What the clock of the wall shows, and from which moment of the play on.
    clock: (i64, Time),
    is_first: bool,
    /// Whether these are the lines of a recording. Their values were read with their types,
    /// and are those of a host, which does not hold them to its packs.
    is_recorded: bool,
    line: u32,
    /// The calls and the streams that were named, by their numbers.
    calls: BTreeMap<i64, usize>,
    streams: BTreeMap<i64, usize>,
    /// The lines of the events that have a number, by it, and whether an answer is awaited.
    events: BTreeMap<i64, (u32, bool)>,
}

/// How a line names a call or a stream.
enum Which<'v> {
    Number(i64),
    Name(&'v str),
}

impl<'v> Which<'v> {
    fn of(field: &str, value: &'v Value, name: &str) -> Result<Self, Bad> {
        match value {
            Value::Int(number) if *number > 0 => Ok(Self::Number(*number)),
            Value::Text(text) => Ok(Self::Name(text.as_str())),
            _ => Err(format!("`{field}` is a number from 1, or the name of {name}").into()),
        }
    }
}

fn number_of(field: &str, value: &Value) -> Result<i64, Bad> {
    match value {
        Value::Int(number) if *number > 0 => Ok(*number),
        _ => Err(format!("`{field}` is a number from 1").into()),
    }
}

impl Reader<'_> {
    /// Reads one line. The first may say in `start` when the play begins, and in `zone` where.
    fn step(&mut self, line: &str) -> Result<Step, Bad> {
        let of = if self.is_recorded {
            cotl_run::recorded(line).ok_or("this is no line of a recording")?
        } else {
            match Value::from_json(line, Limits::default()) {
                Ok(Value::Record(of)) => of,
                Ok(_) => return Err("a line is an object of JSON".into()),
                Err(failure) => return Err(failure.message.clone().into()),
            }
        };
        fields_fit(&of)?;
        let Some(at) = of.get_str("at") else {
            return Err("a line says in `at` when it counts".into());
        };
        let at = micros_of("at", at)?;
        if at < self.before {
            let before = as_written(&Value::Duration(Duration(self.before)));
            return Err(
                format!("a line before this one counts at {before}, and this one earlier").into(),
            );
        }
        let late = of.get_str("late").map(|late| micros_of("late", late));
        let late = late.transpose()?;
        // A run that waited before the host began may have been due before it.
        if !self.is_recorded && late.is_some_and(|late| late > at) {
            return Err("`late` is no longer than the time that is over by then".into());
        }
        let after = match of.get_str("after") {
            None => None,
            Some(Value::Int(after)) if *after >= 0 => usize::try_from(*after).ok(),
            Some(_) => return Err("`after` is a number".into()),
        };
        if has(&of, "recording") {
            if !self.is_first {
                return Err("`recording` stands in the first line".into());
            }
            self.row.recording = Some(recording_of(&of)?);
        }
        if let Some(said) = of.get_str("start") {
            if !self.is_first {
                return Err("`start` stands in the first line".into());
            }
            let start = time_of("start", said)?;
            self.row.start = Some(start);
            self.clock = (0, start);
        }
        let mut about: Vec<&str> = ABOUT.into_iter().filter(|name| has(&of, name)).collect();
        if has(&of, "action") && !has(&of, "call") {
            about.push("action");
        }
        // The first line has the zone at the beginning beside anything else.
        if self.is_first
            && let Some(zone) = of.get_str("zone")
            && !has(&of, "from")
        {
            self.row.zone = zone_of(zone)?;
            about.retain(|name| *name != "zone");
        }
        if let [one, other, ..] = *about {
            return Err(format!(
                "a line is about one thing, and this one has both `{one}` and `{other}`"
            )
            .into());
        }
        let what = match about.first() {
            Some(about) => self.what(about, &of, at)?,
            None => What::Nothing,
        };
        if let What::Clock(shows) = what {
            self.clock = (at, shows);
        }
        // The language holds no moment after that, and no clock of a play goes past it.
        let (since, shows) = self.clock;
        if moment(shows, at - since).is_none() {
            return Err("`at` is past the end of the year 9999".into());
        }
        self.before = at;
        Ok(Step {
            line: self.line,
            at,
            late,
            after,
            what,
        })
    }

    fn what(&mut self, about: &str, of: &Record, at: i64) -> Result<What, Bad> {
        let Some(said) = of.get_str(about) else {
            return Ok(What::Nothing);
        };
        match about {
            "event" => self.event(said, of),
            "cancel" => {
                let number = number_of("cancel", said)?;
                match self.events.get(&number) {
                    Some((line, true)) => Ok(What::Cancel(*line)),
                    Some((line, false)) => {
                        Err(format!("the event {number}, in line {line}, awaits no answer").into())
                    }
                    None => Err(format!("no line above this one has the event {number}").into()),
                }
            }
            "facts" => self.facts(said, of),
            "action" => self.action(said, of),
            "call" => self.call(said, of, at),
            "ended" => self.ended(said, of, at),
            "given_up" => {
                let call = self.goes_on(number_of("given_up", said)?)?;
                let made = &mut self.row.calls[call];
                made.became = Became::GivenUp(at - made.at);
                Ok(What::Numbered(Numbered::GivenUp(call)))
            }
            "stream" => self.stream(said, of, at),
            "element" => {
                let Some(stream) = of.get_str("of") else {
                    return Err("a line with `element` says in `of` of which stream it is".into());
                };
                self.comes("of", stream, at, |schema| {
                    let element = match schema {
                        None => said.clone(),
                        Some(schema) => {
                            let element = came(schema, typed(said.clone())?)?;
                            fits(schema, &element, Taker::Named("element"))?;
                            element
                        }
                    };
                    Ok(Ok(Some(element)))
                })
            }
            "no_more" => {
                let how = match of.get_str("fails") {
                    Some(fails) => Err(self.failure_of(fails)?),
                    None => Ok(None),
                };
                self.comes("no_more", said, at, |_| Ok(how))
            }
            "clock" => Ok(What::Clock(time_of("clock", said)?)),
            "zone" => {
                let from = of.get_str("from").map(|from| time_of("from", from));
                Ok(What::Zone {
                    ahead: zone_of(said)?,
                    from: from.transpose()?,
                })
            }
            "over" => match said {
                Value::Text(how) if how.as_str() == "host" => Ok(What::Over(Over::Host)),
                Value::Text(how) if how.as_str() == "limit" => Ok(What::Over(Over::Limit)),
                _ => Err("`over` is \"host\" or \"limit\"".into()),
            },
            _ => match said {
                Value::Text(how) if how.as_str() == "as_they_wait" => {
                    Ok(What::End(End::AsTheyWait))
                }
                Value::Text(how) if how.as_str() == "with_defer" => {
                    Ok(What::End(End::WaitingStand))
                }
                Value::Text(how) if how.as_str() == "at_once" => Ok(What::End(End::AtOnce)),
                _ => Err("`end` is \"as_they_wait\", \"with_defer\" or \"at_once\"".into()),
            },
        }
    }

    fn event(&mut self, name: &Value, of: &Record) -> Result<What, Bad> {
        let Value::Text(name) = name else {
            return Err("`event` is the name of an event".into());
        };
        let name = name.as_str();
        if matches!(name, "clock.at" | "clock.tick") {
            return Err(format!(
                "`{name}` comes by the clock of the play, as the rules ask for it"
            )
            .into());
        }
        let Some(event) = self.host.event_named(name) else {
            return Err(self.no_such(Entry::Event, "event", name));
        };
        let (schema, asks) = tools::heard(event);
        let fields = match of.get_str("fields") {
            None => Record::default(),
            Some(Value::Record(fields)) if self.is_recorded => fields.clone(),
            Some(fields) => match typed(fields.clone())? {
                Value::Record(fields) => event
                    .read_wire(fields)
                    .map_err(|failure| no_bytes(&failure))?,
                _ => return Err("`fields` is an object".into()),
            },
        };
        if !self.is_recorded {
            fits(schema, &Value::Record(fields.clone()), Taker::Named(name))?;
        }
        let awaited = match of.get_str("awaited") {
            None => event.takes_answers(),
            Some(awaited @ Value::Bool(_)) => awaited.holds() && event.takes_answers(),
            Some(_) => return Err("`awaited` is true or false".into()),
        };
        if let Some(number) = of.get_str("number") {
            let number = number_of("number", number)?;
            if let Some((line, _)) = self.events.get(&number) {
                return Err(format!("the event {number} stands in line {line} already").into());
            }
            self.events.insert(number, (self.line, awaited));
        }
        Ok(What::Event {
            name: name.to_owned(),
            fields,
            asked: {
                let asked = match of.get_str("asks") {
                    Some(Value::List(all)) if self.is_recorded => {
                        Asked::One(all.iter().cloned().collect())
                    }
                    _ => asked_of(name, asks, of)?,
                };
                let just = match of.get_str("just") {
                    None => false,
                    Some(just @ Value::Bool(_)) => just.holds(),
                    Some(_) => return Err("`just` is true or false".into()),
                };
                match asked {
                    asked if !just => asked,
                    Asked::One(all) => Asked::Just(all),
                    _ => return Err("`just` stands beside `asks`".into()),
                }
            },
            awaited,
        })
    }

    fn facts(&self, facts: &Value, of: &Record) -> Result<What, Bad> {
        let Value::Record(facts) = facts else {
            return Err("`facts` is an object: each fact, and its value".into());
        };
        let told = match of.get_str("told") {
            None => true,
            Some(told @ Value::Bool(_)) => told.holds(),
            Some(_) => return Err("`told` is true or false".into()),
        };
        let facts = facts.iter();
        let stated = facts.map(|(name, value)| {
            if !self.is_recorded {
                return stated(name.as_str(), value.clone(), self.host);
            }
            // The use stands there as the host wrote it, and is found by its text.
            Ok(Stated {
                name: name.as_str().to_owned(),
                args: None,
                value: match fails_of(value) {
                    Some(fails) => Err(self.failure_of(fails)?),
                    None => Ok(value.clone()),
                },
            })
        });
        Ok(What::Facts {
            facts: stated.collect::<Result<_, _>>()?,
            told,
        })
    }

    /// What an action gives, where the place has it. `None` where nothing is held to that.
    fn gives(&self, name: &str) -> Result<Option<&Schema>, Bad> {
        if self.is_recorded {
            return Ok(None);
        }
        let gives = self.host.gives(name);
        let gives = gives.ok_or_else(|| self.no_such(Entry::Action, "action", name))?;
        Ok(Some(gives))
    }

    /// What a line says that a call gave, or how it failed.
    fn how_of(&self, of: &Record, action: &str) -> Result<Fallible<Value>, Bad> {
        let schema = self.gives(action)?;
        match (of.get_str("gives"), of.get_str("fails")) {
            (Some(_), Some(_)) => Err("a call has one of `gives` and `fails`".into()),
            (Some(gives), None) => {
                let Some(schema) = schema else {
                    return Ok(Ok(gives.clone()));
                };
                let gives = came(schema, typed(gives.clone())?)?;
                fits(schema, &gives, Taker::Named("gives"))?;
                Ok(Ok(gives))
            }
            (None, Some(fails)) => Ok(Err(self.failure_of(fails)?)),
            (None, None) => Ok(Ok(Value::None)),
        }
    }

    /// A failure as a line has it. That of a recording has all that the host knew of it.
    fn failure_of(&self, fails: &Value) -> Result<Box<Failure>, Bad> {
        match fails {
            Value::Record(of) if self.is_recorded => cotl_run::recorded_failure(of)
                .ok_or_else(|| "`fails` is no failure as a recording has one".into()),
            _ => failure_of(fails),
        }
    }

    /// The arguments of a call.
    fn with_of(&self, of: &Record) -> Result<Record, Bad> {
        let shape = "`with` is an object: the arguments of the call, by their names";
        match of.get_str("with") {
            None => Ok(Record::default()),
            Some(Value::Record(with)) if self.is_recorded => Ok(with.clone()),
            Some(with) => match typed(with.clone())? {
                Value::Record(with) => Ok(with),
                _ => Err(shape.into()),
            },
        }
    }

    /// The place has nothing of this kind with the name.
    fn no_such(&self, entry: Entry, kind: &str, name: &str) -> Bad {
        no_such(self.host, entry, kind, name)
    }

    fn action(&self, name: &Value, of: &Record) -> Result<What, Bad> {
        let Value::Text(name) = name else {
            return Err("`action` is the name of an action".into());
        };
        let name = name.as_str();
        let takes = match of.get_str("takes") {
            Some(takes) => micros_of("takes", takes)?,
            None => 0,
        };
        let how = self.how_of(of, name)?;
        Ok(What::Action(name.to_owned(), Outcome { takes, how }))
    }

    /// A call that the rules made. The line does nothing by itself.
    fn call(&mut self, number: &Value, of: &Record, at: i64) -> Result<What, Bad> {
        let number = number_of("call", number)?;
        let Some(Value::Text(action)) = of.get_str("action") else {
            return Err("a line with `call` says in `action` what was called".into());
        };
        let action = action.as_str();
        self.gives(action)?;
        if ["takes", "gives", "fails"].iter().any(|name| has(of, name)) {
            return Err("what became of a call stands in a line of its own, with `ended`".into());
        }
        let with = self.with_of(of)?;
        let key = key_of_call(action, &with);
        let made = Made {
            line: self.line,
            at,
            action: action.to_owned(),
            args: with,
            became: Became::Open,
        };
        let place = self.row.calls.len();
        if let Some(&before) = self.calls.get(&number) {
            let line = self.row.calls[before].line;
            return Err(format!("the call {number} stands in line {line} already").into());
        }
        self.calls.insert(number, place);
        self.row.calls_by.add(key, place);
        self.row.calls.push(made);
        Ok(What::Numbered(Numbered::Call(place)))
    }

    /// The place of a call that a line above names, and that has not ended.
    fn goes_on(&self, number: i64) -> Result<usize, Bad> {
        let Some(&at) = self.calls.get(&number) else {
            return Err(format!("no line above this one has the call {number}").into());
        };
        match self.row.calls[at].became {
            Became::Open => Ok(at),
            _ => Err(format!("a line above this one says what became of the call {number}").into()),
        }
    }

    fn ended(&mut self, call: &Value, of: &Record, at: i64) -> Result<What, Bad> {
        match Which::of("ended", call, "an action")? {
            Which::Number(number) => {
                if has(of, "with") {
                    return Err("`with` stands beside the name of an action, and `ended` is the number of a call here".into());
                }
                let call = self.goes_on(number)?;
                let how = self.how_of(of, &self.row.calls[call].action)?;
                let made = &mut self.row.calls[call];
                let takes = at - made.at;
                made.became = Became::Ended(Outcome { takes, how });
                let holds = of.get_str("holds").is_some_and(Value::holds);
                Ok(What::Numbered(Numbered::Ended { call, holds }))
            }
            Which::Name(action) => Ok(What::Ended(Named {
                how: self.how_of(of, action)?,
                action: action.to_owned(),
                with: self.with_of(of)?,
            })),
        }
    }

    /// The type of the elements of a fact that is a stream. `None` where nothing is held to
    /// it.
    fn elements(&self, fact: &str) -> Result<Option<&Schema>, Bad> {
        if self.is_recorded {
            return Ok(None);
        }
        let Some(schema) = self.host.fact_type(fact) else {
            return Err(self.no_such(Entry::Fact, "fact", fact));
        };
        if !tools::is_stream(self.host, fact) {
            return Err(format!("the fact `{fact}` is no stream").into());
        }
        Ok(Some(schema))
    }

    /// A stream that the rules opened. The line does nothing by itself.
    fn stream(&mut self, number: &Value, of: &Record, at: i64) -> Result<What, Bad> {
        let number = number_of("stream", number)?;
        let Some(Value::Text(fact)) = of.get_str("fact") else {
            return Err("a line with `stream` says in `fact` what was opened".into());
        };
        let fact = fact.as_str();
        self.elements(fact)?;
        let args: Vec<Value> = match of.get_str("with") {
            None => Vec::new(),
            Some(Value::List(args)) if self.is_recorded => args.iter().cloned().collect(),
            Some(with) => match typed(with.clone())? {
                Value::List(args) => args.iter().cloned().collect(),
                _ => return Err("`with` of a stream is the list of its arguments".into()),
            },
        };
        let place = self.row.streams.len();
        if let Some(&before) = self.streams.get(&number) {
            let line = self.row.streams[before].line;
            return Err(format!("the stream {number} stands in line {line} already").into());
        }
        self.streams.insert(number, place);
        self.row.streams_by.add(key_of_stream(fact, &args), place);
        self.row.streams.push(Opened {
            line: self.line,
            at,
            fact: fact.to_owned(),
            args,
            came: Vec::new(),
            is_over: false,
        });
        Ok(What::Numbered(Numbered::Stream(place)))
    }

    /// What came of a stream, which `field` names: `next` reads it by the type of its
    /// elements.
    fn comes(
        &mut self,
        field: &str,
        stream: &Value,
        at: i64,
        next: impl FnOnce(Option<&Schema>) -> Result<Fallible<Option<Value>>, Bad>,
    ) -> Result<What, Bad> {
        match Which::of(field, stream, "a fact")? {
            Which::Number(number) => {
                let Some(&place) = self.streams.get(&number) else {
                    return Err(format!("no line above this one has the stream {number}").into());
                };
                if self.row.streams[place].is_over {
                    return Err(format!("the stream {number} has ended above this line").into());
                }
                let next = next(self.elements(&self.row.streams[place].fact)?)?;
                let opened = &mut self.row.streams[place];
                opened.is_over = !matches!(next, Ok(Some(_)));
                opened.came.push((at - opened.at, next));
                Ok(What::Numbered(Numbered::Came {
                    stream: place,
                    at: opened.came.len() - 1,
                }))
            }
            Which::Name(fact) => Ok(What::Comes {
                next: next(self.elements(fact)?)?,
                fact: fact.to_owned(),
            }),
        }
    }
}

/// What the first line of a recording says of it.
fn recording_of(of: &Record) -> Result<Recording, Bad> {
    let of_none = |what: &str| Bad::from(format!("`{what}` is not as a recording has it"));
    match of.get_str("recording") {
        Some(Value::Int(1)) => {}
        Some(Value::Int(form)) => {
            return Err(format!(
                "the recording has the form {form}, and this `cotl` reads the form 1"
            )
            .into());
        }
        _ => return Err(of_none("recording")),
    }
    let text = |of: &Record, name: &str| match of.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str().to_owned()),
        _ => None,
    };
    let files = match of.get_str("files") {
        None => None,
        Some(Value::List(files)) => {
            let files = files.iter().map(|file| {
                let Value::Record(file) = file else {
                    return None;
                };
                Some(OfFile {
                    role: text(file, "role")?,
                    path: text(file, "path")?,
                    sha256: text(file, "sha256")?,
                    absolute: text(file, "absolute")?,
                })
            });
            Some(
                files
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| of_none("files"))?,
            )
        }
        Some(_) => return Err(of_none("files")),
    };
    let kept = match of.get_str("kept") {
        None => None,
        Some(Value::List(kept)) => {
            let kept = kept.iter().map(|kept| {
                let Value::Record(kept) = kept else {
                    return None;
                };
                let Some(Value::Int(file)) = kept.get_str("file") else {
                    return None;
                };
                Some((usize::try_from(*file).ok()?, State::from_record(kept)?))
            });
            Some(
                kept.collect::<Option<Vec<_>>>()
                    .ok_or_else(|| of_none("kept"))?,
            )
        }
        Some(_) => return Err(of_none("kept")),
    };
    Ok(Recording {
        cotl: text(of, "cotl").unwrap_or_default(),
        files,
        kept,
    })
}

/// Whether a line has a field.
fn has(of: &Record, name: &str) -> bool {
    of.get_str(name).is_some()
}

/// Holds the names of a line to those that one may have, and each to what it stands beside.
fn fields_fit(of: &Record) -> Result<(), Bad> {
    for (name, _) in of.iter() {
        let name = name.as_str();
        let found = FIELDS.iter().find(|(known, _)| *known == name);
        let Some((_, beside)) = found else {
            let near = Nearest::new().to(name, FIELDS.map(|(known, _)| known));
            return Err(Bad(format!("a line has no field `{name}`"), near));
        };
        if !beside.is_empty() && !beside.iter().any(|name| has(of, name)) {
            let beside = match beside {
                [one] => format!("`{one}`"),
                [first @ .., last] => {
                    let first: Vec<String> = first.iter().map(|one| format!("`{one}`")).collect();
                    format!("{} or `{last}`", first.join(", "))
                }
                [] => continue,
            };
            return Err(format!("`{name}` stands beside {beside}").into());
        }
    }
    Ok(())
}

/// A length of time as a line says it, in microseconds: a duration as a file writes one, in a
/// text, or a number of seconds.
fn micros_of(field: &str, said: &Value) -> Result<i64, Bad> {
    let micros = match said {
        Value::Text(text) => match cotl_core::read_literal(text.as_str()) {
            Some(Value::Duration(time)) => Some(time.0),
            _ => None,
        },
        Value::Int(seconds) => seconds.checked_mul(Duration::SECOND),
        Value::Num(seconds) => {
            let micros = (seconds.get() * Duration::SECOND as f64).round();
            (micros.abs() < 9e18).then_some(micros as i64)
        }
        _ => None,
    };
    micros.filter(|micros| *micros >= 0).ok_or_else(|| {
        format!(
            "`{field}` is a duration, as \"90s\", or a number of seconds, and not less than nothing"
        )
        .into()
    })
}

/// A moment as a line says it.
fn time_of(field: &str, said: &Value) -> Result<Time, Bad> {
    let time = match typed(said.clone())? {
        Value::Time(time) => Some(time),
        Value::Text(text) => Time::parse(text.as_str()).ok(),
        _ => None,
    };
    time.ok_or_else(|| {
        format!("`{field}` is a time with its zone, as \"2026-03-01T08:00:00+01:00\"").into()
    })
}

/// The seconds that a zone is ahead of UTC: less than a day, before it or behind it.
fn zone_of(said: &Value) -> Result<i32, Bad> {
    let ahead = match said {
        Value::Int(ahead) => i32::try_from(*ahead).ok(),
        _ => None,
    };
    let ahead = ahead.filter(|ahead| ahead.abs() < 24 * 60 * 60);
    ahead.ok_or_else(|| {
        "`zone` is the number of seconds that the zone is ahead of UTC, as 3600, and less than a day".into()
    })
}

pub(super) fn as_written(value: &Value) -> String {
    let mut out = String::new();
    tools::ops::write(value, &mut out);
    out
}

/// A value of a line with the types that JSON has not, as a recording writes them:
/// `{"$time": …}`, `{"$duration": …}`, `{"$bytes": …}`, and `{"$record": …}` for a record with a name that
/// begins with `$`. The JSON that was read is 64 deep at most.
fn typed(value: Value) -> Result<Value, Bad> {
    match value {
        Value::List(list) => {
            let elements = list.iter().map(|element| typed(element.clone()));
            Ok(Value::list(elements.collect::<Result<_, _>>()?))
        }
        Value::Record(record) => {
            let mut fields = record.iter();
            if let (Some((name, value)), 1) = (fields.next(), record.len()) {
                match name.as_str() {
                    "$time" => return Ok(Value::Time(time_of("$time", value)?)),
                    "$duration" => return length_of(value),
                    "$bytes" => return bytes_of(value),
                    "$record" => return pairs_of(value),
                    _ => {}
                }
            }
            let mut all = Record::default();
            for (name, value) in record.iter() {
                all.set(name.as_str().into(), typed(value.clone())?);
            }
            Ok(Value::Record(all))
        }
        value => Ok(value),
    }
}

/// The bytes of `$bytes`.
fn bytes_of(said: &Value) -> Result<Value, Bad> {
    let read = match said {
        Value::Text(text) => tools::read_base64(text.as_str()),
        _ => None,
    };
    (read.map(Value::bytes)).ok_or_else(|| "`$bytes` is bytes in base64, as \"iVBORw==\"".into())
}

/// The duration of `$duration`, which may be less than nothing.
fn length_of(said: &Value) -> Result<Value, Bad> {
    let read = match said {
        Value::Text(text) => cotl_core::read_literal(text.as_str()),
        _ => None,
    };
    read.filter(|read| matches!(read, Value::Duration(_)))
        .ok_or_else(|| "`$duration` is a duration as a file writes one, as \"90s\"".into())
}

/// The record of `$record`, whose names stand in pairs with their values.
fn pairs_of(said: &Value) -> Result<Value, Bad> {
    let shape = "`$record` is a list of pairs, each a name and its value";
    let Value::List(pairs) = said else {
        return Err(shape.into());
    };
    let mut record = Record::default();
    for pair in pairs.iter() {
        let Value::List(pair) = pair else {
            return Err(shape.into());
        };
        let (Some(Value::Text(name)), Some(value), 2) = (pair.get(0), pair.get(1), pair.len())
        else {
            return Err(shape.into());
        };
        record.set(name.clone(), typed(value.clone())?);
    }
    Ok(Value::Record(record))
}

/// Which rules an event is for, as its line says.
fn asked_of(event: &str, asks: Option<&Schema>, of: &Record) -> Result<Asked, Bad> {
    let of_no_rule = || Bad::from(format!("no rule asks `{event}` for anything"));
    match (of.get_str("asked"), of.get_str("asks")) {
        (Some(_), Some(_)) => Err("a line has one of `asked` and `asks`".into()),
        (None, None) => Ok(Asked::Nothing),
        (Some(asked), None) => {
            let asks = asks.ok_or_else(of_no_rule)?;
            let asked = came(asks, typed(asked.clone())?)?;
            fits(asks, &asked, Taker::Named("asked"))?;
            Ok(Asked::For(asked))
        }
        (None, Some(all)) => {
            let Value::List(all) = typed(all.clone())? else {
                return Err("`asks` is a list of what rules ask the event for".into());
            };
            let each = all.iter().map(|asked| {
                if matches!(asked, Value::None) {
                    return Ok(Value::None);
                }
                let asks = asks.ok_or_else(of_no_rule)?;
                let asked = came(asks, asked.clone())?;
                fits(asks, &asked, Taker::Named("asks"))?;
                Ok(asked)
            });
            Ok(Asked::One(each.collect::<Result<_, Bad>>()?))
        }
    }
}

pub(super) fn fits(schema: &Schema, value: &Value, taker: Taker<'_>) -> Result<(), Bad> {
    match schema.refuses(value, taker) {
        Some(misfit) => Err(misfit.message.into()),
        None => Ok(()),
    }
}

fn no_such(host: &Host, entry: Entry, kind: &str, name: &str) -> Bad {
    let near = Nearest::new().to(name, tools::mounted(host, entry));
    let place = host.place().name();
    Bad(format!("the place `{place}` has no {kind} `{name}`"), near)
}

/// What is said of a fact: its name alone, or a use as a file writes one, `env("HOME")`.
pub(super) fn stated(said: &str, value: Value, host: &Host) -> Result<Stated, Bad> {
    let (name, args, schema) = fact_of(said, host)?;
    let value = match fails_of(&value) {
        Some(fails) => {
            let failure = failure_of(fails);
            // It is that of a call which a line has in `fails`.
            Err(failure.map_err(|Bad(message, nearest)| {
                Bad(message.replace("`fails`", "`$fails`"), nearest)
            })?)
        }
        None => Ok(value_of_fact(name, typed(value)?, schema, host)?),
    };
    Ok(Stated {
        name: name.to_owned(),
        args,
        value,
    })
}

/// That a fact fails so.
pub(super) fn stated_to_fail(
    said: &str,
    failure: Box<Failure>,
    host: &Host,
) -> Result<Stated, Bad> {
    let (name, args, _) = fact_of(said, host)?;
    Ok(Stated {
        name: name.to_owned(),
        args,
        value: Err(failure),
    })
}

/// A fact of which a value is said, the arguments for which it is, and its type.
fn fact_of<'s, 'h>(
    said: &'s str,
    host: &'h Host,
) -> Result<(&'s str, Option<Vec<Value>>, &'h Schema), Bad> {
    let (name, args) = match said.split_once('(') {
        None => (said, None),
        Some((name, args)) => {
            let args = args.strip_suffix(')');
            let args = args.and_then(|args| cotl_core::read_literal(&format!("[{args}]")));
            let Some(Value::List(args)) = args else {
                return Err(format!("`{said}` is no use of a fact, as `env(\"HOME\")` is").into());
            };
            (name, Some(args.iter().cloned().collect()))
        }
    };
    let Some(schema) = host.fact_type(name) else {
        return Err(no_such(host, Entry::Fact, "fact", name));
    };
    if name == "clock.now" {
        return Err(
            "`clock.now` is the time of the play, which begins at the `start` of the first line"
                .into(),
        );
    }
    Ok((name, args, schema))
}

/// How a fact fails to be read, where its value says `{"$fails": …}`.
fn fails_of(value: &Value) -> Option<&Value> {
    match value {
        Value::Record(record) if record.len() == 1 => record.get_str("$fails"),
        _ => None,
    }
}

/// A value of a line with the times and the bytes that its schema says are in it. Bytes may
/// stand there as `{"$bytes": …}` too, and are bytes by now.
fn came(schema: &Schema, value: Value) -> Result<Value, Bad> {
    schema
        .read_wire(value)
        .map_err(|failure| no_bytes(&failure))
}

fn no_bytes(failure: &Failure) -> Bad {
    failure.message.to_string().into()
}

/// The value of a fact, held to its type. The type of a stream is that of its elements.
fn value_of_fact(name: &str, value: Value, schema: &Schema, host: &Host) -> Result<Value, Bad> {
    if !tools::is_stream(host, name) {
        let value = came(schema, value)?;
        fits(schema, &value, Taker::Fact(name))?;
        return Ok(value);
    }
    let Value::List(elements) = value else {
        return Err(format!("`{name}` is a stream, and what it gives is a list").into());
    };
    let elements = elements.iter().map(|element| {
        let element = came(schema, element.clone())?;
        fits(schema, &element, Taker::Fact(name)).map(|()| element)
    });
    Ok(Value::list(elements.collect::<Result<_, _>>()?))
}

/// The failure of a call: an object with a `code` and a `message`, both texts.
fn failure_of(fails: &Value) -> Result<Box<Failure>, Bad> {
    let shape = "`fails` is an object with a `code`, a word in small letters, and a `message`";
    let Value::Record(of) = fails else {
        return Err(shape.into());
    };
    let (Some(Value::Text(code)), Some(Value::Text(_)), 2) =
        (of.get_str("code"), of.get_str("message"), of.len())
    else {
        return Err(shape.into());
    };
    let made = tools::failure_of(fails);
    if made.code.as_str() != code.as_str() {
        return Err(made.message.clone().into());
    }
    // It is the host that says how a call ended, and by the code whether it ends so again.
    Ok(Failure::new(made.code.clone(), made.message.clone()))
}

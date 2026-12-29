//! `cotl try --events`: a row of events that is played to the rules of files by a clock of
//! its own (RFC 0019, "Events played by their times").
//!
//! It is one more host of `cotl_rules`. It says the times itself, goes from one thing that is
//! due to the next, and gives each call what the row says of it. Nothing is done, and nothing
//! of the machine is read but the files.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use cotl_core::tools::{self, nearest_line};
use cotl_core::{
    Ahead, Duration, Entry, Facts, Failure, Fallible, Finding, Host, Limits, Nearest, Origin,
    Record, Taker, Time, Value,
};
use cotl_rules::{Awaited, Ended, NotRead, Now, Occurrence, Output, Rules, Setup, Source, WhyNot};
use cotl_run::{Disk, Told, shown};

use crate::args::{Failed, Words};
use crate::texts::OfHost;
use crate::{
    Printed, Reading, USE, as_json, failure_fields, host_said, json_most, sources_of, text_of,
    too_long,
};

/// The microseconds after which a `wait until` that read the time looks again, as one of
/// `cotl serve` does. Of any other fact the play knows when it changes.
const LOOK: i64 = Duration::SECOND / 10;

/// The fields that a line of the row may have, and beside which one each of them stands.
const FIELDS: [(&str, Option<&str>); 10] = [
    ("at", None),
    ("start", None),
    ("event", None),
    ("fields", Some("event")),
    ("asked", Some("event")),
    ("facts", None),
    ("action", None),
    ("takes", Some("action")),
    ("gives", Some("action")),
    ("fails", Some("action")),
];

/// A line of the row.
struct Step {
    /// Its number in the file.
    line: u32,
    /// The microseconds from the beginning at which it counts.
    at: i64,
    what: What,
}

/// What a line says.
enum What {
    /// How long the play goes on.
    Nothing,
    Event {
        name: String,
        fields: Record,
        asked: Option<Value>,
    },
    Facts(Vec<Stated>),
    Action(String, Outcome),
}

/// The value that a fact has from a line on.
#[derive(Clone)]
struct Stated {
    name: String,
    /// The arguments for which it has the value, or `None` where it has it for all of which
    /// nothing else is said.
    args: Option<Vec<Value>>,
    value: Value,
}

impl Stated {
    /// Whether it is said of a use with these arguments. An argument that was left out is
    /// `none` to the host.
    fn is_of(&self, name: &str, args: &[Value]) -> bool {
        self.name == name && self.args.as_deref().is_none_or(|own| same(own, args))
    }
}

fn same(some: &[Value], others: &[Value]) -> bool {
    let is_none = |value: Option<&Value>| matches!(value, None | Some(Value::None));
    (0..some.len().max(others.len())).all(|at| match (some.get(at), others.get(at)) {
        (Some(one), Some(other)) => one.equals(other),
        (one, other) => is_none(one) && is_none(other),
    })
}

/// How a call of an action ends, and the microseconds after which it does.
#[derive(Clone)]
struct Outcome {
    takes: i64,
    how: Fallible<Value>,
}

/// What is wrong with a line of the row.
struct Wrong {
    line: u32,
    message: String,
    nearest: Vec<String>,
}

/// The row as it was read: when it begins, and its lines.
#[derive(Default)]
struct Row {
    start: Option<Time>,
    steps: Vec<Step>,
    wrong: Vec<Wrong>,
}

/// Why a line is none, with the names that are nearest to one that is wrong.
struct Bad(String, Vec<String>);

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
fn row_of(text: &str, host: &Host) -> Row {
    let mut row = Row::default();
    let (mut before, mut is_first) = (0, true);
    for (number, line) in (1..).zip(text.lines()) {
        if line.trim().is_empty() {
            continue;
        }
        let read = step_of(line, &mut row.start, is_first, before, host);
        is_first = false;
        match read {
            Ok((at, what)) => {
                before = at;
                row.steps.push(Step {
                    line: number,
                    at,
                    what,
                });
            }
            Err(Bad(message, nearest)) => row.wrong.push(Wrong {
                line: number,
                message,
                nearest,
            }),
        }
    }
    row
}

/// 2026-01-01 at 00:00 in UTC, when a play begins of which nothing else is said.
fn first_moment() -> Time {
    Time::parse("2026-01-01T00:00:00Z").unwrap_or(Time::FIRST)
}

fn moment(start: Time, at: i64) -> Option<Time> {
    start.micros().checked_add(at).and_then(Time::at)
}

/// Reads one line. The first may say in `start` when the play begins.
fn step_of(
    line: &str,
    start: &mut Option<Time>,
    is_first: bool,
    before: i64,
    host: &Host,
) -> Result<(i64, What), Bad> {
    let of = match Value::from_json(line, Limits::default()) {
        Ok(Value::Record(of)) => of,
        Ok(_) => return Err("a line is an object of JSON".into()),
        Err(failure) => return Err(failure.message.clone().into()),
    };
    for (name, _) in of.iter() {
        match FIELDS.iter().find(|(known, _)| *known == name.as_str()) {
            None => {
                let near = Nearest::new().to(name.as_str(), FIELDS.map(|(known, _)| known));
                return Err(Bad(format!("a line has no field `{name}`"), near));
            }
            Some((name, Some(beside))) if of.get_str(beside).is_none() => {
                return Err(format!("`{name}` stands beside `{beside}`").into());
            }
            Some(_) => {}
        }
    }
    let Some(at) = of.get_str("at") else {
        return Err("a line says in `at` when it counts".into());
    };
    let at = micros_of("at", at)?;
    if at < before {
        let before = as_written(&Value::Duration(Duration(before)));
        return Err(
            format!("a line before this one counts at {before}, and this one earlier").into(),
        );
    }
    if let Some(said) = of.get_str("start") {
        if !is_first {
            return Err("`start` stands in the first line".into());
        }
        let moment = match said {
            Value::Text(text) => Time::parse(text.as_str()).ok(),
            _ => None,
        };
        let Some(moment) = moment else {
            return Err("`start` is a time with its zone, as \"2026-03-01T08:00:00+01:00\"".into());
        };
        *start = Some(moment);
    }
    // The language holds no moment after that, and no clock of a play goes past it.
    if moment(start.unwrap_or(first_moment()), at).is_none() {
        return Err("`at` is past the end of the year 9999".into());
    }
    let whats = [
        of.get_str("event"),
        of.get_str("facts"),
        of.get_str("action"),
    ];
    if whats.iter().flatten().count() > 1 {
        return Err("a line has one of `event`, `facts` and `action`".into());
    }
    let what = match whats {
        [Some(event), ..] => event_of(event, &of, host)?,
        [_, Some(Value::Record(facts)), _] => {
            let facts = facts.iter();
            let stated = facts.map(|(name, value)| stated(name.as_str(), value.clone(), host));
            What::Facts(stated.collect::<Result<_, _>>()?)
        }
        [_, Some(_), _] => return Err("`facts` is an object: each fact, and its value".into()),
        [.., Some(action)] => action_of(action, &of, host)?,
        _ => What::Nothing,
    };
    Ok((at, what))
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

fn as_written(value: &Value) -> String {
    let mut out = String::new();
    tools::ops::write(value, &mut out);
    out
}

fn event_of(name: &Value, of: &Record, host: &Host) -> Result<What, Bad> {
    let Value::Text(name) = name else {
        return Err("`event` is the name of an event".into());
    };
    let name = name.as_str();
    if matches!(name, "clock.at" | "clock.tick") {
        return Err(
            format!("`{name}` comes by the clock of the play, as the rules ask for it").into(),
        );
    }
    let Some(event) = host.event_named(name) else {
        let near = Nearest::new().to(name, tools::mounted(host, Entry::Event));
        let place = host.place().name();
        return Err(Bad(
            format!("the place `{place}` has no event `{name}`"),
            near,
        ));
    };
    let fields = match of.get_str("fields") {
        None => Record::default(),
        Some(Value::Record(fields)) => event.with_times(fields.clone()),
        Some(_) => return Err("`fields` is an object".into()),
    };
    let (schema, asks) = tools::heard(event);
    fits(schema, &Value::Record(fields.clone()), Taker::Named(name))?;
    let asked = of.get_str("asked").cloned();
    if let Some(asked) = &asked {
        match asks {
            None => return Err(format!("no rule asks `{name}` for anything").into()),
            Some(schema) => fits(schema, asked, Taker::Named("asked"))?,
        }
    }
    Ok(What::Event {
        name: name.to_owned(),
        fields,
        asked,
    })
}

fn fits(schema: &cotl_core::Schema, value: &Value, taker: Taker<'_>) -> Result<(), Bad> {
    match schema.refuses(value, taker) {
        Some(misfit) => Err(misfit.message.into()),
        None => Ok(()),
    }
}

/// What is said of a fact: its name alone, or a use as a file writes one, `env("HOME")`.
fn stated(said: &str, value: Value, host: &Host) -> Result<Stated, Bad> {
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
        let near = Nearest::new().to(name, tools::mounted(host, Entry::Fact));
        let place = host.place().name();
        return Err(Bad(
            format!("the place `{place}` has no fact `{name}`"),
            near,
        ));
    };
    if name == "clock.now" {
        return Err(
            "`clock.now` is the time of the play, which begins at the `start` of the first line"
                .into(),
        );
    }
    // The type of a stream is that of its elements.
    let value = if tools::is_stream(host, name) {
        let Value::List(elements) = value else {
            return Err(format!("`{name}` is a stream, and what it gives is a list").into());
        };
        let elements = elements.iter().map(|element| {
            let element = schema.with_times(element.clone());
            fits(schema, &element, Taker::Fact(name)).map(|()| element)
        });
        Value::list(elements.collect::<Result<_, _>>()?)
    } else {
        let value = schema.with_times(value);
        fits(schema, &value, Taker::Fact(name))?;
        value
    };
    Ok(Stated {
        name: name.to_owned(),
        args,
        value,
    })
}

fn action_of(name: &Value, of: &Record, host: &Host) -> Result<What, Bad> {
    let Value::Text(name) = name else {
        return Err("`action` is the name of an action".into());
    };
    let name = name.as_str();
    let Some(schema) = host.gives(name) else {
        let near = Nearest::new().to(name, tools::mounted(host, Entry::Action));
        let place = host.place().name();
        return Err(Bad(
            format!("the place `{place}` has no action `{name}`"),
            near,
        ));
    };
    let takes = match of.get_str("takes") {
        Some(takes) => micros_of("takes", takes)?,
        None => 0,
    };
    let how = match (of.get_str("gives"), of.get_str("fails")) {
        (Some(_), Some(_)) => return Err("a call has one of `gives` and `fails`".into()),
        (Some(gives), None) => {
            let gives = schema.with_times(gives.clone());
            fits(schema, &gives, Taker::Named("gives"))?;
            Ok(gives)
        }
        (None, Some(fails)) => Err(failure_of(fails)?),
        (None, None) => Ok(Value::None),
    };
    Ok(What::Action(name.to_owned(), Outcome { takes, how }))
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

/// The facts as the row says them, with the time of the play.
struct World<'a> {
    host: &'a Host,
    stated: Vec<Stated>,
    now: Time,
    /// Whether the time was read since this was last put back.
    read_the_time: bool,
}

impl World<'_> {
    /// What is said of a use: of its arguments before what is said of any.
    fn of(&self, name: &str, args: &[Value]) -> Option<&Value> {
        let of = self.stated.iter().filter(|stated| stated.is_of(name, args));
        let first = of.max_by_key(|stated| stated.args.is_some());
        first.map(|stated| &stated.value)
    }

    fn states(&mut self, stated: Stated) {
        self.stated.retain(|of| {
            let same = match (&of.args, &stated.args) {
                (None, None) => true,
                (Some(some), Some(others)) => same(some, others),
                _ => false,
            };
            !(same && of.name == stated.name)
        });
        self.stated.push(stated);
    }
}

impl Facts for World<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if name == "clock.now" {
            self.read_the_time = true;
            return Ok(Value::Time(self.now));
        }
        Ok(match self.of(name, args) {
            Some(value) => value.clone(),
            None => self
                .host
                .fact_type(name)
                .map_or(Value::None, cotl_core::Schema::empty),
        })
    }
}

/// A file of rules: as the command line names it, and as it is known to the files that use
/// it.
struct File<'a> {
    written: &'a str,
    known: String,
    text: &'a str,
}

/// A call that goes on.
struct Calling {
    number: u64,
    run: u64,
    action: String,
    at: Origin,
    ends: i64,
    how: Fallible<Value>,
}

/// The play of a row.
struct Play<'a> {
    host: &'a Host,
    files: &'a [File<'a>],
    steps: &'a [Step],
    rules: Rules,
    world: World<'a>,
    start: Time,
    /// The microseconds that are over since the beginning.
    now: i64,
    /// What is said of the calls of each action.
    outcomes: Vec<(String, Outcome)>,
    calls: Vec<Calling>,
    /// The runs that go on, each with its rule.
    runs: Vec<(u64, usize)>,
    streams: Vec<(u64, VecDeque<Value>)>,
    /// The kept values that were told, by the file.
    kept: Vec<(Arc<str>, Record)>,
    /// When the waits that read the time look again.
    looks: Option<i64>,
    json: bool,
    out: &'a mut Printed,
    /// How many runs began, how many calls were made, and how many runs and conditions
    /// failed.
    began: u64,
    called: u64,
    failed: u64,
}

/// A value that is too long to be written ends the play.
type Written<T = ()> = Result<T, String>;

fn written(value: &Value) -> Written<String> {
    let mut out = String::new();
    if !tools::ops::write_most(value, &mut out, cotl_run::WRITTEN) {
        return Err(too_long());
    }
    Ok(out)
}

fn text(text: &str) -> String {
    as_json(&Value::text(text))
}

fn json(value: &Value) -> Written<String> {
    json_most(value).ok_or_else(too_long)
}

/// Seconds, as JSON has a duration.
fn seconds(micros: i64) -> String {
    as_json(&Value::Duration(Duration(micros)))
}

/// `NAME = VALUE` for each, with commas between them.
fn pairs<'v>(of: impl Iterator<Item = (&'v str, &'v Value)>) -> Written<String> {
    let each = of.map(|(name, value)| Ok(format!("{name} = {}", written(value)?)));
    Ok(each.collect::<Written<Vec<_>>>()?.join(", "))
}

/// An object of JSON with a field for each.
fn object<'v>(of: impl Iterator<Item = (&'v str, &'v Value)>) -> Written<String> {
    let each = of.map(|(name, value)| Ok(format!("{}: {}", text(name), json(value)?)));
    Ok(format!(
        "{{{}}}",
        each.collect::<Written<Vec<_>>>()?.join(", ")
    ))
}

impl Play<'_> {
    /// Plays the row to its end.
    fn plays(&mut self) -> Written {
        self.works()?;
        for step in self.steps {
            self.goes_to(step.at)?;
            self.counts(step)?;
            self.works()?;
        }
        self.closes()
    }

    fn time(&self) -> Now {
        Now {
            passed: Duration(self.now),
            // Every moment up to the last line is one that the language holds.
            wall: moment(self.start, self.now).unwrap_or(Time::LAST),
        }
    }

    /// Lets the time go on to a moment, and does all that is due up to it, in its order.
    fn goes_to(&mut self, until: i64) -> Written {
        loop {
            let call = self.calls.iter().map(|call| (call.ends, call.number)).min();
            let wakes = self.rules.wake_at().map(|at| at.0);
            let due = [call.map(|(ends, _)| ends), wakes, self.looks];
            let next = due.into_iter().flatten().min();
            let Some(at) = next.filter(|at| *at <= until) else {
                break;
            };
            self.is_at(at.max(self.now));
            let ends = call.filter(|(ends, _)| *ends <= self.now);
            if let Some((_, number)) = ends {
                let at = self.calls.iter().position(|call| call.number == number);
                if let Some(call) = at.map(|at| self.calls.remove(at)) {
                    self.rules.call_ended(call.number, call.how, self.time());
                }
            } else if self.looks.is_some_and(|looks| looks <= self.now) {
                self.looks = None;
                self.rules.facts_changed(self.time());
            } else {
                self.rules.time_passed(self.time());
            }
            self.works()?;
        }
        self.is_at(until);
        Ok(())
    }

    fn is_at(&mut self, at: i64) {
        self.now = at;
        self.world.now = self.time().wall;
    }

    /// Does what a line says.
    fn counts(&mut self, step: &Step) -> Written {
        match &step.what {
            What::Nothing => {}
            What::Action(name, outcome) => {
                self.outcomes.retain(|(of, _)| of != name);
                self.outcomes.push((name.clone(), outcome.clone()));
            }
            What::Facts(facts) => {
                let said: Vec<(String, &Value)> = facts
                    .iter()
                    .map(|stated| (use_of(stated), &stated.value))
                    .collect();
                let said = said.iter().map(|(name, value)| (name.as_str(), *value));
                if self.json {
                    self.object("facts", &[("facts", object(said)?)]);
                } else {
                    self.line(&pairs(said)?);
                }
                for stated in facts {
                    self.world.states(stated.clone());
                }
                self.rules.facts_changed(self.time());
            }
            What::Event {
                name,
                fields,
                asked,
            } => {
                let all = Value::Record(fields.clone());
                if self.json {
                    let mut said = vec![("event", text(name))];
                    if let Some(asked) = asked {
                        said.push(("asked", json(asked)?));
                    }
                    said.push(("fields", json(&all)?));
                    said.push(("events_line", step.line.to_string()));
                    self.object("event", &said);
                } else {
                    let mut line = name.clone();
                    if let Some(asked) = asked {
                        let _ = write!(line, " {}", written(asked)?);
                    }
                    if !fields.is_empty() {
                        let _ = write!(line, " {}", written(&all)?);
                    }
                    self.line(&line);
                }
                let takes_answers = self
                    .host
                    .event_named(name)
                    .is_some_and(cotl_core::Event::takes_answers);
                let rules = asked_by(&self.rules, name, asked.as_ref()).0;
                let came = Occurrence::new(name.clone(), fields.clone())
                    .id(Value::Int(i64::from(step.line)))
                    .awaited(takes_answers)
                    .for_rules(rules);
                // The place has the event, since the line was held to it.
                let _ = self.rules.event(came, self.time());
            }
        }
        Ok(())
    }

    /// Does what the rules say until they say nothing more.
    fn works(&mut self) -> Written {
        while let Some(output) = self.rules.next_output(&mut self.world) {
            self.does(output)?;
        }
        let waits = |(run, _): &(u64, usize)| {
            let awaited = self.rules.awaited(*run);
            awaited.iter().any(|of| matches!(of, Awaited::Until(_)))
        };
        if std::mem::take(&mut self.world.read_the_time) && self.runs.iter().any(waits) {
            self.looks.get_or_insert(self.now + LOOK);
        }
        Ok(())
    }

    fn does(&mut self, output: Output) -> Written {
        match output {
            Output::Began {
                run, rule, event, ..
            } => {
                self.began += 1;
                self.runs.push((run, rule));
                // One that waited for its turn says which it was.
                let step = self.step_of(&event);
                let earlier = step.filter(|step| step.at < self.now).map(|step| step.at);
                if self.json {
                    let mut said = vec![("run", run.to_string())];
                    said.extend(step.map(|step| ("events_line", step.line.to_string())));
                    self.of_rule("begins", rule, said);
                } else {
                    let of = earlier.map_or(String::new(), |at| {
                        let at = as_written(&Value::Duration(Duration(at)));
                        format!(", for the event of {at}")
                    });
                    self.at_rule(rule, &format!("run {run} begins{of}"));
                }
            }
            Output::NotSetOff {
                rule, event, why, ..
            } => self.not_set_off(rule, &event, why)?,
            Output::ConditionFailed {
                rule,
                event,
                failure,
                ..
            } => {
                self.failed += 1;
                if self.json {
                    let mut said = vec![("why", text("failed"))];
                    said.push(("", failure_fields(&failure)));
                    said.extend(self.line_of(&event));
                    self.of_rule("not_set_off", rule, said);
                } else {
                    self.at_rule(
                        rule,
                        &format!("not set off: its condition failed: {failure}"),
                    );
                }
            }
            Output::Call {
                number,
                run,
                action,
                args,
                at,
                deferred,
                ..
            } => self.calls(number, run, action, &args, at, deferred)?,
            Output::GiveUp { number, .. } => {
                if let Some(at) = self.calls.iter().position(|call| call.number == number) {
                    let call = self.calls.remove(at);
                    if self.json {
                        let mut said = vec![("run", call.run.to_string())];
                        said.push(("do", text(&call.action)));
                        said.extend(self.place(&call.at));
                        self.object("given_up", &said);
                    } else {
                        let (file, line) = (self.told(&call.at.file), call.at.line);
                        self.line(&format!(
                            "{file}:{line}: run {} waits no longer for {}",
                            call.run, call.action
                        ));
                    }
                }
            }
            Output::Open {
                stream, fact, args, ..
            } => {
                let elements = match self.world.of(&fact, &args) {
                    Some(Value::List(list)) => list.iter().cloned().collect(),
                    _ => VecDeque::new(),
                };
                self.streams.push((stream, elements));
            }
            Output::Next { number, stream, .. } => {
                let mut streams = self.streams.iter_mut();
                let of = streams.find(|(of, _)| *of == stream);
                let element = of.and_then(|(_, elements)| elements.pop_front());
                self.rules.next_element(number, Ok(element), self.time());
            }
            Output::Close { stream, .. } => self.streams.retain(|(of, _)| *of != stream),
            Output::Keep { file, state, .. } => self.keeps(&file, state.values())?,
            Output::Answer { event, answer, .. } => {
                let name = self.step_of(&event).map(|step| &step.what);
                let name = match name {
                    Some(What::Event { name, .. }) => name.clone(),
                    _ => String::new(),
                };
                let answer = answer.map(Value::Record);
                if self.json {
                    let gave = answer.as_ref().map_or(Ok("null".to_owned()), json)?;
                    let mut said = vec![("event", text(&name)), ("answer", gave)];
                    said.extend(self.line_of(&event));
                    self.object("answer", &said);
                } else {
                    let how = match &answer {
                        Some(answer) => format!("is answered with {}", written(answer)?),
                        None => "is answered by no rule".to_owned(),
                    };
                    self.line(&format!("{name} {how}"));
                }
            }
            Output::Ended { run, rule, how, .. } => self.ended(run, rule, &how),
            // Nothing outlasts this host, and none was before it.
            _ => {}
        }
        Ok(())
    }

    /// A use of an action: told, and answered at once where it takes no time.
    fn calls(
        &mut self,
        number: u64,
        run: u64,
        action: String,
        args: &Record,
        at: Origin,
        deferred: bool,
    ) -> Written {
        self.called += 1;
        if self.json {
            let mut said = vec![("run", run.to_string()), ("do", text(&action))];
            said.push(("with", json(&Value::Record(args.clone()))?));
            said.extend(self.place(&at));
            if deferred {
                said.push(("deferred", "true".to_owned()));
            }
            self.object("call", &said);
        } else {
            let call = self.host.written_most(&action, args, cotl_run::WRITTEN);
            let call = call.ok_or_else(too_long)?;
            self.line(&format!("{}:{}: {call}", self.told(&at.file), at.line));
        }
        // An action that never gives fails here as a host has it.
        let never = tools::never_gives(self.host, &action, args);
        let said = self.outcomes.iter().find(|(of, _)| *of == action);
        let Outcome { takes, how } = match (never, said) {
            (Some(failure), _) => Outcome {
                takes: 0,
                how: Err(failure),
            },
            (None, Some((_, outcome))) => outcome.clone(),
            (None, None) => Outcome {
                takes: 0,
                how: Ok(Value::None),
            },
        };
        if takes == 0 {
            self.rules.call_ended(number, how, self.time());
        } else {
            self.calls.push(Calling {
                number,
                run,
                action,
                at,
                ends: self.now.saturating_add(takes),
                how,
            });
        }
        Ok(())
    }

    /// Why an event did not set off a rule.
    fn not_set_off(&mut self, rule: usize, event: &Value, why: WhyNot) -> Written {
        let going: Vec<String> = self
            .runs
            .iter()
            .filter(|(_, of)| *of == rule)
            .map(|(run, _)| run.to_string())
            .collect();
        let runs = match &*going {
            [one] => format!("run {one}"),
            all => format!("the runs {}", all.join(", ")),
        };
        let go_on = if going.len() == 1 { "goes on" } else { "go on" };
        let mut said = Vec::new();
        let (word, line) = match why {
            WhyNot::Condition { read, more, .. } => {
                let when = self.condition(rule);
                let reads = read.iter().map(|(name, value)| (name.as_str(), value));
                if self.json {
                    said.push(("when", text(&when)));
                    said.push(("read", object(reads)?));
                    if more > 0 {
                        said.push(("more", more.to_string()));
                    }
                    ("condition", String::new())
                } else {
                    let mut line = format!("not set off: when {when}");
                    if !read.is_empty() {
                        let _ = write!(line, ", with {}", pairs(reads)?);
                    }
                    if more > 0 {
                        let _ = write!(line, ", and {more} more");
                    }
                    ("condition", line)
                }
            }
            WhyNot::GoesOn => ("goes_on", format!("not set off: {runs} {go_on}")),
            WhyNot::Parallel(most) => (
                "parallel",
                format!("not set off: {runs} {go_on}, and `mode parallel {most}` lets no more"),
            ),
            WhyNot::Waits => ("waits", format!("the event waits for the end of {runs}")),
            WhyNot::Full(most) => ("full", {
                let wait = if most == 1 {
                    "event waits"
                } else {
                    "events wait"
                };
                format!("not set off: {most} {wait}, and `mode queue {most}` lets no more")
            }),
            WhyNot::Overtaken => {
                let at = self.step_of(event).map_or(0, |step| step.at);
                let at = as_written(&Value::Duration(Duration(at)));
                (
                    "overtaken",
                    format!("not set off by the event of {at}: a later one took its place"),
                )
            }
            _ => ("other", "not set off".to_owned()),
        };
        if self.json {
            said.insert(0, ("why", text(word)));
            if !matches!(word, "condition" | "overtaken") {
                said.push(("runs", format!("[{}]", going.join(", "))));
            }
            said.extend(self.line_of(event));
            self.of_rule("not_set_off", rule, said);
        } else {
            self.at_rule(rule, &line);
        }
        Ok(())
    }

    /// The condition of a rule, as its file writes it.
    fn condition(&self, rule: usize) -> String {
        let rules = self.rules.rules();
        let of = &rules[rule].file;
        let number = rules[..rule].iter().filter(|rule| rule.file == *of).count();
        let source = self.files.iter().find(|file| *file.known == **of);
        let loaded = self.rules.loaded(of);
        let said = loaded
            .zip(source)
            .and_then(|(loaded, source)| tools::condition_text(loaded, number, source.text));
        said.unwrap_or_default()
    }

    /// The kept values of a file that are another than they were.
    fn keeps(&mut self, file: &Arc<str>, values: &Record) -> Written {
        let before = self.kept.iter().position(|(of, _)| of == file);
        let before = before.map(|at| self.kept.swap_remove(at).1);
        let is_new = |name: &str, value: &Value| {
            let before = before.as_ref().and_then(|before| before.get_str(name));
            !before.is_some_and(|before| before.equals(value))
        };
        for (name, value) in values.iter() {
            let name = name.as_str();
            if !is_new(name, value) {
                continue;
            }
            let of = self.told(file);
            if self.json {
                let said = [
                    ("file", text(&of)),
                    ("name", text(name)),
                    ("value", json(value)?),
                ];
                self.object("keeps", &said);
            } else {
                self.line(&format!("{of}: keeps {name} = {}", written(value)?));
            }
        }
        self.kept.push((file.clone(), values.clone()));
        Ok(())
    }

    fn ended(&mut self, run: u64, rule: usize, how: &Ended) {
        self.runs.retain(|(of, _)| *of != run);
        let failure = match how {
            Ended::Failed(failure) => Some(failure),
            _ => None,
        };
        self.failed += u64::from(failure.is_some());
        let word = match how {
            Ended::Failed(_) => "failed",
            Ended::Stopped => "stopped",
            _ => "done",
        };
        if self.json {
            let mut said = vec![("run", run.to_string()), ("ended", text(word))];
            if let Some(failure) = failure {
                said.push(("", failure_fields(failure)));
                if let Some(at) = &failure.at {
                    let [file, line] = self.place(at);
                    said.push((
                        "failed_at",
                        format!("{{\"file\": {}, \"line\": {}}}", file.1, line.1),
                    ));
                }
            }
            self.of_rule("ended", rule, said);
        } else {
            let how = failure.map_or(word.to_owned(), |failure| {
                let at = failure.at.as_ref().map_or(String::new(), |at| {
                    format!(" at {}:{}", self.told(&at.file), at.line)
                });
                format!("{word}{at}: {failure}")
            });
            self.at_rule(rule, &format!("run {run} has ended: {how}"));
        }
    }

    /// The runs that go on at the end, and the numbers.
    fn closes(&mut self) -> Written {
        for (run, rule) in std::mem::take(&mut self.runs) {
            let awaited = self.rules.awaited(run);
            let mut said = Vec::new();
            for of in &awaited {
                let time = |at: i64| {
                    if self.json {
                        seconds(at)
                    } else {
                        as_written(&Value::Duration(Duration(at)))
                    }
                };
                let one = match of {
                    Awaited::Time(at) if self.json => {
                        format!("{{\"for\": \"time\", \"until\": {}}}", time(at.0))
                    }
                    Awaited::Time(at) => format!("until {}", time(at.0)),
                    Awaited::Until(at) if self.json => {
                        format!("{{\"for\": \"value\", \"until\": {}}}", time(at.0))
                    }
                    Awaited::Until(at) => {
                        format!("for its value, until {} at the latest", time(at.0))
                    }
                    Awaited::Call(number) => {
                        let mut calls = self.calls.iter();
                        let Some(call) = calls.find(|call| call.number == *number) else {
                            continue;
                        };
                        let (until, action) = (time(call.ends), &call.action);
                        if self.json {
                            let action = text(action);
                            format!("{{\"for\": \"call\", \"do\": {action}, \"until\": {until}}}")
                        } else {
                            format!("for {action}, until {until}")
                        }
                    }
                    // An element is there at once.
                    _ => continue,
                };
                said.push(one);
            }
            if self.json {
                let waits = format!("[{}]", said.join(", "));
                let said = vec![("run", run.to_string()), ("waits", waits)];
                self.of_rule("goes_on", rule, said);
            } else {
                let waits = said.join(", and ");
                self.at_rule(rule, &format!("run {run} goes on, and waits {waits}"));
            }
        }
        if self.json {
            let said = [
                ("runs", self.began.to_string()),
                ("calls", self.called.to_string()),
                ("failed", self.failed.to_string()),
            ];
            self.object("summary", &said);
        }
        Ok(())
    }

    /// The line that an event of the row came from, by what the rules call the event: none
    /// for one of the clock.
    fn step_of(&self, event: &Value) -> Option<&Step> {
        let Value::Int(line) = event else {
            return None;
        };
        let line = u32::try_from(*line).ok()?;
        let at = self.steps.binary_search_by_key(&line, |step| step.line);
        self.steps.get(at.ok()?)
    }

    fn line_of(&self, event: &Value) -> Option<(&'static str, String)> {
        let step = self.step_of(event)?;
        Some(("events_line", step.line.to_string()))
    }

    /// A file as the command line names it, and one that it uses by its whole path.
    fn told(&self, known: &str) -> String {
        let of = self.files.iter().find(|file| file.known == known);
        of.map_or(known, |file| file.written).to_owned()
    }

    fn place(&self, at: &Origin) -> [(&'static str, String); 2] {
        [
            ("file", text(&self.told(&at.file))),
            ("line", at.line.to_string()),
        ]
    }

    /// Prints a line with its time.
    fn line(&mut self, said: &str) {
        let at = as_written(&Value::Duration(Duration(self.now)));
        self.out.line(&format!("{at}: {said}"));
    }

    /// Prints a line about a rule.
    fn at_rule(&mut self, rule: usize, said: &str) {
        let of = &self.rules.rules()[rule];
        let (file, line) = (self.told(&of.file), of.head.line);
        self.line(&format!("{file}:{line}: {said}"));
    }

    /// Prints a line of JSON: fields, each with its value written as JSON. One without a name
    /// is several, written out.
    fn object(&mut self, kind: &str, fields: &[(&str, String)]) {
        let mut line = format!("{{\"kind\": \"{kind}\", \"at\": {}", seconds(self.now));
        for (name, value) in fields {
            if name.is_empty() {
                let _ = write!(line, ", {value}");
            } else {
                let _ = write!(line, ", \"{name}\": {value}");
            }
        }
        line.push('}');
        self.out.line(&line);
    }

    /// Prints a line of JSON about a rule.
    fn of_rule(&mut self, kind: &str, rule: usize, more: Vec<(&'static str, String)>) {
        let of = &self.rules.rules()[rule];
        let mut fields = vec![
            ("file", text(&self.told(&of.file))),
            ("line", of.head.line.to_string()),
        ];
        fields.extend(more);
        self.object(kind, &fields);
    }
}

/// A fact as a file writes its use.
fn use_of(stated: &Stated) -> String {
    let mut said = stated.name.clone();
    if let Some(args) = &stated.args {
        let args: Vec<String> = args.iter().map(as_written).collect();
        let _ = write!(said, "({})", args.join(", "));
    }
    said
}

/// The rules that an event with this is for: those that ask it for the same, and those that
/// ask it for nothing. Beside them, whether a rule names the event at all.
fn asked_by(rules: &Rules, event: &str, asked: Option<&Value>) -> (Vec<usize>, bool) {
    let mut is_named = false;
    let mut of = Vec::new();
    for (at, rule) in rules.rules().iter().enumerate() {
        for watched in rule.head.events.iter().filter(|of| of.event == event) {
            is_named = true;
            let fits = match (&watched.asked, asked) {
                (None, _) => true,
                (Some(one), Some(other)) => one.equals(other),
                (Some(_), None) => false,
            };
            if fits && of.last() != Some(&at) {
                of.push(at);
            }
        }
    }
    (of, is_named)
}

/// `cotl try --events EVENTS FILE …`: plays the row of events to the rules of the files.
pub(crate) fn played(
    reading: &Reading<'_>,
    words: &Words<'_>,
    events: &str,
    files: &[&str],
    assumed: &Record,
) -> Result<ExitCode, Failed> {
    if files.is_empty() {
        return Err(words.wrong("--events is played to the rules of a FILE"));
    }
    let json = reading.json.get();
    let sources = sources_of(files)?;
    let row = text_of(events)?;
    let of_told = reading.host_for(&sources)?;
    let told = reading.told();
    let mut out = Printed::new("try");
    let host = match host_of(files, &sources, &told, of_told)? {
        Ok(host) => host.worked_out(),
        Err((file, finding)) => {
            return Ok(wrong_files(&mut out, json, &[(file, vec![*finding])]));
        }
    };
    let row = row_of(&row, &host);
    let mut outcomes = Vec::new();
    let mut world = World {
        host: &host,
        stated: Vec::new(),
        now: row.start.unwrap_or(first_moment()),
        read_the_time: false,
    };
    for (name, value) in assumed.iter() {
        let name = name.as_str();
        let wrong = |Bad(why, near): Bad| {
            words.wrong(format!("--assume {name}: {why}{}", nearest_line(&near)))
        };
        if let Some(schema) = host.gives(name) {
            fits(schema, value, Taker::Named(name)).map_err(wrong)?;
            let how = Ok(value.clone());
            outcomes.push((name.to_owned(), Outcome { takes: 0, how }));
        }
        if host.gives(name).is_none() || host.fact_type(name).is_some() {
            world.states(stated(name, value.clone(), &host).map_err(wrong)?);
        }
    }
    let files: Vec<File<'_>> = files
        .iter()
        .zip(&sources)
        .map(|(file, text)| File {
            written: file,
            known: Disk::known_as(Path::new(file)),
            text,
        })
        .collect();
    let read: Vec<Source<'_>> = files
        .iter()
        .map(|file| Source {
            name: &file.known,
            text: file.text,
        })
        .collect();
    let mut disk = Disk;
    let mut nothing_kept = |_: &str| Ok(None);
    let setup = Setup::new(host.clone(), Ahead(0), &mut disk, &mut nothing_kept).says_why_not(true);
    let start = world.now;
    let begins = Now {
        passed: Duration(0),
        wall: start,
    };
    let rules = match Rules::new(&read, setup, begins) {
        Ok(rules) => rules,
        Err(NotRead::Files(wrong)) => {
            let of = |known: &str| files.iter().find(|file| file.known == known);
            let wrong: Vec<(&str, Vec<Finding>)> = wrong
                .into_iter()
                .filter_map(|(known, found)| Some((of(&known)?.written, found)))
                .collect();
            return Ok(wrong_files(&mut out, json, &wrong));
        }
        Err(NotRead::Clock {
            file,
            line,
            message,
            ..
        }) => {
            let of = files.iter().find(|of| of.known == file);
            let file = of.map_or(&*file, |of| of.written);
            let wrong = Wrong {
                line,
                message,
                nearest: Vec::new(),
            };
            return Ok(wrong_lines(&mut out, json, file, &[wrong]));
        }
        Err(NotRead::SameName(known)) => {
            let of = files.iter().find(|of| of.known == known);
            let file = of.map_or(&*known, |of| of.written);
            return Err(words.wrong(format!("{file} is given twice")));
        }
        Err(why) => return Err(Failed::Other(format!("cotl try: {why}"))),
    };
    let mut wrong = row.wrong;
    if wrong.is_empty() {
        wrong.extend(
            row.steps
                .iter()
                .filter_map(|step| for_no_rule(step, &rules)),
        );
    }
    if !wrong.is_empty() {
        return Ok(wrong_lines(&mut out, json, events, &wrong));
    }
    let mut play = Play {
        host: &host,
        files: &files,
        steps: &row.steps,
        rules,
        world,
        start,
        now: 0,
        outcomes,
        calls: Vec::new(),
        runs: Vec::new(),
        streams: Vec::new(),
        kept: Vec::new(),
        looks: None,
        json,
        out: &mut out,
        began: 0,
        called: 0,
        failed: 0,
    };
    play.plays()?;
    let failed = play.failed > 0;
    Ok(ExitCode::from(out.status(u8::from(failed))))
}

/// The one host at which every file is read. Where a file names its place otherwise than the
/// command line, that is a finding of the file.
fn host_of<'f>(
    files: &[&'f str],
    sources: &[String],
    told: &Told,
    of_told: Host,
) -> Result<Result<Host, (&'f str, Box<Finding>)>, Failed> {
    let mut first: Option<(&str, Told)> = None;
    for (file, source) in files.iter().zip(sources) {
        let both = match cotl_core::said(source) {
            None => told.clone(),
            Some(said) => match cotl_run::agreed(Path::new(file), &said, told) {
                Ok(both) => both,
                Err(finding) => return Ok(Err((file, finding))),
            },
        };
        match &first {
            None => first = Some((file, both)),
            Some((one, of)) if *of != both => {
                return Err(Failed::Other(format!(
                    "cotl try: {one} and {file} are read at different places, and the events are played at one: --place says it for a file whose first line does not"
                )));
            }
            Some(_) => {}
        }
    }
    let said = files.iter().zip(sources).next();
    let Some((file, source)) = said else {
        return Ok(Ok(of_told));
    };
    Ok(match host_said(file, source, told, &OfHost::default()) {
        Ok(own) => Ok(own.unwrap_or(of_told)),
        Err(finding) => Err((file, finding)),
    })
}

/// An event that comes without `asked`, where every rule that names it asks it for something:
/// none of them would hear it.
fn for_no_rule(step: &Step, rules: &Rules) -> Option<Wrong> {
    let What::Event {
        name, asked: None, ..
    } = &step.what
    else {
        return None;
    };
    let (of, is_named) = asked_by(rules, name, None);
    (is_named && of.is_empty()).then(|| Wrong {
        line: step.line,
        message: format!(
            "each rule on `{name}` asks it for something, and this line has no `asked`"
        ),
        nearest: Vec::new(),
    })
}

/// Prints what is wrong with the files. The status is that of a wrong use.
fn wrong_files(out: &mut Printed, json: bool, files: &[(&str, Vec<Finding>)]) -> ExitCode {
    let mut errors = 0;
    for (file, findings) in files {
        for finding in findings.iter().filter(|finding| finding.is_error()) {
            errors += 1;
            out.line(&if json {
                finding.to_json(file)
            } else {
                shown(file, finding)
            });
        }
    }
    ends(out, json, errors)
}

/// Prints what is wrong with the lines of the row.
fn wrong_lines(out: &mut Printed, json: bool, file: &str, wrong: &[Wrong]) -> ExitCode {
    for Wrong {
        line,
        message,
        nearest,
    } in wrong
    {
        out.line(&if json {
            let near = if nearest.is_empty() {
                String::new()
            } else {
                let near: Vec<String> = nearest.iter().map(|name| text(name)).collect();
                format!(", \"nearest\": [{}]", near.join(", "))
            };
            format!(
                "{{\"kind\": \"finding\", \"file\": {}, \"line\": {line}, \"level\": \"error\", \"message\": {}{near}}}",
                text(file),
                text(message)
            )
        } else {
            format!("{file}:{line}: error: {message}{}", nearest_line(nearest))
        });
    }
    ends(out, json, wrong.len())
}

fn ends(out: &mut Printed, json: bool, errors: usize) -> ExitCode {
    if json {
        out.line(&format!("{{\"kind\": \"summary\", \"errors\": {errors}}}"));
    }
    ExitCode::from(out.status(USE))
}

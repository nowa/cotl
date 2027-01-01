//! `cotl try --events`: a row of events that is played to the rules of files by a clock of
//! its own (RFC 0019, "Events played by their times").
//!
//! It is one more host of `cotl_rules`. It says the times itself, goes from one thing that is
//! due to the next, and gives each call what the row says of it. Nothing is done, and nothing
//! of the machine is read but the files.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use cotl_core::tools::{self, Assumed, nearest_line};
use cotl_core::{
    Duration, Fallible, Files, Finding, Host, Origin, Record, Taker, Time, UseError, Used, Value,
};
use cotl_rules::{
    Asker, Awaited, End, Ended, NotRead, Now, Occurrence, Output, RuleFacts, Rules, Setup, Source,
    State, WhyNot,
};
use cotl_run::{
    Disk, NotRead as Unread, READ, Told, Zones, folder_of_file, shown, use_of as said_use,
};

mod again;
mod row;

use again::{Again, Made};
use row::{
    Asked, Bad, Became, Outcome, Over, Row, Stated, Step, What, Wrong, as_written, first_moment,
    fits, moment, row_of, same, stated, stated_to_fail,
};

use crate::args::{Failed, Words};
use crate::texts::OfHost;
use crate::{
    Printed, Reading, USE, as_json, failure_fields, host_said, json_most, sources_of, too_long,
};

/// The microseconds after which a `wait until` that read the time looks again, as one of
/// `cotl serve` does. Of any other fact the play knows when it changes.
const LOOK: i64 = Duration::SECOND / 10;

/// The facts as the row says them, with the time of the play.
struct World<'a> {
    host: &'a Host,
    stated: Vec<Stated>,
    /// What `--assume` says of calls with certain arguments: the place of each among `assumed`.
    of_calls: Assumed,
    assumed: Vec<Fallible<Value>>,
    /// The values of a recording, by the text of each use, where the row is one.
    recorded: Option<BTreeMap<String, Fallible<Value>>>,
    /// The uses that a recording does not have, as they were read, each once.
    missed: BTreeSet<String>,
    /// Those of them that are not told yet, with the value that they have.
    untold: Vec<(String, Value)>,
    /// The whole name of the file of each rule, where the row is a recording.
    names: Vec<String>,
    /// The whole names that the files had when the recording was made, by those that they
    /// have now.
    then: BTreeMap<String, String>,
    now: Time,
    /// Whether the time was read since this was last put back.
    read_the_time: bool,
}

impl World<'_> {
    /// What is said of a use: by a line for that very use, then by an `--assume` for calls
    /// that it fits, and then of the name.
    fn of(&self, name: &str, args: &[Value]) -> Option<&Fallible<Value>> {
        let recorded = self.recorded.as_ref();
        let recorded_of = |of: &str| recorded.and_then(|recorded| recorded.get(of));
        let said = |with: bool| {
            let mut stated = self.stated.iter();
            stated.find(|of| of.args.is_some() == with && of.is_of(name, args))
        };
        recorded_of(&said_use(name, args))
            .or_else(|| said(true).map(|stated| &stated.value))
            .or_else(|| self.assumed_as(self.of_calls.of_fact(name, args)))
            .or_else(|| recorded_of(name))
            .or_else(|| said(false).map(|stated| &stated.value))
    }

    /// What `--assume` says of a call, by its place among what is assumed.
    fn assumed_as(&self, at: Option<&Fallible<Value>>) -> Option<&Fallible<Value>> {
        match at? {
            Ok(Value::Int(at)) => self.assumed.get(usize::try_from(*at).ok()?),
            _ => None,
        }
    }

    fn states(&mut self, stated: Stated) {
        if let Some(recorded) = &mut self.recorded {
            recorded.insert(stated.name, stated.value);
            return;
        }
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

impl RuleFacts for World<'_> {
    fn fact(&mut self, by: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        if name == "clock.now" {
            self.read_the_time = true;
            return Ok(Value::Time(self.now));
        }
        if let Some(value) = self.of(name, args) {
            return value.clone();
        }
        // The two are another for each file, so a recording says them with the files.
        if let Some(file) = self.names.get(by.rule) {
            match name {
                "script.path" => return Ok(Value::text(file)),
                "script.dir" => return Ok(Value::text(folder_of_file(file))),
                _ => {}
            }
        }
        let schema = self.host.fact_type(name);
        let empty = schema.map_or(Value::None, cotl_core::Schema::empty);
        if self.recorded.is_some() {
            let of = said_use(name, args);
            if self.missed.insert(of.clone()) {
                self.untold.push((of, empty.clone()));
            }
        }
        Ok(empty)
    }

    /// The folder of a file is known in each play, by where the file lies, or lay when the
    /// recording was made.
    fn fact_of_file(&mut self, by: Asker, file: &str, name: &str) -> Fallible<Value> {
        if name != "script.here" {
            return self.fact(by, name, &[]);
        }
        if let Some(value) = self.of(name, &[]) {
            return value.clone();
        }
        let file = self.then.get(file).map_or(file, String::as_str);
        Ok(Value::text(folder_of_file(file)))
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
    action: Arc<str>,
    args: Record,
    at: Origin,
    /// When it ends. `None` where only a line of the row ends it, or nothing does.
    ends: Option<i64>,
    how: Fallible<Value>,
    /// Whether a line of the row is to end it, by the name of its action.
    waits_for_a_line: bool,
    /// The call of the recording that it is, where the recording is played as it was.
    of: Option<usize>,
}

/// What comes next of a stream: an element, or its end.
type Next = Fallible<Option<Value>>;

/// A stream that a run goes through.
struct Streaming {
    number: u64,
    fact: String,
    args: Vec<Value>,
    /// What is there, and was not asked for yet.
    ready: VecDeque<Next>,
    /// What is still to come by the time, and when.
    later: VecDeque<(i64, Next)>,
    /// The number under which the next element is awaited.
    awaited: Option<u64>,
    /// Whether lines of the row speak of it, by the name of its fact.
    by_lines: bool,
    /// The stream of the recording that it is, where the recording is played as it was.
    of: Option<usize>,
}

/// The play of a row.
struct Play<'a> {
    host: &'a Host,
    /// The place, with no bound of a play where it has none of its own.
    place: &'a cotl_core::Place,
    files: &'a [File<'a>],
    row: &'a Row,
    /// The place of the first line of the row that does not count yet.
    next: usize,
    rules: Rules,
    world: World<'a>,
    zones: Rc<Zones>,
    /// What the clock of the wall shows, and from which moment of the play on.
    clock: (i64, Time),
    /// Whether the clock or the zone is another, and the rules were not told the time since.
    is_set: bool,
    /// The microseconds that are over since the beginning.
    now: i64,
    /// What is said of the calls of each action.
    outcomes: Vec<(String, Outcome)>,
    calls: Vec<Calling>,
    /// The runs that go on, each with its rule.
    runs: Vec<(u64, usize)>,
    streams: Vec<Streaming>,
    /// The calls and the streams of the row that were some of the play already.
    taken: (BTreeSet<usize>, BTreeSet<usize>),
    /// The kept values that were told, by the file.
    kept: Vec<(Arc<str>, Record)>,
    /// When the waits that read the time look again.
    looks: Option<i64>,
    /// Whether a line ended the host: it takes no more events.
    has_ended: bool,
    /// Where the row is a recording that is played as it was: how it goes.
    again: Option<Again>,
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

impl<'a> Play<'a> {
    /// Plays the row to its end, or for as long as somebody reads what is said.
    fn plays(&mut self) -> Written {
        self.works()?;
        let row = self.row;
        for (at, step) in row.steps.iter().enumerate() {
            if step.at > self.now {
                self.tells_of_the_clock()?;
            }
            match step.late {
                // What came due in that time is done with this line, and not before it.
                Some(late) => self.goes_to(step.at - late, false)?,
                None => self.goes_to(step.at, true)?,
            }
            if self.is_unread() {
                return Ok(());
            }
            self.is_at(step.at);
            self.next = at + 1;
            if let What::Over(_) = step.what {
                break;
            }
            self.counts(step)?;
            self.works()?;
            if step.late.is_some() {
                self.goes_to(step.at, true)?;
            }
        }
        self.tells_of_the_clock()?;
        self.closes()
    }

    /// Whether nobody reads what is said any more. A play does nothing else, so it goes on for
    /// nobody then: `| head -1` of a recording of a week ends with that line.
    fn is_unread(&self) -> bool {
        self.out.ended.is_some()
    }

    fn time(&self) -> Now {
        let (since, shows) = self.clock;
        Now {
            passed: Duration(self.now),
            // Every moment up to the last line is one that the language holds.
            wall: moment(shows, self.now - since).unwrap_or(Time::LAST),
        }
    }

    /// Tells the rules that the clock or the zone was set, where no line of the same moment
    /// told them the time.
    fn tells_of_the_clock(&mut self) -> Written {
        if std::mem::take(&mut self.is_set) {
            self.rules.time_passed(self.time());
            self.works()?;
        }
        Ok(())
    }

    /// Lets the time go on to a moment, and does all that is due up to it, in its order: also
    /// what is due at that moment, or only what is due before it.
    fn goes_to(&mut self, until: i64, with_it: bool) -> Written {
        loop {
            let calls = self.calls.iter();
            let call = calls.filter_map(|call| Some((call.ends?, call.number)));
            let call = call.min();
            let streams = self.streams.iter().enumerate();
            let next = streams.filter_map(|(at, stream)| Some((stream.later.front()?.0, at)));
            let next = next.min();
            let wakes = self.rules.wake_at().map(|at| at.0);
            let due = [
                call.map(|(ends, _)| ends),
                next.map(|(comes, _)| comes),
                wakes,
                self.looks,
            ];
            let first = due.into_iter().flatten().min();
            let Some(at) = first.filter(|at| *at < until || (with_it && *at == until)) else {
                break;
            };
            if self.is_unread() {
                return Ok(());
            }
            self.is_at(at);
            let now = self.now;
            let is_due = |at: &i64| *at <= now;
            if let Some((_, number)) = call.filter(|(ends, _)| is_due(ends)) {
                let at = self.calls.iter().position(|call| call.number == number);
                if let Some(call) = at.map(|at| self.calls.remove(at)) {
                    self.rules.call_ended(call.number, call.how, self.time());
                }
            } else if let Some((_, at)) = next.filter(|(comes, _)| is_due(comes)) {
                if let Some((_, next)) = self.streams[at].later.pop_front() {
                    self.comes(at, next);
                }
            } else if self.looks.is_some_and(|looks| is_due(&looks)) {
                self.looks = None;
                self.rules.facts_changed(self.time());
            } else {
                self.rules.time_passed(self.time());
            }
            self.is_set = false;
            self.works()?;
        }
        self.is_at(until);
        Ok(())
    }

    /// The time goes on to a moment, and never back.
    fn is_at(&mut self, at: i64) {
        self.now = self.now.max(at);
        self.world.now = self.time().wall;
    }

    /// The next of a stream came, by its place: the run that asked for it has it, and
    /// otherwise it is there for when it is asked for.
    fn comes(&mut self, at: usize, next: Next) {
        let stream = &mut self.streams[at];
        match stream.awaited.take() {
            Some(number) => self.rules.next_element(number, next, self.time()),
            None => stream.ready.push_back(next),
        }
    }

    /// A line that counts for nothing, since what it names is not there.
    fn passed_over(&mut self, step: &Step, why: &str) {
        if self.json {
            let said = [("events_line", step.line.to_string()), ("why", text(why))];
            self.object("passed_over", &said);
        } else {
            let line = step.line;
            self.line(&format!("line {line} is passed over: {why}"));
        }
    }

    /// Does what a line says.
    fn counts(&mut self, step: &Step) -> Written {
        match &step.what {
            What::Nothing | What::Numbered(_) | What::Over(_) => {
                self.is_set = false;
                self.rules.time_passed(self.time());
            }
            What::Action(name, outcome) => {
                self.outcomes.retain(|(of, _)| of != name);
                self.outcomes.push((name.clone(), outcome.clone()));
            }
            What::Facts { facts, told } => {
                self.says_facts(facts, *told)?;
                for stated in facts {
                    self.world.states(stated.clone());
                }
                if *told {
                    self.is_set = false;
                    self.rules.facts_changed(self.time());
                }
            }
            What::Event { .. } => self.happens(step)?,
            What::Cancel(line) => {
                let event = Value::Int(i64::from(*line));
                if !self.rules.awaits_answer(&event) {
                    self.passed_over(step, "the event waits for no answer any more");
                    return Ok(());
                }
                let name = self.name_of(&event);
                if self.json {
                    let mut said = vec![("event", text(&name))];
                    said.extend(self.line_of(&event));
                    self.object("cancel", &said);
                } else {
                    self.line(&format!("{name} needs no answer any more"));
                }
                self.is_set = false;
                self.rules.cancel(&event, self.time());
            }
            What::Ended(named) => {
                let mut calls = self.calls.iter();
                match calls.position(|call| named.is_of(&call.action, &call.args)) {
                    Some(at) => {
                        let call = self.calls.remove(at);
                        self.is_set = false;
                        let how = named.how.clone();
                        self.rules.call_ended(call.number, how, self.time());
                    }
                    None => {
                        let why = format!("no such call of `{}` goes on", named.action);
                        self.passed_over(step, &why);
                    }
                }
            }
            What::Comes { fact, next } => {
                let mut streams = self.streams.iter();
                match streams.position(|of| of.by_lines && of.fact == *fact) {
                    Some(at) => {
                        self.is_set = false;
                        if !matches!(next, Ok(Some(_))) {
                            // The next one of this name is meant from here on.
                            self.streams[at].by_lines = false;
                        }
                        self.comes(at, next.clone());
                    }
                    None => {
                        let why = format!("no stream of `{fact}` is open");
                        self.passed_over(step, &why);
                    }
                }
            }
            What::Clock(shows) => {
                self.clock = (self.now, *shows);
                self.is_at(self.now);
                self.is_set = true;
                if self.json {
                    self.object("clock", &[("clock", json(&Value::Time(*shows))?)]);
                } else {
                    let shows = as_written(&Value::Time(*shows));
                    self.line(&format!("the clock shows {shows}"));
                }
            }
            What::Zone { ahead, from } => {
                match from {
                    Some(from) => self.zones.is(*from, *ahead),
                    None => self.zones.is_from_here(self.time().wall, *ahead),
                }
                self.is_set = true;
                let from = from.map(Value::Time);
                if self.json {
                    let mut said = vec![("zone", ahead.to_string())];
                    if let Some(from) = &from {
                        said.push(("from", json(from)?));
                    }
                    self.object("zone", &said);
                } else {
                    let ahead = as_written(&Value::Duration(Duration(
                        i64::from(*ahead) * Duration::SECOND,
                    )));
                    let from = from.map_or(String::new(), |from| {
                        format!(" from {} on", as_written(&from))
                    });
                    self.line(&format!("the zone is {ahead} ahead of UTC{from}"));
                }
            }
            What::End(how) => {
                let (word, line) = match how {
                    End::AsTheyWait => (
                        "as_they_wait",
                        "no more events come, and each run goes on to its end or to a wait",
                    ),
                    End::AtOnce => (
                        "at_once",
                        "the host ends, and waits for no deferred step any longer",
                    ),
                    _ => (
                        "with_defer",
                        "the host ends, with the deferred steps of the runs",
                    ),
                };
                if self.json {
                    self.object("end", &[("end", text(word))]);
                } else {
                    self.line(line);
                }
                self.is_set = false;
                self.has_ended = true;
                self.rules.end(*how, self.time());
            }
        }
        Ok(())
    }

    /// Prints what a line says of facts.
    fn says_facts(&mut self, facts: &[Stated], told: bool) -> Written {
        let mut said = Vec::new();
        for stated in facts {
            let name = use_of(stated);
            said.push(match (&stated.value, self.json) {
                (Ok(value), true) => format!("{}: {}", text(&name), json(value)?),
                (Ok(value), false) => format!("{name} = {}", written(value)?),
                (Err(failure), true) => format!(
                    "{}: {{\"$fails\": {{{}}}}}",
                    text(&name),
                    failure_fields(failure)
                ),
                (Err(failure), false) => format!("{name} fails: {failure}"),
            });
        }
        let said = said.join(", ");
        if self.json {
            let mut said = vec![("facts", format!("{{{said}}}"))];
            if !told {
                said.push(("told", "false".to_owned()));
            }
            self.object("facts", &said);
        } else {
            self.line(&said);
        }
        Ok(())
    }

    /// An event comes.
    fn happens(&mut self, step: &Step) -> Written {
        let What::Event {
            name,
            fields,
            asked,
            awaited,
        } = &step.what
        else {
            return Ok(());
        };
        let all = Value::Record(fields.clone());
        let asked_for = match asked {
            Asked::Nothing => None,
            Asked::For(value) => Some(("asked", value.clone())),
            Asked::One(all) | Asked::Just(all) => Some(("asks", Value::list(all.clone()))),
        };
        if self.json {
            let mut said = vec![("event", text(name))];
            if let Some((field, asked)) = &asked_for {
                said.push((field, json(asked)?));
            }
            if matches!(asked, Asked::Just(_)) {
                said.push(("just", "true".to_owned()));
            }
            said.push(("fields", json(&all)?));
            said.push(("events_line", step.line.to_string()));
            self.object("event", &said);
        } else {
            let mut line = name.clone();
            if let Some((_, asked)) = &asked_for {
                let _ = write!(line, " {}", written(asked)?);
            }
            if !fields.is_empty() {
                let _ = write!(line, " {}", written(&all)?);
            }
            self.line(&line);
        }
        if self.has_ended {
            self.passed_over(step, "the host takes no more events");
            return Ok(());
        }
        let rules = asked_by(&self.rules, name, asked).0;
        let came = Occurrence::new(name.clone(), fields.clone())
            .id(Value::Int(i64::from(step.line)))
            .awaited(*awaited)
            .for_rules(rules);
        self.is_set = false;
        // The place has the event, since the line was held to it.
        let _ = self.rules.event(came, self.time());
        Ok(())
    }

    /// Does what the rules say until they say nothing more.
    fn works(&mut self) -> Written {
        while !self.is_unread()
            && let Some(output) = self.rules.next_output(&mut self.world)
        {
            self.does(output)?;
            self.tells_what_was_missed()?;
        }
        self.tells_what_was_missed()?;
        let waits = |(run, _): &(u64, usize)| {
            let awaited = self.rules.awaited(*run);
            awaited.iter().any(|of| matches!(of, Awaited::Until(_)))
        };
        if std::mem::take(&mut self.world.read_the_time) && self.runs.iter().any(waits) {
            self.looks.get_or_insert(self.now + LOOK);
        }
        Ok(())
    }

    /// Tells of each fact that a recording does not have, once.
    fn tells_what_was_missed(&mut self) -> Written {
        for (of, value) in std::mem::take(&mut self.world.untold) {
            if self.json {
                let said = [("fact", text(&of)), ("value", json(&value)?)];
                self.object("not_recorded", &said);
            } else {
                let value = written(&value)?;
                self.line(&format!(
                    "{of} is not in the recording, and is {value} here"
                ));
            }
        }
        Ok(())
    }

    fn does(&mut self, output: Output) -> Written {
        match output {
            Output::Began {
                run,
                rule,
                goes_on: true,
                ..
            } => {
                self.runs.push((run, rule));
                if self.json {
                    let said = vec![("run", run.to_string()), ("goes_on", "true".to_owned())];
                    self.of_rule("begins", rule, said);
                } else {
                    self.at_rule(rule, &format!("run {run} goes on from where it waited"));
                }
            }
            Output::LetGo {
                file, line, why, ..
            } => {
                let of = self.told(&file);
                if self.json {
                    let mut said = vec![("file", text(&of))];
                    said.extend(line.map(|line| ("line", line.to_string())));
                    said.push(("why", text(&why)));
                    self.object("let_go", &said);
                } else {
                    let line = line.map_or(String::new(), |line| format!(":{line}"));
                    self.line(&format!("{of}{line}: a run that waited is let go: {why}"));
                }
            }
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
            } => {
                let made = Made {
                    number,
                    run,
                    action,
                    args,
                    at,
                    deferred,
                };
                if self.again.is_some() {
                    self.calls_again(made)?;
                } else {
                    self.calls(made)?;
                }
            }
            Output::GiveUp { number, .. } => {
                if let Some(at) = self.calls.iter().position(|call| call.number == number) {
                    let call = self.calls.remove(at);
                    if let Some(of) = call.of {
                        self.is_given_up_again(of);
                    }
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
                let opened = if self.again.is_some() {
                    self.opens_again(stream, fact, args)?
                } else {
                    self.opens(stream, fact, args)
                };
                self.streams.push(opened);
            }
            Output::Next { number, stream, .. } if self.again.is_some() => {
                self.asks_again(number, stream)?;
            }
            Output::Next { number, stream, .. } => {
                let mut streams = self.streams.iter_mut();
                let of = streams.find(|of| of.number == stream);
                let next = of.and_then(|of| {
                    let next = of.ready.pop_front();
                    if next.is_none() {
                        of.awaited = Some(number);
                    }
                    next
                });
                if let Some(next) = next {
                    self.rules.next_element(number, next, self.time());
                }
            }
            Output::Close { stream, .. } => self.streams.retain(|of| of.number != stream),
            Output::Keep { file, state, .. } => self.keeps(&file, state.values())?,
            Output::Answer {
                event,
                answer,
                missed,
                ..
            } => {
                let name = self.name_of(&event);
                let answer = answer.map(Value::Record);
                let missed = [
                    ("busy", missed.busy),
                    ("failed", missed.failed),
                    ("late", missed.late),
                ];
                let missed = missed.into_iter().filter(|(_, count)| *count > 0);
                if self.json {
                    let gave = answer.as_ref().map_or(Ok("null".to_owned()), json)?;
                    let mut said = vec![("event", text(&name)), ("answer", gave)];
                    said.extend(missed.map(|(name, count)| (name, count.to_string())));
                    said.extend(self.line_of(&event));
                    self.object("answer", &said);
                } else {
                    let how = match &answer {
                        Some(answer) => format!("is answered with {}", written(answer)?),
                        None => "is answered by no rule".to_owned(),
                    };
                    let missed: Vec<String> = missed
                        .map(|(name, count)| format!("{count} {name}"))
                        .collect();
                    let without = match missed.as_slice() {
                        [] => String::new(),
                        missed => format!(" ({})", missed.join(", ")),
                    };
                    self.line(&format!("{name} {how}{without}"));
                }
            }
            Output::Ended { run, rule, how, .. } => self.ended(run, rule, &how),
            // Nothing outlasts this host, and none was before it.
            _ => {}
        }
        Ok(())
    }

    /// Tells of a use of an action. `from` is the moment of the call of a recording that it
    /// is, and `is_given_up` says that its run waited for that one no longer.
    fn tells_of_a_call(&mut self, made: &Made, from: Option<i64>, is_given_up: bool) -> Written {
        self.called += 1;
        let Made {
            run,
            action,
            args,
            at,
            deferred,
            ..
        } = made;
        // What prints or fails by what it was given is not held to a recording.
        let is_held = self.row.recording.is_some() && !cotl_run::is_free(self.host, action);
        if self.json {
            let mut said = vec![("run", run.to_string()), ("do", text(action))];
            said.push(("with", json(&Value::Record(args.clone()))?));
            said.extend(self.place(at));
            if *deferred {
                said.push(("deferred", "true".to_owned()));
            }
            if is_held {
                said.push(("recorded", from.map_or("null".to_owned(), seconds)));
            }
            self.object("call", &said);
        } else {
            let call = self.host.written_most(action, args, cotl_run::WRITTEN);
            let call = call.ok_or_else(too_long)?;
            let mark = match from {
                _ if !is_held => "",
                Some(_) if is_given_up => " (given up in the recording)",
                Some(_) => "",
                None => " (not in the recording)",
            };
            self.line(&format!(
                "{}:{}: {call}{mark}",
                self.told(&at.file),
                at.line
            ));
        }
        Ok(())
    }

    /// A use of an action: told, and answered at once where it takes no time.
    fn calls(&mut self, made: Made) -> Written {
        let (action, args) = (&*made.action, &made.args);
        let never = tools::never_gives(self.host, action, args);
        let waits_for_a_line = never.is_none() && self.is_ended_by_a_line(action, args);
        let mut of = None;
        let (ends, how) = match never {
            // An action that never gives fails here as a host has it.
            Some(failure) => (Some(self.now), Err(failure)),
            None if waits_for_a_line => (None, Ok(Value::None)),
            None => {
                let (found, ends, how) = self.becomes(action, args);
                of = found;
                (ends, how)
            }
        };
        let of = of.map(|of| &self.row.calls[of]);
        let is_given_up = of.is_some_and(|of| matches!(of.became, Became::GivenUp(_)));
        self.tells_of_a_call(&made, of.map(|of| of.at), is_given_up)?;
        let Made {
            number,
            run,
            action,
            args,
            at,
            ..
        } = made;
        if ends == Some(self.now) {
            self.rules.call_ended(number, how, self.time());
        } else {
            self.calls.push(Calling {
                number,
                run,
                action,
                args,
                at,
                ends,
                how,
                waits_for_a_line,
                of: None,
            });
        }
        Ok(())
    }

    /// When a call that is made now ends, and with what: `None` where the row does not say
    /// that it did. Before them the call of the row that it is, where it is one.
    fn becomes(
        &mut self,
        action: &str,
        args: &Record,
    ) -> (Option<usize>, Option<i64>, Fallible<Value>) {
        // What only prints is done as in any play.
        let is_free = self.row.recording.is_some() && cotl_run::is_free(self.host, action);
        let at = self.row.call(action, args, self.now, &self.taken.0);
        if let Some(at) = at.filter(|_| !is_free) {
            self.taken.0.insert(at);
            let (after, how) = match &self.row.calls[at].became {
                Became::Ended(Outcome { takes, how }) => (Some(*takes), how.clone()),
                Became::GivenUp(after) => (Some(*after), Ok(Value::None)),
                Became::Open => (None, Ok(Value::None)),
            };
            let ends = after.map(|after| self.now.saturating_add(after));
            return (Some(at), ends, how);
        }
        let of_call = self.world.of_calls.of_action(action, args);
        if let Some(how) = self.world.assumed_as(of_call) {
            return (None, Some(self.now), how.clone());
        }
        let said = self.outcomes.iter().find(|(of, _)| of == action);
        match said {
            Some((_, Outcome { takes, how })) => {
                (None, Some(self.now.saturating_add(*takes)), how.clone())
            }
            None => (None, Some(self.now), Ok(Value::None)),
        }
    }

    /// Whether a line behind this one ends a call that is made now, by the name of its
    /// action: each line ends the first of the calls that goes on by then, and those that
    /// wait for such a line already come before this one.
    fn is_ended_by_a_line(&self, action: &str, args: &Record) -> bool {
        let row = self.row;
        let mut waiting: Vec<&Record> = self
            .calls
            .iter()
            .filter(|call| call.waits_for_a_line && *call.action == *action)
            .map(|call| &call.args)
            .collect();
        for named in row.ends_named(action, self.next) {
            match waiting.iter().position(|args| named.is_of(action, args)) {
                Some(at) => {
                    waiting.remove(at);
                }
                None if named.is_of(action, args) => return true,
                None => {}
            }
        }
        false
    }

    /// A stream that is opened now, with what the row says of it.
    fn opens(&mut self, number: u64, fact: String, args: Vec<Value>) -> Streaming {
        let mut stream = Streaming {
            number,
            fact,
            args,
            ready: VecDeque::new(),
            later: VecDeque::new(),
            awaited: None,
            by_lines: false,
            of: None,
        };
        let (fact, args) = (stream.fact.as_str(), &*stream.args);
        if let Some(at) = self.row.stream(fact, args, self.now, &self.taken.1) {
            self.taken.1.insert(at);
            let came = self.row.streams[at].came.iter();
            let later = came.map(|(after, next)| (self.now.saturating_add(*after), next.clone()));
            stream.later = later.collect();
            return stream;
        }
        let is_over = match self.world.of(fact, args) {
            Some(Ok(Value::List(list))) => {
                let elements = list.iter().map(|element| Ok(Some(element.clone())));
                stream.ready = elements.collect();
                false
            }
            Some(Err(failure)) => {
                stream.ready.push_back(Err(failure.clone()));
                true
            }
            _ => false,
        };
        // What the lines behind this one say by the name of the fact is of the streams of it
        // in their order.
        let open = self.streams.iter();
        let open = open.filter(|of| of.by_lines && of.fact == fact).count();
        stream.by_lines = !is_over && open < self.row.streams_named(fact, self.next);
        if !is_over && !stream.by_lines {
            stream.ready.push_back(Ok(None));
        }
        stream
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
            WhyNot::Joined => (
                "joined",
                format!("{runs} {go_on}: what the event lists sets the rule off after that"),
            ),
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
            Ended::Stands => "kept",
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
            self.at_rule(
                rule,
                &match how.as_str() {
                    "kept" => format!("run {run} is kept as it waits, for the next host"),
                    how => format!("run {run} has ended: {how}"),
                },
            );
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
                        let (until, action) = (call.ends.map(time), &call.action);
                        if self.json {
                            let until = until.map(|until| format!(", \"until\": {until}"));
                            let (action, until) = (text(action), until.unwrap_or_default());
                            format!("{{\"for\": \"call\", \"do\": {action}{until}}}")
                        } else {
                            let until = until.map(|until| format!(", until {until}"));
                            format!("for {action}{}", until.unwrap_or_default())
                        }
                    }
                    Awaited::Element(number) => {
                        let mut streams = self.streams.iter();
                        let Some(stream) = streams.find(|of| of.number == *number) else {
                            continue;
                        };
                        if self.json {
                            format!("{{\"for\": \"element\", \"of\": {}}}", text(&stream.fact))
                        } else {
                            format!("for the next element of {}", stream.fact)
                        }
                    }
                    _ => continue,
                };
                said.push(one);
            }
            if self.json {
                let waits = format!("[{}]", said.join(", "));
                let said = vec![("run", run.to_string()), ("waits", waits)];
                self.of_rule("goes_on", rule, said);
            } else {
                // A recording may end while its run did something.
                let waits = match &*said.join(", and ") {
                    "" => String::new(),
                    waits => format!(", and waits {waits}"),
                };
                self.at_rule(rule, &format!("run {run} goes on{waits}"));
            }
        }
        self.tells_of_the_end();
        let (spent, looked) = (self.rules.most_spent(), self.rules.most_looked());
        if self.json {
            let mut said = vec![
                ("runs", self.began.to_string()),
                ("calls", self.called.to_string()),
                ("failed", self.failed.to_string()),
                ("units", spent.units.to_string()),
            ];
            said.extend(looked.map(|units| ("condition_units", units.to_string())));
            self.object("summary", &said);
            return Ok(());
        }
        if let Some(units) = looked {
            let units = crate::counted_of(units, self.place.units(), "unit");
            self.line(&format!("a condition used at most {units}"));
        }
        if self.began > 0 {
            let spent = crate::spent_of(spent, (self.place.units(), self.place.calls()));
            self.line(&format!("a run used at most {spent}"));
        }
        Ok(())
    }

    /// Why the recording has no more lines, and which of its calls the rules did not make.
    fn tells_of_the_end(&mut self) {
        if self.row.recording.is_none() {
            return;
        }
        if self.again.is_none() {
            let calls = self.row.calls.iter().enumerate();
            let mut left = calls.filter(|(at, call)| {
                !self.taken.0.contains(at) && !cotl_run::is_free(self.host, &call.action)
            });
            if let Some((_, first)) = left.next() {
                let (count, at, action) = (1 + left.count(), first.at, first.action.clone());
                if self.json {
                    let first = format!("{{\"at\": {}, \"do\": {}}}", seconds(at), text(&action));
                    let said = [("calls", count.to_string()), ("first", first)];
                    self.object("not_made", &said);
                } else {
                    let at = as_written(&Value::Duration(Duration(at)));
                    let calls = if count == 1 {
                        "1 call of the recording was".to_owned()
                    } else {
                        format!("{count} calls of the recording were")
                    };
                    self.line(&format!("{calls} not made, the first {action} at {at}"));
                }
            }
        }
        let steps = &self.row.steps;
        let over = steps.last().map_or(Over::Unsaid, |step| match step.what {
            What::Over(over) => over,
            _ => Over::Unsaid,
        });
        let (word, line) = match over {
            Over::Host => ("host", "the recording ends with its host"),
            Over::Limit => (
                "limit",
                "the recording ends here at the most that it may have, and its host went on",
            ),
            Over::Unsaid => (
                "unsaid",
                "the recording ends here without a word: its host was killed or goes on, or the system took no more of it",
            ),
        };
        if self.json {
            self.object("recording_ends", &[("over", text(word))]);
        } else {
            self.line(line);
        }
    }

    /// The line that an event of the row came from, by what the rules call the event: none
    /// for one of the clock.
    fn step_of(&self, event: &Value) -> Option<&'a Step> {
        let Value::Int(line) = event else {
            return None;
        };
        let line = u32::try_from(*line).ok()?;
        let steps = &self.row.steps;
        steps.get(steps.binary_search_by_key(&line, |step| step.line).ok()?)
    }

    fn name_of(&self, event: &Value) -> String {
        match self.step_of(event).map(|step| &step.what) {
            Some(What::Event { name, .. }) => name.clone(),
            _ => String::new(),
        }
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

/// The rules that an event is for by what its line says of that. Beside them, whether a rule
/// names the event at all.
fn asked_by(rules: &Rules, event: &str, asked: &Asked) -> (Vec<usize>, bool) {
    let mut is_named = false;
    let mut of = Vec::new();
    for (at, rule) in rules.rules().iter().enumerate() {
        let watched = || rule.head.events.iter().filter(|of| of.event == event);
        if watched().next().is_none() {
            continue;
        }
        is_named = true;
        if asked.takes(watched().map(|watched| watched.asked.as_ref())) {
            of.push(at);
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
    let row = events_of(events)?;
    let of_told = reading.host_for(&sources)?;
    let told = reading.told();
    let mut out = Printed::new("try");
    let of_host = &reading.read;
    let whole = match host_of(files, &sources, &told, of_told, of_host)? {
        Ok(host) => host,
        Err((file, finding)) => {
            return Ok(wrong_files(&mut out, json, &[(file, vec![*finding])]));
        }
    };
    let host = whole.clone().worked_out();
    let row = row_of(&row, &host);
    let mut outcomes = Vec::new();
    let mut world = World {
        host: &host,
        stated: Vec::new(),
        of_calls: Assumed::default(),
        assumed: Vec::new(),
        recorded: row.recording.is_some().then(BTreeMap::new),
        missed: BTreeSet::new(),
        untold: Vec::new(),
        names: Vec::new(),
        then: BTreeMap::new(),
        now: row.start.unwrap_or(first_moment()),
        read_the_time: false,
    };
    let mut of_calls = Record::default();
    for (said, value) in assumed.iter() {
        let name = tools::given_name(said.as_str());
        let wrong = |Bad(why, near): Bad| {
            words.wrong(format!("--assume {name}: {why}{}", nearest_line(&near)))
        };
        // A failure is that of every use, or of the one call, whatever the two give.
        let failure = (name.len() < said.as_str().len())
            .then(|| tools::given_failure(value).map_err(|why| wrong(why.into())));
        let failure = failure.transpose()?;
        let of_fact = |name: &str| match &failure {
            Some(failure) => stated_to_fail(name, failure.clone(), &host),
            None => stated(name, value.clone(), &host),
        };
        let of_action = |schema, name| match &failure {
            Some(failure) => Ok(Err(failure.clone())),
            None => fits(schema, value, Taker::Named(name)).map(|()| Ok(value.clone())),
        };
        // A call with its arguments: the value is held to what its fact or its action gives.
        if let Some((of, _)) = name.split_once('(') {
            let value = match host.gives(of) {
                Some(schema) if host.fact_type(of).is_none() => {
                    of_action(schema, of).map_err(wrong)?
                }
                _ => of_fact(of).map_err(wrong)?.value,
            };
            let at = i64::try_from(world.assumed.len()).unwrap_or(i64::MAX);
            of_calls.set(name.into(), Value::Int(at));
            world.assumed.push(value);
            continue;
        }
        if let Some(schema) = host.gives(name) {
            let how = of_action(schema, name).map_err(wrong)?;
            outcomes.push((name.to_owned(), Outcome { takes: 0, how }));
        }
        if host.gives(name).is_none() || host.fact_type(name).is_some() {
            world.states(of_fact(name).map_err(wrong)?);
        }
    }
    world.of_calls =
        Assumed::read(&of_calls, &host).map_err(|why| words.wrong(format!("--assume: {why}")))?;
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
    let used = Rc::default();
    let mut disk = Kept(Rc::clone(&used));
    let zones = Rc::new(Zones::new(row.zone));
    let begins = Now {
        passed: Duration(0),
        wall: world.now,
    };
    let mut rules_at = |host: Host, kept: &[(String, State)]| {
        let mut states = |file: &str| {
            let of = kept.iter().find(|(name, _)| name == file);
            Ok(of.map(|(_, state)| state.bytes()))
        };
        let setup = Setup::new(host, zones.clone(), &mut disk, &mut states);
        Rules::new(&read, setup.says_why_not(true), begins)
    };
    let mut rules = match rules_at(host.clone(), &[]) {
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
    let mut row = row;
    let mut wrong = std::mem::take(&mut row.wrong);
    if wrong.is_empty() && row.recording.is_none() {
        wrong.extend(
            row.steps
                .iter()
                .filter_map(|step| for_no_rule(step, &rules)),
        );
    }
    if !wrong.is_empty() {
        return Ok(wrong_lines(&mut out, json, events, &wrong));
    }
    // A real host keeps what waits where it has a folder for it, which it needs for a `keep`.
    // Where no file has one, the runs that wait end with the host.
    let ends = |step: &Step| matches!(step.what, What::End(_));
    let mut loaded = files.iter().filter_map(|file| rules.loaded(&file.known));
    let mut keeps = loaded.any(|loaded| loaded.keeps().next().is_some());
    let mut kept = Vec::new();
    let mut again = None;
    // The host as the rules have it, bounded where its place bounds nothing.
    let mut own = &host;
    if let Some(recording) = &row.recording {
        let known: Vec<(&str, &str)> = files
            .iter()
            .map(|file| (file.known.as_str(), file.text))
            .collect();
        let had = again::Had::of(&known, &used.borrow(), &of_host.all());
        if had.is_as_it_was(recording) {
            // Nothing is bounded that the host did not bound.
            own = &whole;
            again = Some(Again::default());
        }
        world.names = rules
            .rules()
            .iter()
            .map(|rule| had.name_then(recording, &rule.file))
            .collect();
        world.then = had.names_then(recording);
        keeps = recording.kept.is_some();
        kept = had.kept(recording);
        // What the host asked of the zone when it read the files stands before all else.
        for step in &row.steps {
            match step.what {
                What::Zone {
                    ahead,
                    from: Some(from),
                } if step.at == 0 => zones.is(from, ahead),
                What::Nothing => {}
                _ => break,
            }
        }
    }
    let is_another = !kept.is_empty() || again.is_some();
    if is_another || (!keeps && (row.recording.is_some() || row.steps.iter().any(ends))) {
        let own = if keeps {
            own.clone()
        } else {
            tools::keeping_nothing(own.clone())
        };
        rules = rules_at(own, &kept).map_err(|why| Failed::Other(format!("cotl try: {why}")))?;
    }
    let mut play = Play {
        host: own,
        place: whole.place(),
        files: &files,
        row: &row,
        next: 0,
        rules,
        world,
        zones,
        clock: (0, begins.wall),
        is_set: false,
        now: 0,
        outcomes,
        calls: Vec::new(),
        runs: Vec::new(),
        streams: Vec::new(),
        taken: Default::default(),
        kept: Vec::new(),
        looks: None,
        has_ended: false,
        again,
        json,
        out: &mut out,
        began: 0,
        called: 0,
        failed: 0,
    };
    if play.again.is_some() {
        if !play.plays_again()? {
            return Ok(ExitCode::from(out.status(USE)));
        }
    } else {
        play.plays()?;
    }
    let failed = play.failed > 0;
    Ok(ExitCode::from(out.status(u8::from(failed))))
}

/// The text of the row. A recording may be longer than a file that a person writes.
fn events_of(path: &str) -> Result<String, String> {
    let read = || {
        let text = cotl_run::text_within(std::fs::File::open(path)?, cotl_run::RECORDING)?;
        let first = text.lines().next().and_then(cotl_run::recorded);
        let is_recorded = first.is_some_and(|first| first.get_str("recording").is_some());
        if text.len() as u64 > READ && !is_recorded {
            return Err(Unread::Over(READ));
        }
        Ok(text)
    };
    read().map_err(|error: Unread| format!("cotl: {path}: {error}"))
}

/// The files of the disk, with the name and the text of each as it was read.
struct Kept(Rc<RefCell<Vec<(String, String)>>>);

impl Files for Kept {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let used = Disk.used(from, path)?;
        let mut read = self.0.borrow_mut();
        if !read.iter().any(|(name, _)| *name == used.name) {
            read.push((used.name.clone(), used.text.clone()));
        }
        Ok(used)
    }
}

/// The one host at which every file is read. Where a file names its place otherwise than the
/// command line, that is a finding of the file.
fn host_of<'f>(
    files: &[&'f str],
    sources: &[String],
    told: &Told,
    of_told: Host,
    read: &OfHost,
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
    Ok(match host_said(file, source, told, read) {
        Ok(own) => Ok(own.unwrap_or(of_told)),
        Err(finding) => Err((file, finding)),
    })
}

/// An event that comes without `asked`, where every rule that names it asks it for something:
/// none of them would hear it.
fn for_no_rule(step: &Step, rules: &Rules) -> Option<Wrong> {
    let What::Event {
        name,
        asked: asked @ Asked::Nothing,
        ..
    } = &step.what
    else {
        return None;
    };
    let (of, is_named) = asked_by(rules, name, asked);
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

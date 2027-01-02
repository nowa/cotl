//! The examples of a file, computed: `example VALUE gives VALUE`, with `given RECORD`
//! where the value reads facts, and `example RECORD gives VALUE` directly after an
//! action, whose run is worked out with what the record gives and uses nothing. With
//! `fails` in the place of `gives`, a failure must come, and with `keeps RECORD` a run must
//! leave kept values of the file as the record says.
//!
//! An example is computed with nothing but what it is given. A fact that the record
//! names is that value, for any arguments, and one that it does not name is the
//! empty value of its type, `none` where its type takes that, or the first of the
//! values that its type names: the same file gives the same findings on every
//! machine. What is worked out here ends at 10,000,000
//! units where the place sets no limit.

use crate::tables::{HashMap, HashSet};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use crate::assumed::{Assumed, given_name, is_failing};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::finding::{Code, Finding, Found};
use crate::form::{FieldKey, Form, Node, Rule};
use crate::host::{Host, Mounted};
use crate::names::{NEAR_WORK, listed};
use crate::pack::{Kinds, Limits, Schema};
use crate::reference::Facts;
use crate::run::{Needs, Reply, Spent};
use crate::span::{Lines, Origin, Position, Span};
use crate::time::Zone;
use crate::value::{Duration, List, Num, Record, Text, Time, Value};
use crate::{Loaded, ops};

mod calls;
pub(crate) mod failing;
mod keeping;

use calls::{Bad, Wanted, as_written, held, wanted as wanted_calls};
use failing::Failing;
use keeping::Kept;

/// The units of what is worked out and not done, at a place that sets none.
pub(crate) const UNITS: u64 = 10_000_000;
/// The calls of a run that is worked out, at a place that sets none.
pub(crate) const CALLS: u64 = 10_000;

/// A call that a run which was worked out would make.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Call {
    /// The name of the action.
    pub action: std::sync::Arc<str>,
    /// Its arguments, by their names.
    pub args: Record,
    /// The step that uses it.
    pub at: Origin,
    /// Whether a step that was put off makes it, itself or through the actions of
    /// the file that it uses.
    pub deferred: bool,
}

/// An action that was worked out and not done, as `cotl try` shows it: the calls
/// that it would make, in order, and what it would give, or its failure.
#[derive(Debug)]
#[non_exhaustive]
pub struct Tried {
    /// The name of the action, or the head of the rule, on one line.
    pub action: String,
    /// Of a rule, whether it would be set off: whether its `when` holds, or the
    /// failure of a condition that failed, which does not hold. Where it would not be
    /// set off, there are no calls, and nothing is given.
    pub set_off: Option<Fallible<bool>>,
    /// Of a rule that has a `when`, the condition and what it read.
    pub condition: Option<Condition>,
    /// Of a rule with `held`, how long its run would have waited before its steps.
    pub held: Option<Duration>,
    /// Of a rule with `every`, the time after which its steps would be done again.
    /// What is worked out ends there.
    pub every: Option<Duration>,
    /// The calls, where a run would make them.
    pub calls: Vec<Call>,
    /// The kept values of the file that the run would set, each with what it would
    /// then be, in the order in which they were last set.
    pub kept: Vec<(String, Value)>,
    /// What the run would give, or the failure that it would end with.
    pub ended: Fallible<Value>,
    /// The most that the run would count toward the limits of its place.
    pub spent: Spent,
    /// Why what was worked out ended before its end, and where: it came to a use of a fact
    /// or of an action for which something is given for calls with certain arguments, and the
    /// use is none of them. What stands here beside it is what came before.
    pub missed: Option<Box<Failure>>,
}

/// The condition of a rule that was tried: what decided whether it is set off.
#[derive(Debug)]
#[non_exhaustive]
pub struct Condition {
    /// The value after `when` on one line, as the file writes it.
    pub said: String,
    /// What it read, each once, in the order in which it first read them, with what
    /// that was: a fact as a file writes its use, with its arguments where it was
    /// given some, and a kept value of the file under its name. Of a condition that
    /// failed, what it read up to there.
    pub read: Vec<(String, Value)>,
    /// How often it read what is not listed. Past the [`READS`] that are, a second
    /// reading is not told from a first: each counts.
    pub more: u64,
    /// What it counted toward the limits of its place. A condition uses no action.
    pub spent: Spent,
}

/// The most that a trial lists of what a condition read. A condition may read as many
/// facts as it has units, each with arguments of its own, and a list of them all
/// would be a thousand times what the run itself may hold.
pub const READS: usize = 1_000;

/// How a run that was worked out ended, and the calls that it made, in order.
struct Outcome {
    used: Vec<Call>,
    /// What it read, where that was to be written down: the kept values that were
    /// not given have no value here yet.
    read: Reads,
    /// The limit of the first `wait until` that it came to: of a rule with `held`,
    /// the wait of that, which stands before its steps.
    until: Option<Duration>,
    /// The time of a rule's `every`, where the run came to that wait.
    every: Option<Duration>,
    /// The kept values of the file that the run set, each as it then is.
    kept: Vec<(String, Value)>,
    ended: Result<Value, Box<Failure>>,
    spent: Spent,
    /// As [`Tried::missed`] has it.
    missed: Option<Box<Failure>>,
}

/// The facts that examples read and do not give, of those that are a time.
#[derive(Default)]
struct Times {
    /// Where the example stands that is computed.
    of: Cell<Span>,
    found: RefCell<Vec<(Span, String)>>,
}

impl Times {
    fn note(&self, fact: &str) {
        let mut found = self.found.borrow_mut();
        let span = self.of.get();
        if !found.iter().any(|(of, one)| *of == span && one == fact) {
            found.push((span, fact.to_owned()));
        }
    }
}

/// What is given to what is worked out: the record, and what of it is for calls with
/// certain arguments.
struct Said<'r> {
    record: &'r Record,
    of_calls: Assumed,
}

impl<'r> Said<'r> {
    fn read(record: &'r Record, host: &Host) -> Result<Self, String> {
        let of_calls = Assumed::read(record, host)?;
        Ok(Self { record, of_calls })
    }

    /// The same for an example, with what helps where a failure is none. `near` is the work that
    /// is left for finding the nearest names.
    fn of_example(record: &'r Record, host: &Host, near: &mut u64) -> Result<Self, Bad> {
        for (said, failure) in record.iter() {
            let said = said.as_str();
            let name = given_name(said);
            if name.len() < said.len()
                && let Err(wrong) = Failing::of(failure, near)
            {
                return Err(Bad {
                    message: format!("`{name}`: {}", wrong.message),
                    ..wrong
                });
            }
        }
        Self::read(record, host).map_err(Bad::from)
    }

    /// What is given for a use of a fact: a value, or the failure that it has.
    fn of_fact(&self, name: &str, args: &[Value]) -> Option<Fallible<Value>> {
        let given = self.of_calls.of_fact(name, args).cloned();
        given.or_else(|| self.of_name(name))
    }

    /// The same of an action.
    fn of_action(&self, name: &str, args: &Record) -> Option<Fallible<Value>> {
        let given = self.of_calls.of_action(name, args).cloned();
        given.or_else(|| self.of_name(name))
    }

    /// The value for every use of it.
    fn of_name(&self, name: &str) -> Option<Fallible<Value>> {
        let parts: Vec<&str> = name.split('.').collect();
        named(self.record, &parts).cloned().map(Ok)
    }
}

/// What an example is given, without the keys that only look like the name of a failure. A failure
/// has a name that is written down for it, and any other key that looks so was computed, or is a
/// text of the file. It names no fact and no action, as no name has a space.
fn as_given(given: Record, loaded: &Loaded, number: u32) -> Record {
    if !given.iter().any(|(name, _)| is_failing(name.as_str())) {
        return given;
    }
    let form = loaded.main();
    let (_, row) = &form.lets[number as usize];
    let Node::Record(fields) = &form.nodes[row.value as usize] else {
        return given;
    };
    let fails = |said: &Text| {
        (fields.iter()).any(|(key, _)| matches!(key, FieldKey::Name(name) if name == said))
    };
    let mut kept = Record::default();
    for (name, value) in given.iter() {
        if !is_failing(name.as_str()) || fails(name) {
            kept.set(name.clone(), value.clone());
        }
    }
    kept
}

/// Works a run of an action out: no action is used. Each call gives what is given
/// for its action, or `none`, and an action that always fails, fails; a wait counts
/// as passed, a `wait until` whose value does not hold is at its limit, and a stream
/// gives the elements of the list that is given for it.
fn work_out(
    loaded: &Loaded,
    action: u32,
    given: &Said<'_>,
    host: &Host,
    zone: &dyn Zone,
    times: Option<&Times>,
) -> Outcome {
    work_out_noting(loaded, action, given, host, zone, times, false)
}

/// The same, and with `noting`, what the run read is written down.
fn work_out_noting(
    loaded: &Loaded,
    action: u32,
    given: &Said<'_>,
    host: &Host,
    zone: &dyn Zone,
    times: Option<&Times>,
    noting: bool,
) -> Outcome {
    let form = loaded.main();
    // The arguments are what the record gives under the names of the parameters.
    let mut args = Record::default();
    for param in &form.actions[action as usize].head.params {
        if let Some(value) = given.record.get_str(&param.name) {
            args.set(param.name.as_str().into(), value.clone());
        }
    }
    let units = loaded.units.unwrap_or(UNITS);
    let calls = loaded.calls.unwrap_or(CALLS);
    let mut run = loaded.worked_out(action, args, units, calls);
    let mut facts = Given::new(Some(given), host, loaded);
    facts.read = noting.then(Reads::default);
    facts.times = times;
    let mut used = Vec::new();
    let mut streams: HashMap<u32, VecDeque<Value>> = HashMap::default();
    let mut answer = None;
    let (mut until, mut every) = (None, None);
    let ended = loop {
        let needs = run.go(answer.take(), &mut facts, zone);
        if let Some(missed) = &mut facts.missed {
            // The run fails where it stands, and nothing takes that. What its deferred steps
            // ask is refused, and where it failed is then known.
            answer = needs.refused(missed);
            if answer.is_some() {
                continue;
            }
            if let Needs::Failed(failure) = needs {
                missed.at = failure.at;
            }
            break Ok(Value::None);
        }
        let (id, reply) = match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                let gives = given.of_action(&action, &args);
                // An action that never gives fails here as a host has it.
                let reply = match host.never_gives(&action, &args) {
                    Some(failure) => Reply::Failed(failure),
                    None => match gives {
                        Some(Ok(value)) => Reply::Gave(value),
                        Some(Err(failure)) => Reply::Failed(failure),
                        None => match given.of_calls.missed_action(&action, &args, host) {
                            Some(missed) => Reply::Failed(facts.misses(missed)),
                            None => Reply::Gave(Value::None),
                        },
                    },
                };
                used.push(Call {
                    action,
                    args,
                    at,
                    deferred,
                });
                (id, reply)
            }
            // The wait of a rule's `every`: the steps were done once, and what is
            // worked out does them no more.
            Needs::Wait {
                again: true, time, ..
            } => {
                every = Some(time);
                break Ok(Value::None);
            }
            Needs::Wait { id, .. } => (id, Reply::Go),
            Needs::Until { id, limit, .. } => {
                until.get_or_insert(limit);
                (id, Reply::AtLimit)
            }
            Needs::Next { id, stream, opens } => {
                if let Some((fact, args)) = opens {
                    let gives = given.of_fact(&fact, &args);
                    if let Some(Err(failure)) = gives {
                        answer = Some((id, Reply::Failed(failure)));
                        continue;
                    }
                    if gives.is_none()
                        && let Some(missed) = given.of_calls.missed_fact(&fact, &args)
                    {
                        answer = Some((id, Reply::Failed(facts.misses(missed))));
                        continue;
                    }
                    let elements = match gives {
                        Some(Ok(Value::List(list))) => {
                            (0..list.len()).filter_map(|at| list.get(at)).collect()
                        }
                        _ => VecDeque::new(),
                    };
                    streams.insert(stream, elements);
                }
                let next = streams.get_mut(&stream).and_then(VecDeque::pop_front);
                (id, next.map_or(Reply::Ended, Reply::Gave))
            }
            Needs::Close { id, stream } => {
                streams.remove(&stream);
                (id, Reply::Go)
            }
            // Every ask was answered at once, so nothing is left to wait for, and a
            // run that is worked out hands no use to a host.
            Needs::Answers | Needs::Use { .. } => {
                let failure = Failure::by_language(
                    FailureCode::Failed,
                    "the run waits for an answer that an example does not give",
                );
                break Err(failure);
            }
            Needs::Done(value) => {
                break Ok(value);
            }
            Needs::Stopped => {
                break Ok(Value::None);
            }
            Needs::Failed(failure) => {
                break Err(failure);
            }
        };
        answer = Some((id, reply));
    };
    let missed = facts.missed.take();
    // What the run set of the kept values of its file, each as it then is.
    let own =
        |(of, name, value): (String, String, Value)| (of == facts.file).then_some((name, value));
    let kept = facts.set.into_iter().filter_map(own).collect();
    Outcome {
        used,
        read: facts.read.unwrap_or_default(),
        until,
        every,
        kept,
        ended,
        spent: run.spent(),
        missed,
    }
}

/// Why the `event_name` that is given sets a rule off by no event that it names, or
/// nothing where none is given or the rule names it.
fn no_event_of(rule: &Rule, given: &Record) -> Option<String> {
    let name = given.get_str("event_name")?;
    let is_one = |name: &Text| rule.triggers.iter().any(|of| *of.event == *name.as_str());
    if matches!(name, Value::Text(name) if is_one(name)) {
        return None;
    }
    let events: Vec<String> = rule
        .triggers
        .iter()
        .map(|trigger| format!("`{}`", trigger.event))
        .collect();
    Some(format!(
        "`event_name` is {}, and the rule is one on {}",
        written(name),
        listed(&events, "and")
    ))
}

/// Whether a rule is set off with what is given: whether its `when` holds, worked
/// out as its steps are. A condition that fails does not hold, and its failure is given in the
/// place of that. The outer failure is that of [`Tried::missed`].
fn set_off(
    loaded: &Loaded,
    rule: &Rule,
    given: &Said<'_>,
    host: &Host,
    zone: &dyn Zone,
    times: Option<&Times>,
) -> Result<Fallible<bool>, Box<Failure>> {
    let Some(when) = rule.when else {
        return Ok(Ok(true));
    };
    let outcome = work_out(loaded, when, given, host, zone, times);
    match outcome.missed {
        Some(missed) => Err(missed),
        None => Ok(outcome.ended.map(|value| value.holds())),
    }
}

/// The same for a trial, with the condition as the text has it and what it read.
fn condition_of(
    loaded: &Loaded,
    rule: &Rule,
    given: &Said<'_>,
    source: &str,
    host: &Host,
    zone: &dyn Zone,
) -> (Fallible<bool>, Option<Condition>, Option<Box<Failure>>) {
    let (Some(when), Some(at)) = (rule.when, rule.condition) else {
        return (Ok(true), None, None);
    };
    let outcome = work_out_noting(loaded, when, given, host, zone, None, true);
    let mut facts = Given::new(Some(given), host, loaded);
    let more = outcome.read.more;
    let text = source.get(at.start as usize..at.end as usize);
    let condition = Condition {
        said: text.map(on_one_line).unwrap_or_default(),
        read: outcome.read.values(loaded, &mut facts, zone),
        more,
        spent: outcome.spent,
    };
    let holds = match &outcome.missed {
        Some(missed) => Err(missed.clone()),
        None => outcome.ended.map(|value| value.holds()),
    };
    (holds, Some(condition), outcome.missed)
}

/// The value after the `when` of a rule on one line, as the file writes it. `None` where the
/// rule has none.
pub(crate) fn condition_text(loaded: &Loaded, rule: usize, source: &str) -> Option<String> {
    let at = loaded.main().rules.get(rule)?.condition?;
    let text = source.get(at.start as usize..at.end as usize)?;
    Some(on_one_line(text))
}

/// A piece of the text of a file on one line. What stands between two tokens is one
/// space where the text has a line end or a comment there, and is kept as it is
/// written otherwise. A text may go over lines itself: a line end in double quotes,
/// or in a piece of a text with values, is written as its escape, which is the same
/// text, and a text in single quotes, which read no escape, as a value is written. A text
/// block is written so too, since it has no form on one line.
pub(crate) fn on_one_line(text: &str) -> String {
    use crate::token::Kind;
    let mut said = String::with_capacity(text.len());
    let mut from = 0;
    let lexed = crate::token::lex(text);
    let read = |index: u32| lexed.texts.get(index as usize).map_or("", String::as_str);
    // Whether a text that begins with these quotes has no such form on one line.
    let no_such = |quotes: &str| {
        quotes.starts_with("\"\"\"")
            || quotes.starts_with("\'\'\'")
            || quotes.starts_with('\'') && quotes.contains(['\n', '\r'])
    };
    // Of each text with values that is open: whether it is written in double quotes instead.
    let mut anew: Vec<bool> = Vec::new();
    for token in &lexed.tokens {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        let (Some(gap), Some(written)) = (text.get(from..start), text.get(start..end)) else {
            continue;
        };
        let is_of_text = matches!(
            token.kind,
            Kind::TextPiece(_) | Kind::ValueOpen(_) | Kind::TextClose
        );
        let is_anew = is_of_text && anew.last() == Some(&true);
        if is_anew {
            // Nothing stands between the parts of a text but the margin of a text block.
        } else if gap.contains(['\n', '#']) {
            said.push(' ');
        } else {
            said.push_str(gap);
        }
        match token.kind {
            Kind::Text(index) if no_such(written) => {
                ops::write(&Value::text(read(index)), &mut said);
            }
            Kind::TextOpen => {
                let quotes = text.get(start + 1..).unwrap_or_default();
                anew.push(no_such(quotes));
                said.push_str(if no_such(quotes) { "f\"" } else { written });
            }
            Kind::TextPiece(index) if is_anew => ops::write_inside(read(index), true, &mut said),
            Kind::TextClose => {
                anew.pop();
                said.push_str(if is_anew { "\"" } else { written });
            }
            // A line may end between two bytes, where a space may stand too.
            Kind::Bytes(_) => said.push_str(&written.replace('\n', " ")),
            Kind::Text(_) | Kind::TextPiece(_) => {
                for c in written.chars() {
                    match c {
                        '\n' => said.push_str("\\n"),
                        '\r' => said.push_str("\\r"),
                        c => said.push(c),
                    }
                }
            }
            _ => said.push_str(written),
        }
        from = end;
    }
    said.trim().to_owned()
}

/// A rule that is not set off: nothing is used, and nothing is answered.
fn held_back() -> Outcome {
    Outcome {
        used: Vec::new(),
        read: Reads::default(),
        until: None,
        every: None,
        kept: Vec::new(),
        ended: Ok(Value::None),
        spent: Spent::default(),
        missed: None,
    }
}

/// Whether a part of the file goes over a line of it.
fn stands_on(form: &Form, span: Span, line: u32) -> bool {
    let line_of = |offset: u32| form.line_starts.partition_point(|&begins| begins <= offset) as u32;
    (line_of(span.start)..=line_of(span.end.saturating_sub(1))).contains(&line)
}

/// Why the `event_name` that is given sets the rule on that line off by no event that
/// it names: what a trial refuses before it works the rule out.
pub(crate) fn no_event_on(loaded: &Loaded, line: u32, given: &Record) -> Option<String> {
    let form = loaded.main();
    let rule = form
        .rules
        .iter()
        .find(|rule| stands_on(form, rule.span, line))?;
    no_event_of(rule, given)
}

/// The event by which a trial sets off the rule on that line, by its name.
pub(crate) fn event_on<'l>(loaded: &'l Loaded, line: u32, given: &Record) -> Option<&'l str> {
    let form = loaded.main();
    let mut rules = form.rules.iter();
    let rule = rules.find(|rule| stands_on(form, rule.span, line))?;
    let of = match given.get_str("event_name") {
        Some(Value::Text(name)) => rule
            .triggers
            .iter()
            .find(|of| *of.event == *name.as_str())?,
        Some(_) => return None,
        None => rule.triggers.first()?,
    };
    Some(&of.event)
}

/// Works out the rule or the action that stands on a line of the file, with what is
/// given as an example gives it: the event, arguments, facts, and what each action
/// gives, under their names. Nothing where neither stands there.
pub(crate) fn try_action(
    loaded: &Loaded,
    line: u32,
    given: &Record,
    source: &str,
    host: &Host,
    zone: &dyn Zone,
) -> Option<Tried> {
    let form = loaded.main();
    let stands = |span: Span| stands_on(form, span, line);
    if let Some(rule) = form.rules.iter().find(|rule| stands(rule.span)) {
        // The name of the event counts as what a host hands the run.
        let mut given = given.clone();
        if let (None, Some(first)) = (given.get_str("event_name"), rule.triggers.first()) {
            given.set("event_name".into(), Value::text(&*first.event));
        }
        let given = &Said::read(&given, host).ok()?;
        let (set_off, condition, missed) = condition_of(loaded, rule, given, source, host, zone);
        let outcome = match set_off {
            Ok(true) => work_out(loaded, rule.then, given, host, zone, None),
            _ => held_back(),
        };
        return Some(Tried {
            action: rule.said.to_string(),
            set_off: Some(set_off),
            condition,
            held: outcome.until.filter(|_| rule.held),
            every: outcome.every,
            calls: outcome.used,
            kept: outcome.kept,
            ended: outcome.ended,
            spent: outcome.spent,
            missed: missed.or(outcome.missed),
        });
    }
    let at = form
        .actions
        .iter()
        .position(|action| action.own_name().is_some() && stands(action.span))?;
    tried(loaded, at, given, host, zone)
}

/// Works out the action of the file that has a name.
pub(crate) fn try_named(
    loaded: &Loaded,
    name: &str,
    given: &Record,
    host: &Host,
    zone: &dyn Zone,
) -> Option<Tried> {
    let mut actions = loaded.main().actions.iter();
    let at = actions.position(|action| action.own_name() == Some(name))?;
    tried(loaded, at, given, host, zone)
}

/// What came of the action with this number.
fn tried(
    loaded: &Loaded,
    at: usize,
    given: &Record,
    host: &Host,
    zone: &dyn Zone,
) -> Option<Tried> {
    let given = Said::read(given, host).ok()?;
    let outcome = work_out(loaded, at as u32, &given, host, zone, None);
    Some(Tried {
        action: loaded.main().actions[at].name.to_string(),
        set_off: None,
        condition: None,
        held: None,
        every: None,
        calls: outcome.used,
        kept: outcome.kept,
        ended: outcome.ended,
        spent: outcome.spent,
        missed: outcome.missed,
    })
}

/// The most bytes that a finding writes of a value: a line that a person reads.
const WRITTEN: usize = 1_000;

/// The facts of an example: what it is given, and nothing of the machine. The kept
/// values of the file are given under their names, as its facts are; one that is not
/// given is the value of its `keep`, and one that the run set is what it set.
struct Given<'a> {
    given: Option<&'a Said<'a>>,
    /// Where the facts go that are times and that were read and not given.
    times: Option<&'a Times>,
    host: &'a Host,
    /// The name of the file whose kept values the record gives.
    file: &'a str,
    /// What was set, each under the name of its file and its own.
    set: Vec<(String, String, Value)>,
    /// What was read, where that is written down.
    read: Option<Reads>,
    /// The first use that none of those fits for which something is given, as
    /// [`Tried::missed`] has it. Nothing is read from then on.
    missed: Option<Box<Failure>>,
}

/// What a run read of what it was given: each fact as a file writes its use, and each
/// kept value of the file under its name, once, in the order in which they were first
/// read, with what that was. A kept value that was not given has no value here: it is
/// what its `keep` says.
#[derive(Default)]
struct Reads {
    listed: Vec<(String, Option<Value>)>,
    /// What is listed, to tell a second reading from a first.
    known: HashSet<String>,
    /// How many were read past those that are listed.
    more: u64,
}

impl Reads {
    fn note(&mut self, said: String, value: Option<&Value>) {
        if self.known.contains(&said) {
            return;
        }
        if self.listed.len() == READS {
            // Past the list, a second reading is not told from a first.
            self.more += 1;
            return;
        }
        self.known.insert(said.clone());
        self.listed.push((said, value.cloned()));
    }

    /// What is listed, each with its value. A kept value that was not given is what its
    /// `keep` says: the row of that value, which the run computed for itself.
    fn values(
        self,
        loaded: &Loaded,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Vec<(String, Value)> {
        let form = loaded.main();
        let units = Some(loaded.units.unwrap_or(UNITS));
        let with_value = |(name, value): (String, Option<Value>)| {
            let value = value.or_else(|| {
                let row = format!("keep {name}");
                let number = form.lets.iter().position(|(of, _)| **of == *row)?;
                let computed = loaded.compute_number(number, units, &mut *facts, zone);
                computed.value.ok()
            })?;
            Some((name, value))
        };
        self.listed.into_iter().filter_map(with_value).collect()
    }
}

/// The facts of a host, and what is read of them: each fact, as a file writes its use, and
/// each kept value of one file, once. A host that says why a rule was not set off has the
/// `when` read them through this.
pub struct Noting<'a> {
    facts: &'a mut dyn Facts,
    loaded: &'a Loaded,
    read: Reads,
}

impl std::fmt::Debug for Noting<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Noting").finish_non_exhaustive()
    }
}

impl<'a> Noting<'a> {
    /// Nothing is read as yet. The kept values are those of `loaded`.
    pub fn new(loaded: &'a Loaded, facts: &'a mut dyn Facts) -> Self {
        Self {
            facts,
            loaded,
            read: Reads::default(),
        }
    }

    /// What was read, with its value, as [`Condition::read`] has it, and how often something
    /// was read that is not listed: the list has [`READS`] at the most.
    pub fn read(self, zone: &dyn Zone) -> (Vec<(String, Value)>, u64) {
        let more = self.read.more;
        (self.read.values(self.loaded, self.facts, zone), more)
    }
}

impl Facts for Noting<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let value = self.facts.fact(name, args);
        self.read.note(use_of(name, args), value.as_ref().ok());
        value
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        let value = self.facts.fact_of_file(file, name);
        let said = if *file == *self.loaded.main().name {
            name.to_owned()
        } else {
            format!("{name} of {file}")
        };
        self.read.note(said, value.as_ref().ok());
        value
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        let value = self.facts.kept(file, name);
        if *file == *self.loaded.main().name {
            self.read.note(name.to_owned(), value.as_ref());
        }
        value
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        self.facts.kept_past(file, name)
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        self.facts.keep(file, name, value, size)
    }
}

/// A fact as a file writes its use: its name, and in brackets the arguments that it
/// was given, each cut where it is longer than a line may be.
pub(crate) fn use_of(name: &str, args: &[Value]) -> String {
    let mut said = name.to_owned();
    if !args.is_empty() {
        said.push('(');
        for (at, arg) in args.iter().enumerate() {
            if at > 0 {
                said.push_str(", ");
            }
            ops::write_most(arg, &mut said, WRITTEN);
        }
        said.push(')');
    }
    said
}

impl<'a> Given<'a> {
    fn new(given: Option<&'a Said<'a>>, host: &'a Host, loaded: &'a Loaded) -> Self {
        Self {
            given,
            times: None,
            host,
            file: &loaded.main().name,
            set: Vec::new(),
            read: None,
            missed: None,
        }
    }

    /// A use came that is none of those for which something is given. No `else`, no `??` and
    /// no `retry` takes the failure that it gets.
    fn misses(&mut self, message: String) -> Box<Failure> {
        let failure = Failure::by_language(FailureCode::Limit, message);
        self.missed.get_or_insert(failure).clone()
    }
}

impl Facts for Given<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if let Some(missed) = &self.missed {
            return Err(missed.clone());
        }
        let gives = self.given.and_then(|given| given.of_fact(name, args));
        if gives.is_none()
            && let Some(given) = self.given
            && let Some(missed) = given.of_calls.missed_fact(name, args)
        {
            return Err(self.misses(missed));
        }
        let value = match gives {
            Some(value) => value?,
            None => match self.host.fact(name) {
                Mounted::Here(fact) => {
                    let value = empty(&fact.kind);
                    if let (Value::Time(_), Some(times)) = (&value, self.times) {
                        times.note(name);
                    }
                    value
                }
                _ => Value::None,
            },
        };
        if let Some(read) = &mut self.read {
            read.note(use_of(name, args), Some(&value));
        }
        Ok(value)
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        let set = self
            .set
            .iter()
            .find(|(of, named, _)| of == file && named == name);
        if let Some((_, _, value)) = set {
            return Some(value.clone());
        }
        if file != self.file {
            return None;
        }
        let given = self.given.and_then(|given| given.record.get_str(name));
        if let Some(read) = &mut self.read {
            read.note(name.to_owned(), given);
        }
        given.cloned()
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, _: u64) -> Fallible<()> {
        self.set
            .retain(|(of, named, _)| !(of == file && named == name));
        self.set.push((file.to_owned(), name.to_owned(), value));
        Ok(())
    }
}

/// The value that a record gives a name with dots: under the whole name, written as a
/// text, or under its first words with a record for the rest.
fn named<'r>(given: &'r Record, parts: &[&str]) -> Option<&'r Value> {
    for count in (1..=parts.len()).rev() {
        let Some(value) = given.get_str(&parts[..count].join(".")) else {
            continue;
        };
        if count == parts.len() {
            return Some(value);
        }
        if let Value::Record(inner) = value
            && let Some(found) = named(inner, &parts[count..])
        {
            return Some(found);
        }
    }
    None
}

/// The empty value of a type, or `none` where the type takes that. A type that names
/// its values has no empty one: it is the first of them.
pub(crate) fn empty(kind: &Schema) -> Value {
    let kinds = kind.kinds;
    let first = kind.one_of.as_ref().and_then(|values| values.first());
    let first = first.and_then(|first| {
        let mut free = Work::new(None, Limits::default());
        let first = Value::of_json(first, &mut free).ok()?;
        kind.read_wire(first).ok()
    });
    if kinds.has(Kinds::NULL) {
        Value::None
    } else if let Some(first) = first {
        first
    } else if kinds.has(Kinds::STRING) {
        if kind.format() == Some("date-time") {
            Value::Time(Time(0))
        } else {
            Value::text("")
        }
    } else if kinds.has(Kinds::BYTES) {
        Value::bytes(Vec::new())
    } else if kinds.has(Kinds::INTEGER) {
        Value::Int(0)
    } else if kinds.meets(Kinds::FRACTION) {
        Num::new(0.0).map_or(Value::None, Value::Num)
    } else if kinds.has(Kinds::BOOLEAN) {
        Value::bool(false)
    } else if kinds.has(Kinds::ARRAY) {
        Value::List(List::new(Vec::new()))
    } else if kinds.has(Kinds::OBJECT) {
        Value::Record(Record::default())
    } else {
        Value::None
    }
}

/// A value as a finding writes it: cut where it is longer than a line may be.
fn written(value: &Value) -> String {
    let mut out = String::new();
    ops::write_most(value, &mut out, WRITTEN);
    out
}

/// What must come of the run of an example.
enum Must<'w> {
    /// This value.
    Give(&'w Value),
    /// These calls, however the run ends.
    Use(Vec<Wanted>, &'w Value),
    /// This failure.
    Fail(Failing<'w>),
    /// Nothing: the example says only what is kept, however the run ends.
    Any,
}

/// The finding of a value after `gives` or `fails` that cannot be computed.
fn not_said(fails: bool, failure: &Failure) -> String {
    let what = if fails { "fail with" } else { "give" };
    format!(
        "what the example is to {what} fails with {}",
        failed(failure)
    )
}

/// Names in each finding the action or the rule that its example is of. An example belongs to
/// what stands above it, which may be another one than its writer had in mind.
fn say_whose(form: &Form, findings: &mut [(Span, Position, Bad)]) {
    let mut examples = form.action_examples.iter().peekable();
    for (span, _, bad) in findings {
        // Both are in the order of the examples, and an example may have several findings.
        while examples.next_if(|example| example.span != *span).is_some() {}
        let Some(example) = examples.peek() else {
            return;
        };
        let (what, whose) = match example.rule {
            Some(rule) => {
                let rule = format!("the rule `{}`", form.rules[rule as usize].said);
                if bad.message.starts_with("the rule ") {
                    ("the rule", rule)
                } else {
                    ("the example", format!("the example of {rule}"))
                }
            }
            None => {
                let action = &form.actions[example.action as usize];
                ("the example", format!("the example of `{}`", action.name))
            }
        };
        bad.message = bad.message.replacen(what, &whose, 1);
    }
}

/// The finding of two values that took more to compare than what is worked out has.
fn not_compared(failure: &Failure) -> String {
    format!(
        "what the example gives is not compared with what it was to give: {}",
        failed(failure)
    )
}

fn failed(failure: &Failure) -> String {
    format!("`{}`: {}", failure.code.as_str(), failure.message)
}

/// The same with the step that failed, where there is one: by its line in the file of the
/// example, and by its file as well in one that this one uses.
fn failed_in(failure: &Failure, main: &str) -> String {
    let failed = failed(failure);
    match &failure.at {
        Some(at) if *at.file == *main => format!("at line {} with {failed}", at.line),
        Some(at) => format!("at {}:{} with {failed}", at.file, at.line),
        None => format!("with {failed}"),
    }
}

/// Computes the examples of a file, and gives a finding for each that does not hold:
/// its own, and before them those of the files that it uses.
///
/// A host runs no file of which this gives a finding, so a warning is none of them.
pub(crate) fn compute(loaded: &Loaded, source: &str, host: &Host, zone: &dyn Zone) -> Vec<Finding> {
    let mut findings = checked(loaded, source, host, zone);
    findings.retain(Finding::is_error);
    findings
}

/// The same with the warnings about its examples behind them.
pub(crate) fn checked(loaded: &Loaded, source: &str, host: &Host, zone: &dyn Zone) -> Vec<Finding> {
    let lines = Lines::new(source);
    let mut findings = of_used(loaded, &lines, host, zone);
    let times = Times::default();
    for (span, _, bad) in not_held(loaded, host, zone, &times) {
        let mut found = Found::error(Code::BadExample, span, bad.message).nearest(bad.nearest);
        found.hint = bad.hint;
        found.failure = bad.failure;
        findings.push(found.place(&lines));
    }
    for (span, fact) in times.found.take() {
        findings.push(not_given(loaded, span, &fact).place(&lines));
    }
    findings
}

/// The warning of a fact that an example read and did not give, where the fact is a time.
fn not_given(loaded: &Loaded, span: Span, fact: &str) -> Found {
    let field = format!("{{\"{fact}\": time.parse(\"2026-05-01T08:00:00Z\")}}");
    let message = format!(
        "the example reads `{fact}` and does not give it, so the time is 1970-01-01T00:00:00Z, and nearly any other is later"
    );
    let mut of_values = loaded.main().examples.iter();
    let hint = match of_values.any(|example| example.span == span && example.given.is_none()) {
        true => format!("`example VALUE given {field} gives VALUE`"),
        false => format!(
            "`{}` in the record of what it is given",
            &field[1..field.len() - 1]
        ),
    };
    Found::warning(Code::FactNotGiven, span, message).hint(hint)
}

/// The examples of the files that a file uses (RFC 0017, "The language: a file that
/// uses another"): a used file is read with its examples computed, and an error in it
/// is an error of the file that uses it. Each file is computed once, by whatever
/// chain it is reached and however many files use it, with the forms and the rows
/// that the file was loaded into. What does not hold is told where the file is named,
/// or, of a file that only a used file uses, where the `use` stands that first
/// reaches it: one finding for a file, which says how many of its examples do not
/// hold and the first of them.
fn of_used(loaded: &Loaded, lines: &Lines, host: &Host, zone: &dyn Zone) -> Vec<Finding> {
    let forms = loaded.files();
    let main = forms.len() - 1;
    let mut findings = Vec::new();
    // The files whose examples were computed, and those whose own uses were gone to.
    let mut computed = vec![false; main];
    let mut gone = vec![false; main];
    let mut tell = |at: usize, through: &crate::form::UseOf| {
        if computed.get(at).is_none_or(|computed| *computed) {
            return;
        }
        computed[at] = true;
        let bad = not_held(&loaded.used(at), host, zone, &Times::default());
        let Some((
            _,
            first,
            Bad {
                message, failure, ..
            },
        )) = bad.first()
        else {
            return;
        };
        let file = if at == through.form as usize {
            format!("the file `{}`", through.path)
        } else {
            let name = forms[at].name.rsplit(['/', '\\']).next().unwrap_or("");
            format!(
                "the file `{name}`, which is used through `{}`,",
                through.path
            )
        };
        let message = match bad.len() {
            1 => format!(
                "{file} has an example that does not hold, at {}:{}: {message}",
                first.line, first.column
            ),
            count => format!(
                "{file} has {count} examples that do not hold, the first at {}:{}: {message}",
                first.line, first.column
            ),
        };
        let mut found = Found::error(Code::BadExample, through.span, message);
        found.failure.clone_from(failure);
        findings.push(found.place(lines));
    };
    // A file that the file names itself is told of where it is named.
    for used in &forms[main].uses {
        tell(used.form as usize, used);
    }
    // Each of the others, at the `use` that first reaches it. They are gone through
    // in a loop: a file may use as many as its text has room for.
    for used in &forms[main].uses {
        let mut open = vec![used.form as usize];
        while let Some(at) = open.pop() {
            tell(at, used);
            let Some(gone) = gone.get_mut(at) else {
                continue;
            };
            if !std::mem::replace(gone, true) {
                open.extend(forms[at].uses.iter().rev().map(|used| used.form as usize));
            }
        }
    }
    findings
}

/// The examples of the file itself that do not hold: where each stands, and what is
/// wrong with it. `times` gets the facts that they read and that are times which they do not give.
fn not_held(
    loaded: &Loaded,
    host: &Host,
    zone: &dyn Zone,
    times: &Times,
) -> Vec<(Span, Position, Bad)> {
    let units = Some(loaded.units.unwrap_or(UNITS));
    let main = &*loaded.main().name;
    let mut findings = Vec::new();
    let mut near = NEAR_WORK;
    // What is given, and what is wanted, are computed with nothing given.
    let mut nothing = Given::new(None, host, loaded);
    for example in &loaded.main().examples {
        let mut bad = |message: String| {
            findings.push((example.span, example.at, Bad::from(message)));
        };
        let given = match example.given {
            None => None,
            Some(number) => match loaded
                .compute_number(number as usize, units, &mut nothing, zone)
                .value
            {
                Ok(Value::Record(given)) => Some(as_given(given, loaded, number)),
                Ok(other) => {
                    bad(format!(
                        "what the example is given is a record, and this is {}",
                        written(&other)
                    ));
                    continue;
                }
                Err(failure) => {
                    bad(format!(
                        "what the example is given fails with {}",
                        failed(&failure)
                    ));
                    continue;
                }
            },
        };
        let wanted = loaded.compute_number(example.wanted as usize, units, &mut nothing, zone);
        let wanted = match wanted.value {
            Ok(wanted) => wanted,
            Err(failure) => {
                bad(not_said(example.fails, &failure));
                continue;
            }
        };
        let given = given.as_ref();
        let given = given.map(|given| Said::of_example(given, host, &mut near));
        let given = match given.transpose() {
            Ok(given) => given,
            Err(wrong) => {
                findings.push((example.span, example.at, wrong));
                continue;
            }
        };
        let mut facts = Given::new(given.as_ref(), host, loaded);
        facts.times = Some(times);
        times.of.set(example.span);
        let gave = loaded.compute_number(example.value as usize, units, &mut facts, zone);
        if let Some(missed) = facts.missed {
            bad(missed.message.clone());
            continue;
        }
        if example.fails {
            let mut work = Work::new(units, loaded.limits);
            let otherwise = Failing::of(&wanted, &mut near).and_then(|wanted| {
                wanted.held(gave.value.as_ref().map_err(Box::as_ref), main, &mut work)
            });
            if let Err(otherwise) = otherwise {
                findings.push((example.span, example.at, otherwise));
            }
            continue;
        }
        match gave.value {
            Ok(gave) => {
                // Two values whose parts are held more than once may hold more
                // than can be gone through: the comparison has the units of what
                // is worked out, as each of the two had.
                let mut work = Work::new(units, loaded.limits);
                match ops::equal(&gave, &wanted, &mut work) {
                    Ok(true) => {}
                    Ok(false) => bad(format!(
                        "the example gives {}, and not {}",
                        written(&gave),
                        written(&wanted)
                    )),
                    Err(failure) => bad(not_compared(&failure)),
                }
            }
            Err(failure) => {
                let message = format!(
                    "the example fails {}, and was to give {}",
                    failed_in(&failure, main),
                    written(&wanted)
                );
                findings.push((example.span, example.at, Bad::from(message).of(&failure)));
            }
        }
    }
    let of_values = findings.len();
    for example in &loaded.main().action_examples {
        let mut bad = |message: String| {
            findings.push((example.span, example.at, Bad::from(message)));
        };
        let given = loaded.compute_number(example.given as usize, units, &mut nothing, zone);
        let given = match given.value {
            Ok(Value::Record(given)) => as_given(given, loaded, example.given),
            Ok(other) => {
                bad(format!(
                    "what the example is given is a record, and this is {}",
                    written(&other)
                ));
                continue;
            }
            Err(failure) => {
                bad(format!(
                    "what the example is given fails with {}",
                    failed(&failure)
                ));
                continue;
            }
        };
        let wanted = match example.wanted {
            None => None,
            Some(number) => {
                let wanted = loaded.compute_number(number as usize, units, &mut nothing, zone);
                match wanted.value {
                    Ok(wanted) => Some(wanted),
                    Err(failure) => {
                        bad(not_said(example.fails, &failure));
                        continue;
                    }
                }
            }
        };
        let keeps = match example.keeps {
            None => None,
            Some(number) => {
                let keeps = loaded.compute_number(number as usize, units, &mut nothing, zone);
                match keeps.value {
                    Ok(Value::Record(keeps)) => Some(keeps),
                    // The names of the file were held to a written record.
                    Ok(_) => None,
                    Err(failure) => {
                        bad(format!(
                            "what the example is to keep fails with {}",
                            failed(&failure)
                        ));
                        continue;
                    }
                }
            }
        };
        let is_of_file = |name: &str| {
            let mut own = loaded.main().actions.iter();
            own.any(|action| *action.name == *name)
        };
        let must = match &wanted {
            None => Ok(Must::Any),
            Some(wanted) if example.fails => Failing::of(wanted, &mut near).map(Must::Fail),
            // A list is the actions that are used, in order, however the run ends.
            Some(wanted @ Value::List(list)) => wanted_calls(list, host, is_of_file, &mut near)
                .map(|calls| Must::Use(calls, wanted)),
            Some(wanted) => Ok(Must::Give(wanted)),
        };
        let must = match must {
            Ok(must) => must,
            Err(bad) => {
                findings.push((example.span, example.at, bad));
                continue;
            }
        };
        let mut bad = |message: String| {
            findings.push((example.span, example.at, Bad::from(message)));
        };
        // A rule whose condition does not hold, or fails, is not set off.
        let rule = example.rule.map(|rule| &loaded.main().rules[rule as usize]);
        if let Some(message) = rule.and_then(|rule| no_event_of(rule, &given)) {
            bad(message);
            continue;
        }
        let said = match Said::of_example(&given, host, &mut near) {
            Ok(said) => said,
            Err(wrong) => {
                findings.push((example.span, example.at, wrong));
                continue;
            }
        };
        times.of.set(example.span);
        let is_set_off = rule.map_or(Ok(Ok(true)), |rule| {
            set_off(loaded, rule, &said, host, zone, Some(times))
        });
        let outcome = match is_set_off {
            Ok(Ok(true)) => work_out(loaded, example.action, &said, host, zone, Some(times)),
            _ => held_back(),
        };
        let not_set_off = match &is_set_off {
            Ok(Ok(true)) | Err(_) => None,
            Ok(Ok(false)) => Some(Bad::from("the rule is not set off".to_owned())),
            Ok(Err(failure)) => {
                let why = failed(failure);
                let message =
                    format!("the rule is not set off, since its condition fails with {why}");
                Some(Bad::from(message).of(failure))
            }
        };
        if let Some(missed) = is_set_off.err().or(outcome.missed) {
            bad(missed.message.clone());
            continue;
        }
        let mut work = Work::new(units, loaded.limits);
        let of_kept = keeps.and_then(|keeps| {
            let kept = Kept {
                loaded,
                given: &given,
                set: &outcome.kept,
            };
            match kept.held(&keeps, &mut nothing, zone, &mut work) {
                Ok(otherwise) if otherwise.is_empty() => None,
                Ok(otherwise) => {
                    let otherwise = otherwise.join("; ");
                    Some(match (&not_set_off, &outcome.ended) {
                        (Some(not), _) => not.and(": ", &otherwise),
                        // Where the example says no failure, one that came may be why.
                        (None, Err(failure)) if !example.fails => {
                            let why = failed_in(failure, main);
                            Bad::from(format!("{otherwise}; the run failed {why}")).of(failure)
                        }
                        _ => Bad::from(otherwise),
                    })
                }
                Err(bad) => Some(bad),
            }
        });
        let mut tell = |bad: Bad| findings.push((example.span, example.at, bad));
        let was_to = |not: &Bad, what: String| not.and(", and the example was to ", &what);
        match (must, outcome.ended) {
            (Must::Any, _) => {}
            (Must::Fail(failure), ended) => match &not_set_off {
                // A rule that is not set off has not failed.
                Some(not) => tell(was_to(not, format!("fail with {failure}"))),
                None => {
                    let ended = ended.as_ref().map_err(Box::as_ref);
                    if let Err(otherwise) = failure.held(ended, main, &mut work) {
                        tell(otherwise);
                    }
                }
            },
            (Must::Use(calls, wanted), ended) => {
                match (held(&outcome.used, &calls, wanted, &mut work), &not_set_off) {
                    (Ok(None), _) => {}
                    (Ok(Some(_)), Some(not)) => {
                        tell(was_to(not, format!("use {}", written(wanted))));
                    }
                    // What was used before the run failed is not all that the rule would use.
                    (Ok(Some(message)), None) => tell(match &ended {
                        Err(failure) => {
                            let why = failed_in(failure, main);
                            Bad::from(format!("{message}: the run failed {why}")).of(failure)
                        }
                        Ok(_) => Bad::from(message),
                    }),
                    (Err(failure), _) => tell(Bad::from(not_compared(&failure))),
                }
            }
            (Must::Give(wanted), Ok(gave)) => match as_written(&gave, wanted, false, &mut work) {
                Ok(true) => {}
                Ok(false) if let Some(not) = &not_set_off => {
                    tell(was_to(not, format!("give {}", written(wanted))));
                }
                Ok(false) => {
                    let message = format!(
                        "the example gives {}, and not {}",
                        written(&gave),
                        written(wanted)
                    );
                    let hint = keeping::meant(loaded, &gave, wanted);
                    tell(Bad {
                        hint,
                        ..Bad::from(message)
                    });
                }
                Err(failure) => tell(Bad::from(not_compared(&failure))),
            },
            (Must::Give(wanted), Err(failure)) => {
                let message = format!(
                    "the example fails {}, and was to give {}",
                    failed_in(&failure, main),
                    written(wanted)
                );
                tell(Bad::from(message).of(&failure));
            }
        }
        findings.extend(of_kept.map(|bad| (example.span, example.at, bad)));
    }
    say_whose(loaded.main(), &mut findings[of_values..]);
    // In the order of the text: the examples of values were computed first.
    findings.sort_by_key(|(span, _, _)| span.start);
    findings
}

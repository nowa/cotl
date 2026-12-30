//! The rules of a file, as a host sets them off.
//!
//! RFC 0017, "The language: rules". The form holds a rule as two actions that no text
//! can name, each with the event and its name as its arguments: one gives the value of its
//! `when`, and one does what follows, with the waits of `held` and of `every` around
//! it. So a run of a rule is a run as any other, and asks of its host what the run of
//! an action asks. What is the host's alone is said here: which events a rule names,
//! and what happens when it is set off while a run of it goes on.

use crate::about::Spot;
use crate::failure::{Failure, FailureCode, Fallible};
use crate::fits::{bad_arguments, refuses_fields};
use crate::form::{Form, Rule};
use crate::names::listed;
use crate::pack::{Combine, Event};
use crate::tree;
use crate::value::{Record, Text, Value};

/// The most runs that wait their turn, or that go on beside one another, where the
/// `mode` of a rule writes no number.
pub const MODE_WITHOUT_NUMBER: u32 = 10;

/// How many runs of a rule go on beside one another whose head names no `mode`, where the pack
/// of one of its events says `answers`.
pub(crate) const MODE_OF_A_QUESTION: u32 = 64;

/// What happens when a rule is set off while a run of it goes on or waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Nothing: the rule is not set off.
    Single,
    /// That run is ended, as stopped, and a new one begins once its deferred steps
    /// are done.
    Restart,
    /// The new run waits its turn, and at most so many wait. Past that, nothing.
    Queue(u32),
    /// The new run begins beside the others, and at most so many go on. Past that,
    /// nothing.
    Parallel(u32),
}

/// An event that a rule names, with what the rule asks it for.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Watched {
    /// The name of the event.
    pub event: String,
    /// The value that is written after the name, where one is.
    pub asked: Option<Value>,
}

/// The head of a rule: what a host sets it off by.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RuleHead {
    /// The line of the file on which the rule begins.
    pub line: u32,
    /// Its head on one line: `on`, and its events with what each is asked for, as a
    /// file writes them.
    pub said: String,
    /// The events that set it off, in the order of the text.
    pub events: Vec<Watched>,
    /// What happens when it is set off while a run of it goes on or waits. Where its head names
    /// no `mode`, it is [`Mode::Parallel`] with 64 for a rule that watches an event with
    /// answers, and [`Mode::Single`] for any other. An action, which the
    /// host starts, has no such bound, and has `Mode::Parallel(u32::MAX)` here: how many of its
    /// runs go on beside one another is for the host to bound.
    pub mode: Mode,
    /// Whether it has a `when`.
    pub conditional: bool,
    /// Whether it has `held`: its run waits before its steps.
    pub held: bool,
    /// Whether it has `every`: its run does its steps again while its `when` holds.
    pub every: bool,
    /// Whether a run of it may give an answer: its events take one, and it has `=>`, or a
    /// `return` in its own steps whose value is not a written `none`. Another rule works for
    /// itself, and nobody waits for it.
    pub may_answer: bool,
}

/// The heads of the rules of a file, in the order of the text.
pub(crate) fn heads(form: &Form) -> Vec<RuleHead> {
    let line_of = |offset: u32| form.line_starts.partition_point(|&begins| begins <= offset);
    let rules = form.rules.iter();
    rules
        .map(|rule| RuleHead {
            line: line_of(rule.span.start).max(1) as u32,
            said: rule.said.to_string(),
            events: rule
                .triggers
                .iter()
                .map(|trigger| Watched {
                    event: trigger.event.to_string(),
                    asked: trigger.asked.clone(),
                })
                .collect(),
            mode: match rule.mode {
                tree::Mode::Single => Mode::Single,
                tree::Mode::Restart => Mode::Restart,
                tree::Mode::Queue(most) => Mode::Queue(most.unwrap_or(MODE_WITHOUT_NUMBER)),
                tree::Mode::Parallel(most) => Mode::Parallel(most.unwrap_or(MODE_WITHOUT_NUMBER)),
            },
            conditional: rule.when.is_some(),
            held: rule.held,
            every: rule.every,
            may_answer: rule.may_answer,
        })
        .collect()
}

/// The head of an action as that of a rule which no event sets off.
pub(crate) fn head_of_action(form: &Form, name: &str) -> Option<RuleHead> {
    let gives = |of: &&crate::form::Action| *of.name == *name && !of.head.name.starts_with('_');
    let action = form.actions.iter().find(gives)?;
    let line = form
        .line_starts
        .partition_point(|&begins| begins <= action.span.start);
    Some(RuleHead {
        line: line.max(1) as u32,
        said: format!("action {name}"),
        events: Vec::new(),
        mode: Mode::Parallel(u32::MAX),
        conditional: false,
        held: false,
        every: false,
        may_answer: false,
    })
}

/// The arguments of an action of a rule: the event, and its name where the host says it.
pub(crate) fn given(by: Option<&str>, event: Record) -> Record {
    let mut args = Record::default();
    if let Some(name) = by {
        args.set(Text::new("event_name"), Value::text(name));
    }
    args.set(Text::new("event"), Value::Record(event));
    args
}

/// Holds what a run of a rule gave to the answers that its events take, as the
/// reader holds an answer that is written (RFC 0017, "An answer"). `none` is no
/// answer. A record with a text in its field `answer` is an answer: where the events
/// do not take one of that name, or where its other fields are not what the
/// parameters of that answer take, it is `bad_arguments`. Where the events take an
/// answer, any other value is `wrong_kind`. Where they take none, what the run gave
/// goes to no one, and is left as it is.
pub(crate) fn taken(rule: &Rule, gave: &Value) -> Fallible<()> {
    let named = match gave {
        Value::None => return Ok(()),
        Value::Record(record) => match record.get_str("answer") {
            Some(Value::Text(name)) => Some((record, name.as_str())),
            _ => None,
        },
        _ => None,
    };
    let Some((record, name)) = named else {
        return if rule.answers.is_empty() {
            Ok(())
        } else {
            answer_of(gave).map(|_| ())
        };
    };
    let Some(answer) = rule.answers.iter().find(|answer| answer.name == name) else {
        let events: Vec<String> = rule
            .triggers
            .iter()
            .map(|trigger| format!("`{}`", trigger.event))
            .collect();
        let (heard, they) = match events.as_slice() {
            [one] => (format!("the event {one} does"), "it takes"),
            _ => (
                format!("the events {} do", listed(&events, "and")),
                "together they take",
            ),
        };
        let takes: Vec<String> = rule
            .answers
            .iter()
            .map(|answer| format!("`{}`", answer.name))
            .collect();
        let takes = if takes.is_empty() {
            "no answer".to_owned()
        } else {
            listed(&takes, "and")
        };
        return Err(bad_arguments(format!(
            "{heard} not take the answer `{name}`: {they} {takes}"
        )));
    };
    let mut fields = Record::default();
    for (field, value) in record.iter() {
        if field.as_str() != "answer" {
            fields.set(field.clone(), value.clone());
        }
    }
    let words = format!("the answer `{name}`");
    let at = Spot::Said {
        words: &words,
        name: &answer.name,
    };
    refuses_fields(&answer.params, &fields, &at).map_or(Ok(()), |misfit| Err(misfit.failure()))
}

/// What a run of a rule gave, as an answer: `None` where it answered nothing, which
/// `none` is. An answer is a record with the name of the answer in its field `answer`;
/// any other value is a failure, `wrong_kind`.
pub fn answer_of(gave: &Value) -> Fallible<Option<&Record>> {
    match gave {
        Value::None => Ok(None),
        Value::Record(record) if matches!(record.get_str("answer"), Some(Value::Text(_))) => {
            Ok(Some(record))
        }
        other => Err(Failure::by_language(
            FailureCode::WrongKind,
            format!(
                "a rule answers with an answer of its event or with `none`, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

impl Event {
    /// The name of the event.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the event takes an answer.
    pub fn takes_answers(&self) -> bool {
        !self.answers.is_empty()
    }

    /// The field that lists what has changed since the last such event, where the pack
    /// says so with `gathers`.
    pub fn gathers(&self) -> Option<&str> {
        self.gathers.as_deref()
    }

    /// The seconds for which a host waits for the answers of the rules, where the
    /// pack says so.
    pub fn within(&self) -> Option<f64> {
        self.within
    }

    /// Joins the answers of the rules of this event, each with the place of its rule
    /// in the order of the files and of the lines: the answer that counts, by its
    /// place, or `None` where nothing was answered. With `"first"` it is the first
    /// rule's; with a list, the answer whose name stands earliest in the list, and
    /// among the rules that gave that one, the first. An answer whose name the list
    /// does not hold counts after all that it holds.
    pub fn joined<'a>(
        &self,
        answers: impl IntoIterator<Item = (usize, &'a Record)>,
    ) -> Option<usize> {
        let rank = |answer: &Record| match (&self.combine, answer.get_str("answer")) {
            (Combine::Order(names), Some(Value::Text(name))) => names
                .iter()
                .position(|of| of.as_str() == name.as_str())
                .unwrap_or(names.len()),
            _ => 0,
        };
        let ranked = answers
            .into_iter()
            .map(|(place, answer)| (rank(answer), place));
        ranked.min().map(|(_, place)| place)
    }

    /// Whether the event's answer is that of the first rule that answers, in the
    /// order of the files and of the lines: with `"first"`.
    pub fn takes_the_first(&self) -> bool {
        matches!(self.combine, Combine::First)
    }

    /// Whether an answer decides the event whatever the other rules give: with a
    /// list, the answer whose name stands first in it. With `"first"`, none does by
    /// its name.
    pub fn decides(&self, answer: &Record) -> bool {
        match (&self.combine, answer.get_str("answer")) {
            (Combine::Order(names), Some(Value::Text(name))) => names
                .first()
                .is_some_and(|first| first.as_str() == name.as_str()),
            _ => false,
        }
    }
}

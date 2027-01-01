//! Where a build checks itself, the engine is held against the reference.
//!
//! What the engine computes is computed by the reference as well, with the answers that
//! the host gave the first time, and the two must give the same value or the same
//! failure, ask the host for the same things in the same order, and count the same
//! units. A difference ends the program there: it is a fault of this crate, and no file
//! is to be run by an engine that reads it otherwise than the specification does.

use crate::tables::HashSet;

use crate::Computed;
use crate::failure::{Failure, FailureCode, Fallible};
use crate::reference::{Act, Facts};
use crate::run::{Needs, Reply};
use crate::span::Origin;
use crate::value::{Record, Value};

/// What was asked of the host, with what it gave: a fact, a kept value that was
/// read, or one that was set.
enum Asked {
    Fact {
        name: String,
        args: Vec<Value>,
        gave: Fallible<Value>,
    },
    FactOfFile {
        name: String,
        gave: Fallible<Value>,
    },
    Kept {
        name: String,
        gave: Option<Value>,
    },
    Past {
        name: String,
        gave: Option<u64>,
    },
    Keep {
        name: String,
        value: Value,
        size: u64,
        gave: Fallible<()>,
    },
    NextElement {
        stream: u32,
        gave: Option<Reply>,
    },
    Act {
        act: Used,
        gave: Option<Fallible<Value>>,
    },
}

/// A use of an action that the host was asked to do at once.
struct Used {
    action: String,
    args: Record,
    at: Origin,
    deferred: bool,
}

impl Used {
    fn of(act: &Act<'_>) -> Self {
        Self {
            action: act.action().to_owned(),
            args: act.args(),
            at: act.at(),
            deferred: act.is_deferred(),
        }
    }

    fn said(&self) -> String {
        let put_off = if self.deferred { ", put off" } else { "" };
        let (action, args, at) = (&self.action, &self.args, &self.at);
        format!("the action `{action}` with {args:?} at {at:?}{put_off}")
    }

    fn is(&self, other: &Self) -> bool {
        let held = |used: &Self| Value::Record(used.args.clone());
        self.action == other.action
            && self.at == other.at
            && self.deferred == other.deferred
            && same(&held(self), &held(other))
    }
}

impl Asked {
    /// What it is, for a person who reads why the two differ.
    fn said(&self) -> String {
        match self {
            Self::Fact { name, args, .. } => format!("the fact `{name}` with {args:?}"),
            Self::FactOfFile { name, .. } => format!("the fact `{name}`"),
            Self::Kept { name, .. } => format!("the kept value `{name}`"),
            Self::Past { name, .. } => format!("what the kept value `{name}` counts as"),
            Self::Keep { name, value, .. } => format!("to keep {value:?} as `{name}`"),
            Self::NextElement { stream, .. } => format!("the next element of the stream {stream}"),
            Self::Act { act, .. } => act.said(),
        }
    }
}

/// The facts of a host, with every fact that is asked for written down.
pub(crate) struct Told<'a> {
    facts: &'a mut dyn Facts,
    asked: Vec<Asked>,
}

impl<'a> Told<'a> {
    pub(crate) fn new(facts: &'a mut dyn Facts) -> Self {
        Self {
            facts,
            asked: Vec::new(),
        }
    }

    /// The facts themselves, for a build that does not check itself.
    pub(crate) fn facts(&mut self) -> &mut dyn Facts {
        self.facts
    }

    /// What was asked, to be asked again in the same order.
    pub(crate) fn again(self) -> Again {
        Again {
            asked: self.asked,
            next: 0,
        }
    }
}

impl Facts for Told<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let gave = self.facts.fact(name, args);
        self.asked.push(Asked::Fact {
            name: name.to_owned(),
            args: args.to_vec(),
            gave: gave.clone(),
        });
        gave
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        let gave = self.facts.fact_of_file(file, name);
        self.asked.push(Asked::FactOfFile {
            name: format!("{file}: {name}"),
            gave: gave.clone(),
        });
        gave
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        let gave = self.facts.kept(file, name);
        self.asked.push(Asked::Kept {
            name: format!("{file}: {name}"),
            gave: gave.clone(),
        });
        gave
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        let gave = self.facts.kept_past(file, name);
        self.asked.push(Asked::Past {
            name: format!("{file}: {name}"),
            gave,
        });
        gave
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let gave = self.facts.keep(file, name, value.clone(), size);
        self.asked.push(Asked::Keep {
            name: format!("{file}: {name}"),
            value,
            size,
            gave: gave.clone(),
        });
        gave
    }

    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        let gave = self.facts.next_element(stream);
        self.asked.push(Asked::NextElement {
            stream,
            gave: gave.clone(),
        });
        gave
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        let gave = self.facts.act(act);
        self.asked.push(Asked::Act {
            act: Used::of(act),
            gave: gave.clone(),
        });
        gave
    }
}

/// The facts that were asked for the first time, each given again as the host gave it.
pub(crate) struct Again {
    asked: Vec<Asked>,
    next: usize,
}

impl Again {
    /// Every fact that was asked for the first time was asked for again.
    pub(crate) fn ended(&self) {
        assert!(
            self.next == self.asked.len(),
            "the engine and the reference differ in how many facts they ask for\nthe engine asked for {}, and the reference for {}",
            self.asked.len(),
            self.next
        );
    }
}

impl Again {
    /// What the engine asked for where the reference asks for something.
    fn asked(&mut self, what: &dyn Fn() -> String) -> &Asked {
        let Some(asked) = self.asked.get(self.next) else {
            panic!(
                "the engine and the reference differ in how many facts they ask for\nthe reference asks for {}, and the engine asked for no more",
                what()
            );
        };
        self.next += 1;
        asked
    }
}

/// The engine and the reference asked the host for two things.
fn differ(asked: &Asked, what: String) -> ! {
    panic!(
        "the engine and the reference differ in what they ask the host for\nthe engine asked for {}, and the reference for {what}",
        asked.said()
    )
}

impl Facts for Again {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let what = || format!("the fact `{name}` with {args:?}");
        match self.asked(&what) {
            Asked::Fact {
                name: asked,
                args: with,
                gave,
            } if asked == name
                && with.len() == args.len()
                && with.iter().zip(args).all(|(one, other)| same(one, other)) =>
            {
                gave.clone()
            }
            asked => differ(asked, what()),
        }
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        let named = format!("{file}: {name}");
        let what = || format!("the fact `{named}`");
        match self.asked(&what) {
            Asked::FactOfFile { name: asked, gave } if *asked == named => gave.clone(),
            asked => differ(asked, what()),
        }
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        let named = format!("{file}: {name}");
        let what = || format!("the kept value `{named}`");
        match self.asked(&what) {
            Asked::Kept { name: asked, gave } if *asked == named => gave.clone(),
            asked => differ(asked, what()),
        }
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        let named = format!("{file}: {name}");
        let what = || format!("what the kept value `{named}` counts as");
        match self.asked(&what) {
            Asked::Past { name: asked, gave } if *asked == named => *gave,
            asked => differ(asked, what()),
        }
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let named = format!("{file}: {name}");
        let what = || format!("to keep {value:?} as `{named}`");
        match self.asked(&what) {
            Asked::Keep {
                name: asked,
                value: kept,
                size: counted,
                gave,
            } if *asked == named && same(kept, &value) && *counted == size => gave.clone(),
            asked => differ(asked, what()),
        }
    }

    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        let what = || format!("the next element of the stream {stream}");
        match self.asked(&what) {
            Asked::NextElement {
                stream: asked,
                gave,
            } if *asked == stream => gave.clone(),
            asked => differ(asked, what()),
        }
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        let used = Used::of(act);
        let what = || used.said();
        match self.asked(&what) {
            Asked::Act { act: asked, gave } if asked.is(&used) => gave.clone(),
            asked => differ(asked, what()),
        }
    }
}

/// Whether two values are the same: of one kind, and equal. An `int` and a `num` of
/// the same size are equal to `==`, and are not the same here. The values are gone
/// through with a list of what is still to compare, since they may be as deep as a file
/// can make them.
///
/// A value may hold a text, a list or a record in more than one place. Two such that
/// were compared once are not compared again, so the time follows what the values
/// hold, and not what they would be written out as.
pub(crate) fn same(one: &Value, other: &Value) -> bool {
    let mut open = vec![(one, other)];
    let mut compared: HashSet<(usize, usize)> = HashSet::default();
    while let Some((one, other)) = open.pop() {
        if let (Some(here), Some(there)) = (one.shared_place(), other.shared_place())
            && (here == there || !compared.insert((here, there)))
        {
            continue;
        }
        match (one, other) {
            (Value::List(one), Value::List(other)) => {
                if one.len() != other.len() {
                    return false;
                }
                open.extend(one.iter().zip(other.iter()));
            }
            (Value::Record(one), Value::Record(other)) => {
                if one.len() != other.len() {
                    return false;
                }
                for ((name, value), (other_name, other_value)) in one.iter().zip(other.iter()) {
                    if name != other_name {
                        return false;
                    }
                    open.push((value, other_value));
                }
            }
            _ => {
                if one.kind() != other.kind() || !one.same_plain(other) {
                    return false;
                }
            }
        }
    }
    true
}

/// Whether two failures are the same.
pub(crate) fn same_failure(one: &Failure, other: &Failure) -> bool {
    one.code == other.code
        && one.message == other.message
        && one.is_final == other.is_final
        // The engine counts the units of several nodes at once, so where the work
        // passes a limit it may be in the step before or after the one that the
        // reference is in: of a limit, the place is not held to the step.
        && (one.at == other.at || one.code == FailureCode::Limit)
        && same(&one.result, &other.result)
        && one.by == other.by
        && one.about == other.about
}

/// Whether two values, or the failures in their places, are the same.
pub(crate) fn same_given(one: &Fallible<Value>, other: &Fallible<Value>) -> bool {
    match (one, other) {
        (Ok(one), Ok(other)) => same(one, other),
        (Err(one), Err(other)) => same_failure(one, other),
        _ => false,
    }
}

/// Whether the condition of a rule holds is what a run of it says, and its units are those
/// of the run.
pub(crate) fn same_condition(at_once: (&Fallible<bool>, u64), by_run: (&Fallible<bool>, u64)) {
    let same = match (at_once.0, by_run.0) {
        (Ok(one), Ok(other)) => one == other,
        (Err(one), Err(other)) => same_failure(one, other),
        _ => false,
    };
    assert!(
        same && at_once.1 == by_run.1,
        "the condition of a rule and a run of it differ: {at_once:?} and {by_run:?}"
    );
}

/// What the engine computed is what the reference computed.
pub(crate) fn same_computed(name: &str, engine: &Computed, reference: &Computed) {
    assert!(
        same_given(&engine.value, &reference.value),
        "the engine and the reference differ in what a `let` gives\n`{name}`: the engine gave {:?}\nand the reference {:?}",
        engine.value,
        reference.value
    );
    assert!(
        engine.units == reference.units,
        "the engine and the reference differ in the units of a `let`\n`{name}`: the engine counted {}, and the reference {} ({:?})",
        engine.units,
        reference.units,
        reference.value
    );
}

/// What is written down of a run by the engine is what is written of the same run by the
/// reference.
pub(crate) fn same_written(engine: Option<&Value>, reference: Option<&Value>) {
    let is_same = match (engine, reference) {
        (Some(engine), Some(reference)) => same(engine, reference),
        (engine, reference) => engine.is_none() && reference.is_none(),
    };
    assert!(
        is_same,
        "the engine and the reference differ in what is written down of a run\nthe engine: {engine:?}\nand the reference: {reference:?}"
    );
}

/// What a run by the engine needs of its host, or how it ended, is what the same run
/// by the reference needs, or how that ended.
pub(crate) fn same_needs(engine: &Needs, reference: &Needs) {
    let same = match (engine, reference) {
        (
            Needs::Call {
                id,
                action,
                args,
                at,
                apart,
                deferred,
            },
            Needs::Call {
                id: other_id,
                action: other_action,
                args: other_args,
                at: other_at,
                apart: other_apart,
                deferred: other_deferred,
            },
        ) => {
            id == other_id
                && at == other_at
                && action == other_action
                && apart == other_apart
                && deferred == other_deferred
                && same(
                    &Value::Record(args.clone()),
                    &Value::Record(other_args.clone()),
                )
        }
        (
            Needs::Wait { id, time, again },
            Needs::Wait {
                id: other_id,
                time: other_time,
                again: other_again,
            },
        ) => id == other_id && time == other_time && again == other_again,
        (
            Needs::Until { id, limit, again },
            Needs::Until {
                id: other_id,
                limit: other_limit,
                again: other_again,
            },
        ) => id == other_id && limit == other_limit && again == other_again,
        (
            Needs::Next { id, stream, opens },
            Needs::Next {
                id: other_id,
                stream: other_stream,
                opens: other_opens,
            },
        ) => {
            id == other_id
                && stream == other_stream
                && match (opens, other_opens) {
                    (None, None) => true,
                    (Some((fact, args)), Some((other_fact, other_args))) => {
                        fact == other_fact
                            && args.len() == other_args.len()
                            && args
                                .iter()
                                .zip(other_args)
                                .all(|(one, other)| same(one, other))
                    }
                    _ => false,
                }
        }
        (
            Needs::Close { id, stream },
            Needs::Close {
                id: other_id,
                stream: other_stream,
            },
        ) => id == other_id && stream == other_stream,
        (
            Needs::Use { id, of },
            Needs::Use {
                id: other_id,
                of: other,
            },
        ) => id == other_id && of == other,
        (Needs::Answers, Needs::Answers) | (Needs::Stopped, Needs::Stopped) => true,
        (Needs::Done(value), Needs::Done(other)) => same(value, other),
        (Needs::Failed(failure), Needs::Failed(other)) => same_failure(failure, other),
        _ => false,
    };
    assert!(
        same,
        "the engine and the reference differ in what a run needs\nby the engine it came to {engine:?}\nand by the reference to {reference:?}"
    );
}

/// The units and the calls that a run by the engine has counted are those that the
/// same run by the reference has counted.
pub(crate) fn same_counts(engine: (u64, u64), reference: (u64, u64), needs: &Needs) {
    assert!(
        engine == reference,
        "the engine and the reference differ in what a run counted\nby the engine {} units and {} calls, and by the reference {} and {} ({needs:?})",
        engine.0,
        engine.1,
        reference.0,
        reference.1
    );
}

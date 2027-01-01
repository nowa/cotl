//! What is written down of steps that wait, and the steps made of it again (RFC 0017,
//! "The language: rules", a run that waits).
//!
//! A host that keeps writes a run down where it waits for a time, or for the answer to
//! a call that outlasts the host, so that it goes on when the host starts again. What
//! is written is in terms of the text: each use of an action that the run is inside,
//! the outermost first, with the names of the text and their values, and what is open
//! in it that holds something, each by the line and the column of its step. A `for`
//! holds what it goes through and how far it has come, a call its tries and what it was
//! given, and the last of them is the step at which the use waits.
//!
//! A block, an `if` and a `while` hold nothing: they follow from where the innermost
//! step stands in the text. So do the steps that a block has put off, which are the
//! `defer`s that stand in it before that place.
//!
//! Nothing of this names a block, a slot or a step by its number. So a build that
//! makes another form of the same text reads what an earlier one wrote, and a text
//! that is no longer the same is found out where a line holds no such step.

use crate::tables::HashMap;

use super::{
    Awaiting, Calling, Doing, Frame, Given, InRow, Looping, Machine, Open, StepAt, Through, Waits,
};
use crate::about::Spot;
use crate::engine::{Pass, Passing, Places};
use crate::fits;
use crate::form::{Action, BlockAt, Callee, Else, Form, PackAction, Step};
use crate::functions::Numbers;
use crate::span::Origin;
use crate::value::{self, Duration, List, Record, Value};

/// What steps that were made again wait for: the host answers it as it answers what a
/// run asks, with the number.
#[derive(Clone, Debug)]
pub enum Waiting {
    /// A time: a `wait`, the wait of a rule's `every` where `again` is set, or the
    /// time between two tries of a call. The host answers [`crate::Reply::Go`] when
    /// it has passed.
    #[non_exhaustive]
    Time {
        /// The number of what is asked.
        id: u32,
        /// Whether it is the wait of `every`.
        again: bool,
        /// How long it is to be in all, where that is known: [`crate::Run::save`] says it
        /// in its text, and [`crate::Run::written`] leaves it to the host. How much of it
        /// is left the host knows by when the run began to wait.
        time: Option<Duration>,
    },
    /// A `wait until`, or the `held` of a rule: the host answers as it answers
    /// [`crate::Needs::Until`], with the limit counted from when the step began.
    #[non_exhaustive]
    Until {
        /// The number of what is asked.
        id: u32,
        /// The limit of the step.
        limit: Duration,
    },
    /// The answer to a use of an action of a pack that a host before this one was
    /// asked for. It is not asked for anew: this host finds out what became of it, by
    /// the name that it gave the call and kept with the run, and answers with
    /// [`crate::Reply::Gave`] or [`crate::Reply::Failed`]. A call that was not begun
    /// it begins now, with these arguments. Where it cannot tell whether the call was
    /// done, it answers with a failure that has the code `lost` and is final, so that
    /// no `retry` does the call a second time.
    #[non_exhaustive]
    Call {
        /// The number of what is asked.
        id: u32,
        /// The name of the action.
        action: std::sync::Arc<str>,
        /// Its arguments, as they were computed when the call was asked for.
        args: Record,
        /// The step that uses it.
        at: Origin,
    },
}

/// The number under which steps that were made again wait: they have asked for
/// nothing else.
const ASKED: u32 = 0;

/// Where something stands in the text: its line, and the byte of that line at which
/// it begins, both counted from 1.
pub(crate) fn stands(form: &Form, offset: u32) -> (i64, i64) {
    let line = form.line_starts.partition_point(|&begins| begins <= offset);
    let begins = line.checked_sub(1).and_then(|at| form.line_starts.get(at));
    let begins = begins.copied().unwrap_or(0);
    (line as i64, i64::from(offset.saturating_sub(begins)) + 1)
}

fn stands_at(form: &Form, at: StepAt) -> Option<(i64, i64)> {
    let span = form.blocks.get(at.0 as usize)?.spans.get(at.1 as usize)?;
    Some(stands(form, span.start))
}

/// What is written of something that is open: the word of its step, and where the
/// step stands.
fn entry(step: &str, form: &Form, at: StepAt) -> Option<Record> {
    let (line, column) = stands_at(form, at)?;
    let mut entry = Record::default();
    entry.set("step".into(), Value::text(step));
    entry.set("line".into(), Value::Int(line));
    entry.set("column".into(), Value::Int(column));
    Some(entry)
}

fn of_loop(entry: &mut Record, looping: &Looping) {
    entry.set("list".into(), looping.through.listed());
    entry.set("next".into(), Value::Int(looping.next as i64));
    entry.set("done".into(), Value::Int(looping.done));
    entry.set("take".into(), looping.take.map_or(Value::None, Value::Int));
}

/// What is written of a use of an action of a pack that is answered or tried again later.
fn of_call(form: &Form, at: StepAt, waits: &str) -> Option<Record> {
    let mut entry = entry("call", form, at)?;
    entry.set("waits".into(), Value::text(waits));
    // The action of a pack is the host's, and the host may have another under the name when
    // the run goes on.
    if let ("retry" | "answer", Some(action)) = (waits, pack_action(form, at)) {
        entry.set("action".into(), Value::text(&*action.name));
        entry.set("pack".into(), Value::text(&*action.pack));
    }
    Some(entry)
}

/// A `for` of a row that has stopped in the middle of it, as the steps have one.
fn looping_of(pass: &Pass, places: &Places<'_>) -> Option<Looping> {
    let (through, next) = match pass.through {
        Passing::List { list, next } => {
            let through = Through::Value(places.value(list)?.clone());
            (through, usize::try_from(places.int(next)?).ok()?)
        }
        Passing::Numbers(first) => {
            let [number, step, _, from, count] = [0, 1, 2, 3, 4].map(|at| places.int(first + at));
            let (from, step) = (from?, step?);
            let count = usize::try_from(count?).ok()?;
            // The steps are done for an element, so one was gone through at least. The number
            // after the last may be past an `int`, and is any number then: where the place that
            // it would have is none between the first and the last, all of them were.
            let gone = i128::from(number?) - i128::from(from);
            let next = usize::try_from(gone.checked_div(i128::from(step))?).ok();
            let next = next.filter(|next| (1..count).contains(next));
            let numbers = Numbers { from, step, count };
            (Through::Numbers(numbers), next.unwrap_or(count))
        }
    };
    Some(Looping {
        at: (pass.block, pass.step),
        through,
        next,
        // Without a filter and a `take`, the steps are done for each element.
        done: places.int(pass.done).unwrap_or(next as i64),
        take: places.int(pass.take),
    })
}

/// What is written of a row that has stopped at a use of an action of a pack: each `for` that
/// the use stands in, and the use.
fn of_row(form: &Form, row: &InRow, places: &Places<'_>, open: &mut Vec<Value>) -> Option<()> {
    let ask = places.ask(row.ask)?;
    for pass in places.passes(ask) {
        let looping = looping_of(pass, places)?;
        let mut entry = entry("for", form, looping.at)?;
        of_loop(&mut entry, &looping);
        open.push(Value::Record(entry));
    }
    let mut entry = of_call(form, (ask.block, ask.step), "answer")?;
    entry.set("tries".into(), Value::Int(0));
    entry.set("each".into(), Value::None);
    entry.set("given".into(), Value::Record(row.args.clone()?));
    open.push(Value::Record(entry));
    Some(())
}

/// The blocks that a block has put off by the time its step with this number is next:
/// those of the `defer`s that stand before it.
fn put_off(form: &Form, block: BlockAt, next: usize) -> Vec<BlockAt> {
    let steps = form
        .blocks
        .get(block as usize)
        .map(|block| &block.steps[..]);
    let before = steps.unwrap_or(&[]).iter().take(next);
    before
        .filter_map(|step| match step {
            Step::Defer(block) => Some(*block),
            _ => None,
        })
        .collect()
}

/// The blocks that stand directly in a step, each with whether it is the block after
/// the `else` of the step.
fn inside(step: &Step) -> Vec<(BlockAt, bool)> {
    match step {
        Step::If { arms, otherwise } => {
            let arms = arms.iter().map(|(_, block)| (*block, false));
            arms.chain(otherwise.map(|block| (block, false))).collect()
        }
        Step::For { block, .. } | Step::ForStream { block, .. } | Step::While { block, .. } => {
            vec![(*block, false)]
        }
        Step::Defer(block) => vec![(*block, false)],
        Step::Call(call) => match call.otherwise {
            Some(Else::Steps { block, .. }) => vec![(block, true)],
            _ => Vec::new(),
        },
        Step::WaitUntil {
            otherwise: Some(Else::Steps { block, .. }),
            ..
        } => vec![(*block, true)],
        _ => Vec::new(),
    }
}

/// For each block of an action but its first, the step that it stands in.
fn parents(form: &Form, root: BlockAt) -> HashMap<BlockAt, StepAt> {
    let mut parents = HashMap::default();
    let mut open = vec![root];
    while let Some(block) = open.pop() {
        let Some(of) = form.blocks.get(block as usize) else {
            continue;
        };
        for (number, step) in of.steps.iter().enumerate() {
            for (child, _) in inside(step) {
                // A block stands in one step: one that was seen is not gone into again.
                if child != root && parents.insert(child, (block, number as u32)).is_none() {
                    open.push(child);
                }
            }
        }
    }
    parents
}

/// The names that a use has where it waits, by their slots: those that the steps after that
/// may read. What a block has given that has ended is nothing any more, though its slot may
/// hold the value still: the text may lose such a name while the run is written down.
fn given_names(
    form: &Form,
    action: &Action,
    frame: &Frame,
    places: Option<Places<'_>>,
) -> Option<Vec<bool>> {
    let mut given = vec![false; frame.slots.len()];
    given
        .iter_mut()
        .take(action.params.len())
        .for_each(|of| *of = true);
    let mut outside: Option<&Step> = None;
    for (at, doing) in frame.doing.iter().enumerate() {
        let Doing::Block(of) = doing else {
            continue;
        };
        // In the block after an `else` there is `failed`.
        let otherwise = match outside {
            Some(Step::Call(call)) => call.otherwise.as_ref(),
            Some(Step::WaitUntil { otherwise, .. }) => otherwise.as_ref(),
            _ => None,
        };
        if let Some(Else::Steps { failed, .. }) = otherwise {
            *given.get_mut(*failed as usize)? = true;
        }
        let now = (of.block, u32::try_from(of.next.checked_sub(1)?).ok()?);
        until(form, now, &mut given)?;
        outside = form.blocks[now.0 as usize].steps.get(now.1 as usize);
        if let Some(Doing::Row(row)) = frame.doing.get(at + 1) {
            // Which blocks are open inside a loop that has a row follows from the text.
            let ask = places.as_ref()?.ask(row.ask)?;
            let &[(body, _)] = &inside(form.blocks[now.0 as usize].steps.get(now.1 as usize)?)[..]
            else {
                return None;
            };
            let parents = parents(form, body);
            let mut steps = vec![(ask.block, ask.step)];
            while let Some(&(block, _)) = steps.last().filter(|step| step.0 != body) {
                steps.push(*parents.get(&block)?);
            }
            for step in steps.into_iter().rev() {
                until(form, step, &mut given)?;
            }
        }
    }
    Some(given)
}

/// Adds the names that the steps of a block give before one of them, and those that this one
/// gives to the steps inside it.
fn until(form: &Form, (block, step): StepAt, given: &mut [bool]) -> Option<()> {
    let steps = &form.blocks.get(block as usize)?.steps;
    for before in steps.get(..step as usize)? {
        match before {
            Step::Let { slot, .. } => *given.get_mut(*slot as usize)? = true,
            Step::Call(call) => {
                if let Some(slot) = call.result {
                    *given.get_mut(slot as usize)? = true;
                }
            }
            _ => {}
        }
    }
    match steps.get(step as usize)? {
        Step::For { slot, .. } | Step::ForStream { slot, .. } => {
            *given.get_mut(*slot as usize)? = true;
        }
        Step::Call(call) => {
            if let Some(each) = &call.each {
                *given.get_mut(each.slot as usize)? = true;
            }
        }
        _ => {}
    }
    Some(())
}

/// The word under which a step is written where a use waits at it.
fn word_of(step: &Step) -> Option<&'static str> {
    match step {
        Step::Wait(_) => Some("wait"),
        Step::Every(_) => Some("every"),
        Step::WaitUntil { .. } => Some("wait until"),
        Step::Call(_) => Some("call"),
        Step::For { .. } => Some("for"),
        _ => None,
    }
}

impl Machine {
    /// What is written down of steps that wait for a time or for one answer, and for
    /// nothing else: a list with one record for each use of an action that they are
    /// inside, the outermost first. `None` where the steps are no such steps: they
    /// have ended or are being ended, they await a stream or uses beside one another,
    /// or they stand in something that was put off or in a stream's `for`.
    pub(crate) fn written(&self, forms: &[Form], places: Option<Places<'_>>) -> Option<Value> {
        let whole = self.closing.is_empty()
            && self.closes.is_none()
            && self.ended.is_none()
            && self.ended_below == 0;
        let plain = !(self.is_use || self.in_defer || self.stopped || self.limited || self.reached);
        if !(whole && plain) {
            return None;
        }
        let last = self.frames.len().checked_sub(1)?;
        let mut uses = Vec::with_capacity(self.frames.len());
        for (number, frame) in self.frames.iter().enumerate() {
            uses.push(Value::Record(of_use(forms, frame, number == last, places)?));
        }
        Some(Value::list(uses))
    }

    /// What steps wait for, where it is a time or the answer to one call.
    /// `time` is how long it waits, where that is a time.
    pub(crate) fn waiting(
        &self,
        forms: &[Form],
        places: Option<Places<'_>>,
        time: Option<Duration>,
    ) -> Option<Waiting> {
        let frame = self.frames.last()?;
        // A use of an action of a pack that is not answered.
        let answer = |id: u32, at: StepAt, args: &Record| {
            let form = forms.get(frame.form as usize)?;
            args.hand_over();
            Some(Waiting::Call {
                id,
                action: pack_action(form, at)?.name.clone(),
                args: args.clone(),
                at: form.origin(at),
            })
        };
        match frame.doing.last()? {
            Doing::Row(InRow {
                id,
                ask,
                args: Some(args),
                ..
            }) => {
                let ask = places.as_ref()?.ask(*ask)?;
                answer(*id, (ask.block, ask.step), args)
            }
            Doing::Wait { id, anew, .. } => Some(Waiting::Time {
                id: *id,
                again: *anew,
                time,
            }),
            Doing::Until(Awaiting {
                asked: Some(id),
                limit,
                ..
            }) => Some(Waiting::Until {
                id: *id,
                limit: *limit,
            }),
            Doing::Call(Calling {
                waits: Waits::Pause { id, .. },
                beside: None,
                ..
            }) => Some(Waiting::Time {
                id: *id,
                again: false,
                time,
            }),
            Doing::Call(Calling {
                at,
                waits: Waits::Answer(id),
                given: Some(Given::OfPack(args)),
                beside: None,
                ..
            }) => answer(*id, *at, args),
            _ => None,
        }
    }

    /// The steps that were written down, made again against the files as they are
    /// loaded now: `action` is the action of the outermost use, in the file itself.
    /// They wait as they waited, for what has the number that [`Machine::waiting`]
    /// says. What is wrong is told in a few words: the text has no such step any
    /// more, what was written is not what this writes, or the run stands deeper than `deepest`,
    /// the most that the place lets stand inside one another.
    pub(crate) fn resumed(
        forms: &[Form],
        action: u32,
        written: &Value,
        deepest: u32,
    ) -> Result<Self, String> {
        // All that the run holds now came from the host, which may keep what it gave.
        written.hand_over();
        let Value::List(uses) = written else {
            return Err("the uses of the run are no list".to_owned());
        };
        if uses.is_empty() {
            return Err("the run is inside no use of an action".to_owned());
        }
        if uses.len() as u64 > u64::from(deepest) {
            return Err(format!(
                "the actions of the run stand {} deep inside one another, and {deepest} deep at most here",
                uses.len()
            ));
        }
        let mut at = (forms.len().saturating_sub(1) as u32, action);
        let mut frames = Vec::with_capacity(uses.len());
        for number in 0..uses.len() {
            let Some(Value::Record(of)) = uses.get(number) else {
                return Err("a use of the run is no record".to_owned());
            };
            let innermost = number + 1 == uses.len();
            let (frame, uses_next) = use_of(forms, at, &of, innermost)?;
            frames.push(frame);
            match uses_next {
                Some(next) => at = next,
                None if innermost => {}
                None => return Err("a use of the run uses no action of a file".to_owned()),
            }
        }
        let mut machine = Self::new(0, 0, Vec::new(), 1);
        machine.frames = frames;
        Ok(machine)
    }
}

/// What is written of one use.
fn of_use(forms: &[Form], frame: &Frame, last: bool, places: Option<Places<'_>>) -> Option<Record> {
    let form = forms.get(frame.form as usize)?;
    let Some(Doing::Block(first)) = frame.doing.first() else {
        return None;
    };
    let action = form.actions.iter().find(|of| of.block == first.block)?;
    let mut open = Vec::new();
    let count = frame.doing.len();
    for (at, doing) in frame.doing.iter().enumerate() {
        let innermost = at + 1 == count;
        match doing {
            Doing::Block(of) => {
                // Nothing waits at a block, in one that is being left, or in one that
                // was put off. What the block has put off follows from the text.
                let plain = of.leaving.is_none() && !of.is_deferred && !innermost;
                if !plain || of.deferred != put_off(form, of.block, of.next) {
                    return None;
                }
            }
            Doing::While(_) if !innermost => {}
            Doing::Row(row) if innermost && last => {
                of_row(form, row, places.as_ref()?, &mut open)?;
            }
            Doing::For(looping) if !innermost => {
                let mut entry = entry("for", form, looping.at)?;
                of_loop(&mut entry, looping);
                open.push(Value::Record(entry));
            }
            Doing::Call(calling) if calling.beside.is_none() => {
                let waits = match (&calling.waits, innermost, last) {
                    (Waits::Else, false, _) => "else",
                    (Waits::Action, true, false) => "use",
                    (Waits::Pause { rests: true, .. }, true, true) => "retry",
                    (Waits::Answer(_), true, true) => "answer",
                    _ => return None,
                };
                let mut entry = of_call(form, calling.at, waits)?;
                entry.set("tries".into(), Value::Int(i64::from(calling.tries)));
                let each = calling.each.as_ref().map(|(looping, gave)| {
                    let mut each = Record::default();
                    of_loop(&mut each, looping);
                    each.set("gave".into(), Value::list(gave.clone()));
                    Value::Record(each)
                });
                entry.set("each".into(), each.unwrap_or(Value::None));
                let given = match &calling.given {
                    Some(Given::OfPack(args)) => Value::Record(args.clone()),
                    Some(Given::OfFile(args)) => Value::list(args.clone()),
                    None => Value::None,
                };
                entry.set("given".into(), given);
                open.push(Value::Record(entry));
            }
            Doing::Until(awaiting) => {
                let waits = innermost && last && awaiting.asked.is_some();
                if innermost && !waits {
                    return None;
                }
                let mut entry = entry("wait until", form, awaiting.at)?;
                entry.set("waits".into(), Value::bool(waits));
                // Its limit is of the wait: once the block after its `else` is open,
                // the step holds nothing more.
                if waits {
                    entry.set("limit".into(), Value::Duration(awaiting.limit));
                }
                open.push(Value::Record(entry));
            }
            Doing::Wait {
                rests: true, anew, ..
            } if innermost && last => {
                // The step is the one that its block began last.
                let Some(Doing::Block(of)) = at.checked_sub(1).and_then(|at| frame.doing.get(at))
                else {
                    return None;
                };
                let step = (of.block, u32::try_from(of.next.checked_sub(1)?).ok()?);
                let word = if *anew { "every" } else { "wait" };
                open.push(Value::Record(entry(word, form, step)?));
            }
            _ => return None,
        }
    }
    let mut names = Vec::new();
    for (slot, is_given) in given_names(form, action, frame, places)?.iter().enumerate() {
        // A slot without a name holds nothing that the steps read later.
        let (true, Some(Some((name, given)))) = (is_given, action.names.get(slot)) else {
            continue;
        };
        // The names lie with the steps, or in the places of a row that has stopped.
        let value = match (frame.doing.last(), places) {
            (Some(Doing::Row(row)), Some(places)) => places.name(row.unit, slot)?,
            _ => frame.slots[slot].clone(),
        };
        if matches!(value, Value::None) {
            continue;
        }
        let (line, column) = stands(form, given.start);
        let mut named = Record::default();
        named.set("name".into(), Value::text(&**name));
        named.set("line".into(), Value::Int(line));
        named.set("column".into(), Value::Int(column));
        named.set("value".into(), value);
        names.push(Value::Record(named));
    }
    let mut of = Record::default();
    of.set("file".into(), Value::text(&*form.name));
    // The steps of a rule are an action that no text names.
    let name = action.own_name().map(Value::text);
    of.set("action".into(), name.unwrap_or(Value::None));
    of.set("names".into(), Value::list(names));
    of.set("open".into(), Value::list(open));
    Some(of)
}

fn int(of: &Record, name: &str) -> Result<i64, String> {
    match of.get_str(name) {
        Some(Value::Int(int)) => Ok(*int),
        _ => Err(format!("`{name}` is no int")),
    }
}

fn text<'r>(of: &'r Record, name: &str) -> Result<&'r str, String> {
    match of.get_str(name) {
        Some(Value::Text(text)) => Ok(text.as_str()),
        _ => Err(format!("`{name}` is no text")),
    }
}

fn list<'r>(of: &'r Record, name: &str) -> Result<&'r List, String> {
    match of.get_str(name) {
        Some(Value::List(list)) => Ok(list),
        _ => Err(format!("`{name}` is no list")),
    }
}

/// The loop that an entry holds, at its step.
fn loop_of(of: &Record, at: StepAt) -> Result<Looping, String> {
    let list = list(of, "list")?.clone();
    let (next, done) = (int(of, "next")?, int(of, "done")?);
    let take = match of.get_str("take") {
        Some(Value::Int(take)) => Some(*take),
        Some(Value::None) => None,
        _ => return Err("`take` is no int".to_owned()),
    };
    let next = usize::try_from(next)
        .ok()
        .filter(|next| *next <= list.len());
    let Some(next) = next else {
        return Err("a loop has come further than its list is long".to_owned());
    };
    if done < 0 || done > next as i64 {
        return Err("a loop has done more than it has gone through".to_owned());
    }
    Ok(Looping {
        at,
        through: Through::Value(Value::List(list)),
        next,
        done,
        take,
    })
}

/// The action of a pack that the call at a step uses, where it uses one.
fn pack_action(form: &Form, at: StepAt) -> Option<&PackAction> {
    match step(form, at)? {
        Step::Call(call) => match &call.action {
            Callee::OfPack { action, .. } => form.pack_actions.get(*action as usize),
            Callee::OfFile { .. } => None,
        },
        _ => None,
    }
}

/// Whether a use of an action of a pack that is written is one of the action that
/// stands there now, and its arguments are such as that one takes. The text is the
/// same: it is the pack that may be another.
fn is_of(action: &PackAction, of: &Record, given: Option<&Given>) -> Result<(), String> {
    let (name, pack) = (text(of, "action")?, text(of, "pack")?);
    if (name, pack) != (&*action.name, &*action.pack) {
        return Err(format!(
            "the call is of `{name}` of the pack `{pack}`, and there is `{}` of the pack `{}` by now",
            action.name, action.pack
        ));
    }
    let Some(Given::OfPack(args)) = given else {
        return Ok(());
    };
    match fits::refuses_fields(&action.params, args, &Spot::Named(name)) {
        Some(misfit) => Err(format!(
            "a call has arguments that its action does not take any more: {}",
            misfit.message
        )),
        None => Ok(()),
    }
}

/// The call that an entry holds, at its step, with what it waits for. Where the call
/// uses an action of a file, the file and the action.
fn call_of(
    forms: &[Form],
    form: &Form,
    of: &Record,
    at: StepAt,
    waits: Waits,
) -> Result<(Calling, Option<(u32, u32)>), String> {
    let Some(Step::Call(call)) = step(form, at) else {
        return Err("a call is written where the text has none".to_owned());
    };
    // Where the text writes no number, how many tries a call has is not known here.
    let most = call.retry.as_ref().map_or(0, |retry| match retry.times {
        crate::form::Tries::Written(times) => times,
        crate::form::Tries::Value(_) => u32::MAX,
    });
    let tries = u32::try_from(int(of, "tries")?)
        .ok()
        .filter(|tries| *tries <= most);
    let Some(tries) = tries else {
        return Err("a call has more tries left than its `retry` says".to_owned());
    };
    let each = match (of.get_str("each"), &call.each) {
        (Some(Value::None), None) => None,
        (Some(Value::Record(each)), Some(_)) => {
            let gave = list(each, "gave")?;
            let gave: Vec<Value> = (0..gave.len()).filter_map(|at| gave.get(at)).collect();
            Some((loop_of(each, at)?, gave))
        }
        _ => return Err("the list of a call is not that of its step".to_owned()),
    };
    let (given, uses) = match (of.get_str("given"), &call.action) {
        (Some(Value::None), Callee::OfPack { .. }) => (None, None),
        (Some(Value::None), Callee::OfFile { form, action, .. }) => (None, Some((*form, *action))),
        (Some(Value::Record(args)), Callee::OfPack { .. }) => {
            (Some(Given::OfPack(args.clone())), None)
        }
        (Some(Value::List(args)), Callee::OfFile { form, action, .. }) => {
            let slots = forms.get(*form as usize);
            let slots = slots.and_then(|form| form.actions.get(*action as usize));
            let slots = slots.map_or(0, |action| action.params.len());
            if args.len() != slots {
                return Err("a use is given other than its action takes".to_owned());
            }
            let args: Vec<Value> = (0..args.len()).filter_map(|at| args.get(at)).collect();
            (Some(Given::OfFile(args)), Some((*form, *action)))
        }
        _ => return Err("what a call was given is not what its step gives".to_owned()),
    };
    // What a call waits for says what it holds: the block after `else` is done with
    // or without arguments, and a use and a pause go on with those of the use.
    let fits = match &waits {
        Waits::Action => uses.is_some() && given.is_some(),
        Waits::Pause { .. } => given.is_some() && call.retry.is_some(),
        Waits::Answer(_) => uses.is_none() && given.is_some(),
        _ => true,
    };
    if !fits {
        return Err("a call waits for what its step does not wait for".to_owned());
    }
    // A call that is done with uses its arguments no more, and its action neither.
    if let (Waits::Pause { .. } | Waits::Answer(_), Some(action)) = (&waits, pack_action(form, at))
    {
        is_of(action, of, given.as_ref())?;
    }
    let calling = Calling {
        at,
        each,
        handed: 0,
        tries,
        given,
        asked_before: matches!(waits, Waits::Answer(_)),
        waits,
        beside: None,
    };
    Ok((calling, uses))
}

fn step(form: &Form, at: StepAt) -> Option<&Step> {
    form.blocks.get(at.0 as usize)?.steps.get(at.1 as usize)
}

/// One use, made again: of the action `at` of a file, by its file and its number. Its
/// last entry is the step at which it waits, and where that is a use of an action of
/// a file, the file and the action of the use that follows.
fn use_of(
    forms: &[Form],
    at: (u32, u32),
    of: &Record,
    innermost: bool,
) -> Result<(Frame, Option<(u32, u32)>), String> {
    let form = forms.get(at.0 as usize).ok_or("no such file")?;
    let action: &Action = form.actions.get(at.1 as usize).ok_or("no such action")?;
    // The use is of the file and of the action that were written.
    if text(of, "file")? != &*form.name {
        return Err(format!("the use is no longer of the file {}", form.name));
    }
    let named = match of.get_str("action") {
        Some(Value::Text(name)) => Some(name.as_str()),
        Some(Value::None) => None,
        _ => return Err("`action` is no text".to_owned()),
    };
    if named != action.own_name() {
        return Err("the use is no longer of its action".to_owned());
    }
    let open = list(of, "open")?;
    let entries: Vec<&Record> = (0..open.len())
        .filter_map(|at| match open.as_slice().get(at) {
            Some(Value::Record(entry)) => Some(entry),
            _ => None,
        })
        .collect();
    if entries.len() != open.len() {
        return Err("what is open in a use is no record".to_owned());
    }
    let Some((waits_at, around)) = entries.split_last() else {
        return Err("a use waits at no step".to_owned());
    };

    // The step at which the use waits: the one of its kind that stands there.
    let wanted = (
        text(waits_at, "step")?,
        int(waits_at, "line")?,
        int(waits_at, "column")?,
    );
    let parents = parents(form, action.block);
    let blocks = std::iter::once(action.block).chain(parents.keys().copied());
    let mut found: Option<StepAt> = None;
    for block in blocks {
        let steps = form.blocks.get(block as usize).map(|of| &of.steps[..]);
        for (number, of) in steps.unwrap_or(&[]).iter().enumerate() {
            let here = (block, number as u32);
            if word_of(of) == Some(wanted.0) && stands_at(form, here) == Some((wanted.1, wanted.2))
            {
                if found.is_some() {
                    return Err("two steps stand where the use waits".to_owned());
                }
                found = Some(here);
            }
        }
    }
    let Some(waits) = found else {
        return Err(format!(
            "the text has no `{}` at line {}, column {} any more",
            wanted.0, wanted.1, wanted.2
        ));
    };

    // The blocks that are open around it, the outermost first.
    let mut path = vec![waits];
    while let Some(parent) = parents.get(&path[path.len() - 1].0) {
        if path.len() > form.blocks.len() {
            return Err("the blocks of the action stand in one another without end".to_owned());
        }
        path.push(*parent);
    }
    if path[path.len() - 1].0 != action.block {
        return Err("the step stands in no block of the action".to_owned());
    }
    path.reverse();

    let mut doing = Vec::new();
    let mut around = around.iter();
    // What an entry must say to be that of a step.
    let is_at = |entry: &Record, word: &str, at: StepAt| -> Result<(), String> {
        let stands = (int(entry, "line")?, int(entry, "column")?);
        if text(entry, "step")? == word && stands_at(form, at) == Some(stands) {
            Ok(())
        } else {
            Err(format!(
                "what is open is no `{word}` of the text where it is written"
            ))
        }
    };
    for (depth, at) in path.iter().enumerate() {
        let mut open = Open::new(at.0);
        open.next = at.1 as usize + 1;
        open.deferred = put_off(form, at.0, open.next);
        doing.push(Doing::Block(open));
        let Some(next) = path.get(depth + 1) else {
            break;
        };
        // The step that the next block stands in, and what it holds while that
        // block is open.
        let of = step(form, *at).ok_or("no such step")?;
        let after_else = inside(of)
            .iter()
            .any(|(block, after)| *block == next.0 && *after);
        match of {
            Step::If { .. } => {}
            Step::While { .. } => doing.push(Doing::While(*at)),
            Step::For { .. } => {
                let entry = around.next().ok_or("a `for` that is open is not written")?;
                is_at(entry, "for", *at)?;
                doing.push(Doing::For(loop_of(entry, *at)?));
            }
            Step::Call(_) if after_else => {
                let entry = around.next().ok_or("a call that is open is not written")?;
                is_at(entry, "call", *at)?;
                if text(entry, "waits")? != "else" {
                    return Err("a call whose `else` is open waits for something else".to_owned());
                }
                let (calling, _) = call_of(forms, form, entry, *at, Waits::Else)?;
                doing.push(Doing::Call(calling));
            }
            Step::WaitUntil { .. } if after_else => {
                let entry = around
                    .next()
                    .ok_or("a `wait until` that is open is not written")?;
                is_at(entry, "wait until", *at)?;
                doing.push(Doing::Until(Awaiting {
                    at: *at,
                    limit: Duration(0),
                    asked: None,
                }));
            }
            // Nothing waits in a stream's `for`, and nothing in what is put off.
            _ => return Err("the step stands where no run waits".to_owned()),
        }
    }
    if around.next().is_some() {
        return Err("more is open in a use than stands around its step".to_owned());
    }

    // The step itself, as it waits.
    let waited = step(form, waits).ok_or("no such step")?;
    let mut uses_next = None;
    match (waited, wanted.0) {
        (Step::Wait(_), "wait") | (Step::Every(_), "every") if innermost => {
            doing.push(Doing::Wait {
                id: ASKED,
                rests: true,
                anew: matches!(waited, Step::Every(_)),
            });
        }
        (Step::WaitUntil { .. }, "wait until") if innermost => {
            let limit = match waits_at.get_str("limit") {
                Some(Value::Duration(limit)) => *limit,
                _ => return Err("`limit` is no duration".to_owned()),
            };
            doing.push(Doing::Until(Awaiting {
                at: waits,
                limit,
                asked: Some(ASKED),
            }));
        }
        (Step::Call(_), "call") => {
            let waits_for = match (text(waits_at, "waits")?, innermost) {
                ("use", false) => Waits::Action,
                ("retry", true) => Waits::Pause {
                    id: ASKED,
                    rests: true,
                },
                ("answer", true) => Waits::Answer(ASKED),
                _ => return Err("a call waits for what it does not wait for there".to_owned()),
            };
            let (calling, uses) = call_of(forms, form, waits_at, waits, waits_for)?;
            if !innermost {
                uses_next = uses;
            }
            doing.push(Doing::Call(calling));
        }
        _ => return Err("the use waits at a step at which nothing waits".to_owned()),
    }

    // The names, each in the slot that the text gives it.
    let mut slots = value::places(action.slots as usize);
    let names = list(of, "names")?;
    for at in 0..names.len() {
        let Some(Value::Record(named)) = names.as_slice().get(at) else {
            return Err("a name of a use is no record".to_owned());
        };
        let wanted = (
            text(named, "name")?,
            int(named, "line")?,
            int(named, "column")?,
        );
        let slot = action.names.iter().position(|given| {
            given.as_ref().is_some_and(|(name, at)| {
                &**name == wanted.0 && stands(form, at.start) == (wanted.1, wanted.2)
            })
        });
        let Some(slot) = slot else {
            return Err(format!(
                "the text gives no name `{}` at line {}, column {} any more",
                wanted.0, wanted.1, wanted.2
            ));
        };
        let value = named.get_str("value").cloned().unwrap_or(Value::None);
        // A value is of the kind that was worked out for its name.
        if action
            .kinds
            .get(slot)
            .is_some_and(|known| !known.admits(&value))
        {
            return Err(format!("the value of `{}` is not of its kind", wanted.0));
        }
        slots[slot] = value;
    }
    let frame = Frame {
        form: at.0,
        slots,
        doing,
    };
    Ok((frame, uses_next))
}

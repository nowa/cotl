//! The reference for steps (RFC 0017, "The language: steps").
//!
//! A value is computed by a function that calls itself. Steps cannot be done so: a run
//! stops at a use of an action of a pack and at a wait, and goes on when its host
//! answers, which may be much later. So what a run is in the middle of is written
//! down here and not kept in calls inside one another: for each use of an action of the
//! file, its names and a list of what is open in it, the innermost last. Each turn of
//! the loop looks at the last of that list and does the next thing.
//!
//! The same loop does the steps of a function of the file. Such a function uses no
//! action and does not wait, so it never stops before its end.

mod beside;
mod written;

pub use written::Waiting;
pub(crate) use written::stands;

use super::{Act, Reference, Rows, UsedBy, wrong_kind};
use crate::about::Spot;
use crate::engine::{Flow, Gave, NOTHING, Places, RowAt, actions_too_deep};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::fits;
use crate::form::{At, BlockAt, Callee, Each, Else, Form, PackAction, Step};
use crate::functions::{FUNCTIONS, Numbers};
use crate::ops;
use crate::run::{Counts, InStream, Needs, Reply};
use crate::value::{self, Duration, Leaving, Record, Value};
use beside::Beside;

/// A step, by its block and its number in it.
type StepAt = (BlockAt, u32);

/// What a call for each element goes through, with what its uses gave so far, and its
/// uses beside one another where it says `concurrent` or `parallel`.
type Uses = (Option<(Looping, Vec<Value>)>, Option<Box<Beside>>);

/// How many more times a use is tried when it fails: what the `retry` of its call
/// says when the use begins, a whole number, 0 or more.
fn tries_of(
    cx: &mut Reference<'_>,
    retry: Option<&crate::form::Retry>,
    slots: &mut [Value],
) -> Fallible<u32> {
    let times = match retry.map(|retry| retry.times) {
        None => return Ok(0),
        Some(crate::form::Tries::Written(times)) => return Ok(times),
        Some(crate::form::Tries::Value(times)) => times,
    };
    match cx.value(times, slots)? {
        Value::Int(times) => u32::try_from(times).map_err(|_| {
            Failure::by_language(
                FailureCode::OutOfRange,
                format!(
                    "`retry` takes a whole number from 0 to {}, and this is {times}",
                    u32::MAX
                ),
            )
        }),
        other => Err(wrong_kind(
            &[&other],
            format!(
                "`retry` takes an int, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

/// How a block is left before its end.
#[derive(Debug)]
enum Exit {
    /// `break`: the `for` or the `while` around it ends.
    Break,
    /// `continue`: the turn of the `for` or the `while` around it ends, and the loop
    /// goes on with its next.
    Continue,
    /// `return`: the action or the function ends, and gives the value.
    Return(Value),
    /// `stop`: the run ends as done.
    Stop,
    /// The host ended the run.
    Ended,
    /// A step failed, and nothing took the failure.
    Failed(Box<Failure>),
}

impl Exit {
    /// How a step that was done as a whole leaves its block: `None` where the next step
    /// follows it.
    #[inline(always)]
    fn of(flow: Flow, value: Value) -> Option<Self> {
        match flow {
            Flow::Next => None,
            Flow::Break => Some(Self::Break),
            Flow::Continue => Some(Self::Continue),
            Flow::Return => Some(Self::Return(value)),
            Flow::Stop => Some(Self::Stop),
        }
    }
}

/// A block whose steps are being done.
#[derive(Debug)]
struct Open {
    block: BlockAt,
    /// The number of its next step.
    next: usize,
    /// The blocks that a `defer` in it put off, in the order in which they were reached.
    deferred: Vec<BlockAt>,
    /// How it is left, once it is: no further step of it is done then.
    leaving: Option<Exit>,
    /// Whether it is a block that was put off, which is done while another is left.
    is_deferred: bool,
}

impl Open {
    fn new(block: BlockAt) -> Self {
        Self {
            block,
            next: 0,
            deferred: Vec::new(),
            leaving: None,
            is_deferred: false,
        }
    }

    /// Leaves the block. A run that fails more than once ends with its first failure,
    /// and a failure stands before any other way of leaving. A limit stands before any
    /// other failure, since nothing takes it.
    fn leave(&mut self, exit: Exit) {
        let stands = match (&self.leaving, &exit) {
            (Some(Exit::Failed(first)), Exit::Failed(next)) => {
                first.code == FailureCode::Limit || next.code != FailureCode::Limit
            }
            (Some(Exit::Failed(_)), _) => true,
            _ => false,
        };
        if !stands {
            self.leaving = Some(exit);
        }
    }
}

/// What a loop goes through.
#[derive(Debug)]
enum Through {
    /// A value, which a loop that has begun knows to be a list.
    Value(Value),
    /// The numbers of a `range` that is written at the loop. No list of them is made.
    Numbers(Numbers),
}

impl Through {
    fn get(&self, at: usize) -> Option<Value> {
        match self {
            Self::Value(Value::List(list)) => list.as_slice().get(at).cloned(),
            Self::Value(_) => None,
            Self::Numbers(numbers) => (at < numbers.count).then(|| Value::Int(numbers.at(at))),
        }
    }

    /// The list of all of it, as a run that is written down has it.
    fn listed(&self) -> Value {
        match self {
            Self::Value(value) => value.clone(),
            Self::Numbers(numbers) => Value::List(numbers.listed()),
        }
    }

    /// The value that it holds, where that is one.
    fn held(&self) -> Option<&Value> {
        match self {
            Self::Value(value) => Some(value),
            Self::Numbers(_) => None,
        }
    }
}

/// A `for` whose block is being done for one element after another.
#[derive(Debug)]
struct Looping {
    at: StepAt,
    through: Through,
    /// The place of the next element in all that it goes through.
    next: usize,
    /// For how many elements the steps were done.
    done: i64,
    take: Option<i64>,
}

/// What a use of an action waits for.
#[derive(Debug, PartialEq, Eq)]
enum Waits {
    /// Nothing: the next use begins, or the same is tried again.
    Nothing,
    /// The answer of the host to a use of an action of a pack.
    Answer(u32),
    /// The time between two tries, by the number of what was asked of the host, and
    /// whether any time passes in it.
    Pause { id: u32, rests: bool },
    /// The end of an action of the file, which is the use above this one.
    Action,
    /// The end of the block after `else`.
    Else,
}

/// What a use is given.
#[derive(Debug)]
enum Given {
    OfPack(Record),
    OfFile(Vec<Value>),
}

/// A call that is being done: one use, or one for each element of a list.
#[derive(Debug)]
struct Calling {
    at: StepAt,
    /// The list of a call for each element, where it is one, with the place of the next
    /// element and what the uses gave so far.
    each: Option<(Looping, Vec<Value>)>,
    /// How many of what the uses gave were handed over when the run waited before.
    handed: usize,
    /// How many times a use that fails is still tried again.
    tries: u32,
    /// The arguments of the use that goes on, which are computed once.
    given: Option<Given>,
    waits: Waits,
    /// Whether the use was asked for by a host before this one, so that its answer may
    /// be older than the packs of this one.
    asked_before: bool,
    /// The uses that go on beside one another, where the call says `concurrent`
    /// or `parallel`. They lie elsewhere: every step that is open has the size of a call.
    beside: Option<Box<Beside>>,
}

/// A `wait until` that is being done.
#[derive(Debug)]
struct Awaiting {
    at: StepAt,
    limit: Duration,
    /// The number of what was asked of the host, once something was.
    asked: Option<u32>,
}

/// A `for` over a stream, whose block is being done for one element after another.
#[derive(Debug)]
struct Streaming {
    at: StepAt,
    /// The arguments of the fact, until the stream begins.
    args: Vec<Value>,
    /// The number of the stream, once the host was asked for its first element.
    stream: Option<u32>,
    /// The number of what was asked of the host, while an element is awaited.
    asked: Option<u32>,
    /// For how many elements the steps were done.
    done: i64,
    take: Option<i64>,
    /// While it is there, no wait begins the units of a run anew that ends by its limits.
    _open: Option<InStream>,
}

impl Streaming {
    /// The next element, or how the stream ended, where the host has it at hand and the
    /// `for` takes one more: it is taken without the way to the host and back.
    fn at_hand(&self, cx: &mut Reference<'_>) -> Option<Reply> {
        if self.take.is_some_and(|take| self.done >= take) {
            return None;
        }
        cx.facts.next_element(self.stream?)
    }

    /// Takes an element, for which the steps are done unless the filter leaves it out.
    fn takes(
        &mut self,
        cx: &mut Reference<'_>,
        element: Value,
        slots: &mut [Value],
    ) -> Fallible<bool> {
        let Step::ForStream { slot, filter, .. } = step_of(cx.form, self.at) else {
            return Ok(false);
        };
        cx.work.count(1)?;
        element.count_made(cx.work)?;
        element.hand_over();
        slots[*slot as usize] = element;
        if let Some(filter) = filter
            && !cx.value(*filter, slots)?.holds()
        {
            return Ok(false);
        }
        self.done += 1;
        Ok(true)
    }
}

/// A loop that is done in a row of the engine, which stops at each use of an action of a
/// pack. While it waits there, the names of the use lie in the places of the run, and so does
/// all that the loop is in the middle of.
#[derive(Debug)]
struct InRow {
    /// The unit whose names they are.
    unit: u32,
    /// The use that the row stopped at, by its number in the program.
    ask: u32,
    /// The number of what was asked of the host.
    id: u32,
    /// What the use is given, until it is answered.
    args: Option<Record>,
    /// Whether a step that was put off does the loop.
    deferred: bool,
}

/// What is open in a use of an action or of a function, the innermost last.
#[derive(Debug)]
enum Doing {
    Block(Open),
    /// Under the block of a `for`.
    For(Looping),
    /// Under the block of a `for` over a stream.
    Stream(Streaming),
    /// Under the block of a `while`.
    While(StepAt),
    /// Over the block that the loop stands in, and under nothing.
    Row(InRow),
    Call(Calling),
    Until(Awaiting),
    /// A `wait`, by the number of what was asked of the host, and whether any time
    /// passes in it: after one of no time the work is counted on, and not anew. With
    /// `anew` it is the wait of `every`, after which the calls are anew as well.
    Wait {
        id: u32,
        rests: bool,
        anew: bool,
    },
}

/// One use of an action or of a function of a file.
#[derive(Debug)]
struct Frame {
    /// The file that has it, by its number among those that were loaded together.
    form: u32,
    slots: Vec<Value>,
    doing: Vec<Doing>,
}

/// The steps of a run, or of a function, as far as they have come.
#[derive(Debug)]
pub(crate) struct Machine {
    frames: Vec<Frame>,
    /// How deep the functions and the `let`s of the file stood where it began.
    base: u32,
    /// The streams whose `for` was left before they ended: the host is asked to let
    /// each go.
    closing: Vec<u32>,
    /// The number of what was asked of the host for a stream that is let go.
    closes: Option<u32>,
    /// How the run ended, while the host still lets streams go.
    ended: Option<Needs>,
    /// Whether these are the steps of a use that goes on beside others.
    is_use: bool,
    /// Whether these are the steps of a function.
    is_function: bool,
    /// Whether a step that was put off uses these steps: the call of the use stands
    /// in a `defer`, or in what one uses.
    in_defer: bool,
    /// Whether the steps ended with `stop`, which ends the run.
    stopped: bool,
    /// Whether the steps have failed with a limit: once the run has reached one of
    /// its two limits, every strand of it fails so where it goes on.
    limited: bool,
    /// Whether the steps failed because other steps of the run had reached a limit.
    reached: bool,
    /// How many of the uses were open when the host ended the run, and are open
    /// still: each of them is left when the use above it ends, however that ends.
    ended_below: usize,
    /// Whether the host ended the run in the middle of deferred steps: that `defer`
    /// is done to its end, and the run is ended where it is over.
    ends_after: bool,
}

/// What looks at a value that steps hold.
type Look<'a> = dyn FnMut(&Value) -> Fallible<()> + 'a;

/// Something that was open is given up. A stream that had begun is one that the host
/// is asked to let go.
fn let_go(doing: Option<Doing>, closing: &mut Vec<u32>) {
    if let Some(Doing::Stream(Streaming {
        stream: Some(stream),
        ..
    })) = doing
    {
        closing.push(stream);
    }
}

/// A failure that a host handed over: its message and what it carries are held to the
/// sizes of values, and count as what made them.
fn handed(failure: Box<Failure>, work: &mut Work) -> Box<Failure> {
    let counted = work.make_text(failure.message.len());
    match counted.and_then(|()| failure.result.count_made(work)) {
        Ok(()) => {
            failure.result.hand_over();
            failure
        }
        Err(limit) => limit,
    }
}

/// What a host gave that did an action at once: held to the sizes of values, and counted as
/// what made it, as what it answers.
#[inline]
pub(crate) fn handed_at_once(gave: Fallible<Value>, work: &mut Work) -> Fallible<Value> {
    match gave {
        // Most actions give nothing, and nothing is counted for it.
        Ok(Value::None) => Ok(Value::None),
        Ok(value) => {
            value.count_made(work)?;
            value.hand_over();
            Ok(value)
        }
        Err(failure) => Err(handed(failure, work)),
    }
}

/// The same for the failure of a use that the host did apart: what it carries is
/// what a run of the same file made, and may hold a list in more than one place,
/// which is counted once.
fn handed_back(failure: Box<Failure>, work: &mut Work) -> Box<Failure> {
    let counted = work.make_text(failure.message.len());
    match counted.and_then(|()| failure.result.count_made_once(work)) {
        Ok(()) => {
            failure.result.hand_over();
            failure
        }
        Err(limit) => limit,
    }
}

/// The failure of a host that answers what was not asked.
fn not_asked() -> Box<Failure> {
    Failure::by_language(FailureCode::Refused, crate::failure::NOT_ASKED)
}

/// The failure of steps that go on after the run has reached one of its two limits.
fn reached() -> Box<Failure> {
    Failure::by_language(
        FailureCode::Limit,
        "the run has reached a limit of its place",
    )
}

fn step_of(form: &Form, at: StepAt) -> &Step {
    &form.blocks[at.0 as usize].steps[at.1 as usize]
}

impl Machine {
    /// The value of a name of the outermost use, by its slot.
    pub(crate) fn outermost<'a>(
        &'a self,
        slot: usize,
        places: Option<Places<'a>>,
    ) -> Option<&'a Value> {
        let frame = self.frames.first()?;
        match frame.doing.last() {
            Some(Doing::Row(row)) => places?.held(row.unit, slot),
            _ => frame.slots.get(slot),
        }
    }

    /// The steps of a block, with the names that its head gave in their slots.
    pub(crate) fn new(form: u32, block: BlockAt, slots: Vec<Value>, base: u32) -> Self {
        Self {
            frames: vec![Frame {
                form,
                slots,
                doing: vec![Doing::Block(Open::new(block))],
            }],
            base,
            closing: Vec::new(),
            closes: None,
            ended: None,
            is_use: false,
            is_function: false,
            in_defer: false,
            stopped: false,
            limited: false,
            reached: false,
            ended_below: 0,
            ends_after: false,
        }
    }

    /// The steps begin after their run has reached a limit, as where a deferred step
    /// of another run of the same use begins them: they have the tenth of the
    /// deferred steps, and do not fail with the limit where they begin.
    pub(crate) fn begins_over(&mut self) {
        self.limited = true;
    }

    /// The same steps, as those of a use whose call a step that was put off makes.
    pub(crate) fn put_off(mut self, deferred: bool) -> Self {
        self.in_defer = deferred;
        self
    }

    /// Whether a step that was put off does what is done now: the block of a `defer`
    /// is open, in this use or in one that it stands in.
    fn is_put_off(&self) -> bool {
        self.in_defer
            || self.frames.iter().any(|frame| {
                frame
                    .doing
                    .iter()
                    .any(|doing| matches!(doing, Doing::Block(open) if open.is_deferred))
            })
    }

    /// Whether the steps ended with `stop`.
    pub(crate) fn has_stopped(&self) -> bool {
        self.stopped
    }

    /// Whether the steps wait for an answer of the host, and do nothing without it.
    fn awaiting(&self) -> bool {
        if self.closes.is_some() {
            return true;
        }
        match self.frames.last().and_then(|frame| frame.doing.last()) {
            Some(Doing::Wait { .. } | Doing::Row(_)) => true,
            Some(Doing::Until(awaiting)) => awaiting.asked.is_some(),
            Some(Doing::Stream(streaming)) => streaming.asked.is_some(),
            // A call whose uses go on beside one another may have a use to begin.
            Some(Doing::Call(calling)) => {
                calling.beside.is_none()
                    && matches!(calling.waits, Waits::Answer(_) | Waits::Pause { .. })
            }
            _ => false,
        }
    }

    /// Whether the steps wait for the answer to what has this number.
    fn awaits(&self, id: u32) -> bool {
        if self.closes == Some(id) {
            return true;
        }
        match self.frames.last().and_then(|frame| frame.doing.last()) {
            Some(Doing::Wait { id: asked, .. } | Doing::Row(InRow { id: asked, .. })) => {
                *asked == id
            }
            Some(Doing::Until(awaiting)) => awaiting.asked == Some(id),
            Some(Doing::Stream(streaming)) => streaming.asked == Some(id),
            Some(Doing::Call(calling)) => match &calling.beside {
                Some(beside) => beside.awaits(id),
                None => matches!(
                    calling.waits,
                    Waits::Answer(asked) | Waits::Pause { id: asked, .. } if asked == id
                ),
            },
            _ => false,
        }
    }

    /// The names that the head of the first use gave, in its first slots.
    pub(crate) fn begin(&mut self, given: Vec<Value>) {
        if let Some(frame) = self.frames.first_mut() {
            for (slot, value) in frame.slots.iter_mut().zip(given) {
                *slot = value;
            }
        }
    }

    /// What is computed next is of the use that goes on: in its file, and as deep as
    /// it stands.
    fn enter(&self, cx: &mut Reference<'_>) {
        if let Some(frame) = self.frames.last() {
            let forms = cx.forms;
            cx.form = &forms[frame.form as usize];
            cx.form_at = frame.form;
            cx.depth = self.base + self.frames.len() as u32 - 1;
        }
    }

    /// The host ends the run: what it waited for is given up, and the innermost block
    /// that is open is left.
    ///
    /// In the middle of deferred steps the run tidies up already, and is not cut
    /// short there: that `defer` is done to its end, with what it awaits, and the
    /// run is ended where the `defer` is over. Steps of a use whose call a deferred
    /// step makes are a part of that `defer`, and are done to their end.
    ///
    /// With a failure, what the steps awaited under that number has failed while the
    /// host ended it: the block is left as failed with it, so the failure stands as
    /// any that came then, behind one that the steps had before. In the middle of
    /// deferred steps it is the step of the `defer` that has failed so, which ends
    /// its `defer` as any step that fails there.
    pub(crate) fn end(
        &mut self,
        counts: &mut Counts,
        failed: Option<(u32, Box<Failure>)>,
        rows: Option<&mut Rows<'_>>,
    ) {
        if failed.is_none() && self.is_put_off() {
            self.ends_after = true;
            return;
        }
        self.out_of_row(rows);
        self.closes = None;
        self.ended_below = self.frames.len();
        // Steps that were done, and had not said so while their streams were let go,
        // are stopped as any others: a run that its host ends is never done. One that
        // had failed has failed.
        if matches!(self.ended, Some(Needs::Done(_))) {
            self.ended = Some(Needs::Stopped);
        }
        // The uses that go on beside one another leave their own blocks first.
        let top = self.frames.last_mut();
        if let Some(Doing::Call(calling)) = top.and_then(|frame| frame.doing.last_mut())
            && let Some(beside) = &mut calling.beside
        {
            beside.end(counts, failed);
            return;
        }
        self.leave(match failed {
            Some((_, failure)) => Exit::Failed(failure),
            None => Exit::Ended,
        });
    }

    /// Does the steps of a function to their end.
    pub(crate) fn finish(mut self, cx: &mut Reference<'_>) -> Fallible<Value> {
        let mut counts = Counts::of_function(cx.work.limits());
        // Its units are those of the value that uses it, which fails where they end.
        self.limited = true;
        self.is_function = true;
        let needs = self.goes(cx, &mut counts, None);
        cx.depth = self.base;
        match needs {
            Needs::Done(value) => Ok(value),
            Needs::Failed(failure) => Err(failure),
            // The reader lets a function use no action and wait for nothing.
            _ => Err(Failure::by_language(
                FailureCode::Refused,
                "a function of the file does not wait",
            )),
        }
    }

    /// Goes on until the run ends or needs its host.
    #[inline(always)]
    pub(crate) fn go(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Needs {
        // What a use of a loop that has a row gave goes to that row at once: nothing else is
        // open there, and no limit was reached that the steps are not told of.
        match answer {
            Some((id, Reply::Gave(value)))
                if (!counts.over || self.limited)
                    && matches!(self.last(), Some(Doing::Row(row)) if row.id == id) =>
            {
                self.enter(cx);
                if let Some(needs) = self.row_gave(cx, counts, value) {
                    if !self.is_said_later(&needs) {
                        return needs;
                    }
                    self.ended = Some(needs);
                }
                self.goes(cx, counts, None)
            }
            answer => self.goes(cx, counts, answer),
        }
    }

    /// The same with any answer, from what is open last.
    fn goes(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Needs {
        // Without an answer, steps that wait for one are as they were.
        if answer.is_none() && self.awaiting() {
            return Needs::Answers;
        }
        let mut answer = answer;
        let mut came = None;
        if let Some(asked) = self.closes.take() {
            // The host has let a stream go.
            let went = matches!(answer.take(), Some((id, Reply::Go)) if id == asked);
            match (went, &self.ended) {
                (true, _) => {}
                (false, None) => came = self.failed(cx, counts, not_asked()),
                // The steps had ended: a run that failed keeps its first failure, and
                // any other has failed now.
                (false, Some(Needs::Failed(_))) => {}
                (false, Some(_)) => self.ended = Some(Needs::Failed(not_asked())),
            }
        } else {
            let waits = self.frames.last().is_some_and(|frame| {
                matches!(
                    frame.doing.last(),
                    Some(
                        Doing::Call(_)
                            | Doing::Row(_)
                            | Doing::Until(_)
                            | Doing::Wait { .. }
                            | Doing::Stream(_)
                    )
                )
            });
            if !waits && answer.take().is_some() {
                came = self.failed(cx, counts, not_asked());
            }
        }
        if let Some(needs) = came {
            if !self.is_said_later(&needs) {
                return needs;
            }
            self.ended = Some(needs);
        }
        loop {
            if answer.is_none()
                && let Some(stream) = self.closing.pop()
            {
                let id = counts.ask();
                self.closes = Some(id);
                return Needs::Close { id, stream };
            }
            // The slot is looked at before it is taken: taking it moves what is in it,
            // which is nothing at nearly every turn.
            if self.ended.is_some()
                && let Some(ended) = self.ended.take()
            {
                return ended;
            }
            let Some(frame) = self.frames.last() else {
                return Needs::Done(Value::None);
            };
            self.enter(cx);
            // The run has reached one of its two limits: steps that have not failed
            // with it do so now, but for a call whose uses still go on.
            if counts.over
                && !self.limited
                && !matches!(
                    frame.doing.last(),
                    Some(Doing::Call(calling)) if calling.beside.is_some()
                )
            {
                // What the answer brought is given up. A stream that it ended is over
                // all the same, and the host is not asked to let that one go. A limit
                // that the answer brought is the one that was reached, where a run of
                // another file did the call: the steps fail with it, and it says where.
                let mut limit = None;
                match answer.take() {
                    Some((id, Reply::Failed(failure))) => {
                        self.stream_over(id);
                        limit = Some(failure).filter(|failure| failure.code == FailureCode::Limit);
                    }
                    Some((id, Reply::Ended)) => self.stream_over(id),
                    _ => {}
                }
                self.reached = limit.is_none();
                let mut limit = limit.unwrap_or_else(reached);
                self.out_of_failed_row(cx, &mut limit);
                if let Some(needs) = self.failed(cx, counts, limit) {
                    if !self.is_said_later(&needs) {
                        return needs;
                    }
                    self.ended = Some(needs);
                }
                continue;
            }
            let came = match frame.doing.last() {
                None => self.frame_ended(cx, counts, None),
                Some(Doing::Block(_)) => self.block(cx, counts),
                Some(Doing::For(_)) => self.next_element(cx, counts),
                Some(Doing::Stream(_)) => self.next_of_stream(cx, counts, answer.take()),
                Some(Doing::While(_)) => self.test_again(cx, counts),
                Some(Doing::Call(calling)) if calling.beside.is_some() => {
                    self.beside(cx, counts, answer.take())
                }
                Some(Doing::Call(_)) => self.call(cx, counts, answer.take()),
                Some(Doing::Row(_)) => self.row(cx, counts, answer.take()),
                Some(Doing::Until(_)) => self.until(cx, counts, answer.take()),
                Some(&Doing::Wait {
                    id: asked,
                    rests,
                    anew,
                }) => {
                    self.pop();
                    match answer.take() {
                        // The time has passed.
                        Some((id, Reply::Go)) if id == asked => {
                            if rests {
                                counts.rested(cx.work);
                            }
                            if anew {
                                counts.anew();
                            }
                            None
                        }
                        // The host cannot let the run wait, as where what it
                        // keeps of the run would pass what its place keeps: the
                        // step fails where it would have waited.
                        Some((id, Reply::Failed(failure))) if id == asked => {
                            let failure = handed(failure, cx.work);
                            self.failed(cx, counts, failure)
                        }
                        _ => self.failed(cx, counts, not_asked()),
                    }
                }
            };
            // In nearly every turn the steps go on and came to nothing, and then
            // nothing is moved: what a turn came to is looked at where it is.
            if let Some(needs) = came {
                if !self.is_said_later(&needs) {
                    return needs;
                }
                self.ended = Some(needs);
            }
        }
    }

    /// What the steps came to is for the host as it is, but for the end of a run that
    /// left streams: how the run ended is kept, and said once the host has let them go.
    fn is_said_later(&self, needs: &Needs) -> bool {
        let over = matches!(needs, Needs::Done(_) | Needs::Failed(_) | Needs::Stopped);
        over && !self.closing.is_empty()
    }

    /// Where the run waits for a time, its host may write it down, and make it again from
    /// that: all that it holds is handed over, whether the host does so or not. A run
    /// that was made again so counts what one counts that went on.
    ///
    /// This comes before the wait. Where it passes the limit of the run, the step fails and
    /// the run does not wait: its units begin anew after a wait, and nothing would find that
    /// they were passed before it.
    ///
    /// A run whose uses go on beside one another is not written down. Those uses are looked
    /// at for their parts of bytes alone, which are to be counted before the units begin anew:
    /// in a run that made none, what another use holds may be changed in place as before.
    fn hand_out(&mut self, work: &mut Work) -> Fallible<()> {
        let beside = work.has_parts();
        if beside {
            let mut leaving = Leaving::default();
            self.each_held(beside, &mut |value| leaving.count(value, work))?;
        }
        self.each_held(beside, &mut |value| {
            value.hand_over();
            Ok(())
        })?;
        self.handed_over(beside);
        Ok(())
    }

    /// What the steps hold, a value at a time, and with `beside` what uses beside one another
    /// hold, but for what was handed over before: a call for each of many elements, whose uses
    /// all wait, would go through what they gave again and again.
    fn each_held(&self, beside: bool, each: &mut Look<'_>) -> Fallible<()> {
        for frame in &self.frames {
            frame.slots.iter().try_for_each(&mut *each)?;
            for doing in &frame.doing {
                match doing {
                    Doing::For(looping) => looping
                        .through
                        .held()
                        .into_iter()
                        .try_for_each(&mut *each)?,
                    // What the block is left with waits for what it put off.
                    Doing::Block(open) => match &open.leaving {
                        Some(Exit::Return(value)) => each(value)?,
                        Some(Exit::Failed(failure)) => each(&failure.result)?,
                        _ => {}
                    },
                    Doing::Call(calling) => {
                        if let Some((looping, gave)) = &calling.each {
                            looping
                                .through
                                .held()
                                .into_iter()
                                .try_for_each(&mut *each)?;
                            gave.iter().skip(calling.handed).try_for_each(&mut *each)?;
                        }
                        // What an action of a pack is used with was handed over then.
                        if let Some(Given::OfFile(args)) = &calling.given {
                            args.iter().try_for_each(&mut *each)?;
                        }
                        if let Some(uses) = calling.beside.as_ref().filter(|_| beside) {
                            uses.each_held(each)?;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// All that the steps hold was handed over, and what uses beside one another hold with
    /// `beside`.
    fn handed_over(&mut self, beside: bool) {
        for doing in self.frames.iter_mut().flat_map(|frame| &mut frame.doing) {
            if let Doing::Call(calling) = doing {
                calling.handed = calling.each.as_ref().map_or(0, |(_, gave)| gave.len());
                if let Some(uses) = calling.beside.as_mut().filter(|_| beside) {
                    uses.handed_over();
                }
            }
        }
    }

    /// What a block is left with, where that is what the run gives or fails with: it leaves the
    /// run there, before what was put off is done. Where it passes the limit of the run, the
    /// step that gives it fails, and the deferred steps have their tenth.
    #[cold]
    #[inline(never)]
    fn gives_out(&mut self, cx: &mut Reference<'_>, counts: &mut Counts) {
        let returned = cx.work.take_returned();
        // What a function or a use beside others gives stays in the run. What a deferred step
        // fails with is looked at in the block that put it off, which may have failed before.
        let is_run = !(self.is_function || self.is_use) && self.frames.len() == 1;
        if !is_run || self.is_put_off() {
            return;
        }
        let Some(Doing::Block(open)) = self.last() else {
            return;
        };
        let (held, at) = match &open.leaving {
            Some(Exit::Return(value)) => (value, returned.map(|at| cx.form.origin(at))),
            Some(Exit::Failed(failure)) => (&failure.result, failure.at.clone()),
            _ => return,
        };
        if let Err(mut limit) = value::hand_out(std::iter::once(held), cx.work) {
            limit.at = at;
            self.failed(cx, counts, limit);
        }
    }

    /// The stream that awaited the answer with this number is over.
    fn stream_over(&mut self, id: u32) {
        let top = self.frames.last_mut();
        if let Some(Doing::Stream(streaming)) = top.and_then(|frame| frame.doing.last_mut())
            && streaming.asked == Some(id)
        {
            streaming.stream = None;
        }
    }

    /// Gives up what is open last in the use that goes on.
    fn pop(&mut self) {
        if let Some(frame) = self.frames.last_mut() {
            let_go(frame.doing.pop(), &mut self.closing);
        }
    }

    /// What is open last in the use that goes on.
    fn last(&mut self) -> Option<&mut Doing> {
        self.frames.last_mut()?.doing.last_mut()
    }

    fn push(&mut self, doing: Doing) {
        if let Some(frame) = self.frames.last_mut() {
            frame.doing.push(doing);
        }
    }

    /// A value of the use that goes on.
    fn value(&mut self, cx: &mut Reference<'_>, at: At) -> Fallible<Value> {
        match self.frames.last_mut() {
            Some(frame) => cx.value(at, &mut frame.slots),
            None => Ok(Value::None),
        }
    }

    /// What a loop goes through, before it is looked at. A `range` that is written there
    /// counts what the list of its numbers does, and none is made.
    fn through(&mut self, cx: &mut Reference<'_>, list: At) -> Fallible<Through> {
        let form = cx.form;
        let Some((function, args)) = form.range(list) else {
            return Ok(Through::Value(self.value(cx, list)?));
        };
        cx.work.count(1)?;
        let args: Vec<Value> = (args.iter())
            .map(|arg| self.value(cx, *arg))
            .collect::<Fallible<_>>()?;
        let numbers = FUNCTIONS[function as usize].numbers(&args, cx.work)?;
        Ok(Through::Numbers(numbers))
    }

    fn set_slot(&mut self, slot: u32, value: Value) {
        if let Some(frame) = self.frames.last_mut() {
            frame.slots[slot as usize] = value;
        }
    }

    /// The block that is open in the use that goes on, under whatever a step of it had
    /// begun, which is given up.
    fn open_block(&mut self) -> Option<&mut Open> {
        let frame = self.frames.last_mut()?;
        while !matches!(frame.doing.last(), Some(Doing::Block(_)) | None) {
            let_go(frame.doing.pop(), &mut self.closing);
        }
        match frame.doing.last_mut() {
            Some(Doing::Block(open)) => Some(open),
            _ => None,
        }
    }

    /// A step failed, and nothing after it takes the failure: its block is left.
    fn failed(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        mut failure: Box<Failure>,
    ) -> Option<Needs> {
        // The step that failed is the last that its block began. A failure that
        // comes up from a step inside keeps the place of that step.
        if failure.at.is_none() {
            let frame = self.frames.last();
            let block = frame.and_then(|frame| {
                let open = frame.doing.iter().rev().find_map(|doing| match doing {
                    Doing::Block(open) => Some(open),
                    _ => None,
                })?;
                Some((frame.form, open.block, open.next.checked_sub(1)?))
            });
            if let Some((form, block, step)) = block {
                failure.at = Some(cx.forms[form as usize].origin((block, step as u32)));
            }
        }
        if failure.code == FailureCode::Limit {
            self.limited = true;
            // Past their tenth, the deferred steps that are left are not done: each
            // block sees that where it would begin one.
            counts.tenth(cx.work);
        }
        match self.open_block() {
            Some(open) => {
                open.leave(Exit::Failed(failure));
                None
            }
            None => self.frame_ended(cx, counts, Some(Exit::Failed(failure))),
        }
    }

    /// Leaves the block that is open, as a step of it says.
    fn leave(&mut self, exit: Exit) {
        if let Some(open) = self.open_block() {
            open.leave(exit);
        }
    }

    /// The next step of the block that is open, or its end.
    fn block(&mut self, cx: &mut Reference<'_>, counts: &mut Counts) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let (Doing::Block(open), under) = frame.doing.split_last_mut()? else {
            return None;
        };
        let steps = &form.blocks[open.block as usize].steps;
        // Where the run is done with the rows of the engine, a step that does not wait is
        // done by its row, with every step inside it, and the next one after it at once.
        while open.leaving.is_none() {
            if open.next == steps.len() {
                if !open.deferred.is_empty() {
                    break;
                }
                let streaming = match under.last_mut() {
                    // The block of a `for` begins anew at once with its next element.
                    Some(Doing::For(looping)) => match looping.begins(cx, &mut frame.slots) {
                        Ok(Some(_)) => {
                            open.next = 0;
                            continue;
                        }
                        Ok(None) => break,
                        Err(failure) => {
                            frame.doing.pop();
                            return self.failed(cx, counts, failure);
                        }
                    },
                    // That of a `for` over a stream does so with an element that the host
                    // has at hand.
                    Some(Doing::Stream(streaming)) => streaming,
                    _ => break,
                };
                match streaming.at_hand(cx) {
                    None => break,
                    Some(Reply::Gave(element)) => {
                        match streaming.takes(cx, element, &mut frame.slots) {
                            Ok(true) => open.next = 0,
                            Ok(false) => {}
                            Err(failure) => {
                                frame.doing.pop();
                                return self.failed(cx, counts, failure);
                            }
                        }
                        continue;
                    }
                    Some(reply) => {
                        frame.doing.pop();
                        return self.stream_ends(cx, counts, reply);
                    }
                }
            }
            let at = (open.block, open.next as u32);
            open.next += 1;
            match cx.whole_step(at.0, at.1, &mut frame.slots) {
                None => return self.step(cx, counts, at),
                Some(Ok((flow, value))) => match Exit::of(flow, value) {
                    None => continue,
                    Some(exit) => self.leave(exit),
                },
                Some(Err(failure)) => return self.failed(cx, counts, failure),
            }
            return None;
        }
        let frame = if cx.work.has_parts() && open.leaving.is_some() {
            self.gives_out(cx, counts);
            self.frames.last_mut()?
        } else {
            frame
        };
        let Some(Doing::Block(open)) = frame.doing.last_mut() else {
            return None;
        };
        // The block ends, or is left. What it put off is done first, the last first.
        if counts.dropped {
            open.deferred.clear();
        }
        if let Some(deferred) = open.deferred.pop() {
            let mut put_off = Open::new(deferred);
            put_off.is_deferred = true;
            frame.doing.push(Doing::Block(put_off));
            cx.work.puts_off(true);
            return None;
        }
        let Some(Doing::Block(open)) = frame.doing.pop() else {
            return None;
        };
        self.left(cx, counts, open)
    }

    /// A block has ended or was left, with what it had put off done. What stands under
    /// it goes on, or is left in its turn.
    fn left(&mut self, cx: &mut Reference<'_>, counts: &mut Counts, open: Open) -> Option<Needs> {
        let mut exit = open.leaving;
        let frame = self.frames.last_mut()?;
        if open.is_deferred {
            // A step that fails in a `defer` ends that `defer`. The others are still
            // done, and the run then ends as failed. So it is where what the step
            // awaited failed while the host ended that, and where an action that
            // it uses ends the run with `stop`, which the reader lets no file write.
            if let (
                Some(exit @ (Exit::Failed(_) | Exit::Ended | Exit::Stop)),
                Some(Doing::Block(outer)),
            ) = (exit, frame.doing.last_mut())
            {
                outer.leave(exit);
            }
            // The host ended the run in the middle of deferred steps, and the
            // `defer` that the run was at is over: the run leaves its blocks from
            // here, as it would have where it was ended.
            if cx.work.has_purse() {
                cx.work.puts_off(self.is_put_off());
            }
            if self.ends_after && !self.is_put_off() {
                self.ends_after = false;
                self.ended_below = self.frames.len();
                self.leave(Exit::Ended);
            }
            return None;
        }
        loop {
            match frame.doing.last_mut() {
                Some(Doing::Block(outer)) => {
                    if let Some(exit) = exit {
                        outer.leave(exit);
                    }
                    return None;
                }
                Some(Doing::For(_) | Doing::While(_) | Doing::Stream(_)) => match exit {
                    // The loop goes on with its next turn.
                    None | Some(Exit::Continue) => return None,
                    Some(Exit::Break) => {
                        let_go(frame.doing.pop(), &mut self.closing);
                        exit = None;
                    }
                    Some(_) => let_go(frame.doing.pop(), &mut self.closing),
                },
                // The block after `else` has ended, and its step with it.
                Some(Doing::Call(_) | Doing::Until(_) | Doing::Wait { .. } | Doing::Row(_)) => {
                    frame.doing.pop();
                }
                None => return self.frame_ended(cx, counts, exit),
            }
        }
    }

    /// A use of an action or of a function has ended: what it gives goes to the use
    /// that waits for it, or the run ends.
    fn frame_ended(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        exit: Option<Exit>,
    ) -> Option<Needs> {
        self.frames.pop();
        if self.frames.is_empty() {
            self.stopped = matches!(exit, Some(Exit::Stop));
            return Some(match exit {
                None | Some(Exit::Stop | Exit::Break | Exit::Continue) => Needs::Done(Value::None),
                Some(Exit::Return(value)) => Needs::Done(value),
                Some(Exit::Failed(failure)) => Needs::Failed(failure),
                Some(Exit::Ended) => Needs::Stopped,
            });
        }
        self.enter(cx);
        // The use that waited for this one was open when the host ended the run: it
        // is left in its turn, and no `else` takes a failure that comes so.
        let was_open = self.frames.len() < self.ended_below;
        self.ended_below = self.ended_below.min(self.frames.len());
        match exit {
            Some(Exit::Failed(failure)) if was_open => {
                self.leave(Exit::Failed(failure));
                None
            }
            Some(_) | None if was_open => {
                self.leave(Exit::Ended);
                None
            }
            // `stop` ends the run, and so does the host: every block that the run is
            // in is left.
            Some(exit @ (Exit::Stop | Exit::Ended)) => {
                self.leave(exit);
                None
            }
            None | Some(Exit::Break | Exit::Continue) => self.gave(cx, counts, Ok(Value::None)),
            Some(Exit::Return(value)) => self.gave(cx, counts, Ok(value)),
            Some(Exit::Failed(failure)) => self.gave(cx, counts, Err(failure)),
        }
    }

    /// Begins a step.
    fn step(&mut self, cx: &mut Reference<'_>, counts: &mut Counts, at: StepAt) -> Option<Needs> {
        let form = cx.form;
        // Evaluates a value of the step, which fails with the value.
        macro_rules! value {
            ($at:expr) => {
                match self.value(cx, $at) {
                    Ok(value) => value,
                    Err(failure) => return self.failed(cx, counts, failure),
                }
            };
        }
        let step = step_of(form, at);
        // The names of a use that goes on beside others stay with its steps: the others go on
        // while it waits, in the same places.
        if matches!(step, Step::For { .. } | Step::While { .. })
            && !self.is_use
            && let Some(row) = cx.row_that_stops(at)
        {
            return self.enters_row(cx, counts, row);
        }
        if let Err(failure) = cx.work.count(u64::from(!matches!(step, Step::Free(_)))) {
            return self.failed(cx, counts, failure);
        }
        match step {
            Step::Free(slot) => self.set_slot(*slot, Value::None),
            Step::Let { slot, value } => {
                let value = value!(*value);
                self.set_slot(*slot, value);
            }
            Step::Set {
                slot,
                places,
                add,
                value,
            } => {
                let mut keys = Vec::with_capacity(places.len());
                for place in places {
                    keys.push(value!(*place));
                }
                let value = value!(*value);
                // The name lets go of its value while that is changed, so that the
                // value is changed in place where nothing else holds it.
                let frame = self.frames.last_mut()?;
                let mut target = std::mem::take(&mut frame.slots[*slot as usize]);
                let put = ops::put(&mut target, &keys, &value, *add, cx.work);
                frame.slots[*slot as usize] = target;
                if let Err(failure) = put {
                    return self.failed(cx, counts, failure);
                }
            }
            Step::Keep {
                keep,
                places,
                add,
                value,
            } => {
                let mut keys = Vec::with_capacity(places.len());
                for place in places {
                    keys.push(value!(*place));
                }
                let value = value!(*value);
                // What the name has: what the host keeps, or the value of its `keep`.
                let kept = &form.keeps[*keep as usize];
                let mut target = match cx.facts.kept(&form.name, &kept.name) {
                    Some(target) => {
                        target.hand_over();
                        target
                    }
                    None => value!(kept.begins),
                };
                let most = cx.work.limits().kept;
                let set = ops::put(&mut target, &keys, &value, *add, cx.work).and_then(|()| {
                    // The value is counted as it is kept, and each 64 bytes of that
                    // are a unit, as those of a text that is made are. One that is
                    // more than the place keeps is taken only where the host keeps
                    // one that is larger still under the name: then it is counted up
                    // to that one.
                    let size = crate::tools::kept_size(&target, most).or_else(|| {
                        let past = cx.facts.kept_past(&form.name, &kept.name)?;
                        crate::tools::kept_size(&target, past)
                    });
                    let size = size.ok_or_else(|| {
                        let message = format!(
                            "the kept value `{}` would be more than the {most} bytes that the place keeps for a file",
                            kept.name
                        );
                        Failure::of_limit("kept", most, message)
                    })?;
                    cx.work.count(size.div_ceil(64))?;
                    value::hand_out(std::iter::once(&target), cx.work)?;
                    cx.facts.keep(&form.name, &kept.name, target, size)
                });
                if let Err(failure) = set {
                    return self.failed(cx, counts, failure);
                }
            }
            Step::If { arms, otherwise } => {
                for (test, block) in arms {
                    if value!(*test).holds() {
                        self.push(Doing::Block(Open::new(*block)));
                        return None;
                    }
                }
                if let Some(block) = otherwise {
                    self.push(Doing::Block(Open::new(*block)));
                }
            }
            Step::For { list, take, .. } => {
                // The list and the number of `take` are computed once.
                let through = match self.through(cx, *list) {
                    Ok(through) => through,
                    Err(failure) => return self.failed(cx, counts, failure),
                };
                let take = match take {
                    Some(take) => Some(value!(*take)),
                    None => None,
                };
                match looping(at, through, take.as_ref(), "a `for`") {
                    Ok(looping) => self.push(Doing::For(looping)),
                    Err(failure) => return self.failed(cx, counts, failure),
                }
            }
            Step::ForStream {
                fact, args, take, ..
            } => {
                // The arguments of the fact and the number of `take` are computed once.
                let mut given = Vec::with_capacity(args.len());
                for arg in args {
                    given.push(value!(*arg));
                }
                let take = match take {
                    Some(take) => match value!(*take) {
                        Value::Int(take) => Some(take),
                        other => {
                            let failure = wrong_kind(
                                &[&other],
                                format!(
                                    "`take` takes an int, and this is {}",
                                    other.kind().with_article()
                                ),
                            );
                            return self.failed(cx, counts, failure);
                        }
                    },
                    None => None,
                };
                // They go to the host when it is asked for the first element.
                let of = (*fact, &*cx.form.facts[*fact as usize]);
                let held = fits::reach(cx.form.reaching.as_deref(), of, &given, cx.work);
                if let Err(failure) = held.and_then(|()| value::hand_out(given.iter(), cx.work)) {
                    return self.failed(cx, counts, failure);
                }
                self.push(Doing::Stream(Streaming {
                    at,
                    args: given,
                    stream: None,
                    asked: None,
                    done: 0,
                    take,
                    _open: counts.goes_through(),
                }));
            }
            Step::While { .. } => self.push(Doing::While(at)),
            Step::Wait(time) | Step::Every(time) => {
                let time = match value!(*time) {
                    Value::Duration(time) => time,
                    other => {
                        let failure = wrong_kind(
                            &[&other],
                            format!(
                                "`wait` takes a duration, and this is {}",
                                other.kind().with_article()
                            ),
                        );
                        return self.failed(cx, counts, failure);
                    }
                };
                if time.0 > 0
                    && let Err(failure) = self.hand_out(cx.work)
                {
                    return self.failed(cx, counts, failure);
                }
                let id = counts.ask_for(time);
                let again = matches!(step_of(form, at), Step::Every(_));
                self.push(Doing::Wait {
                    id,
                    rests: time.0 > 0,
                    anew: again,
                });
                return Some(Needs::Wait { id, time, again });
            }
            Step::WaitUntil { limit, .. } => {
                let limit = match value!(*limit) {
                    Value::Duration(limit) => limit,
                    other => {
                        let failure = wrong_kind(
                            &[&other],
                            format!(
                                "`up to` takes a duration, and this is {}",
                                other.kind().with_article()
                            ),
                        );
                        return self.failed(cx, counts, failure);
                    }
                };
                self.push(Doing::Until(Awaiting {
                    at,
                    limit,
                    asked: None,
                }));
            }
            Step::Defer(block) => {
                if let Some(open) = self.open_block() {
                    open.deferred.push(*block);
                }
            }
            Step::Return(value) => {
                let value = value!(*value);
                self.leave(Exit::Return(value));
            }
            Step::Stop => self.leave(Exit::Stop),
            Step::Break => self.leave(Exit::Break),
            Step::Continue => self.leave(Exit::Continue),
            Step::Fail(value) => {
                let value = value!(*value);
                return self.failed(cx, counts, Failure::from_value(&value));
            }
            Step::Call(call) => {
                let uses = match &call.each {
                    None => Ok((None, None)),
                    Some(each) => self.uses(cx, at, each, counts.over),
                };
                let (each, beside, failure) = match uses {
                    Ok((each, beside)) => (each, beside, None),
                    Err(failure) => (None, None, Some(failure)),
                };
                // A use that waits for a call beside inside it is not one of those
                // that go on, so that the call has room for one.
                if beside.is_some() && self.is_use {
                    counts.going = counts.going.saturating_sub(1);
                }
                // Uses beside one another begin with the next turn of the steps.
                let goes_on = beside.is_none();
                self.push(Doing::Call(Calling {
                    at,
                    each,
                    handed: 0,
                    tries: 0,
                    given: None,
                    waits: Waits::Nothing,
                    asked_before: false,
                    beside,
                }));
                // A list or a number that fails is the failure of the step, and its
                // `else` has its turn.
                if let Some(failure) = failure {
                    return self.use_failed(cx, counts, failure);
                }
                if goes_on {
                    return self.call(cx, counts, None);
                }
            }
            Step::Unbuilt(what) => {
                let failure = crate::form::not_built(what);
                return self.failed(cx, counts, failure);
            }
        }
        None
    }

    /// What a call for each element goes through. The list, the number of `take` and
    /// that of `concurrent` or `parallel` are computed once, in this order.
    fn uses(
        &mut self,
        cx: &mut Reference<'_>,
        at: StepAt,
        each: &Each,
        over: bool,
    ) -> Fallible<Uses> {
        let through = self.through(cx, each.list)?;
        let take = each.take.map(|take| self.value(cx, take)).transpose()?;
        let most = each.most.map(|most| self.value(cx, most));
        let most = most.transpose()?;
        let looping = looping(at, through, take.as_ref(), "a call for each element")?;
        let word = if each.apart { "parallel" } else { "concurrent" };
        let beside = most.as_ref().map(|most| Beside::new(most, over, word));
        let beside = beside.transpose()?.map(Box::new);
        Ok((Some((looping, Vec::new())), beside))
    }

    /// Begins the row of a loop that stops for its host.
    fn enters_row(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        row: RowAt,
    ) -> Option<Needs> {
        let deferred = self.is_put_off();
        let frame = self.frames.last_mut()?;
        let rows = cx.rows.as_mut()?;
        rows.files
            .row_begins(rows.program, row.unit, &mut frame.slots);
        frame.doing.push(Doing::Row(InRow {
            unit: row.unit,
            ask: NOTHING,
            id: 0,
            args: None,
            deferred,
        }));
        self.row_goes(cx, counts, row.entry)
    }

    /// The answer to what a row asked of the host: the row goes on with what the use gave,
    /// or the loop has failed.
    fn row(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Option<Needs> {
        let Some(Doing::Row(row)) = self.last() else {
            return None;
        };
        let asked = row.id;
        let mut failure = match answer {
            Some((id, Reply::Gave(value))) if asked == id => {
                return self.row_gave(cx, counts, value);
            }
            Some((id, Reply::Failed(failure))) if asked == id => handed(failure, cx.work),
            _ => not_asked(),
        };
        self.out_of_failed_row(cx, &mut failure);
        self.failed(cx, counts, failure)
    }

    /// The row goes on with what the use gave. What a host hands over is held to the sizes of
    /// values, and counts as what made it.
    #[inline]
    fn row_gave(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        value: Value,
    ) -> Option<Needs> {
        let Some(Doing::Row(row)) = self.last() else {
            return None;
        };
        row.args = None;
        let ask = row.ask;
        if let Err(mut limit) = value.count_made(cx.work) {
            self.out_of_failed_row(cx, &mut limit);
            return self.failed(cx, counts, limit);
        }
        value.hand_over();
        let rows = cx.rows.as_mut()?;
        let ask = rows.program.ask(ask)?;
        rows.files.answered(ask, value);
        self.row_goes(cx, counts, ask.next)
    }

    /// Goes on with the row of a loop until it ends, or stops at a use of an action of a
    /// pack: the host is asked for that. Where it does the action at once, the row goes on.
    fn row_goes(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        entry: u32,
    ) -> Option<Needs> {
        let Some(Doing::Row(row)) = self.frames.last_mut()?.doing.last_mut() else {
            return None;
        };
        counts.deferred = row.deferred;
        let ask = match cx.goes_on((entry, row.unit), counts) {
            Ok(Gave::Asks(ask)) => ask,
            // The loop has ended, or an instruction of it failed.
            gave => {
                self.out_of_row(cx.rows.as_mut());
                match gave {
                    Ok(Gave::Step(flow, value)) => {
                        if let Some(exit) = Exit::of(flow, value) {
                            self.leave(exit);
                        }
                        return None;
                    }
                    Ok(_) => return None,
                    Err(failure) => return self.failed(cx, counts, failure),
                }
            }
        };
        row.ask = ask;
        // The host does the action later.
        let rows = cx.rows.as_mut()?;
        let ask = rows.program.ask(ask)?;
        let at = (ask.block, ask.step);
        let Step::Call(call) = step_of(cx.form, at) else {
            return None;
        };
        let args = rows.files.args_of(ask);
        row.id = counts.next_id - 1;
        row.args = Some(args.clone());
        Some(Needs::Call {
            id: row.id,
            action: ask.action.clone(),
            args,
            at: cx.form.origin_of(call, at),
            apart: false,
            deferred: row.deferred,
        })
    }

    /// Gives up the row that is open, if one is, where it stopped: the loop is over, and the
    /// use has its names again. The step that the row stopped at is given.
    fn out_of_row(&mut self, rows: Option<&mut Rows<'_>>) -> Option<StepAt> {
        let frame = self.frames.last_mut()?;
        let Some(Doing::Row(row)) = frame.doing.last() else {
            return None;
        };
        let (unit, ask) = (row.unit, row.ask);
        frame.doing.pop();
        let rows = rows?;
        rows.files.row_ends(rows.program, unit, &mut frame.slots);
        let ask = rows.program.ask(ask)?;
        Some((ask.block, ask.step))
    }

    /// The same where the use that the row stopped at has failed: a failure without a
    /// place has that of the step.
    #[cold]
    fn out_of_failed_row(&mut self, cx: &mut Reference<'_>, failure: &mut Failure) {
        let Some(at) = self.out_of_row(cx.rows.as_mut()) else {
            return;
        };
        if failure.at.is_none() {
            failure.at = Some(cx.form.origin(at));
        }
    }

    /// The next element of a `for`, or its end.
    fn next_element(&mut self, cx: &mut Reference<'_>, counts: &mut Counts) -> Option<Needs> {
        let frame = self.frames.last_mut()?;
        let Some(Doing::For(looping)) = frame.doing.last_mut() else {
            return None;
        };
        match looping.begins(cx, &mut frame.slots) {
            Ok(Some(block)) => frame.doing.push(Doing::Block(Open::new(block))),
            Ok(None) => {
                frame.doing.pop();
            }
            Err(failure) => return self.failed(cx, counts, failure),
        }
        None
    }

    /// The next element of a stream, or its end: the host is asked for each, and what
    /// it gives is an element gone through, which counts as what made it.
    fn next_of_stream(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Stream(streaming)) = frame.doing.last_mut() else {
            return None;
        };
        let Step::ForStream { fact, block, .. } = step_of(form, streaming.at) else {
            return None;
        };
        let mut reply = match (streaming.asked.take(), answer) {
            (None, None) => None,
            (Some(asked), Some((id, reply))) if asked == id => Some(reply),
            _ => {
                self.pop();
                return self.failed(cx, counts, not_asked());
            }
        };
        if reply.is_none() {
            // The steps were done for as many elements as the `for` takes.
            if streaming.take.is_some_and(|take| streaming.done >= take) {
                self.pop();
                return None;
            }
            reply = streaming.at_hand(cx);
        }
        match reply {
            None => {}
            Some(Reply::Gave(element)) => {
                match streaming.takes(cx, element, &mut frame.slots) {
                    Ok(true) => frame.doing.push(Doing::Block(Open::new(*block))),
                    Ok(false) => {}
                    Err(failure) => return self.failed(cx, counts, failure),
                }
                return None;
            }
            Some(reply) => return self.stream_ends(cx, counts, reply),
        }
        let id = counts.ask();
        streaming.asked = Some(id);
        let (stream, opens) = match streaming.stream {
            Some(stream) => (stream, None),
            None => {
                streaming.stream = Some(id);
                let args = std::mem::take(&mut streaming.args);
                (id, Some((form.facts[*fact as usize].to_string(), args)))
            }
        };
        Some(Needs::Next { id, stream, opens })
    }

    /// A `for` over a stream is over: by the end of its source, or with the failure of it.
    fn stream_ends(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        reply: Reply,
    ) -> Option<Needs> {
        // The host has no stream any more that it would be asked to let go.
        if matches!(reply, Reply::Ended | Reply::Failed(_)) {
            self.frames.last_mut()?.doing.pop();
        } else {
            self.pop();
        }
        match reply {
            Reply::Ended => None,
            // The step has failed with the stream.
            Reply::Failed(failure) => {
                let failure = handed(failure, cx.work);
                self.failed(cx, counts, failure)
            }
            _ => self.failed(cx, counts, not_asked()),
        }
    }

    /// The test of a `while`, before each turn.
    fn test_again(&mut self, cx: &mut Reference<'_>, counts: &mut Counts) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let Some(Doing::While(at)) = frame.doing.last() else {
            return None;
        };
        let Step::While { test, block } = step_of(form, *at) else {
            return None;
        };
        let held = cx
            .work
            .count(1)
            .and_then(|()| Ok(cx.value(*test, &mut frame.slots)?.holds()));
        match held {
            Ok(true) => frame.doing.push(Doing::Block(Open::new(*block))),
            Ok(false) => {
                frame.doing.pop();
            }
            Err(failure) => return self.failed(cx, counts, failure),
        }
        None
    }

    /// A step that takes `else` has failed: the block after it has its turn, or the
    /// failure is that of the block that the step stands in. A limit is taken by
    /// nothing. What the step was in the middle of is the last thing that is open.
    fn step_failed(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        otherwise: Option<Else>,
        failure: Box<Failure>,
    ) -> Option<Needs> {
        match otherwise {
            Some(Else::Pass) if failure.code != FailureCode::Limit => {
                self.pop();
                None
            }
            Some(Else::Steps { block, failed }) if failure.code != FailureCode::Limit => {
                self.set_slot(failed, failure.to_value());
                if let Some(Doing::Call(calling)) = self.frames.last_mut()?.doing.last_mut() {
                    calling.waits = Waits::Else;
                }
                self.push(Doing::Block(Open::new(block)));
                None
            }
            _ => {
                self.pop();
                self.failed(cx, counts, failure)
            }
        }
    }

    /// A `wait until`: its value is worked out, and where it does not hold the host is
    /// asked to say when a fact has changed, and when the limit has passed.
    fn until(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Until(awaiting)) = frame.doing.last_mut() else {
            return None;
        };
        let Step::WaitUntil {
            test, otherwise, ..
        } = step_of(form, awaiting.at)
        else {
            return None;
        };
        let at_limit = match (awaiting.asked, answer) {
            (None, None) => false,
            (Some(asked), Some((id, Reply::Go))) if asked == id => false,
            (Some(asked), Some((id, Reply::AtLimit))) if asked == id => true,
            // The host cannot let the run wait: the step fails where it would have
            // waited, and no `else` takes a limit.
            (Some(asked), Some((id, Reply::Failed(failure)))) if asked == id => {
                let otherwise = *otherwise;
                let failure = handed(failure, cx.work);
                return self.step_failed(cx, counts, otherwise, failure);
            }
            _ => {
                self.pop();
                return self.failed(cx, counts, not_asked());
            }
        };
        if awaiting.asked.is_some() && awaiting.limit.0 > 0 {
            counts.rested(cx.work);
        }
        match cx.value(*test, &mut frame.slots) {
            Ok(value) if value.holds() => {
                frame.doing.pop();
                None
            }
            Ok(_) if at_limit => {
                let failure = Failure::by_language(
                    FailureCode::Timeout,
                    "the value of `wait until` did not hold within its limit",
                );
                self.step_failed(cx, counts, *otherwise, failure)
            }
            Ok(_) => {
                let (limit, again) = (awaiting.limit, awaiting.asked.is_some());
                if let Err(failure) = self.hand_out(cx.work) {
                    return self.step_failed(cx, counts, *otherwise, failure);
                }
                let id = counts.ask();
                if let Some(Doing::Until(awaiting)) = self.last() {
                    awaiting.asked = Some(id);
                }
                Some(Needs::Until { id, limit, again })
            }
            Err(failure) => self.step_failed(cx, counts, *otherwise, failure),
        }
    }

    /// A call: its next use begins, or the use that failed is tried again.
    fn call(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Option<Needs> {
        let form = cx.form;
        let depth = cx.depth;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Call(calling)) = frame.doing.last_mut() else {
            return None;
        };
        let Step::Call(call) = step_of(form, calling.at) else {
            return None;
        };
        match (&calling.waits, answer) {
            (Waits::Nothing, None) => {}
            // What a host hands over is held to the sizes of values, and counts as
            // what made it, as a fact that is read does.
            (Waits::Answer(asked), Some((id, Reply::Gave(value)))) if *asked == id => {
                let mut outcome = value.count_made(cx.work).map(|()| {
                    value.hand_over();
                    value
                });
                if std::mem::take(&mut calling.asked_before)
                    && let (Ok(value), Callee::OfPack { action, .. }) = (&outcome, &call.action)
                    && let Some(failure) = not_given(&form.pack_actions[*action as usize], value)
                {
                    outcome = Err(failure);
                }
                match outcome {
                    // The step of one use is done, and its block goes on in this turn.
                    Ok(value) if calling.each.is_none() => {
                        frame.doing.pop();
                        if let Some(slot) = call.result {
                            frame.slots[slot as usize] = value;
                        }
                        return self.block(cx, counts);
                    }
                    outcome => return self.gave(cx, counts, outcome),
                }
            }
            (Waits::Answer(asked), Some((id, Reply::Failed(failure)))) if *asked == id => {
                let mut failure = handed(failure, cx.work);
                // Another host may have done the call, and nobody can tell.
                if std::mem::take(&mut calling.asked_before)
                    && matches!(&failure.code, FailureCode::Other(code) if &**code == "lost")
                {
                    failure.is_final = true;
                }
                return self.gave(cx, counts, Err(failure));
            }
            (Waits::Pause { id: asked, rests }, Some((id, Reply::Go))) if *asked == id => {
                if *rests {
                    counts.rested(cx.work);
                }
                calling.waits = Waits::Nothing;
            }
            // The host cannot let the run wait: the use has failed with that, and no try of
            // it follows.
            (Waits::Pause { id: asked, .. }, Some((id, Reply::Failed(failure))))
                if *asked == id =>
            {
                let failure = handed(failure, cx.work);
                return self.use_failed(cx, counts, failure);
            }
            _ => {
                self.pop();
                return self.failed(cx, counts, not_asked());
            }
        }
        if calling.given.is_none() {
            // The next use: of a call for each element, that of the next element.
            if let (Some(each), Some((looping, gave))) = (&call.each, &mut calling.each) {
                loop {
                    let Some(element) = looping.element() else {
                        let gave = Value::list(std::mem::take(gave));
                        frame.doing.pop();
                        if let Some(slot) = call.result {
                            frame.slots[slot as usize] = gave;
                        }
                        return None;
                    };
                    let held = cx.work.count(1).and_then(|()| {
                        frame.slots[each.slot as usize] = element;
                        match each.filter {
                            Some(filter) => Ok(cx.value(filter, &mut frame.slots)?.holds()),
                            None => Ok(true),
                        }
                    });
                    match held {
                        Ok(false) => {}
                        Ok(true) => {
                            looping.done += 1;
                            break;
                        }
                        Err(failure) => return self.use_failed(cx, counts, failure),
                    }
                }
            }
            // Its arguments are computed once, and are those of every try.
            let given = match &call.action {
                Callee::OfPack {
                    action,
                    args,
                    names,
                    fits,
                } => {
                    let action = &form.pack_actions[*action as usize];
                    cx.given_to_pack(action, names, (args, fits), &mut frame.slots)
                        .map(Given::OfPack)
                }
                Callee::OfFile {
                    form: of,
                    action,
                    args,
                } => {
                    let action = &cx.forms[*of as usize].actions[*action as usize];
                    cx.given(&action.name, &action.params, args, &mut frame.slots, *of)
                        .map(Given::OfFile)
                }
            };
            match given {
                Ok(given) => calling.given = Some(given),
                Err(failure) => return self.use_failed(cx, counts, failure),
            }
            calling.tries = match tries_of(cx, call.retry.as_ref(), &mut frame.slots) {
                Ok(tries) => tries,
                Err(failure) => return self.use_failed(cx, counts, failure),
            };
        }
        // One try of the use.
        match (&call.action, &calling.given) {
            (Callee::OfPack { action, .. }, Some(Given::OfPack(args))) => {
                if let Err(failure) = counts.call(cx.work) {
                    return self.use_failed(cx, counts, failure);
                }
                if let Err(failure) = args.hand_out(cx.work) {
                    return self.use_failed(cx, counts, failure);
                }
                let id = counts.ask();
                let action = &form.pack_actions[*action as usize];
                let (args, at) = (args.clone(), calling.at);
                let deferred = self.is_put_off();
                if let Some(gave) = cx.facts.act(&Act {
                    values: args.values_held(),
                    by: UsedBy::Step { form, call, at },
                    deferred,
                }) {
                    let gave = handed_at_once(gave, cx.work);
                    return self.gave(cx, counts, gave);
                }
                if let Some(Doing::Call(calling)) = self.last() {
                    calling.waits = Waits::Answer(id);
                }
                Some(Needs::Call {
                    id,
                    action: action.name.clone(),
                    args,
                    at: form.origin_of(call, at),
                    apart: false,
                    deferred,
                })
            }
            (
                Callee::OfFile {
                    form: of, action, ..
                },
                Some(Given::OfFile(given)),
            ) => {
                let action = &cx.forms[*of as usize].actions[*action as usize];
                let deepest = cx.work.limits().depth;
                if depth >= deepest {
                    return self.use_failed(cx, counts, actions_too_deep(deepest));
                }
                let mut slots = value::places(action.slots as usize);
                slots[..given.len()].clone_from_slice(given);
                calling.waits = Waits::Action;
                self.frames.push(Frame {
                    form: *of,
                    slots,
                    doing: vec![Doing::Block(Open::new(action.block))],
                });
                None
            }
            _ => None,
        }
    }

    /// A use has ended: with what it gave, or with a failure, after which it is tried
    /// again where the call says so.
    fn gave(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        outcome: Fallible<Value>,
    ) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Call(calling)) = frame.doing.last_mut() else {
            return None;
        };
        let Step::Call(call) = step_of(form, calling.at) else {
            return None;
        };
        match outcome {
            Ok(value) => {
                calling.given = None;
                calling.waits = Waits::Nothing;
                match &mut calling.each {
                    Some((_, gave)) => {
                        if let Err(failure) = cx.work.list_fits(gave.len() + 1) {
                            return self.use_failed(cx, counts, failure);
                        }
                        gave.push(value);
                    }
                    None => {
                        frame.doing.pop();
                        if let Some(slot) = call.result {
                            frame.slots[slot as usize] = value;
                        }
                    }
                }
                None
            }
            // A failure that is final is not tried again, and neither is a limit.
            Err(failure) if calling.tries == 0 || failure.is_final => {
                self.use_failed(cx, counts, failure)
            }
            Err(_) => {
                calling.tries -= 1;
                calling.waits = Waits::Nothing;
                let wait = call.retry.as_ref().and_then(|retry| retry.wait);
                let wait = wait?;
                match cx.value(wait, &mut frame.slots) {
                    Ok(Value::Duration(time)) => {
                        let rests = time.0 > 0;
                        if rests && let Err(failure) = self.hand_out(cx.work) {
                            return self.use_failed(cx, counts, failure);
                        }
                        let id = counts.ask_for(time);
                        if let Some(Doing::Call(calling)) = self.last() {
                            calling.waits = Waits::Pause { id, rests };
                        }
                        Some(Needs::Wait {
                            id,
                            time,
                            again: false,
                        })
                    }
                    Ok(other) => {
                        let failure = wrong_kind(
                            &[&other],
                            format!(
                                "`wait` after `retry` takes a duration, and this is {}",
                                other.kind().with_article()
                            ),
                        );
                        self.use_failed(cx, counts, failure)
                    }
                    Err(failure) => self.use_failed(cx, counts, failure),
                }
            }
        }
    }

    /// A use has failed for good, and so has its step: the name after `as` is `none`,
    /// and the `else` of the step has its turn.
    fn use_failed(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        failure: Box<Failure>,
    ) -> Option<Needs> {
        let form = cx.form;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Call(calling)) = frame.doing.last() else {
            return self.failed(cx, counts, failure);
        };
        let Step::Call(call) = step_of(form, calling.at) else {
            return None;
        };
        if let Some(slot) = call.result {
            frame.slots[slot as usize] = Value::None;
        }
        self.step_failed(cx, counts, call.otherwise, failure)
    }
}

impl Looping {
    /// The next element, where the loop has one and has not done its steps for as many
    /// as it takes.
    fn element(&mut self) -> Option<Value> {
        if self.take.is_some_and(|take| self.done >= take) {
            return None;
        }
        let element = self.through.get(self.next)?;
        self.next += 1;
        Some(element)
    }

    /// Gives a `for` the next element that its filter lets through, and the block that is
    /// done for it: `None` where the loop is at its end.
    fn begins(&mut self, cx: &mut Reference<'_>, slots: &mut [Value]) -> Fallible<Option<BlockAt>> {
        let Step::For {
            slot,
            filter,
            block,
            ..
        } = step_of(cx.form, self.at)
        else {
            return Ok(None);
        };
        while let Some(element) = self.element() {
            // One element gone through.
            cx.work.count(1)?;
            slots[*slot as usize] = element;
            if let Some(filter) = filter
                && !cx.value(*filter, slots)?.holds()
            {
                continue;
            }
            self.done += 1;
            return Ok(Some(*block));
        }
        Ok(None)
    }
}

/// The failure of an answer that is not what the action gives. Only a run that was made
/// again is answered so by a host that keeps to its packs: the answer came before the
/// pack was another. The same answer would come again, so the failure is final. It is
/// `wrong_kind` for `none` as well: the answer is there, and is not what it should be.
#[cold]
fn not_given(action: &PackAction, value: &Value) -> Option<Box<Failure>> {
    let gives = action.gives.as_deref()?;
    let what = Spot::Said {
        words: &format!("the answer to `{}`", action.name),
        name: &action.name,
    };
    let misfit = fits::refuses(gives, value, &what)?;
    let mut failure = Failure::by_language(FailureCode::WrongKind, misfit.message);
    failure.about = Some(Box::new(misfit.about));
    failure.is_final = true;
    Some(failure)
}

/// What a `for` goes through, with the number of its `take`.
fn looping(at: StepAt, through: Through, take: Option<&Value>, what: &str) -> Fallible<Looping> {
    if let Through::Value(value) = &through {
        ops::elements(value, what)?;
    }
    let take = match take {
        None => None,
        Some(Value::Int(take)) => Some(*take),
        Some(other) => {
            return Err(wrong_kind(
                &[other],
                format!(
                    "`take` takes an int, and this is {}",
                    other.kind().with_article()
                ),
            ));
        }
    };
    Ok(Looping {
        at,
        through,
        next: 0,
        done: 0,
        take,
    })
}

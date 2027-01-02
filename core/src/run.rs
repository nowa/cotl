//! A run: the steps of an action as they are done, one after another (RFC 0017, "The
//! language: steps" and "What a host does").
//!
//! A run goes on until it ends or needs its host: for a use of an action of a pack, or
//! for a time to pass. It then says what it needs, and the host calls it again with the
//! answer. Between two such calls a run holds nothing that is not its own, so a host
//! may put it aside for as long as it likes. A fact is another matter: a value that
//! reads one asks the host at once, through [`Facts`], and gets its answer at once.

use std::cell::Cell;
use std::rc::Rc;

use crate::apart::UseApart;
use crate::check;
use crate::engine::{Files, Places, Program};
use crate::failure::{Failure, FailureCode, Fallible, StopWord, Work};
use crate::form::{Form, Rule};
use crate::pack::Limits;
use crate::purse::{self, Left, Purse};
use crate::reference::steps::{self, Waiting};
use crate::reference::{Facts, Reference, Rows, steps::Machine};
use crate::rules;
use crate::same::Hash;
use crate::saved;
use crate::span::Origin;
use crate::time::Zone;
use crate::value::{self, Duration, Record, Value};

/// What a run needs of its host before it goes on, or how it ended. Each thing that is
/// asked has a number, and the host gives that number back with its answer.
#[derive(Debug)]
#[must_use = "a run goes on when its host answers what it needs, and how it ended is told here alone"]
pub enum Needs {
    /// A use of an action of a pack, with its arguments by their names. The host
    /// answers with what the action gave, or with its failure.
    #[non_exhaustive]
    Call {
        /// The number of what is asked.
        id: u32,
        /// The name of the action.
        action: std::sync::Arc<str>,
        /// Its arguments.
        args: Record,
        /// The step that uses it.
        at: Origin,
        /// Whether the use is one of a call with `parallel`: the host may do it
        /// apart from the run, at the same time as the others of the call and in
        /// whatever order, and answers when it is done.
        apart: bool,
        /// Whether a step that was put off makes the call, itself or through the
        /// actions of the file that it uses: the call is made while a block is left.
        deferred: bool,
    },
    /// A time to let pass. The host answers [`Reply::Go`] when it has passed: at once
    /// where the time is nothing or less. After a time of more than nothing the work
    /// of the run is counted anew.
    #[non_exhaustive]
    Wait {
        /// The number of what is asked.
        id: u32,
        /// How long.
        time: Duration,
        /// Whether it is the wait of a rule's `every`: after it the steps of the rule
        /// are done again for as long as its `when` holds. A host that works a run
        /// out, and does not do it, ends there: the steps are done once.
        again: bool,
    },
    /// A `wait until` whose value does not hold. The host answers [`Reply::Go`] when
    /// a fact has changed, so that the value is worked out again, and
    /// [`Reply::AtLimit`] once the limit has passed since the first time that this was
    /// asked for the step.
    #[non_exhaustive]
    Until {
        /// The number of what is asked.
        id: u32,
        /// The limit of the step.
        limit: Duration,
        /// Whether the step asked before, so that its limit runs already.
        again: bool,
    },
    /// The next element of a stream, for a `for` that goes through it. With `opens`
    /// the stream begins: the fact that gives it, and its arguments in the order of
    /// its parameters. The asks after it name the stream by its number alone. The
    /// host answers with [`Reply::Gave`] and the element, with [`Reply::Ended`] where
    /// the source has ended, or with [`Reply::Failed`]; after the last two the stream
    /// is over.
    #[non_exhaustive]
    Next {
        /// The number of what is asked.
        id: u32,
        /// The number of the stream.
        stream: u32,
        /// The fact and its arguments, where the stream begins.
        opens: Option<(String, Vec<Value>)>,
    },
    /// A `for` was left before its stream ended: the host lets the stream go, and
    /// answers [`Reply::Go`].
    #[non_exhaustive]
    Close {
        /// The number of what is asked.
        id: u32,
        /// The number of the stream.
        stream: u32,
    },
    /// A use of an action of the file that is apart from the run: one of a call with
    /// `parallel`, where the host said by [`Run::apart`] that it does such uses. The
    /// host does it in a run of its own, [`crate::Loaded::start_apart`], and answers
    /// with what that run gave, [`Reply::Gave`], with its failure, [`Reply::Failed`],
    /// or with [`Reply::Stopped`] where it ended with `stop`. Once the host has ended
    /// the run that asked, it ends that run as well, and answers when its deferred
    /// steps are done: [`Reply::Ended`], or the failure of a deferred step.
    #[non_exhaustive]
    Use {
        /// The number of what is asked.
        id: u32,
        /// The use.
        of: UseApart,
    },
    /// The run waits for the answers to what it asked, and asks nothing more before
    /// one comes. It is what [`Run::go`] gives without an answer once everything that
    /// can go on has asked: a host that lets the uses of a call go on beside one
    /// another goes on so after each thing that is asked, and then answers in the
    /// order in which its answers come.
    Answers,
    /// The run is done, and gives this.
    Done(Value),
    /// The run has failed.
    Failed(Box<Failure>),
    /// The host ended the run, and its deferred steps are done.
    Stopped,
}

impl Needs {
    /// The answer that refuses what the run asks, with a failure. `None` where the run asks
    /// nothing.
    pub(crate) fn refused(&self, with: &Failure) -> Option<(u32, Reply)> {
        match self {
            Self::Call { id, .. }
            | Self::Wait { id, .. }
            | Self::Until { id, .. }
            | Self::Next { id, .. }
            | Self::Use { id, .. } => Some((*id, Reply::Failed(Box::new(with.clone())))),
            Self::Close { id, .. } => Some((*id, Reply::Go)),
            Self::Answers | Self::Done(_) | Self::Failed(_) | Self::Stopped => None,
        }
    }
}

/// What a host answers to what a run asked.
#[derive(Clone, Debug)]
pub enum Reply {
    /// The time has passed, or a fact has changed.
    Go,
    /// The limit of a `wait until` has passed.
    AtLimit,
    /// What the action gave, or the next element of the stream.
    Gave(Value),
    /// The stream has ended, or the use that the host did apart was ended with the
    /// run.
    Ended,
    /// The use that the host did apart ended with `stop`, which ends the run.
    Stopped,
    /// The action failed. A failure with the code `limit` is taken by no `else` and
    /// ends the run: a host gives it for a limit of the language alone.
    Failed(Box<Failure>),
}

/// What a run has counted, and what it may still count.
#[derive(Debug)]
pub(crate) struct Counts {
    /// The units of the place, where it sets them.
    pub(crate) most_units: Option<u64>,
    /// The calls of the place, where it sets them.
    pub(crate) most_calls: Option<u64>,
    /// The most uses of calls for each element that go on at a time: the `parallel` of
    /// the place.
    pub(crate) most_going: u32,
    /// The uses that go on beside others now. One that waits for such a call inside
    /// it is not counted.
    pub(crate) going: u32,
    /// The most uses that the host does apart from the run at a time, or 0 where it
    /// does none: the uses of a call with `parallel` take turns in the run then.
    pub(crate) most_apart: u32,
    /// The uses that the host does apart now.
    pub(crate) apart: u32,
    /// Whether the host has ended the run: what is left are deferred steps, of which
    /// the host is handed none.
    pub(crate) ended: bool,
    /// Whether the deferred steps have spent their tenth: those that are left are not
    /// done.
    pub(crate) dropped: bool,
    pub(crate) limits: Limits,
    /// The units of the run so far, without those since it last waited.
    pub(crate) units: u64,
    pub(crate) calls: u64,
    /// The calls that the run may still make.
    pub(crate) calls_left: u64,
    /// The most that it had counted toward its two limits whenever one of them was begun
    /// anew.
    most_spent: Spent,
    /// Whether the run has reached one of its two limits: its deferred steps then have
    /// a tenth of each beside them, and no more.
    pub(crate) over: bool,
    /// Whether a use was refused for the calls of the run, since that was last looked
    /// at.
    refused: bool,
    /// The number of the next thing that is asked of the host.
    pub(crate) next_id: u32,
    /// Whether the row that is done now is of steps that were put off.
    pub(crate) deferred: bool,
    /// The word by which the host ends the run while it computes, where it gave one.
    stop: Option<StopWord>,
    /// Whether the host has ended the run by that word.
    stopped: bool,
    /// Whether a use found that word while others beside it go on: the run has it from then on,
    /// and [`Counts::tenth`] takes it once they are over.
    found: bool,
    /// The units that the run had counted each time that it found that word.
    pub(crate) stopped_at: Vec<u64>,
    /// The units at which the host has the run end, as at that word.
    pub(crate) ends_at: Vec<u64>,
    /// How long the last wait for a time was to be, where it is known.
    pub(crate) waited: Option<Duration>,
    /// What only a run with limits has whose host does uses apart in this process, and such a
    /// use: [`Run::apart_within_limits`].
    shared: Option<Box<Shared>>,
    /// Whether the run ends by its limits at the latest, as at each place below level 3.
    bounded: bool,
    /// How many streams such a run goes through, once it went through one.
    streams: Option<Rc<Cell<u32>>>,
}

/// A `for` goes through a stream, until this is dropped.
#[derive(Debug)]
pub(crate) struct InStream(Rc<Cell<u32>>);

impl Drop for InStream {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// What a run with limits and its uses in other threads have with one another.
#[derive(Debug, Default)]
struct Shared {
    /// What they may still count, while one of them goes on. `calls_left` is 0 then, so that
    /// each call asks the purse.
    purse: Option<Purse>,
    /// Whether the run hands out such uses, which one of them does not.
    hands_out: bool,
    /// The units that the work of the run had counted before it did.
    before: u64,
    /// What the uses had of the tenth, where one of them found that the run has reached a
    /// limit. [`Counts::tenth`] takes it.
    reached: Option<Left>,
    /// What it took to write out what the uses are given and give, in units. It is none of
    /// what the run counts.
    copied: u64,
}

impl Counts {
    /// The counts of a run at a place, or of a function, which makes no call.
    pub(crate) fn new(
        units: Option<u64>,
        calls: Option<u64>,
        parallel: u32,
        limits: Limits,
    ) -> Self {
        Self {
            most_going: parallel,
            going: 0,
            most_apart: 0,
            apart: 0,
            ended: false,
            dropped: false,
            most_units: units,
            most_calls: calls,
            limits,
            units: 0,
            calls: 0,
            calls_left: calls.unwrap_or(u64::MAX),
            most_spent: Spent::default(),
            over: false,
            refused: false,
            next_id: 0,
            deferred: false,
            stop: None,
            stopped: false,
            found: false,
            stopped_at: Vec::new(),
            ends_at: Vec::new(),
            waited: None,
            shared: None,
            bounded: false,
            streams: None,
        }
    }

    /// Whether the run is to end by its limits at the latest.
    pub(crate) fn bounded(mut self, bounded: bool) -> Self {
        self.bounded = bounded;
        self
    }

    /// A `for` begins to go through a stream, which may have no end. While one does, a wait
    /// does not begin the units anew where the run is to end by its limits.
    pub(crate) fn goes_through(&mut self) -> Option<InStream> {
        let streams = self.bounded.then(|| self.streams.get_or_insert_default())?;
        streams.set(streams.get() + 1);
        Some(InStream(Rc::clone(streams)))
    }

    /// Whether a run that is to end by its limits goes through a stream.
    fn is_in_a_stream(&self) -> bool {
        self.streams.as_ref().is_some_and(|open| open.get() > 0)
    }

    /// The counts of the steps of a function. A function makes no call and does not
    /// wait, and its units are those of the value that uses it: no tenth is beside them.
    pub(crate) fn of_function(limits: Limits) -> Self {
        Self {
            over: true,
            ..Self::new(None, None, 1, limits)
        }
    }

    /// The number of the next thing that is asked of the host.
    pub(crate) fn ask(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// The number of a wait for a time.
    pub(crate) fn ask_for(&mut self, time: Duration) -> u32 {
        self.waited = Some(time);
        self.ask()
    }

    /// Whether the units or the calls of the run have a limit.
    pub(crate) fn is_limited(&self) -> bool {
        self.most_units.is_some() || self.most_calls.is_some()
    }

    /// What the run has together with its uses in other threads, while some of them go on.
    fn purse(&self) -> Option<&Purse> {
        self.shared.as_ref()?.purse.as_ref()
    }

    /// The run hands out a use of its own to another thread: what it has left is in a purse
    /// from here on, until [`Counts::settles`]. `None` where it has no limit.
    pub(crate) fn shares(&mut self, work: &mut Work) -> Option<Purse> {
        let shared = self.shared.as_mut()?;
        if shared.purse.is_none() {
            let left = (work.left(), std::mem::take(&mut self.calls_left));
            let purse = Purse::new((self.most_units, self.most_calls), left);
            shared.before = work.units();
            work.draws_on(purse.clone(), false);
            shared.purse = Some(purse);
        }
        shared.purse.clone()
    }

    /// Whether uses that the run handed out have a part of what it may count.
    pub(crate) fn is_shared(&self) -> bool {
        self.apart > 0 && self.purse().is_some()
    }

    /// Whether a run with limits hands out a further use. What goes to a use in another thread
    /// and comes back is copied, which the run does not count: in turns nothing would be. Once
    /// that took as much as all that the run may count, its uses take turns.
    pub(crate) fn shares_more(&self) -> bool {
        let most = self.most_units.unwrap_or(u64::MAX);
        let shared = self.shared.as_ref();
        shared.is_some_and(|shared| shared.hands_out && shared.copied <= most)
    }

    /// So much was copied for a use in another thread.
    pub(crate) fn copied(&mut self, units: u64) {
        if let Some(shared) = &mut self.shared {
            shared.copied = shared.copied.saturating_add(units);
        }
    }

    /// No use goes on in another thread any more: the run has alone what is left.
    pub(crate) fn settles(&mut self, work: &mut Work) {
        let Some(shared) = &mut self.shared else {
            return;
        };
        let Some(purse) = shared.purse.take() else {
            return;
        };
        work.gives_back();
        let (steps, deferred) = purse.settled();
        let units = shared.before.saturating_add(steps.counted);
        work.settles(units, self.most_units.unwrap_or(u64::MAX));
        self.calls += steps.called;
        self.calls_left = steps.calls;
        shared.reached = deferred;
    }

    /// The counts of a use that another run handed out, which draw on what that one has.
    pub(crate) fn of_use(mut self, purse: Option<Purse>) -> Self {
        if purse.is_some() {
            self.calls_left = 0;
            self.shared = Some(Box::new(Shared {
                purse,
                ..Shared::default()
            }));
        }
        self
    }

    /// The work of a run with these counts, as it begins.
    fn work(&self) -> Work {
        let mut work = Work::new(self.most_units, self.limits);
        if let Some(purse) = self.purse() {
            work.draws_on(purse.clone(), false);
        }
        work
    }

    /// Counts one use of an action of a pack.
    #[inline]
    pub(crate) fn call(&mut self, work: &mut Work) -> Fallible<()> {
        if self.calls_left == 0 {
            return self.call_of_the_last(work);
        }
        self.calls_left -= 1;
        self.calls += 1;
        Ok(())
    }

    /// A call where the run has none left by itself: it draws one where it has a purse. The
    /// host may take long for it, so what was drawn and not counted goes back first.
    #[cold]
    fn call_of_the_last(&mut self, work: &mut Work) -> Fallible<()> {
        work.gives_back();
        if !work.draws_a_call() {
            self.refused = true;
            return Err(work.has_no_call(self.most_calls.unwrap_or(u64::MAX)));
        }
        self.calls += 1;
        Ok(())
    }

    /// The work, which ends where the host said by units that the run is to end.
    fn ending(&self, work: Work) -> Work {
        let next = self.ends_at.iter().min();
        work.ending_at(next.map(|units| units.saturating_sub(self.units)))
    }

    /// The run has waited: the work between two waits begins anew.
    pub(crate) fn rested(&mut self, work: &mut Work) {
        // What is left of the tenth of the deferred steps stays what it is.
        if !self.over && !self.is_in_a_stream() {
            self.most_spent = self.spent(work);
            self.units += work.units();
            let fresh = Work::new(self.most_units, self.limits).watching(self.stop.clone());
            *work = self.ending(fresh).in_place_of(work);
        }
    }

    /// The steps of a rule are done again, by its `every`: the run has the calls of its
    /// place anew. Its units are anew after the wait before.
    pub(crate) fn anew(&mut self) {
        // What is left of the tenth of the deferred steps stays what it is.
        if !self.over {
            let calls = self.most_calls.unwrap_or(u64::MAX);
            let used = calls.saturating_sub(self.calls_left);
            self.most_spent.calls = self.most_spent.calls.max(used);
            self.calls_left = calls;
        }
    }

    /// The most that the run has counted toward its two limits. The deferred steps of a
    /// run that has reached one have a tenth beside them, which is none of it. A run that
    /// counts on from one of a place with more calls has more of them left than its own
    /// place gives, and has used none.
    fn spent(&self, work: &Work) -> Spent {
        let most = self.most_spent;
        if self.over {
            return most;
        }
        let units = work.units().min(self.most_units.unwrap_or(u64::MAX));
        let calls = self.most_calls.unwrap_or(u64::MAX);
        let calls = calls.saturating_sub(self.calls_left);
        Spent {
            units: most.units.max(units),
            calls: most.calls.max(calls),
        }
    }

    /// A use has failed with `limit`, and its run awaits those beside it before it leaves its
    /// blocks. Where it was the word of the host, the run takes it now: the host may put it back
    /// before they are over, as one does that ends the run by [`Run::end`] then.
    pub(crate) fn finds_the_word(&mut self, work: &mut Work) {
        self.found |= self.takes_the_word(work);
    }

    /// Whether the word of the host is set, which is put back with this, and where the run
    /// found it is written down.
    fn takes_the_word(&mut self, work: &mut Work) -> bool {
        let stopped = work.take_stopped();
        if stopped {
            let at = self.units + work.units();
            self.stopped_at.push(at);
            // The first of what was to end the run by its units has done so, or the word
            // of the host stands for it.
            let first = (0..self.ends_at.len()).min_by_key(|of| self.ends_at[*of]);
            if let Some(first) = first {
                self.ends_at.remove(first);
            }
        }
        stopped
    }

    /// A failure with `limit` has come. Where the run has spent its units or its calls
    /// for the first time, its deferred steps get a tenth of each beside them, and
    /// `true` is given. Where it has spent that tenth as well, `false`: the deferred
    /// steps that are left are not done.
    ///
    /// The word of a host that ends the run is such a limit: the first time the run
    /// is over, as it is past its units, and the second time the deferred steps that
    /// are left are not done.
    pub(crate) fn tenth(&mut self, work: &mut Work) -> bool {
        let stopped = std::mem::take(&mut self.found) || self.takes_the_word(work);
        self.stopped |= stopped;
        let shared = self.shared.as_mut();
        let reached = shared.and_then(|shared| shared.reached.take());
        let refused = std::mem::take(&mut self.refused);
        let spent = stopped || work.is_spent() || refused || reached.is_some();
        if !spent {
            return true;
        }
        if self.over || work.is_of_the_tenth() {
            self.over = true;
            self.dropped = true;
            return false;
        }
        self.most_spent = self.spent(work);
        self.over = true;
        self.units += work.units();
        if let Some(purse) = self.purse() {
            // The run is a use in another thread: the deferred steps of all have one tenth. Where
            // it is only ended by its host, it goes on with what all of them have, as a use does
            // that is ended by [`Run::end`]: the others have reached no limit by that.
            work.gives_back();
            let mut tenth = Work::new(None, self.limits);
            tenth.draws_on(purse.clone(), purse.is_over());
            let tenth = tenth.watching(self.stop.clone());
            *work = self.ending(tenth).in_place_of(work);
            return true;
        }
        let tenth = Work::new(purse::tenth(self.most_units), self.limits);
        let mut calls = purse::tenth(self.most_calls).unwrap_or(u64::MAX);
        let mut counted = 0;
        // Uses in other threads, which have ended, had some of it.
        if let Some(had) = reached {
            counted = had.counted;
            calls = had.calls;
            self.calls += had.called;
        }
        let tenth = tenth.counted(counted).watching(self.stop.clone());
        *work = self.ending(tenth).in_place_of(work);
        self.calls_left = calls;
        true
    }
}

/// The most that a run has counted toward the two limits of work of its place. Its units
/// are counted anew after each wait in which time passes, and its calls each time that the
/// `every` of a rule has its steps done again: this is the most that either came to. What
/// the deferred steps do once the run has reached a limit is none of it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Spent {
    /// The units, which the `units` of the place limits.
    pub units: u64,
    /// The uses of actions of packs, which the `calls` of the place limits.
    pub calls: u64,
}

/// What a run has counted toward the limits of its place, and whether it has reached
/// one. A host that does a call of a run as a run of another file hands it from the
/// one to the other, [`Run::counted`] and [`Run::counts_on`]: the runs of one use
/// then have the units and the calls of the place together, as the uses of the
/// actions of one file have them.
#[derive(Debug, Clone, Copy)]
pub struct Counted {
    /// The units since the run last waited, or since it reached a limit.
    units: u64,
    calls_left: u64,
    over: bool,
    dropped: bool,
}

/// The steps of a run as far as they have come, with what they have counted.
#[derive(Debug)]
struct Going {
    /// The arguments that the host gave, until the run has begun.
    begins: Option<Record>,
    machine: Machine,
    work: Work,
    counts: Counts,
    /// Whether the run has ended: it then needs nothing more.
    ended: bool,
}

impl Going {
    /// The work with what the host said last of where the run is to end: at its word, and by
    /// units. Whichever of the two was said first, both hold.
    fn looks_anew(&mut self) {
        let work = std::mem::replace(&mut self.work, Work::new(None, self.counts.limits));
        self.work = (self.counts).ending(work.watching(self.counts.stop.clone()));
    }

    /// The steps of a use that another run handed to its host.
    fn of_use(forms: &[Form], of: &UseApart, counts: Counts) -> Self {
        let action = &forms[of.form as usize].actions[of.action as usize];
        let mut slots = value::places(action.slots as usize);
        for (slot, given) in slots.iter_mut().zip(&of.given) {
            *slot = given.clone().into_value();
            // A run with limits says so of what it hands to a use, and counts by it.
            if counts.is_limited() {
                slot.hand_over();
            }
        }
        Self {
            begins: None,
            // The action stands as deep as it stood in the run that asked.
            machine: Machine::new(of.form, action.block, slots, of.depth),
            work: counts.work(),
            counts,
            ended: false,
        }
    }

    fn new(forms: &[Form], action: u32, args: Record, counts: Counts) -> Self {
        let main = forms.len() - 1;
        let of = &forms[main].actions[action as usize];
        let slots = value::places(of.slots as usize);
        Self {
            begins: Some(args),
            // The action that a host begins stands at the first level.
            machine: Machine::new(main as u32, of.block, slots, 1),
            work: Work::new(counts.most_units, counts.limits),
            counts,
            ended: false,
        }
    }

    fn go(
        &mut self,
        forms: &[Form],
        action: u32,
        rows: Option<Rows<'_>>,
        answer: Option<(u32, Reply)>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        if self.ended {
            return Needs::Failed(Failure::by_language(
                FailureCode::Refused,
                "the run has ended, and goes on no more",
            ));
        }
        let main = &forms[forms.len() - 1];
        let mut reference = Reference {
            forms,
            form: main,
            form_at: forms.len() as u32 - 1,
            rows,
            facts,
            zone,
            work: &mut self.work,
            depth: 1,
        };
        if let Some(args) = self.begins.take() {
            let action = &main.actions[action as usize];
            match reference.given_by_host(&action.name, &action.params, &args) {
                Ok(given) => self.machine.begin(given),
                Err(failure) => {
                    self.ended = true;
                    return Needs::Failed(failure);
                }
            }
        }
        let needs = self.machine.go(&mut reference, &mut self.counts, answer);
        self.ended = matches!(needs, Needs::Done(_) | Needs::Failed(_) | Needs::Stopped);
        needs
    }

    /// The same for a run that shares what it may count with uses in other threads, and for such
    /// a use. It asks its host for something after that, or has ended: what it drew and did not
    /// count is there for the others meanwhile.
    #[cold]
    #[inline(never)]
    fn goes_shared(
        &mut self,
        (forms, action): (&[Form], u32),
        rows: Option<Rows<'_>>,
        answer: Option<(u32, Reply)>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        let needs = self.go(forms, action, rows, answer, facts, zone);
        self.work.gives_back();
        needs
    }

    /// The host ends the run, with the failure of what the run awaited where that
    /// has failed. `None` where the steps go on to their end as in `go`.
    fn end(
        &mut self,
        failed: Option<(u32, Box<Failure>)>,
        rows: Option<&mut Rows<'_>>,
    ) -> Option<Needs> {
        if self.ended {
            return None;
        }
        if self.begins.take().is_some() {
            // A run that has not begun awaited nothing.
            self.ended = true;
            return Some(Needs::Stopped);
        }
        self.counts.ended = true;
        self.machine.end(&mut self.counts, failed, rows);
        None
    }

    fn units(&self) -> u64 {
        self.counts.units + self.work.units()
    }

    fn counted(&self) -> Counted {
        Counted {
            units: self.work.units(),
            calls_left: self.counts.calls_left,
            over: self.counts.over,
            dropped: self.counts.dropped,
        }
    }

    fn counts_on(&mut self, counted: Counted) {
        let counts = &mut self.counts;
        // A limit that was reached stays reached: a run that is past one takes no
        // counts from before it.
        if counts.over && !counted.over {
            return;
        }
        counts.over = counted.over;
        counts.dropped = counted.dropped;
        counts.calls_left = counted.calls_left;
        // A run that has reached a limit has the tenth of its deferred steps.
        let most = if counts.over {
            counts.most_units.map(|units| units.div_ceil(10))
        } else {
            counts.most_units
        };
        let work = Work::new(most, counts.limits)
            .counted(counted.units)
            .watching(counts.stop.clone());
        self.work = counts.ending(work).in_place_of(&self.work);
        // Steps that begin after a limit are deferred ones. Steps that go on are told
        // of the limit as they are of one that they reached: they fail with it now.
        if counts.over && self.begins.is_some() {
            self.machine.begins_over();
        }
    }

    /// Steps that were made again from what a host wrote down, with the counts of
    /// the place and what the run had counted. It comes to a limit where it would
    /// have come to it without that.
    fn resumed(machine: Machine, mut counts: Counts, before: Before) -> Self {
        counts.units = before.units.saturating_sub(before.since);
        counts.calls = before.calls;
        counts.calls_left = counts.calls_left.saturating_sub(before.spent);
        // The steps wait under the first number, and ask on from there.
        counts.next_id = 1;
        Self {
            begins: None,
            machine,
            work: Work::new(counts.most_units, counts.limits).counted(before.since),
            counts,
            ended: false,
        }
    }
}

/// What a run had counted when it was written down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Before {
    /// Its units.
    pub(crate) units: u64,
    /// Those of its units that it counted since it last waited for a time: they count
    /// toward the units of its place still.
    pub(crate) since: u64,
    /// Its calls.
    pub(crate) calls: u64,
    /// Those of its calls that count toward the calls of its place.
    pub(crate) spent: u64,
}

/// The files of a run. A run holds them together with the file that they were
/// loaded for, so it goes on where its host has let that file go: a host reads its
/// files again while runs of them wait.
#[derive(Debug)]
pub(crate) struct Held {
    /// The files that were loaded together.
    forms: Rc<Vec<Form>>,
    /// The file of the action, by its number among them: the run has the files up
    /// to it.
    main: usize,
    /// The same files as rows of instructions, where the run is done with them.
    program: Option<Rc<Program>>,
}

impl Held {
    pub(crate) fn new(forms: &Rc<Vec<Form>>, main: usize, program: Option<&Rc<Program>>) -> Self {
        Self {
            forms: Rc::clone(forms),
            main,
            program: program.map(Rc::clone),
        }
    }

    /// The files of the run, the file of the action last.
    fn forms(&self) -> &[Form] {
        &self.forms[..=self.main]
    }

    /// The file of the action.
    fn main(&self) -> &Form {
        &self.forms[self.main]
    }

    /// A rule of the file of the action, by its number.
    fn rule(&self, rule: usize) -> &Rule {
        &self.main().rules[rule]
    }
}

/// Why [`Run::save`] gave no text, in a few words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveError {
    message: &'static str,
}

impl SaveError {
    /// What keeps the run where it is, in a few words.
    #[must_use]
    pub fn message(&self) -> &str {
        self.message
    }
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the run cannot be put away: {}", self.message)
    }
}

impl std::error::Error for SaveError {}

/// A run of an action of a file. It holds the files that it is a run of, and
/// borrows nothing: it outlives the [`crate::Loaded`] that started it.
#[derive(Debug)]
pub struct Run {
    /// The files that were loaded together, the file of the action last.
    held: Held,
    /// The places of the row that is done.
    files: Files,
    /// The number of its action.
    action: u32,
    going: Going,
    /// The same run by the reference alone, where the run checks itself.
    beside: Option<Box<Going>>,
    /// The rule, by its number among the rules of the file, where the action is
    /// what follows one: what the run gives is held to the answers that the events
    /// of the rule take.
    rule: Option<usize>,
}

impl Run {
    pub(crate) fn new(
        held: Held,
        action: u32,
        rule: Option<usize>,
        args: Record,
        counts: Counts,
        beside: Option<Counts>,
    ) -> Self {
        let forms = held.forms();
        let beside = beside.map(|counts| Box::new(Going::new(forms, action, args.clone(), counts)));
        let going = Going::new(forms, action, args, counts);
        Self {
            held,
            files: Files::default(),
            action,
            going,
            beside,
            rule,
        }
    }

    /// A run of a use that another run handed to its host.
    pub(crate) fn of_use(held: Held, of: UseApart, counts: Counts, beside: Option<Counts>) -> Self {
        let forms = held.forms();
        let beside = beside.map(|counts| Box::new(Going::of_use(forms, &of, counts)));
        let going = Going::of_use(forms, &of, counts.of_use(of.purse.clone()));
        Self {
            held,
            files: Files::default(),
            action: of.action,
            going,
            beside,
            rule: None,
        }
    }

    /// What a host that keeps writes down of the run where it waits, so that the run
    /// goes on when the host starts again (RFC 0017, "The language: rules"): a
    /// record in terms of the text. It holds the line and the column of the rule, or
    /// the name of the action where the run is that of an action; what the run has
    /// counted; and its `uses`: for each use of an action that the run is inside, the
    /// outermost first, the file and the action, the names of the text with their
    /// values, and what is open in it, each by the word of its step, its line and its
    /// column, the step at which the use waits last. A column counts the bytes of its
    /// line, from 1.
    ///
    /// A run that has asked for an action is written as well, with the action, its pack
    /// and its arguments, for a host whose call outlasts it: one that finds out later,
    /// by a name that it gave the call, whether the call was begun and how it ended.
    /// Such a host has what is written on its disk before it begins the call. Of any
    /// other call nothing would be known when the run goes on, so its host keeps
    /// nothing of the run there.
    ///
    /// [`Run::save`] gives the same as a text, which also says later whether the files are
    /// still the same.
    ///
    /// `None` where nothing is written of the run: it has not begun, has ended or is
    /// being ended, it has reached a limit, or it waits for something else than a time
    /// and one answer: for a stream, for the uses of a call with `concurrent` or
    /// `parallel`, for a call in a `defer`, or for one in a `for` over a stream. Such a
    /// run is lost with its host.
    pub fn written(&self) -> Option<Record> {
        let (going, counts) = (&self.going, &self.going.counts);
        let quiet = !(going.ended || going.begins.is_some() || counts.over || counts.ended)
            && counts.going == 0
            && counts.apart == 0
            && !counts.stopped;
        if !quiet {
            return None;
        }
        let uses = going.machine.written(self.held.forms(), self.places());
        if crate::CHECKS
            && let Some(beside) = &self.beside
        {
            let by_reference = beside.machine.written(self.held.forms(), None);
            check::same_written(uses.as_ref(), by_reference.as_ref());
        }
        let uses = uses?;
        let main = self.held.main();
        let most_calls = counts.most_calls.unwrap_or(u64::MAX);
        let spent = most_calls.saturating_sub(counts.calls_left);
        let count = |count: u64| Value::Int(i64::try_from(count).unwrap_or(i64::MAX));
        let mut written = Record::default();
        match self.rule {
            Some(rule) => {
                let rule = self.held.rule(rule);
                let (line, column) = steps::stands(main, rule.span.start);
                written.set("line".into(), Value::Int(line));
                written.set("column".into(), Value::Int(column));
            }
            None => {
                let action = main.actions.get(self.action as usize)?;
                written.set("action".into(), Value::text(&*action.name));
            }
        }
        written.set("units".into(), count(going.units()));
        written.set("since".into(), count(going.work.units()));
        written.set("calls".into(), count(counts.calls));
        written.set("spent".into(), count(spent));
        written.set("uses".into(), uses);
        Some(written)
    }

    /// The run as a text, to put it away while it waits and to have it again with
    /// [`crate::Loaded::resume_saved`], in another process or with a later version of this
    /// crate. The text has the steps, the values and the counts of the run, as
    /// [`Run::written`] does, and what tells whether its files are the same then. A host
    /// keeps with it the moment at which a wait is over, or the name of the call that the run
    /// waits for, since neither is known here.
    ///
    /// # Errors
    ///
    /// Where the run cannot be put away, with the reason: what [`Run::written`] has nothing
    /// for.
    pub fn save(&self) -> Result<String, SaveError> {
        let written = self.written().ok_or_else(|| SaveError {
            message: self.stays(),
        })?;
        let mut said = Record::default();
        said.set("run".into(), Value::Record(written));
        if let Some(Waiting::Time {
            time: Some(time), ..
        }) = self.waits()
        {
            said.set("time".into(), Value::Duration(time));
        }
        Ok(saved::write(
            Hash::of_all(self.held.forms()),
            &Value::Record(said),
        ))
    }

    /// Why nothing is written of the run.
    fn stays(&self) -> &'static str {
        let (going, counts) = (&self.going, &self.going.counts);
        if going.ended {
            "the run has ended"
        } else if going.begins.is_some() {
            "the run has not begun"
        } else if counts.ended || counts.stopped {
            "the run is being ended"
        } else if counts.over {
            "the run has reached a limit"
        } else if counts.going > 0 || counts.apart > 0 {
            "the run has several calls that go on side by side"
        } else {
            "the run reads a stream, or waits for a call of a deferred step"
        }
    }

    /// How long the run is to wait in all, for one that was made again.
    pub(crate) fn is_to_wait(&mut self, time: Duration) {
        self.going.counts.waited = Some(time);
    }

    /// The rule of the run, by its number among the rules of the file, where the run
    /// is that of a rule: a host that made the run again from what was written down
    /// reads here whose run it is.
    pub fn rule(&self) -> Option<usize> {
        self.rule
    }

    /// What the run waits for, where that is a time or the answer to one call: a host
    /// that made the run again from what was written down reads here what it is to
    /// answer. A call is not asked for a second time: only a `retry` in the text uses
    /// its action again.
    pub fn waits(&self) -> Option<Waiting> {
        if self.going.ended {
            return None;
        }
        let time = self.going.counts.waited;
        self.going
            .machine
            .waiting(self.held.forms(), self.places(), time)
    }

    /// The program and the places of the run, where it is done with the rows of the engine.
    fn places(&self) -> Option<Places<'_>> {
        let program = self.held.program.as_deref()?;
        Some(Places {
            program,
            files: &self.files,
        })
    }

    /// The run that was written down, made again: its steps for the engine, and
    /// beside them those for the reference where the run checks itself.
    pub(crate) fn resumed(
        held: Held,
        of: (u32, Option<usize>),
        machines: (Machine, Option<Machine>),
        counts: impl Fn() -> Counts,
        before: Before,
    ) -> Self {
        let (machine, twin) = machines;
        let beside = twin.map(|twin| Box::new(Going::resumed(twin, counts(), before)));
        Self {
            held,
            files: Files::default(),
            action: of.0,
            going: Going::resumed(machine, counts(), before),
            beside,
            rule: of.1,
        }
    }

    /// Goes on with the run until it ends or needs its host. The first time, nothing
    /// is answered; after that, the answer to what the run asked, with its number.
    ///
    /// The arguments are looked at when the run begins: with one that its action does
    /// not take, or without one that it needs, the run fails with `bad_arguments` and
    /// has done nothing.
    ///
    /// Without an answer, a run that waits for one gives [`Needs::Answers`], and is
    /// as it was.
    ///
    /// A run that has ended fails with `refused` when it is asked to go on, and so
    /// does one that is given an answer to what it did not ask.
    ///
    /// What the run of a rule gives is its answer to the event. It is held to the
    /// answers that the events of the rule take, as the reader holds an answer that
    /// is written: one that they do not take, or whose fields are not what its
    /// parameters take, fails the run with `bad_arguments`, and a value that is no
    /// answer with `wrong_kind`. The deferred steps of the run are done by then.
    pub fn go(
        &mut self,
        answer: Option<(u32, Reply)>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        let needs = self.turn(answer, facts, zone);
        if let (Needs::Done(gave), Some(rule)) = (&needs, self.rule)
            && let Err(failure) = rules::taken(self.held.rule(rule), gave)
        {
            return Needs::Failed(failure);
        }
        needs
    }

    /// One turn of the run, with the reference beside it where the run checks itself.
    fn turn(
        &mut self,
        answer: Option<(u32, Reply)>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        let (forms, action) = (self.held.forms(), self.action);
        let rows = self.held.program.as_deref().map(|program| Rows {
            program,
            files: &mut self.files,
        });
        let Some(beside) = &mut self.beside else {
            if self.going.counts.shared.is_some() {
                let of = (forms, action);
                return self.going.goes_shared(of, rows, answer, facts, zone);
            }
            return self.going.go(forms, action, rows, answer, facts, zone);
        };
        // The reference does the same turn, with the same answer of the host and with
        // the facts as the host gave them to the engine.
        let same_answer = answer.clone();
        let mut told = check::Told::new(facts);
        let needs = self.going.go(forms, action, rows, answer, &mut told, zone);
        if self.going.counts.stopped || self.going.counts.found {
            // The host ended the run where it computed. The reference counts in
            // other pieces and would be ended elsewhere, so it is let go.
            self.beside = None;
            return needs;
        }
        let mut again = told.again();
        let by_reference = beside.go(forms, action, None, same_answer, &mut again, zone);
        again.ended();
        check::same_needs(&needs, &by_reference);
        check::same_counts(
            (self.going.units(), self.going.counts.calls),
            (beside.units(), beside.counts.calls),
            &needs,
        );
        needs
    }

    /// The host ends the run. What the run waited for is given up, and it leaves every
    /// block that it is in, the innermost first, with the deferred steps of each. Those
    /// may use actions: the run then needs its host as in [`Run::go`], which goes on
    /// with it, until it gives [`Needs::Stopped`], or its failure where a deferred step
    /// failed. A host that will not wait longer for them drops the run.
    ///
    /// A run that is in the middle of deferred steps tidies up already, and does that
    /// `defer` to its end first: what a deferred step asked is awaited still, and
    /// the host goes on with it. Such a step waits for nothing but its calls, and
    /// each of them says so, [`Needs::Call`] with `deferred`: a host gives up
    /// everything else that the run asked. Where the run awaits nothing else, this
    /// gives [`Needs::Answers`]. The run leaves its blocks where that `defer` is
    /// over. Of uses side by side, each is ended so by itself.
    ///
    /// A run that is ended before it said how it ended is never done: one whose last
    /// step was done, and which only let its streams go, is stopped as well. One that
    /// had failed gives its failure.
    pub fn end(&mut self, facts: &mut dyn Facts, zone: &dyn Zone) -> Needs {
        self.ends(None, facts, zone)
    }

    /// The host ends the run as [`Run::end`] does, where what the run awaited under
    /// this number has failed while the host ended that: a run of another file did
    /// the call, the host ended it first, and a deferred step of it failed, or it had
    /// failed before. The run leaves its blocks as failed with that failure, and no
    /// `else` takes it. A run that had failed before ends with its own failure, the
    /// first, but a `limit` stands before any other.
    pub fn end_failed(
        &mut self,
        id: u32,
        failure: Box<Failure>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        self.ends(Some((id, failure)), facts, zone)
    }

    fn ends(
        &mut self,
        failed: Option<(u32, Box<Failure>)>,
        facts: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Needs {
        let twin = self.beside.as_mut();
        let by_reference = twin.and_then(|beside| beside.end(failed.clone(), None));
        let mut rows = self.held.program.as_deref().map(|program| Rows {
            program,
            files: &mut self.files,
        });
        let ended = self.going.end(failed, rows.as_mut());
        match ended {
            Some(needs) => {
                if let (Some(_), Some(by_reference)) = (&self.beside, &by_reference) {
                    check::same_needs(&needs, by_reference);
                }
                needs
            }
            None => self.go(None, facts, zone),
        }
    }

    /// Gives the run a word of its host to look at. While the run computes and asks
    /// its host for nothing, it looks at the word every so many units; once the word
    /// is set, the run has reached a limit: what it does fails with `limit`, which
    /// nothing takes, it leaves its blocks with their deferred steps, and ends as
    /// failed. The run puts the word back when it finds it set. Found set once more,
    /// it ends the deferred steps that are left.
    ///
    /// A failure with the code `limit` that the host gives while the word is set, as
    /// from a fact that waited for something, is that end as well.
    ///
    /// The word is a `&'static AtomicBool` or an `Arc<AtomicBool>`: a host that ends
    /// one of several runs shares a flag with that run alone.
    pub fn stop_at(&mut self, word: impl Into<StopWord>) {
        self.going.counts.stop = Some(word.into());
        self.going.looks_anew();
    }

    /// Ends the run where it has counted so many units of [`Run::units`], as it ends
    /// where it finds the word of its host set, [`Run::stop_at`]: a host that does a run
    /// again ends it so where [`Run::stopped_at`] said that it was. Each of the numbers
    /// ends it once, and they take the place of those that were said before. Where the
    /// run finds that word itself, it stands for the first of the numbers that are left.
    pub(crate) fn end_at_units(&mut self, units: Vec<u64>) {
        if units.is_empty() && self.going.counts.ends_at.is_empty() {
            return;
        }
        self.going.counts.ends_at = units;
        self.going.looks_anew();
    }

    /// The units that the run had counted each time that it found the word of its host
    /// set while it computed.
    pub(crate) fn stopped_at(&self) -> &[u64] {
        &self.going.counts.stopped_at
    }

    /// Says that the host does uses apart from the run, at most so many at a time:
    /// the uses of an action of the file by a call with `parallel` are then asked of
    /// the host, [`Needs::Use`], and are not done in the run. Without this, and with
    /// 0, they take turns in the run, as those of a call with `concurrent` do. It is
    /// said before the run first goes on.
    ///
    /// A run that is held to `units` or to `calls` hands out nothing, since both are
    /// counted in one run: [`crate::Loaded::may_hand_out`] says whether a place sets
    /// either, and [`Run::apart_within_limits`] lets such a run do it. Neither does a run
    /// after it has reached a limit, or after its host has ended it: what it does then are
    /// deferred steps.
    ///
    /// The `parallel` of the place holds for the run with the uses that it hands
    /// out. A use apart counts as one of it where its action has no call with
    /// `concurrent` or `parallel` in its steps, nor reaches one. Where it has, the
    /// use counts as its share: the `parallel` of the place divided by the most uses
    /// of its call that go on at a time, which is the number that the call says, held
    /// to `most` and to the place; and the uses of calls for each element inside that
    /// use are held to the share. So what a use apart has room for follows from the
    /// text and the place, and from the host only where it does fewer at a time than
    /// the call says.
    pub fn apart(&mut self, most: u32) {
        let limited = self.going.counts.is_limited();
        let most = if limited { 0 } else { most };
        self.hands_out(most);
    }

    /// Says what [`Run::apart`] says, of a run that is held to `units` or to `calls` too. Its
    /// uses apart are done in other threads of this process, where they count together what
    /// the place gives the run.
    ///
    /// Such a run hands out the uses of a call that its own steps make, one after another: of
    /// a call inside a use of another call they take turns, and so they do in a use that was
    /// handed out, which may be told this too. They take turns as well where the call has a
    /// `retry` with a `wait`, and where its action waits for a time or for a change, or reaches
    /// one that does: the units begin anew then for the whole run.
    ///
    /// A use waits in its thread while another one may still give back units that it does not
    /// need. So each use that the host was handed has a thread of its own to go on in, or goes
    /// on after those that were handed to it before have ended or have asked for something.
    ///
    /// While such uses go on, [`Run::counted`], [`Run::units`] and [`Run::calls`] say what each
    /// run has counted itself; with the answer to the last of them the run has what they
    /// counted. [`Run::counts_on`] is not for a use that was handed out so.
    pub fn apart_within_limits(&mut self, most: u32) {
        if self.going.counts.is_limited() {
            // The reference beside it would count a second time.
            self.beside = None;
            let shared = self.going.counts.shared.get_or_insert_default();
            // A use has the purse of the run that handed it out, and makes none of its own.
            shared.hands_out |= shared.purse.is_none();
        }
        self.hands_out(most);
    }

    fn hands_out(&mut self, most: u32) {
        let most = most.min(self.going.counts.most_going);
        let twin = self.beside.as_mut().map(|beside| &mut beside.counts);
        for counts in std::iter::once(&mut self.going.counts).chain(twin) {
            counts.most_apart = most;
        }
    }

    /// Whether the run ended with `stop`. A run of a use that was handed to a host
    /// then ends the run that asked for it.
    pub fn has_stopped(&self) -> bool {
        self.going.machine.has_stopped()
    }

    /// Whether the host has ended the run by its word. Such a run has reached a
    /// limit, and leaves its blocks already, with their deferred steps.
    pub fn is_stopped(&self) -> bool {
        self.going.counts.stopped
    }

    /// Whether uses of a call with `parallel` go on now. What the run asks then is
    /// asked by one of them: the steps outside such a call wait for it.
    pub fn side_by_side(&self) -> bool {
        self.going.counts.going > 0
    }

    /// What the run has counted toward the limits of its place: [`Counted`].
    pub fn counted(&self) -> Counted {
        self.going.counted()
    }

    /// The run counts on from what another run of the same place counted, and has
    /// what that one had left: its units until it next waits, its calls, and, where
    /// that one had reached a limit, the tenth of the deferred steps. A host says it
    /// to a run that it begins for a call of another, before the run first goes on,
    /// and to that other with what the run counted, once the run has ended.
    ///
    /// A run that is told of a limit so, and has steps that go on, fails with
    /// `limit` when it next goes on, whatever it is answered then, and leaves its
    /// blocks with their deferred steps. Answered with the failure of the run that
    /// reached the limit, it fails with that one, which says where the limit was
    /// reached. A run that begins so does deferred steps, and fails where their
    /// tenth is spent.
    ///
    /// A limit that was reached stays reached: a run that is past one takes no
    /// counts from before it. The word of a host, [`Run::stop_at`], is of each run,
    /// and is not handed on with the counts.
    pub fn counts_on(&mut self, counted: Counted) {
        self.going.counts_on(counted);
        if let Some(beside) = &mut self.beside {
            beside.counts_on(counted);
        }
    }

    /// The name of the event that set off this run of a rule, and the event, as long as
    /// the run holds them.
    pub(crate) fn event(&self) -> Option<(&crate::Text, &Record)> {
        self.rule?;
        let given = |name| {
            self.going
                .begins
                .as_ref()
                .and_then(|args| args.get_str(name))
        };
        let lies = |slot| self.going.machine.outermost(slot, self.places());
        let event = given("event").or_else(|| lies(0))?;
        let name = given("event_name").or_else(|| lies(1))?;
        match (name, event) {
            (Value::Text(name), Value::Record(event)) => Some((name, event)),
            _ => None,
        }
    }

    /// The units that the run has counted, and with them those that it counted on
    /// from, since the run that counted them last waited.
    pub fn units(&self) -> u64 {
        self.going.units()
    }

    /// The uses of actions of packs that the run has made.
    pub fn calls(&self) -> u64 {
        self.going.counts.calls
    }

    /// The most that the run has counted toward the two limits of work of its place.
    pub fn spent(&self) -> Spent {
        self.going.counts.spent(&self.going.work)
    }
}

//! A call for each element whose uses go on beside one another (RFC 0017, "The
//! language: steps").
//!
//! Each use that goes on is a strand of its own: an action of a pack that the host
//! does, a time between two tries, or the steps of an action of the file, which are a
//! machine of their own. The steps of the strands are done one at a time: a strand
//! goes on until it needs its host, and then another has its turn. Only what the
//! strands wait for goes on at the same time, with the host.
//!
//! The order is fixed, so that the same answers in the same order give the same run.
//! An answer goes to the strand that asked, which goes on. Then each strand that does
//! not wait for an answer goes on, in the order of the elements. Then the next use
//! begins, while the call and the place have room for one.

use super::{
    Doing, Exit, Given, Look, Looping, Machine, StepAt, handed, handed_at_once, handed_back,
    not_asked, reached, step_of,
};
use crate::apart::{Sent, UseApart};
use crate::failure::{Failure, FailureCode, Fallible};
use crate::form::{Call, Callee, Each, Form, Step};
use crate::reference::{Act, Reference, UsedBy, wrong_kind};
use crate::run::{Counts, Needs, Reply};
use crate::value::{self, Value};

/// What a use that goes on waits for.
#[derive(Debug)]
enum Going {
    /// The host does an action of a pack: the number of what was asked.
    Asked(u32),
    /// The time between two tries passes: the number of what was asked, and whether
    /// any time passes in it.
    Pausing { id: u32, rests: bool },
    /// An action of the file is done, as a strand of its own.
    Strand(Box<Machine>),
    /// The host does an action of the file apart from the run: the number of what
    /// was asked.
    Apart(u32),
}

/// One use of the action, for one element.
#[derive(Debug)]
struct Use {
    /// Its number among the uses of the call, in the order of the elements.
    number: usize,
    /// Its element, which the `wait` of a `retry` may read.
    element: Value,
    given: Given,
    /// How many times it is still tried again.
    tries: u32,
    going: Going,
}

impl Use {
    /// Whether the use waits for the answer to what has this number.
    fn awaits(&self, id: u32) -> bool {
        match &self.going {
            Going::Asked(asked) | Going::Pausing { id: asked, .. } | Going::Apart(asked) => {
                *asked == id
            }
            Going::Strand(machine) => machine.awaits(id),
        }
    }

    /// Whether the use is a strand that goes on without an answer.
    fn can_go(&self) -> bool {
        matches!(&self.going, Going::Strand(machine) if !machine.awaiting())
    }
}

/// How a use ended that gave no value.
#[derive(Debug)]
pub(super) enum Fell {
    Failed(Box<Failure>),
    /// With `stop`, which ends the run.
    Stopped,
    /// Because other steps of the run had reached one of its two limits.
    Reached,
    /// The host answered what the call did not ask.
    Misled,
}

impl Fell {
    /// What stands before what: a host that misled before all, then a limit, since
    /// nothing takes it, and the limit that the run reached before the failures of the
    /// steps that met it.
    fn rank(&self) -> u8 {
        match self {
            Self::Misled => 3,
            Self::Failed(failure) if failure.code == FailureCode::Limit => 2,
            Self::Reached => 1,
            Self::Failed(_) | Self::Stopped => 0,
        }
    }
}

/// The uses of a call that go on beside one another.
#[derive(Debug)]
pub(super) struct Beside {
    /// The most uses of this call that go on at a time.
    most: usize,
    /// The uses that go on, in the order of their elements.
    uses: Vec<Use>,
    /// What each use gave, by its number.
    pub(super) gave: Vec<Value>,
    /// The numbers of those that gave what may hold a part of bytes, since what the uses hold
    /// was handed over last.
    came: Vec<usize>,
    /// Whether the list has no further element.
    dry: bool,
    /// The use with the least number that failed or ended the run, and how. After it
    /// no further use begins, and those that go on are awaited.
    pub(super) fell: Option<(usize, Fell)>,
    /// Whether the host ended the run: the strands leave their blocks, and no use
    /// begins.
    pub(super) ending: bool,
    /// Whether the call began after the run had reached one of its two limits: it is
    /// then of the deferred steps, which have their tenth.
    began_over: bool,
}

/// What a call beside is given of the use that it stands in.
struct Around<'a> {
    form: &'a Form,
    depth: u32,
    /// The step of the call.
    at: StepAt,
    call: &'a Call,
    each: &'a Each,
    slots: &'a mut [Value],
    looping: &'a mut Looping,
    /// Whether a step that was put off makes the call.
    deferred: bool,
    /// Whether the call stands in a use of another call whose uses go on beside one another.
    is_inside: bool,
}

impl Around<'_> {
    /// Whether what the uses of this call are given, and what they give, counts as handed over
    /// between a run and its host: where the call says `parallel` and the run has limits. So
    /// the run counts the same whether its host does the uses apart or they take turns.
    fn crosses(&self, counts: &Counts) -> bool {
        self.each.apart && counts.is_limited()
    }

    /// Whether the host does the uses of this call apart from the run: the call says
    /// `parallel`, it uses an action of the file, and the host does such uses. What
    /// a deferred step does stays in the run: a host that ends the run lets it go
    /// on there, and ends the uses that it does apart. Once the run has reached a
    /// limit or its host has ended it, what it does are deferred steps.
    ///
    /// An action that the host asks a program or the source of its events for stays in the
    /// run, and every action that reaches one: that pipe is of the run alone. A run that is
    /// held to `units` or to `calls` hands out only what shares them with it from its
    /// beginning to its end: a use that waited for a time would have the units begin anew for
    /// all.
    fn hands_out(&self, forms: &[Form], counts: &Counts) -> bool {
        let Callee::OfFile { form, action, .. } = &self.call.action else {
            return false;
        };
        if !self.each.apart
            || counts.most_apart == 0
            || self.deferred
            || counts.over
            || counts.ended
        {
            return false;
        }
        let action = &forms[*form as usize].actions[*action as usize];
        let waits = || {
            let retry = self.call.retry.as_ref();
            action.may_rest || retry.is_some_and(|retry| retry.wait.is_some())
        };
        !action.asks_outside
            && (!counts.is_limited() || (counts.shares_more() && !self.is_inside && !waits()))
    }
}

/// What came of a turn of a call beside.
enum Went {
    /// The host is asked something.
    Asks(Needs),
    /// Every use that goes on waits for an answer.
    Waits,
    /// No use goes on, and none begins.
    Over,
}

/// What came of a turn of one use.
enum Turned {
    Asks(Needs),
    /// The use goes on, and waits.
    Waits,
    /// The use has failed, and is tried again at once. It is said, and not done where it is
    /// found: a file may say a million tries, and each would stand in the one before it.
    Again,
    /// The use is over.
    Ended,
}

impl Beside {
    /// How many of the uses that go on at a time a use apart of this call counts as.
    /// One, where its action has no uses of its own side by side: such a use needs no
    /// room, so as many go on as the call says and the place lets, whatever else the
    /// run does. Otherwise the `parallel` of the place, divided among the most uses
    /// of the call that go on at a time: that is the number that the call says, held
    /// to what the host does apart at a time and so to the place. The uses inside a
    /// use apart are held to that many, so that of the whole run no more go on at a
    /// time than the place says.
    fn share(&self, around: &Around<'_>, cx: &Reference<'_>, counts: &Counts) -> u32 {
        let needs_room = match &around.call.action {
            Callee::OfFile { form, action, .. } => {
                cx.forms[*form as usize].actions[*action as usize].side_by_side
            }
            Callee::OfPack { .. } => false,
        };
        if !needs_room {
            return 1;
        }
        let said = u32::try_from(self.most).unwrap_or(u32::MAX);
        let at_a_time = said.min(counts.most_apart).max(1);
        (counts.most_going / at_a_time).max(1)
    }

    /// The uses of a call with `concurrent N` or `parallel N`, whichever word it
    /// says, and whether the run has reached one of its two limits before it.
    pub(super) fn new(most: &Value, over: bool, word: &str) -> Fallible<Self> {
        let most = match most {
            Value::Int(most) if *most >= 1 => usize::try_from(*most).unwrap_or(usize::MAX),
            Value::Int(_) => {
                return Err(Failure::by_language(
                    FailureCode::OutOfRange,
                    format!("`{word}` takes a whole number of 1 or more"),
                ));
            }
            other => {
                return Err(wrong_kind(
                    &[other],
                    format!(
                        "`{word}` takes an int, and this is {}",
                        other.kind().with_article()
                    ),
                ));
            }
        };
        Ok(Self {
            most,
            uses: Vec::new(),
            gave: Vec::new(),
            came: Vec::new(),
            dry: false,
            fell: None,
            ending: false,
            began_over: over,
        })
    }

    /// Whether a use waits for the answer to what has this number.
    pub(super) fn awaits(&self, id: u32) -> bool {
        self.uses.iter().any(|one| one.awaits(id))
    }

    /// What the uses hold and gave, a value at a time, but for what was handed over before.
    pub(super) fn each_held(&self, each: &mut Look<'_>) -> Fallible<()> {
        (self.came.iter()).try_for_each(|number| each(&self.gave[*number]))?;
        if let Some((_, Fell::Failed(failure))) = &self.fell {
            each(&failure.result)?;
        }
        for one in &self.uses {
            each(&one.element)?;
            // What an action of a pack is used with was handed over then.
            if let Given::OfFile(args) = &one.given {
                args.iter().try_for_each(&mut *each)?;
            }
            if let Going::Strand(machine) = &one.going {
                machine.each_held(true, each)?;
            }
        }
        Ok(())
    }

    /// All that the uses hold and gave was handed over.
    pub(super) fn handed_over(&mut self) {
        self.came.clear();
        for one in &mut self.uses {
            if let Going::Strand(machine) = &mut one.going {
                machine.handed_over(true);
            }
        }
    }

    /// The host ends the run: the strands leave their blocks with their deferred
    /// steps, and what the other uses waited for is given up. A use that the host
    /// does apart is awaited: the host ends it, and answers when its deferred steps
    /// are done.
    ///
    /// With a failure, what a use awaited under that number has failed while the
    /// host ended it: it is the failure of that use.
    pub(super) fn end(&mut self, counts: &mut Counts, mut failed: Option<(u32, Box<Failure>)>) {
        self.ending = true;
        let mut fell = None;
        self.uses.retain_mut(|one| {
            let own = match &failed {
                Some((id, _)) if one.awaits(*id) => failed.take(),
                _ => None,
            };
            match &mut one.going {
                Going::Strand(machine) => {
                    machine.end(counts, own, None);
                    true
                }
                Going::Apart(_) => true,
                _ => {
                    counts.going = counts.going.saturating_sub(1);
                    fell = own.map(|(_, failure)| (one.number, failure));
                    false
                }
            }
        });
        // A failure that no use awaited is that of the call.
        let fell = fell.or(failed.map(|(_, failure)| (usize::MAX, failure)));
        if let Some((number, failure)) = fell {
            self.fall(number, Fell::Failed(failure));
        }
    }

    /// A use failed or ended the run: of several, the one with the least number
    /// counts. A limit stands before any other, and of several limits the first that
    /// came.
    fn fall(&mut self, number: usize, fell: Fell) {
        let stands = self.fell.as_ref().is_some_and(|(least, first)| {
            let (first, next) = (first.rank(), fell.rank());
            first > next || (first == next && (first > 0 || *least <= number))
        });
        if !stands {
            self.fell = Some((number, fell));
        }
    }

    /// Whether the run has reached one of its two limits since the call began: no use
    /// begins then, and none is tried again.
    fn is_spent(&self, counts: &Counts) -> bool {
        counts.over && !self.began_over
    }

    /// Goes on until the host is asked something, or until nothing more can be done
    /// without an answer.
    fn go(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Went {
        // The answer goes to the use that waits for it.
        if let Some((id, reply)) = answer {
            match self.uses.iter().position(|one| one.awaits(id)) {
                Some(at) => {
                    let answer = Some((id, reply));
                    if let Turned::Asks(needs) = self.turn(around, cx, counts, at, answer) {
                        return Went::Asks(needs);
                    }
                }
                None => self.fall(0, Fell::Misled),
            }
        }
        loop {
            // The strands that wait for no answer go on, in the order of the elements.
            let mut at = 0;
            while at < self.uses.len() {
                if !self.uses[at].can_go() {
                    at += 1;
                    continue;
                }
                match self.turn(around, cx, counts, at, None) {
                    Turned::Asks(needs) => return Went::Asks(needs),
                    Turned::Waits => at += 1,
                    Turned::Ended | Turned::Again => {}
                }
            }
            // The run has reached a limit: the step fails with it, whatever else
            // its uses did.
            if self.is_spent(counts) {
                self.fall(0, Fell::Reached);
            }
            // The next use begins, while the call and the place have room for one,
            // and the host where it does the use.
            let apart = around.hands_out(cx.forms, counts);
            let counts_as = if apart {
                self.share(around, cx, counts)
            } else {
                1
            };
            // A run with limits does no use itself while others have a part of what it may
            // count.
            let has_host = if apart {
                counts.apart < counts.most_apart
            } else {
                !counts.is_shared()
            };
            let room = self.uses.len() < self.most
                && counts.going + counts_as <= counts.most_going
                && has_host;
            if room && !self.dry && !self.ending && self.fell.is_none() {
                match self.begin(around, cx, counts) {
                    Turned::Asks(needs) => return Went::Asks(needs),
                    Turned::Waits | Turned::Ended | Turned::Again => continue,
                }
            }
            let none_begins = self.dry || self.ending || self.fell.is_some();
            return if self.uses.is_empty() && none_begins {
                Went::Over
            } else {
                Went::Waits
            };
        }
    }

    /// A turn of a use, with the answer that it waited for or without one, and with the tries
    /// that come of it.
    fn turn(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
        answer: Option<(u32, Reply)>,
    ) -> Turned {
        let turned = match answer {
            Some(answer) => self.answered(around, cx, counts, at, answer),
            None => self.goes(around, cx, counts, at, None),
        };
        match turned {
            Turned::Again => self.tries(around, cx, counts, at),
            turned => turned,
        }
    }

    /// The next element for which the action is used, and its use.
    fn begin(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
    ) -> Turned {
        let number = self.gave.len();
        let element = loop {
            let Some(element) = around.looping.element() else {
                self.dry = true;
                return Turned::Ended;
            };
            // One element gone through.
            let held = cx.work.count(1).and_then(|()| {
                around.slots[around.each.slot as usize] = element.clone();
                match around.each.filter {
                    Some(filter) => Ok(cx.value(filter, around.slots)?.holds()),
                    None => Ok(true),
                }
            });
            match held {
                Ok(true) => break element,
                Ok(false) => {}
                Err(failure) => {
                    self.fall(number, Fell::Failed(failure));
                    return Turned::Ended;
                }
            }
        };
        around.looping.done += 1;
        // Its arguments are computed once, and are those of every try.
        let given = cx
            .work
            .list_fits(number + 1)
            .and_then(|()| match &around.call.action {
                Callee::OfPack {
                    action,
                    args,
                    names,
                    fits,
                } => {
                    let action = &around.form.pack_actions[*action as usize];
                    cx.given_to_pack(action, names, (args, fits), around.slots)
                        .map(Given::OfPack)
                }
                Callee::OfFile {
                    form: of,
                    action,
                    args,
                } => {
                    let action = &cx.forms[*of as usize].actions[*action as usize];
                    cx.given(&action.name, &action.params, args, around.slots, *of)
                        .map(Given::OfFile)
                }
            });
        let given = match given {
            Ok(given) => given,
            Err(failure) => {
                self.fall(number, Fell::Failed(failure));
                return Turned::Ended;
            }
        };
        // How often it is tried again is computed with its arguments, once.
        let tries = match super::tries_of(cx, around.call.retry.as_ref(), around.slots) {
            Ok(tries) => tries,
            Err(failure) => {
                self.fall(number, Fell::Failed(failure));
                return Turned::Ended;
            }
        };
        self.gave.push(Value::None);
        counts.going += 1;
        self.uses.push(Use {
            number,
            element,
            given,
            tries,
            // It waits for nothing yet: its first try sets what it waits for.
            going: Going::Asked(u32::MAX),
        });
        self.tries(around, cx, counts, self.uses.len() - 1)
    }

    /// The tries of a use, until one of them waits, or is the last.
    fn tries(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
    ) -> Turned {
        loop {
            match self.one_try(around, cx, counts, at) {
                Turned::Again => {}
                turned => return turned,
            }
        }
    }

    /// One try of a use.
    fn one_try(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
    ) -> Turned {
        if self.is_spent(counts) {
            return self.ended(around, cx, counts, at, Err(Fell::Reached));
        }
        match (&around.call.action, &self.uses[at].given) {
            (Callee::OfPack { action, .. }, Given::OfPack(args)) => {
                if let Err(failure) = counts.call(cx.work) {
                    return self.ended(around, cx, counts, at, Err(Fell::Failed(failure)));
                }
                if let Err(failure) = args.hand_out(cx.work) {
                    return self.ended(around, cx, counts, at, Err(Fell::Failed(failure)));
                }
                let id = counts.ask();
                let action = &around.form.pack_actions[*action as usize];
                if let Some(gave) = cx.facts.act(&Act {
                    values: args.values_held(),
                    by: UsedBy::Step {
                        form: around.form,
                        call: around.call,
                        at: around.at,
                    },
                    deferred: around.deferred,
                }) {
                    let gave = handed_at_once(gave, cx.work).map_err(Fell::Failed);
                    return self.ended(around, cx, counts, at, gave);
                }
                let needs = Needs::Call {
                    id,
                    action: action.name.clone(),
                    args: args.clone(),
                    at: around.form.origin_of(around.call, around.at),
                    apart: around.each.apart,
                    deferred: around.deferred,
                };
                self.uses[at].going = Going::Asked(id);
                Turned::Asks(needs)
            }
            (
                Callee::OfFile {
                    form: of, action, ..
                },
                Given::OfFile(given),
            ) => {
                let action = &cx.forms[*of as usize].actions[*action as usize];
                let deepest = cx.work.limits().depth;
                if around.depth >= deepest {
                    let failure = Failure::by_language(
                        FailureCode::Limit,
                        format!(
                            "actions of the file stand more than {deepest} deep inside one another"
                        ),
                    );
                    return self.ended(around, cx, counts, at, Err(Fell::Failed(failure)));
                }
                let hands_out = around.hands_out(cx.forms, counts);
                if (hands_out && cx.work.has_parts() || around.crosses(counts))
                    && let Err(failure) = value::hand_out(given.iter(), cx.work)
                {
                    return self.ended(around, cx, counts, at, Err(Fell::Failed(failure)));
                }
                if hands_out {
                    let Callee::OfFile { action, .. } = &around.call.action else {
                        return self.ended(around, cx, counts, at, Err(Fell::Misled));
                    };
                    let share = self.share(around, cx, counts);
                    let of = UseApart {
                        form: *of,
                        action: *action,
                        depth: around.depth + 1,
                        room: share,
                        given: given.iter().map(Sent::of).collect(),
                        purse: counts.shares(cx.work),
                    };
                    counts.copied(of.given.iter().map(Sent::units).sum());
                    let id = counts.ask();
                    counts.apart += 1;
                    // It counts as its share of the place, of which one is counted
                    // for every use.
                    counts.going += share - 1;
                    self.uses[at].going = Going::Apart(id);
                    return Turned::Asks(Needs::Use { id, of });
                }
                let mut slots = value::places(action.slots as usize);
                slots[..given.len()].clone_from_slice(given);
                let mut machine = Machine::new(*of, action.block, slots, around.depth + 1)
                    .put_off(around.deferred);
                machine.is_use = true;
                // Steps that begin after a limit are deferred ones, with their tenth.
                machine.limited = counts.over;
                self.uses[at].going = Going::Strand(Box::new(machine));
                self.goes(around, cx, counts, at, None)
            }
            _ => self.ended(around, cx, counts, at, Err(Fell::Misled)),
        }
    }

    /// The host answered what a use waited for.
    fn answered(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
        (id, reply): (u32, Reply),
    ) -> Turned {
        let spent = self.is_spent(counts);
        let share = self.share(around, cx, counts);
        match &self.uses[at].going {
            Going::Asked(_) => {
                let outcome = match reply {
                    Reply::Gave(_) | Reply::Failed(_) if spent => {
                        // The run has reached a limit since the action was asked for:
                        // what it gave is given up, and takes nothing of the tenth of
                        // the deferred steps.
                        Err(Fell::Reached)
                    }
                    // What a host hands over is held to the sizes of values, and
                    // counts as what made it.
                    Reply::Gave(value) => match value.count_made(cx.work) {
                        Ok(()) => {
                            value.hand_over();
                            Ok(value)
                        }
                        Err(limit) => Err(Fell::Failed(limit)),
                    },
                    Reply::Failed(failure) => Err(Fell::Failed(handed(failure, cx.work))),
                    _ => Err(Fell::Misled),
                };
                self.ended(around, cx, counts, at, outcome)
            }
            Going::Pausing { rests, .. } => {
                match reply {
                    Reply::Go => {}
                    // The host cannot let the run wait: no try of the use follows.
                    Reply::Failed(failure) => {
                        let failure = handed(failure, cx.work);
                        self.uses[at].tries = 0;
                        return self.ended(around, cx, counts, at, Err(Fell::Failed(failure)));
                    }
                    _ => return self.ended(around, cx, counts, at, Err(Fell::Misled)),
                }
                if *rests {
                    counts.rested(cx.work);
                }
                self.tries(around, cx, counts, at)
            }
            Going::Strand(_) => self.goes(around, cx, counts, at, Some((id, reply))),
            Going::Apart(_) => {
                counts.apart = counts.apart.saturating_sub(1);
                counts.going = counts.going.saturating_sub(share - 1);
                if counts.apart == 0 {
                    counts.settles(cx.work);
                }
                // A run with limits has one count of all, in which what the use gave is where
                // it was made.
                if counts.is_limited() {
                    let gave = match &reply {
                        Reply::Gave(value) => Some(value),
                        Reply::Failed(failure) => Some(&failure.result),
                        _ => None,
                    };
                    if let Some(gave) = gave {
                        gave.hand_over();
                        counts.copied(gave.units_made(cx.work.limits()));
                    }
                }
                let outcome = match reply {
                    // The host ended the use with the run, and its deferred steps are
                    // done: it is over, and gave nothing.
                    Reply::Ended if self.ending => {
                        self.uses.remove(at);
                        counts.going = counts.going.saturating_sub(1);
                        return Turned::Ended;
                    }
                    Reply::Stopped => Err(Fell::Stopped),
                    // The run has reached a limit since the use was asked for, as
                    // when it found the word of its host: what the use gave is
                    // given up, and so is a use that the host ended with it.
                    Reply::Gave(_) | Reply::Failed(_) | Reply::Ended if spent => Err(Fell::Reached),
                    // What a use gave is what a run of the same file made: a list
                    // that it holds in more than one place is counted once, as it
                    // was made once.
                    Reply::Gave(value) if counts.is_limited() => Ok(value),
                    Reply::Failed(failure) if counts.is_limited() => Err(Fell::Failed(failure)),
                    Reply::Gave(value) => match value.count_made_once(cx.work) {
                        Ok(()) => {
                            value.hand_over();
                            Ok(value)
                        }
                        Err(limit) => Err(Fell::Failed(limit)),
                    },
                    Reply::Failed(failure) => Err(Fell::Failed(handed_back(failure, cx.work))),
                    _ => Err(Fell::Misled),
                };
                self.ended(around, cx, counts, at, outcome)
            }
        }
    }

    /// A strand goes on: with the answer that it waited for, or without one.
    fn goes(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
        answer: Option<(u32, Reply)>,
    ) -> Turned {
        let Going::Strand(machine) = &mut self.uses[at].going else {
            return Turned::Waits;
        };
        // What is computed after it is of the use that the call stands in: of its file,
        // by the text of that file and by its rows.
        let (form, form_at, depth) = (cx.form, cx.form_at, cx.depth);
        if cx.work.has_purse() {
            cx.work.puts_off(machine.is_put_off());
        }
        let needs = machine.goes(cx, counts, answer);
        let (stopped, reached) = (machine.stopped, machine.reached);
        cx.work.puts_off(around.deferred);
        (cx.form, cx.form_at, cx.depth) = (form, form_at, depth);
        match needs {
            Needs::Answers => Turned::Waits,
            Needs::Done(_) if stopped => self.ended(around, cx, counts, at, Err(Fell::Stopped)),
            Needs::Done(value) => {
                let gave = match around.crosses(counts) {
                    true => value::hand_out(std::iter::once(&value), cx.work),
                    false => Ok(()),
                };
                let outcome = gave.map(|()| value).map_err(Fell::Failed);
                self.ended(around, cx, counts, at, outcome)
            }
            Needs::Failed(_) if reached => self.ended(around, cx, counts, at, Err(Fell::Reached)),
            Needs::Failed(failure) => {
                let carries = match around.crosses(counts) {
                    true => value::hand_out(std::iter::once(&failure.result), cx.work),
                    false => Ok(()),
                };
                let failure = carries.err().unwrap_or(failure);
                self.ended(around, cx, counts, at, Err(Fell::Failed(failure)))
            }
            // The host ended the run, and the strand has left its blocks.
            Needs::Stopped => {
                self.uses.remove(at);
                counts.going = counts.going.saturating_sub(1);
                Turned::Ended
            }
            asks => Turned::Asks(asks),
        }
    }

    /// A try of a use has ended: with what it gave, or without. A use that failed is
    /// tried again where the call says so.
    fn ended(
        &mut self,
        around: &mut Around<'_>,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        at: usize,
        outcome: Result<Value, Fell>,
    ) -> Turned {
        let spent = self.is_spent(counts);
        let one = &mut self.uses[at];
        let fell = match outcome {
            Ok(value) => {
                let number = one.number;
                if cx.work.has_parts()
                    && matches!(value, Value::Bytes(_) | Value::List(_) | Value::Record(_))
                {
                    self.came.push(number);
                }
                self.gave[number] = value;
                self.uses.remove(at);
                counts.going = counts.going.saturating_sub(1);
                return Turned::Ended;
            }
            // A failure that is final is not tried again, and neither is a limit.
            Err(Fell::Failed(failure))
                if one.tries > 0 && !failure.is_final && !self.ending && !spent =>
            {
                one.tries -= 1;
                let Some(wait) = around.call.retry.as_ref().and_then(|retry| retry.wait) else {
                    return Turned::Again;
                };
                // The time is computed before each try, with the element of this use.
                around.slots[around.each.slot as usize] = one.element.clone();
                match cx.value(wait, around.slots) {
                    Ok(Value::Duration(time)) => {
                        let id = counts.ask();
                        one.going = Going::Pausing {
                            id,
                            rests: time.0 > 0,
                        };
                        return Turned::Asks(Needs::Wait {
                            id,
                            time,
                            again: false,
                        });
                    }
                    Ok(other) => Fell::Failed(wrong_kind(
                        &[&other],
                        format!(
                            "`wait` after `retry` takes a duration, and this is {}",
                            other.kind().with_article()
                        ),
                    )),
                    Err(failure) => Fell::Failed(failure),
                }
            }
            Err(fell) => fell,
        };
        let number = self.uses[at].number;
        self.uses.remove(at);
        counts.going = counts.going.saturating_sub(1);
        self.fall(number, fell);
        Turned::Ended
    }
}

/// Whether a run that asks this waits for a time, after which its units begin anew.
fn rests(needs: &Needs) -> bool {
    match needs {
        Needs::Wait { time, .. } => time.0 > 0,
        Needs::Until { .. } => true,
        _ => false,
    }
}

impl Machine {
    /// A call whose uses go on beside one another: it goes on until the host is asked
    /// something, until every use waits, or until its uses are over.
    pub(super) fn beside(
        &mut self,
        cx: &mut Reference<'_>,
        counts: &mut Counts,
        answer: Option<(u32, Reply)>,
    ) -> Option<Needs> {
        let (form, depth) = (cx.form, cx.depth);
        let (deferred, is_inside) = (self.is_put_off(), self.is_use);
        let frame = self.frames.last_mut()?;
        let (slots, doing) = (&mut frame.slots, &mut frame.doing);
        let Some(Doing::Call(calling)) = doing.last_mut() else {
            return None;
        };
        let at = calling.at;
        let Step::Call(call) = step_of(form, at) else {
            return None;
        };
        let (Some(each), Some((looping, _)), Some(beside)) =
            (&call.each, &mut calling.each, &mut calling.beside)
        else {
            return None;
        };
        let mut around = Around {
            form,
            depth,
            at,
            call,
            each,
            slots,
            looping,
            deferred,
            is_inside,
        };
        let went = beside.go(&mut around, cx, counts, answer);
        if let Some((_, Fell::Failed(failure))) = &beside.fell
            && failure.code == FailureCode::Limit
        {
            counts.finds_the_word(cx.work);
        }
        match went {
            Went::Asks(needs) => {
                // One of the uses waits for a time. It has handed over what it holds itself,
                // and what the steps around the call hold goes with that. Where this passes
                // the limit of the run, that one still waits, as it does where another use
                // reaches the limit: no use begins any more, and the step fails once they
                // are over. A call inside one of the uses may have passed it on the way here.
                // The units do not begin anew then, and what is held would count against the
                // tenth of the deferred steps.
                if rests(&needs)
                    && !counts.over
                    && let Err(failure) = self.hand_out(cx.work)
                {
                    counts.tenth(cx.work);
                    if let Some(Doing::Call(calling)) = self.last()
                        && let Some(beside) = &mut calling.beside
                    {
                        beside.fall(0, Fell::Failed(failure));
                    }
                }
                Some(needs)
            }
            Went::Waits => Some(Needs::Answers),
            Went::Over => self.beside_over(cx, counts),
        }
    }

    /// The uses of a call beside are over: the step has what they gave, or has failed
    /// with the failure of the earliest element that failed.
    fn beside_over(&mut self, cx: &mut Reference<'_>, counts: &mut Counts) -> Option<Needs> {
        let form = cx.form;
        let is_use = self.is_use;
        let frame = self.frames.last_mut()?;
        let Some(Doing::Call(calling)) = frame.doing.last_mut() else {
            return None;
        };
        let beside = *calling.beside.take()?;
        let Step::Call(call) = step_of(form, calling.at) else {
            return None;
        };
        // The use that this call stands in goes on again.
        if is_use {
            counts.going += 1;
        }
        // Steps that fail with the limit that others reached say so to what awaits
        // them, so that the limit which was reached stands before theirs.
        if matches!(beside.fell, Some((_, Fell::Reached))) {
            self.reached = true;
        }
        match (beside.ending, beside.fell) {
            (true, fell) => {
                frame.doing.pop();
                // A use reached a limit before the host ended the run, and nothing took it yet.
                if matches!(&fell, Some((_, Fell::Failed(failure))) if failure.code == FailureCode::Limit)
                {
                    self.limited = true;
                    counts.tenth(cx.work);
                }
                // A deferred step that failed then makes the run end as failed.
                self.leave(match fell {
                    Some((_, Fell::Failed(failure))) => Exit::Failed(failure),
                    Some((_, Fell::Reached)) => Exit::Failed(reached()),
                    Some((_, Fell::Misled)) => Exit::Failed(not_asked()),
                    _ => Exit::Ended,
                });
                None
            }
            (false, Some((_, Fell::Stopped))) => {
                frame.doing.pop();
                self.leave(Exit::Stop);
                None
            }
            (false, Some((_, Fell::Failed(failure)))) => self.use_failed(cx, counts, failure),
            (false, Some((_, Fell::Reached))) => self.use_failed(cx, counts, reached()),
            // As for a call whose uses follow one another, no `else` takes that.
            (false, Some((_, Fell::Misled))) => {
                frame.doing.pop();
                self.failed(cx, counts, not_asked())
            }
            (false, None) => {
                frame.doing.pop();
                if let Some(slot) = call.result {
                    frame.slots[slot as usize] = Value::list(beside.gave);
                }
                None
            }
        }
    }
}

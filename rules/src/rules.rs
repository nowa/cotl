//! The rules of a host, and the runs of them that go on (RFC 0017, "The language:
//! rules"; RFC 0019, "Events and rules", "State" and "The rules in a program of one's
//! own"). What the host tells stands in a row, and is worked through as the host takes
//! what it is to do: a condition that is looked at after a call sees what that call did.

use std::collections::VecDeque;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use cotl_core::tools::{Gathered, Noting, asked_again};
use cotl_core::{
    Act, Duration, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Mode, Needs, Origin,
    Record, Reply, RuleHead, Run, Spent, StopWord, Time, UseApart, Value, Waiting, Zone, answer_of,
};

use crate::asked::{Asked, Missed, Why};
use crate::clock::Clock;
use crate::files::{self, NotRead, Read, Source, no_longer};
use crate::joining::{InARow, Joining};
use crate::state::{Kept, State, StateRead, Unread};

/// The time at which a host tells something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// The time that has passed since a moment of the host's choice, the same for as
    /// long as the rules are there. It counts the time that the machine slept, and does
    /// not go back: on Linux `CLOCK_BOOTTIME`, on macOS `mach_continuous_time`.
    pub passed: Duration,
    /// The time of the wall.
    pub wall: Time,
}

impl Now {
    /// The time that has passed when the clock of the wall shows this, as that clock is
    /// now. For a time that is over it is less than what has passed.
    const fn passed_at(self, wall: i64) -> i64 {
        let left = wall.saturating_sub(self.wall.micros());
        self.passed.0.saturating_add(left)
    }
}

/// What a host has of the state of a file: its bytes, `None` where it has none, and why where
/// it has one and cannot read it.
pub type Stored = Result<Option<Vec<u8>>, String>;

/// What the rules are made with: what every host gives, by [`Setup::new`], and what one
/// host needs and another does not, by the methods.
pub struct Setup<'a> {
    host: Host,
    zone: Rc<dyn Zone>,
    look_every: Option<Duration>,
    files: &'a mut dyn Files,
    states: &'a mut dyn FnMut(&str) -> Stored,
    stop: Option<StopWord>,
    worked_out: bool,
    says_why_not: bool,
    apart: u32,
}

impl<'a> Setup<'a> {
    /// A setup of four things that every host has:
    ///
    /// - `host` has the packs and the place, which says whether anything is kept.
    /// - `zone` is the time zone, asked anew each time. A host that uses it elsewhere as
    ///   well gives an `Rc` or an `Arc` of it, which is a zone too.
    /// - `files` reads the files that the rules' files use.
    /// - `states` gives what is kept of a file, by its name: the bytes of the last
    ///   [`State`] of it that the host kept. It is asked only at a place that keeps.
    ///   Where the host cannot read what it has, the rules do not start: with nothing in
    ///   its place they would begin anew, and the next state would take the place of the
    ///   old one.
    pub fn new(
        host: Host,
        zone: impl Zone + 'static,
        files: &'a mut dyn Files,
        states: &'a mut dyn FnMut(&str) -> Stored,
    ) -> Self {
        Self {
            host,
            zone: Rc::new(zone),
            look_every: None,
            files,
            states,
            stop: None,
            worked_out: false,
            says_why_not: false,
            apart: 0,
        }
    }

    /// For a host that cannot tell when its facts change: the time after which every
    /// `wait until` and every `held` looks at them again. All of them look at one moment.
    #[must_use]
    pub fn look_every(mut self, every: Duration) -> Self {
        self.look_every = Some(every);
        self
    }

    /// A word that the host sets, from another thread or at a signal, to end a run that
    /// computes and asks for nothing ([`Run::stop_at`]): a `&'static AtomicBool` or an
    /// `Arc<AtomicBool>`. The run puts it back, leaves its blocks with their deferred
    /// steps, and has ended as stopped. A host that ends the run by [`Rules::stop`] or
    /// [`Rules::end`] instead puts the word back first: a run that finds it once more does no
    /// further deferred step. What a use computes that the host does apart is no business of
    /// this word: its run has one of its own.
    #[must_use]
    pub fn stop_at(mut self, word: impl Into<StopWord>) -> Self {
        self.stop = Some(word.into());
        self
    }

    /// Whether the runs are only worked out, as `cotl serve --dry-run` does: no time is
    /// waited, a `wait until` whose value does not hold is at its limit, and the steps of
    /// an `every` are done once. The host does no call then, and says what each gives.
    /// The kept values are read and set, and no state is given. The runs that wait in one
    /// are left as they are.
    #[must_use]
    pub fn worked_out(mut self, worked_out: bool) -> Self {
        self.worked_out = worked_out;
        self
    }

    /// Whether [`Output::NotSetOff`] tells which rules an event did not set off, and why. It
    /// is for a host that shows a person what their rules make of events: most events set
    /// most rules off by nothing, so another host is not told.
    #[must_use]
    pub fn says_why_not(mut self, says: bool) -> Self {
        self.says_why_not = says;
        self
    }

    /// The most uses of calls with `parallel` that the host does apart from each run at a
    /// time, in other threads of this process ([`Run::apart_within_limits`]). The rules then
    /// say [`Output::Use`] for each of them. Without this, and with 0, such uses take turns in
    /// their run.
    #[must_use]
    pub fn apart(mut self, most: u32) -> Self {
        self.apart = most;
        self
    }
}

impl fmt::Debug for Setup<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Setup")
            .field("look_every", &self.look_every)
            .field("worked_out", &self.worked_out)
            .field("says_why_not", &self.says_why_not)
            .field("apart", &self.apart)
            .finish_non_exhaustive()
    }
}

/// A rule of one of the files, or an action of one that the host has started.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Rule {
    /// The name of its file.
    pub file: Arc<str>,
    /// Its head, with the line and the events. An action has no event.
    pub head: RuleHead,
    /// The name of the action, where the host started this one with [`Rules::start`].
    pub action: Option<Arc<str>>,
}

/// An action that the host starts, [`Rules::start`]: the file and the action with its
/// arguments, by [`Start::new`], and what the host calls the run.
#[derive(Clone, Debug)]
pub struct Start {
    file: String,
    action: String,
    args: Record,
    id: Value,
}

impl Start {
    /// An action of a file, both by their names, with its arguments by theirs.
    pub fn new(file: impl Into<String>, action: impl Into<String>, args: Record) -> Self {
        Self {
            file: file.into(),
            action: action.into(),
            args,
            id: Value::None,
        }
    }

    /// What the host calls the run. It comes back where the run begins, and stands in the
    /// state with it: the numbers of the runs begin anew with each host, and by this name the
    /// next one knows whose run goes on. It counts toward what the place keeps for the file,
    /// and is `none` where nothing is said.
    #[must_use]
    pub fn id(mut self, id: Value) -> Self {
        self.id = id;
        self
    }
}

/// Why an action was not started. Nothing was begun.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotStarted {
    /// The rules were made without a file of this name.
    NoFile(String),
    /// The file gives no action of this name.
    #[non_exhaustive]
    NoAction {
        /// The file.
        file: String,
        /// The name.
        action: String,
    },
    /// The host ends, [`Rules::end`].
    Ends,
}

impl fmt::Display for NotStarted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFile(file) => write!(f, "no file was given under the name {file}"),
            Self::NoAction { file, action } => write!(f, "{file} gives no action `{action}`"),
            Self::Ends => f.write_str("the host ends, and nothing is started any more"),
        }
    }
}

impl std::error::Error for NotStarted {}

/// An event that came: its name and its fields, by [`Occurrence::new`], and what the
/// host says of it beside them, by the methods.
#[derive(Clone, Debug)]
pub struct Occurrence {
    name: String,
    fields: Record,
    id: Value,
    awaited: bool,
    rules: Option<Vec<usize>>,
}

impl Occurrence {
    /// An event that no one waits for an answer of, for every rule that names it.
    pub fn new(name: impl Into<String>, fields: Record) -> Self {
        Self {
            name: name.into(),
            fields,
            id: Value::None,
            awaited: false,
            rules: None,
        }
    }

    /// What the host calls the event. It comes back with the runs that the event sets off
    /// and with its answer, and is `none` where nothing is said.
    #[must_use]
    pub fn id(mut self, id: Value) -> Self {
        self.id = id;
        self
    }

    /// Whether someone waits for an answer. An event that takes none has none.
    #[must_use]
    pub fn awaited(mut self, awaited: bool) -> Self {
        self.awaited = awaited;
        self
    }

    /// The rules that the event is for, by their places in [`Rules::rules`]. A rule may
    /// ask an event for something, as `file.changed "notes"` does, and what fits it is the
    /// host's to say.
    #[must_use]
    pub fn for_rules(mut self, rules: Vec<usize>) -> Self {
        self.rules = Some(rules);
        self
    }
}

/// An event that no pack of the place has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoEvent(pub String);

impl fmt::Display for NoEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the place has no event `{}`", self.0)
    }
}

impl std::error::Error for NoEvent {}

/// What the host is to do or is told, in the order of [`Rules::next_output`]: each is
/// done before the next is taken.
#[derive(Debug)]
#[non_exhaustive]
pub enum Output {
    /// The state of a file, which takes the place of the one that the host has of it, as
    /// a whole. Where it cannot be kept, the host says so with [`Rules::not_kept`].
    #[non_exhaustive]
    Keep {
        /// The name of the file.
        file: Arc<str>,
        /// Its state.
        state: State,
    },
    /// A use of an action. The host begins it, and says how it ended with
    /// [`Rules::call_ended`], at once or later. Where it says so before it takes the next
    /// output, the run goes on before anything else does.
    #[non_exhaustive]
    Call {
        /// The number under which the host says how it ended.
        number: u64,
        /// The run that makes it.
        run: u64,
        /// The name of the action.
        action: Arc<str>,
        /// Its arguments, by their names.
        args: Record,
        /// The step that makes it.
        at: Origin,
        /// Whether a step that was put off with `defer` makes it.
        deferred: bool,
        /// The name of the call where it outlasts the host: [`RuleFacts::outlasts`] said
        /// so, and the state behind which this call stands holds the run and this name.
        /// The host notes the call under it, with the file of the rule, before it begins
        /// the call, and its answer before [`Rules::call_ended`]. It is one name, and
        /// nothing is to be read in it.
        ticket: Option<String>,
    },
    /// A use of an action of the file by a call with `parallel`, which the host does apart
    /// from the run: in another thread, where the file of the rule is loaded once more at the
    /// same place ([`Loaded::start_apart`]). Once it has ended, the host says how with
    /// [`Rules::use_ended`]. Said only where [`Setup::apart`] has a number for it.
    #[non_exhaustive]
    Use {
        /// The number under which the host says how it ended.
        number: u64,
        /// The run that asks for it.
        run: u64,
        /// The action, and what it is given.
        of: UseApart,
    },
    /// The use with this number is to end: its run is being ended. The host ends the run of
    /// it with its deferred steps, as [`Run::end`] and [`Run::stop_at`] do, and says with
    /// [`Rules::use_ended`] that it has ended. The run that asked for it waits for that.
    #[non_exhaustive]
    EndUse {
        /// The number that [`Output::Use`] has.
        number: u64,
    },
    /// A call that a host before this one was given with [`Output::Call`], or was about
    /// to be, and that its run waits for still. The host looks it up by its ticket: it
    /// begins a call that was not begun, waits for one that goes on, and hands over an
    /// answer that came, with [`Rules::call_ended`]. Where it cannot tell whether the
    /// call was done, it says that it failed with the code `lost`: that failure is final,
    /// and no `retry` makes the call again.
    ///
    /// Each such call is said once, before [`Rules::next_output`] has nothing more for
    /// the first time. A ticket that the host noted for a file whose state was read, and
    /// that was not said by then, is that of a run that is gone. Until then the host keeps
    /// its note, with the answer: a host that ends soon after [`Rules::call_ended`] may
    /// leave the run at its call, and the next one is asked for the same answer.
    #[non_exhaustive]
    Awaits {
        /// The number under which the host says how it ended.
        number: u64,
        /// The run that made it.
        run: u64,
        /// The name of the action.
        action: Arc<str>,
        /// Its arguments, by their names, as they were when the call was asked for.
        args: Record,
        /// The step that makes it.
        at: Origin,
        /// The name of the call.
        ticket: String,
    },
    /// A stream begins: the fact that gives it, with its arguments in the order of its
    /// parameters. Its first element is asked for by the output behind this one.
    #[non_exhaustive]
    Open {
        /// The number of the stream.
        stream: u64,
        /// The run that goes through it.
        run: u64,
        /// The name of the fact.
        fact: String,
        /// Its arguments.
        args: Vec<Value>,
    },
    /// The next element of a stream is asked for. The host gives it with
    /// [`Rules::next_element`], at once or later.
    #[non_exhaustive]
    Next {
        /// The number under which it is given.
        number: u64,
        /// The number of the stream.
        stream: u64,
    },
    /// A stream is not gone through any further, and had not ended.
    #[non_exhaustive]
    Close {
        /// The number of the stream.
        stream: u64,
    },
    /// What was asked under this number is not waited for any more, since its run was
    /// ended. The host ends it or lets it go on; what it says of it is passed over.
    #[non_exhaustive]
    GiveUp {
        /// The number of the call, of the use, or of the element that was asked for.
        number: u64,
    },
    /// The answer to an event that is awaited. Each such event has one, unless it takes
    /// none, which [`Rules::event`] said.
    #[non_exhaustive]
    Answer {
        /// What the host calls the event.
        event: Value,
        /// The name of the event, by which its pack says what the answer holds.
        name: String,
        /// Which of the events that [`Rules::event`] said are answered it is, from 1 on in
        /// the order in which they came. It tells those apart that the host calls alike.
        number: u64,
        /// The answer: a record with its name in the field `answer`. `None` where no rule
        /// answered.
        answer: Option<Record>,
        /// How many of the rules that may answer gave no judgement. Whoever goes ahead where
        /// nothing is answered looks at it: with one of its numbers, no answer does not say
        /// that no rule was against the event. After [`Rules::cancel`] each is 0.
        missed: Missed,
    },
    /// A run of a rule or of an action began, or was taken up from the state that a host
    /// before this one kept.
    #[non_exhaustive]
    Began {
        /// The number of the run.
        run: u64,
        /// Its rule, by its place in [`Rules::rules`].
        rule: usize,
        /// What the host calls the event that set it off: `none` for one of the clock, and
        /// for a run that goes on.
        event: Value,
        /// Whether it waited in the state, and goes on.
        goes_on: bool,
        /// What the host calls the run, where it started it: [`Start::id`], also for a run
        /// that goes on. `none` for the run of a rule.
        id: Value,
    },
    /// A run has ended, with its deferred steps.
    #[non_exhaustive]
    Ended {
        /// The number of the run.
        run: u64,
        /// Its rule, by its place in [`Rules::rules`].
        rule: usize,
        /// How.
        how: Ended,
        /// What the action gave with its `return`, where the host started the run and it is
        /// done. Else `none`: what the run of a rule gives is its answer to the event.
        gave: Value,
    },
    /// The condition of a rule failed, so it does not hold. A host that tells of it does
    /// so once in a while: the event may come often.
    #[non_exhaustive]
    ConditionFailed {
        /// The rule, by its place in [`Rules::rules`].
        rule: usize,
        /// What the host calls the event.
        event: Value,
        /// Its failure.
        failure: Box<Failure>,
    },
    /// An event did not set off a rule that it was for, or not yet. Only a host that asked
    /// for it with [`Setup::says_why_not`] is told. Of a condition that failed,
    /// [`Output::ConditionFailed`] tells every host.
    #[non_exhaustive]
    NotSetOff {
        /// The rule, by its place in [`Rules::rules`].
        rule: usize,
        /// What the host calls the event.
        event: Value,
        /// Why.
        why: WhyNot,
    },
    /// Five runs of a rule were set off by events that `gather` and list the same, each of which
    /// came while the run of the one before it went on. So the rule may set itself off. It is
    /// said once for a rule.
    #[non_exhaustive]
    Circles {
        /// The rule, by its place in [`Rules::rules`].
        rule: usize,
        /// What each of the events lists.
        elements: Value,
    },
    /// An event that gathers, and waits for a run of a rule to end, lists as much as a list may
    /// have at this place. What is past it is passed over. It is said once for each event that
    /// waits. An event that has a run or a place of a `queue` for itself is given as it came:
    /// one that lists too much fails its run with `limit`.
    #[non_exhaustive]
    Overfull {
        /// The rule, by its place in [`Rules::rules`].
        rule: usize,
        /// How many elements a list may have.
        most: u64,
    },
    /// A run that waited in the state does not go on: its file, or one that it uses, is
    /// another by now, or the run is written in a form that this version does not read.
    /// None of its deferred steps is done.
    #[non_exhaustive]
    LetGo {
        /// The name of the file of its rule.
        file: Arc<str>,
        /// The line of its rule, where that was read.
        line: Option<i64>,
        /// Why.
        why: String,
        /// What the host called the run, where it started it and that was read: so it can
        /// tell whoever waits for the run. Else `none`.
        id: Value,
    },
}

/// How the rules end, [`Rules::end`]: each ends more than the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// The runs that go on, and those whose turn is still to come, do their steps up to
    /// where they wait for a time alone, or for a call with a ticket. One that is kept
    /// there stands in the state, and goes on when the host starts again. Another is
    /// ended.
    AsTheyWait,
    /// The runs that are kept as they wait stand in the state. The others are ended now.
    WaitingStand,
    /// Every run is ended now.
    All,
    /// Every run is let go where it stands, and none of its deferred steps is done.
    AtOnce,
}

/// What a run waits for, [`Rules::awaited`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Awaited {
    /// A time to pass: the time that has passed by then, as [`Now::passed`] counts it.
    Time(Duration),
    /// A value of the text to hold, as `wait until` and `held` wait for one, and the time
    /// that has passed when it is waited for no longer.
    Until(Duration),
    /// The end of the call with this number, [`Output::Call`].
    Call(u64),
    /// The next element of the stream with this number, [`Output::Open`].
    Element(u64),
    /// The end of the use apart with this number, [`Output::Use`].
    Use(u64),
}

/// Why an event did not set off a rule, or did not yet.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum WhyNot {
    /// Its `when` does not hold.
    #[non_exhaustive]
    Condition {
        /// What the condition read: each fact as a file writes its use, and each kept value
        /// of the file under its name, once, with what it was.
        read: Vec<(String, Value)>,
        /// How often it read what is not listed. The list has [`cotl_core::READS`] at the
        /// most.
        more: u64,
    },
    /// A run of the rule goes on, and it has `mode single`, as a rule for events without
    /// answers has where it names no `mode`.
    GoesOn,
    /// As many runs of the rule go on as its `mode parallel` allows, which is this number.
    Parallel(u32),
    /// The event waits in the `queue` of the rule for the end of a run, and begins one then.
    Waits,
    /// So many events wait in the `queue` of the rule, and it takes no more.
    Full(u32),
    /// The event waited for the end of the run that it was to follow, by `mode restart`, and a
    /// later event took its place.
    Overtaken,
    /// A run of the rule goes on, and the pack says that the event `gathers`: what it lists
    /// sets the rule off once the `mode` lets it, with what the others list that wait so.
    Joined,
}

/// How a run ended.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Ended {
    /// Its last step was done, or it ended with `return` or `stop`.
    Done,
    /// It was ended, for the next event of a rule with `restart`, by [`Rules::stop`] or at
    /// the end of the host.
    Stopped,
    /// It stands in the state as it waits, and goes on when the host starts again.
    Stands,
    /// It failed.
    Failed(Box<Failure>),
}

/// What the kept values of a file are held in, and its runs that wait: one for each
/// file that has a `keep`, and for each file of rules at a place that keeps.
#[derive(Debug)]
struct Store {
    file: Arc<str>,
    kept: Kept,
}

/// What the runs of an entry of the list are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    /// A rule, by its place among those of its file.
    Rule(usize),
    /// An action, which the host starts and no event sets off.
    Action,
}

/// A rule, with the runs of it, or an action that the host has started.
#[derive(Debug)]
struct Ruled {
    /// The file, by its place among those of the host.
    file: usize,
    of: Of,
    mode: Mode,
    /// The runs of it that go on, by their numbers.
    going: Vec<u64>,
    /// What waits its turn: with `queue`, the events that have a run of their own, and with
    /// every `mode` those that are joined.
    waiting: VecDeque<Turn>,
    /// With `restart`, the event of the run that begins once the run that goes on has
    /// ended.
    next: Option<Turn>,
    /// The events that are joined, where one that the rule names gathers.
    joining: Option<Box<Joining>>,
}

/// What waits for a run of its rule to end.
#[derive(Debug)]
enum Turn {
    /// An event for itself, with the run that went on when it came, as [`Joining::during`]
    /// has it.
    Event(Pending, Option<Rc<InARow>>),
    /// The event of this name that others are joined to.
    Joined(String),
}

impl Ruled {
    /// Whether the `mode` lets one more run begin beside those that go on.
    fn has_room(&self) -> bool {
        match self.mode {
            Mode::Parallel(most) => self.going.len() < most as usize,
            Mode::Single | Mode::Restart | Mode::Queue(_) => self.going.is_empty(),
        }
    }

    /// How many events wait for a run of their own.
    fn queued(&self) -> usize {
        let is_next = matches!(self.next, Some(Turn::Joined(_)));
        let joined = self.joining.as_ref().map_or(0, |joining| joining.waiting());
        self.waiting.len() - (joined - usize::from(is_next))
    }
}

/// An event that sets a rule off, until the run has begun.
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub(crate) name: String,
    pub(crate) fields: Record,
    /// What the host calls it.
    id: Value,
    /// The event among those that wait for an answer.
    asked: Option<u64>,
}

/// How often a run looks again at what it waits for, because a kept value has changed,
/// before the host is let in between.
const MOST_LOOKS: u32 = 100;

/// A run that goes on.
#[derive(Debug)]
struct Going {
    id: u64,
    rule: usize,
    /// What the host calls it, where it started it.
    called: Value,
    /// What the host calls the event that set it off, where that was since this start and an
    /// event of the rule gathers.
    event: Value,
    run: Run,
    /// What it waits for.
    asks: Vec<Ask>,
    /// Where a host before this one began its wait, the time of the wall at which that
    /// ends, in microseconds. What has passed by then is reckoned anew with each time
    /// that the host tells, since the clock of the wall may be set.
    until: Option<i64>,
    /// The streams that it goes through: the run's number of each, and the host's.
    streams: Vec<(u32, u64)>,
    /// The event that set it off, where that waits for an answer.
    asked: Option<u64>,
    /// Whether it began to wait and was not looked at since, whether it is kept.
    began: bool,
    /// Whether it is kept as it waits.
    kept: bool,
    /// Whether it is being ended.
    ending: bool,
    /// Whether it is ended for the next event of a rule with `restart`.
    restarted: bool,
    /// Whether it goes on without an answer once its turn comes: it has just begun, or
    /// has just asked for something.
    turn: bool,
    /// Whether the host holds something for it that ends with it ([`Rules::holds`]).
    holds: bool,
    /// How often it has looked again for a kept value since the host last told something.
    looked: u32,
}

impl Going {
    const fn asker(&self) -> Asker {
        Asker {
            rule: self.rule,
            run: Some(self.id),
        }
    }
}

/// Something that a run asked and that is not answered yet.
#[derive(Debug)]
struct Ask {
    /// The number that the run gave it.
    id: u32,
    waits: Waits,
}

/// What an ask waits for. Each time is that which has passed by then.
#[derive(Debug)]
enum Waits {
    /// A time to pass.
    Time { at: i64 },
    /// A `wait until` or a `held`: until its limit, or until it looks again.
    Until { limit: i64, look: Option<i64> },
    /// The end of a call, under this number of the host's. That of a deferred step is
    /// awaited when the run is ended as well. A run that is kept waits for one with a
    /// ticket.
    Call { number: u64, deferred: bool },
    /// The next element of a stream, under this number of the host's.
    Element { number: u64, stream: u64 },
    /// The end of a use apart, under this number of the host's. A run that is ended awaits
    /// it.
    Use { number: u64 },
}

impl Ask {
    /// The time that has passed when it is answered without the host.
    fn due(&self) -> Option<i64> {
        match self.waits {
            Waits::Time { at } => Some(at),
            Waits::Until { limit, look } => Some(look.unwrap_or(limit).min(limit)),
            Waits::Call { .. } | Waits::Element { .. } | Waits::Use { .. } => None,
        }
    }

    /// The number under which the host answers it.
    fn number(&self) -> Option<u64> {
        match self.waits {
            Waits::Call { number, .. } | Waits::Element { number, .. } | Waits::Use { number } => {
                Some(number)
            }
            Waits::Time { .. } | Waits::Until { .. } => None,
        }
    }
}

/// What comes after something that a run needed.
enum Next {
    /// The run goes on, with the answer to it where there is one by now.
    Goes(Option<(u32, Reply)>),
    /// The host is asked for it, and may answer at once.
    Asked,
    /// The run waits.
    Waits,
    /// The run has ended, with what it gave.
    Ended(Ended, Value),
}

/// Something that is to be worked through.
#[derive(Debug)]
enum Todo {
    /// A run that was read waits for a call with this ticket. The host is asked whether
    /// it still says that the call outlasts it.
    Awaits { run: u64, ticket: String },
    /// What is due by now: the events of the clock, the answers that are late, and the
    /// waits that are over.
    Due,
    /// An event of the clock came, by its place among them.
    Clock(usize),
    /// The time of the answer to an event has come.
    Late(u64),
    /// A wait of a run is over, or the run is to look again at what it waits for.
    Over { run: u64, ask: u32 },
    /// The condition of a rule is looked at for an event, and the rule set off by it.
    Look { rule: usize, event: Rc<Pending> },
    /// Every rule was looked at for an event.
    Looked(Option<u64>),
    /// A run goes on, with the answer to what it asked where there is one.
    Goes {
        run: u64,
        answer: Option<(u32, Reply)>,
        /// Whether a deferred step asked: a run that is ended has this answer still.
        deferred: bool,
    },
    /// A run is told that it is ended. What it waited for was given up.
    Ends(u64),
    /// The next of the waits in [`Rules::looks`] looks again at what it waits for.
    Looks,
}

/// Who reads a fact: the condition of a rule, or a run of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Asker {
    /// The rule, by its place in [`Rules::rules`].
    pub rule: usize,
    /// The number of the run, where a run reads it.
    pub run: Option<u64>,
}

/// The facts of a host of rules. One whose facts are the same for every rule has them
/// from its [`Facts`]; what those keep is not asked for, since it is kept here.
pub trait RuleFacts {
    /// The value of a fact, by its name, with its arguments in the order of its
    /// parameters, where it has some.
    fn fact(&mut self, by: Asker, name: &str, args: &[Value]) -> Fallible<Value>;

    /// The value of a fact that its pack gives with `of_file`, for a use that is written in
    /// `file`, as [`Facts::fact_of_file`] says. A host that does not give this method is
    /// asked by [`RuleFacts::fact`], and gives each file the same value.
    fn fact_of_file(&mut self, by: Asker, file: &str, name: &str) -> Fallible<Value> {
        let _ = file;
        self.fact(by, name, &[])
    }

    /// A use of an action that the host may do at once, as [`Facts::act`] says. With `None`
    /// it is told of by [`Output::Call`], as every use is at a host that does not give this
    /// method. A call that outlasts the host is never done at once: [`RuleFacts::outlasts`] is
    /// asked first, and this is not asked for one.
    ///
    /// Before an action is done the host has the state of what was set by then, and of a run
    /// that it wrote down. So where a state is to be given, it comes first, as
    /// [`Output::Keep`]: the host is asked when it takes what comes behind that.
    fn act(&mut self, by: Asker, act: &Act<'_>) -> Option<Fallible<Value>> {
        let _ = (by, act);
        None
    }

    /// Whether this call outlasts the host (RFC 0017, "A call that outlasts its host").
    /// It is asked before each call, once more where [`RuleFacts::act`] did not do it at once,
    /// and after a start for a call that a run waits for still. A host says so only where a later one finds out, by the ticket,
    /// whether the call was begun and how it ended. One that does not take the question
    /// has said no.
    fn outlasts(&mut self, by: Asker, action: &str, args: &Record) -> bool {
        let _ = (by, action, args);
        false
    }

    /// Whether [`RuleFacts::outlasts`] may ever say yes. Where it does not, it is not asked
    /// before a call that may be done at once: what it is given would be made for nothing.
    #[doc(hidden)]
    fn may_outlast(&self) -> bool {
        true
    }
}

impl<T: Facts + ?Sized> RuleFacts for T {
    fn may_outlast(&self) -> bool {
        false
    }

    fn fact(&mut self, _: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        Facts::fact(self, name, args)
    }

    fn fact_of_file(&mut self, _: Asker, file: &str, name: &str) -> Fallible<Value> {
        Facts::fact_of_file(self, file, name)
    }

    fn act(&mut self, _: Asker, act: &Act<'_>) -> Option<Fallible<Value>> {
        Facts::act(self, act)
    }
}

/// The facts of the host, with the kept values that are held here.
struct Desk<'a> {
    by: Asker,
    facts: &'a mut dyn RuleFacts,
    stores: &'a mut [Store],
    most: u64,
    /// Whether the host has the run in a state that is to be another before the next action:
    /// the one from which the run went on.
    is_kept: bool,
    /// Whether the host is given states at all.
    gives_states: bool,
}

impl Facts for Desk<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        self.facts.fact(self.by, name, args)
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        self.facts.fact_of_file(self.by, file, name)
    }

    /// A state that has changed is the host's before an action is done: the run stops for
    /// that one, and the host is asked behind the state, [`Rules::next_output`].
    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        if self.gives_states && state_changed(self.is_kept, self.stores) {
            return None;
        }
        if self.facts.may_outlast() && self.facts.outlasts(self.by, act.action(), &act.args()) {
            return None;
        }
        self.facts.act(self.by, act)
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        store(self.stores, file)?.kept.value(name)
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        store(self.stores, file)?.kept.past(name, self.most)
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        match store(self.stores, file) {
            Some(store) => store.kept.set(name, value, size, self.most),
            None => Err(Failure::new(
                FailureCode::Refused,
                format!("nothing is kept for the file {file}"),
            )),
        }
    }
}

/// Whether the host is to be given a state before the next action of a run is done: one that
/// it has the run in still, or one in which a value was set.
fn state_changed(is_kept: bool, stores: &[Store]) -> bool {
    is_kept || stores.iter().any(|store| store.kept.changed)
}

fn store<'s>(stores: &'s mut [Store], file: &str) -> Option<&'s mut Store> {
    stores.iter_mut().find(|store| *store.file == *file)
}

/// The rules of a host's files, and their runs.
///
/// A host tells what came with one of the methods that take a [`Now`], and then takes
/// what is to be done with [`Rules::next_output`], until there is nothing more. It comes
/// back when something else came, and at [`Rules::wake_at`] at the latest.
pub struct Rules {
    host: Host,
    zone: Rc<dyn Zone>,
    look_every: Option<i64>,
    /// When every wait for a value looks again, at a host that has them do so by the time.
    /// It may be over where nothing waited.
    next_look: i64,
    files: Vec<Read>,
    told_of: Vec<Rule>,
    rules: Vec<Ruled>,
    /// Each event that a rule names: the rule, and which of its events it is. They stand in the
    /// order of the names, and those of one name in the order of the rules, each rule once. An
    /// event is not held against every rule then, of which a host may have many that ask for
    /// others.
    named: Vec<(usize, usize)>,
    clocks: Vec<(String, Clock, Vec<usize>)>,
    stores: Vec<Store>,
    /// The runs that go on, in the order in which they began, which is that of their
    /// numbers. A run is taken out for each turn and put back, so it stays where it is and
    /// only its place is moved.
    #[expect(
        clippy::vec_box,
        reason = "a run is large, and is moved with each turn"
    )]
    going: Vec<Box<Going>>,
    /// The rules of which a run has ended, whose next run may begin.
    freed: Vec<usize>,
    asked: Vec<Asked>,
    out: VecDeque<Output>,
    /// How many runs, events with an answer, and things that are asked of the host there
    /// were: the next number of each is one more.
    runs: u64,
    asks: u64,
    asked_host: u64,
    /// The time at which the host last told something.
    now: Now,
    /// What the place keeps for a file.
    most: u64,
    stop: Option<StopWord>,
    worked_out: bool,
    says_why_not: bool,
    /// The most uses that the host does apart from a run at a time.
    apart: u32,
    /// What is still to be worked through, and how many of the first the host told since
    /// it last took an output: those stand before the others, in the order in which they
    /// were told.
    todo: VecDeque<Todo>,
    first: usize,
    /// The waits that are to look again at what they wait for since a kept value changed,
    /// by the run and the number that it gave each. [`Todo::Looks`] stands first for them.
    looks: VecDeque<(u64, u32)>,
    /// Whether the host is asked for the call in `out` when it takes it, [`Desk::act`]. One
    /// stands there at most: what comes behind a call is worked through once it was taken.
    asks_later: bool,
    /// The runs that the event which is looked at ends, for a `restart`.
    restarts: Vec<u64>,
    /// How the host ends, once it does.
    ending: Option<End>,
    /// The most that one of the runs that have ended counted toward each limit.
    spent: Spent,
    /// The most units that a `when` has counted for one event.
    looked: u64,
}

impl fmt::Debug for Rules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rules")
            .field("rules", &self.told_of)
            .field("going", &self.going)
            .finish_non_exhaustive()
    }
}

impl Rules {
    /// Reads the files, and takes up the runs that waited in their states. A run whose
    /// texts are no longer the same is let go, which [`Output::LetGo`] says.
    ///
    /// # Errors
    ///
    /// Where a file has an error, where a rule asks the clock for what it does not take,
    /// and where a state is not read. Nothing was done then.
    pub fn new(sources: &[Source<'_>], setup: Setup<'_>, now: Now) -> Result<Self, NotRead> {
        let read = files::read(sources, &setup.host, setup.files)?;
        let most = setup.host.place().limits().kept;
        let mut made = Self {
            host: setup.host,
            zone: setup.zone,
            look_every: setup.look_every.map(|every| every.0.max(1)),
            next_look: 0,
            files: Vec::new(),
            told_of: Vec::new(),
            rules: Vec::new(),
            named: Vec::new(),
            clocks: Vec::new(),
            stores: Vec::new(),
            going: Vec::new(),
            freed: Vec::new(),
            asked: Vec::new(),
            out: VecDeque::new(),
            runs: 0,
            asks: 0,
            asked_host: 0,
            now,
            most,
            stop: setup.stop,
            worked_out: setup.worked_out,
            says_why_not: setup.says_why_not,
            apart: setup.apart,
            todo: VecDeque::new(),
            first: 0,
            looks: VecDeque::new(),
            asks_later: false,
            restarts: Vec::new(),
            ending: None,
            spent: Spent::default(),
            looked: 0,
        };
        for (at, file) in read.iter().enumerate() {
            let name: Arc<str> = file.name.as_str().into();
            for (number, head) in file.loaded.rules().into_iter().enumerate() {
                made.watches(&name, &head, now)?;
                let rule = made.rules.len();
                let events = 0..head.events.len();
                made.named.extend(events.map(|event| (rule, event)));
                made.rules.push(Ruled {
                    file: at,
                    of: Of::Rule(number),
                    mode: head.mode,
                    going: Vec::new(),
                    waiting: VecDeque::new(),
                    next: None,
                    joining: Joining::of(&made.host, &head),
                });
                made.told_of.push(Rule {
                    file: name.clone(),
                    head,
                    action: None,
                });
            }
        }
        made.files = read;
        let name = |at: &(usize, usize)| &*made.told_of[at.0].head.events[at.1].event;
        made.named.sort_by_key(|at| (name(at), at.0));
        made.named.dedup_by_key(|at| (name(at), at.0));
        if made.host.place().keeps() {
            made.takes_states(setup.states, now)?;
        }
        Ok(made)
    }

    /// Which of `named` are for the rules that name an event.
    fn naming(&self, name: &str) -> Range<usize> {
        let of = |at: &(usize, usize)| &*self.told_of[at.0].head.events[at.1].event;
        // One of them first, and then how far they go to each side of it: where a host has
        // one rule for an event, the name is compared once.
        let Ok(one) = self.named.binary_search_by(|at| of(at).cmp(name)) else {
            return 0..0;
        };
        let from = self.named[..one].partition_point(|at| of(at) < name);
        let behind = &self.named[one + 1..];
        from..one + 1 + behind.partition_point(|at| of(at) == name)
    }

    /// Notes the events of the clock that a rule names, which is the next in the row.
    fn watches(&mut self, file: &Arc<str>, head: &RuleHead, now: Now) -> Result<(), NotRead> {
        let rule = self.rules.len();
        for watched in &head.events {
            let clock = Clock::of(&watched.event, watched.asked.as_ref(), now, &*self.zone);
            let Some(clock) = clock else { continue };
            let clock = clock.map_err(|message| NotRead::Clock {
                file: file.to_string(),
                line: head.line,
                message: format!("{}: {message}", head.said),
            })?;
            // Two rules that ask the clock for the same are set off by one event.
            match self.clocks.iter_mut().find(|(_, of, _)| of.is_same(&clock)) {
                Some((_, _, rules)) if rules.contains(&rule) => {}
                Some((_, _, rules)) => rules.push(rule),
                None => self.clocks.push((watched.event.clone(), clock, vec![rule])),
            }
        }
        Ok(())
    }

    /// Reads the states of the files, and takes up the runs that waited in them.
    fn takes_states(
        &mut self,
        states: &mut dyn FnMut(&str) -> Stored,
        now: Now,
    ) -> Result<(), NotRead> {
        // The files of the rules first, and then those that they use and that have a
        // `keep`: in this order their states are given to the host.
        let own = self.files.iter().map(|file| file.name.as_str());
        let used = self.files.iter().flat_map(|file| file.loaded.keeps());
        let mut names: Vec<&str> = Vec::new();
        for name in own.chain(used.map(|(file, _)| file)) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        // A file has its state by its name, so no two texts have the same.
        for name in &names {
            let mut texts = self.files.iter().filter_map(|file| file.hash_of(name));
            let first = texts.next();
            if texts.any(|hash| Some(hash) != first) {
                return Err(NotRead::SameName((*name).to_owned()));
            }
        }
        let mut waited = Vec::new();
        for name in names {
            let mut kept = Kept::default();
            let unread = |why| NotRead::State {
                file: name.to_owned(),
                why,
            };
            let bytes = states(name).map_err(|why| unread(Unread::ByTheHost(why)))?;
            if let Some(bytes) = bytes {
                let StateRead {
                    tickets,
                    values,
                    runs,
                } = State::read(&bytes).map_err(unread)?;
                let all = self.files.iter().flat_map(|file| file.loaded.keeps());
                let keeps: Vec<&str> = all
                    .filter(|(file, _)| *file == name)
                    .map(|(_, keep)| keep)
                    .collect();
                kept.takes(tickets, &values, &keeps);
                // What is only worked out leaves the runs to the host whose they are.
                if !self.worked_out {
                    waited.push((Arc::from(name), runs));
                }
            }
            self.stores.push(Store {
                file: name.into(),
                kept,
            });
        }
        // Every state was read by now, and what is let go is let go for good.
        for (file, runs) in waited {
            let Some(runs) = runs else {
                let why = "the runs are in a form of another version".into();
                self.lets_go(&file, None, Value::None, why);
                continue;
            };
            for run in runs {
                let called = called_in(&run);
                if let Err((line, why)) = self.takes_up(&file, run, now) {
                    self.lets_go(&file, line, called, why);
                }
            }
        }
        Ok(())
    }

    /// Tells that a run that was kept does not go on. The state is written without it.
    fn lets_go(&mut self, file: &Arc<str>, line: Option<i64>, id: Value, why: String) {
        if let Some(store) = store(&mut self.stores, file) {
            store.kept.changed = true;
        }
        self.out.push_back(Output::LetGo {
            file: file.clone(),
            line,
            why,
            id,
        });
    }

    /// Takes up a run that waited in the state of its file, or says why it is let go,
    /// with the line of its rule where that is known.
    fn takes_up(
        &mut self,
        name: &str,
        whole: Value,
        now: Now,
    ) -> Result<(), (Option<i64>, String)> {
        let not_ours = || (None, "it is not written as a run is".to_owned());
        let Value::Record(record) = &whole else {
            return Err(not_ours());
        };
        let (Some(texts), Some(Value::Record(written))) =
            (record.get_str("files"), record.get_str("run"))
        else {
            return Err(not_ours());
        };
        let until = match record.get_str("at") {
            Some(Value::Int(at)) => Some(*at),
            _ => None,
        };
        let ticket = match record.get_str("ticket") {
            Some(Value::Text(ticket)) => Some(ticket.as_str().to_owned()),
            _ => None,
        };
        let line = match written.get_str("line") {
            Some(Value::Int(line)) => Some(*line),
            _ => None,
        };
        let file = self.files.iter().position(|file| file.name == name);
        let of_no_rule = || (line, "it is the run of no rule".to_owned());
        let file = file.ok_or_else(of_no_rule)?;
        let read = &self.files[file];
        if !texts.equals(&read.hashes) {
            return Err((line, no_longer(texts, &read.hashes)));
        }
        let run = read.loaded.resume(written);
        let mut run = run.map_err(|why| (line, why.to_string()))?;
        if let Some(word) = &self.stop {
            run.stop_at(word.clone());
        }
        if self.apart > 0 {
            run.apart_within_limits(self.apart);
        }
        // The place of an action in the list is made once its run is taken up for sure.
        let rule = match run.rule() {
            Some(number) => {
                let same = |rule: &Ruled| rule.file == file && rule.of == Of::Rule(number);
                Ok(self.rules.iter().position(same).ok_or_else(of_no_rule)?)
            }
            None => match written.get_str("action") {
                Some(Value::Text(action)) if gives(read, action.as_str()) => {
                    Err(action.as_str().to_owned())
                }
                _ => return Err(of_no_rule()),
            },
        };
        let wait = match (run.waits(), until, &ticket) {
            // The host that kept the run was another, so its wait ends by the clock of the
            // wall.
            (Some(Waiting::Time { id, .. }), Some(at), None) => Ask {
                id,
                waits: Waits::Time {
                    at: now.passed_at(at),
                },
            },
            (Some(Waiting::Until { id, .. }), Some(at), None) => Ask {
                id,
                waits: Waits::Until {
                    limit: now.passed_at(at),
                    look: Some(now.passed.0),
                },
            },
            (Some(Waiting::Call { id, .. }), None, Some(_)) => Ask {
                id,
                waits: Waits::Call {
                    number: self.asked_host + 1,
                    deferred: false,
                },
            },
            (None, ..) => return Err((line, "it waits for nothing that ends".to_owned())),
            _ => return Err((line, not_ours().1)),
        };
        let id = self.runs + 1;
        let most = self.most;
        let rule = match rule {
            Ok(rule) => rule,
            Err(action) => self.place_of(file, &action).ok_or_else(of_no_rule)?,
        };
        let store = store(&mut self.stores, name).ok_or_else(of_no_rule)?;
        let ticket_of = |ticket: &String| store.kept.refuses_ticket(name, ticket);
        if let Some(why) = ticket.as_ref().and_then(ticket_of) {
            return Err((line, why.to_owned()));
        }
        if !store.kept.takes_run(id, &whole, most) {
            let why = "the place keeps less for a file by now than the run is";
            return Err((line, why.to_owned()));
        }
        self.runs = id;
        self.asked_host += u64::from(ticket.is_some());
        self.rules[rule].going.push(id);
        self.going.push(Box::new(Going {
            id,
            rule,
            called: called_in(&whole),
            event: Value::None,
            run,
            asks: vec![wait],
            until,
            streams: Vec::new(),
            asked: None,
            began: false,
            kept: true,
            ending: false,
            restarted: false,
            turn: false,
            holds: false,
            looked: 0,
        }));
        match ticket {
            Some(ticket) => self.todo.push_back(Todo::Awaits { run: id, ticket }),
            None => self.goes_on(id, rule, called_in(&whole)),
        }
        Ok(())
    }

    fn goes_on(&mut self, run: u64, rule: usize, id: Value) {
        self.out.push_back(Output::Began {
            run,
            rule,
            event: Value::None,
            goes_on: true,
            id,
        });
    }

    /// The place of an action in the list of the rules, which it has from its first run on.
    /// `None` where the file gives no such action.
    fn place_of(&mut self, file: usize, action: &str) -> Option<usize> {
        let is_it =
            |(of, rule): (&Rule, &Ruled)| rule.file == file && of.action.as_deref() == Some(action);
        let known = self.told_of.iter().zip(&self.rules).position(is_it);
        if known.is_some() {
            return known;
        }
        let read = &self.files[file];
        let head = cotl_core::tools::action_as_a_rule(&read.loaded, action)?;
        self.rules.push(Ruled {
            file,
            of: Of::Action,
            mode: head.mode,
            going: Vec::new(),
            waiting: VecDeque::new(),
            next: None,
            joining: None,
        });
        self.told_of.push(Rule {
            file: read.name.as_str().into(),
            head,
            action: Some(action.into()),
        });
        Some(self.rules.len() - 1)
    }

    /// Says the call that a run which was read waits for, or lets the run go where the
    /// host says of the call by now that it does not outlast it. Nobody is asked where
    /// there are no `facts`: the host ends, and the run stands in the state as it did.
    fn says_what_is_awaited(&mut self, id: u64, ticket: String, facts: Option<&mut dyn RuleFacts>) {
        let Some(going) = self.going.iter().find(|going| going.id == id) else {
            return;
        };
        let (rule, number) = (going.rule, going.asks.first().and_then(Ask::number));
        let called = going.called.clone();
        let Some((
            Waiting::Call {
                action, args, at, ..
            },
            number,
        )) = going.run.waits().zip(number)
        else {
            return;
        };
        if facts.is_none_or(|facts| facts.outlasts(going.asker(), &action, &args)) {
            self.goes_on(id, rule, called);
            self.out.push_back(Output::Awaits {
                number,
                run: id,
                action,
                args,
                at,
                ticket,
            });
            return;
        }
        if let Some(mut going) = self.takes(id) {
            self.is_kept_no_longer(&mut going);
        }
        self.rules[rule].going.retain(|of| *of != id);
        self.freed.push(rule);
        let file = self.told_of[rule].file.clone();
        let line = i64::from(self.told_of[rule].head.line);
        let why = format!("the host says by now that this call of `{action}` does not outlast it");
        self.lets_go(&file, Some(line), called, why);
    }

    /// The rules of the files, in the order of the files and of the lines: the place of
    /// a rule in this list is its name elsewhere. Their events say what the host is to
    /// watch for. `clock.tick` and `clock.at` are seen to here.
    ///
    /// Behind them stand the actions that were started, each once, with
    /// [`Rule::action`]. An action comes in with its first [`Rules::start`], or here at the
    /// start where a run of it is taken up from a state. So a host that starts actions looks
    /// a place up in this list when it needs it, and keeps no copy of the list.
    #[must_use]
    pub fn rules(&self) -> &[Rule] {
        &self.told_of
    }

    /// A file of the rules as it was read, by its name: what its actions are, and what
    /// each of its rules may do.
    #[must_use]
    pub fn loaded(&self, file: &str) -> Option<&Loaded> {
        let read = self.files.iter().find(|read| read.name == file);
        read.map(|read| &read.loaded)
    }

    /// What is to be done next, or `None` where nothing is until the host tells
    /// something. The host does each before it takes the next: what comes after it is
    /// worked out only then, and reads the facts as they are by then.
    pub fn next_output(&mut self, facts: &mut dyn RuleFacts) -> Option<Output> {
        self.first = 0;
        loop {
            if !self.out.is_empty() {
                if self.asks_later && self.is_done_at_once(facts) {
                    continue;
                }
                return self.out.pop_front();
            }
            match self.todo.pop_front() {
                Some(todo) => self.works_through(todo, facts),
                None if self.is_at_rest() => return None,
                None => {}
            }
        }
    }

    /// Asks the host for a call that stood behind a state, now that it has the state and takes
    /// the call next. Whether it did it: the call is taken out then.
    #[inline(never)]
    fn is_done_at_once(&mut self, facts: &mut dyn RuleFacts) -> bool {
        let done = self.out.front();
        let Some((number, reply)) = done.and_then(|call| self.done_at_once(call, facts)) else {
            return false;
        };
        self.out.pop_front();
        self.answers(is_call(number), reply);
        true
    }

    fn done_at_once(&self, output: &Output, facts: &mut dyn RuleFacts) -> Option<(u64, Reply)> {
        let Output::Call {
            number,
            run,
            action,
            args,
            at,
            deferred,
            ..
        } = output
        else {
            return None;
        };
        let by = self.going.iter().find(|going| going.id == *run)?.asker();
        let ask = |act: &Act<'_>| facts.act(by, act);
        let gave = asked_again(&self.host, (action, args), (at, *deferred), ask);
        Some((*number, reply_of(gave??)))
    }

    /// A run went on, and may have set kept values to something else: each wait for a value
    /// looks again then, before anything else is worked through. A rule that an event sets
    /// off finds the runs over that a rule before it ended.
    fn lets_waits_look(&mut self) {
        let mut set = false;
        for Store { kept, .. } in &mut self.stores {
            set |= std::mem::take(&mut kept.set_anew);
        }
        if set {
            self.looks = self.waits_for_values();
        }
        if !self.looks.is_empty() && !matches!(self.todo.front(), Some(Todo::Looks)) {
            self.todo.push_front(Todo::Looks);
        }
    }

    /// Each `wait until` and each `held`, in the order in which their runs began. One that
    /// was to look again and has not is among them still.
    fn waits_for_values(&self) -> VecDeque<(u64, u32)> {
        let of_run = |going: &Going| {
            let id = going.id;
            let asks = going.asks.iter();
            let asks = asks.filter(|ask| matches!(ask.waits, Waits::Until { .. }));
            asks.map(move |ask| (id, ask.id)).collect::<Vec<_>>()
        };
        self.going.iter().flat_map(|going| of_run(going)).collect()
    }

    /// Whether a run looks now at what it waits for. Two runs may set what the other waits
    /// for, over and over: one that has looked so often is to look when the host comes
    /// next, which is asked to come at once.
    fn may_look(&mut self, run: u64, ask: u32) -> bool {
        let now = self.now.passed.0;
        let Some(going) = self.going.iter_mut().find(|going| going.id == run) else {
            return false;
        };
        if going.looked < MOST_LOOKS {
            going.looked += 1;
            return true;
        }
        for asked in going.asks.iter_mut().filter(|asked| asked.id == ask) {
            if let Waits::Until { look, .. } = &mut asked.waits {
                *look = Some(now);
            }
        }
        false
    }

    /// The time that has passed when the host is to come back at the latest, with
    /// [`Rules::time_passed`] where nothing else came. `None` where nothing waits for a
    /// time. It is the moment of the first event of the clock, of the first wait that
    /// ends, or of the first answer that is due, and is known once
    /// [`Rules::next_output`] has nothing more.
    #[must_use]
    pub fn wake_at(&self) -> Option<Duration> {
        let clocks = self.clocks.iter().filter(|_| self.ending.is_none());
        let clocks = clocks.map(|(_, clock, _)| clock.due(self.now));
        let answers = self.asked.iter().filter_map(|asked| asked.until);
        let runs = self.going.iter().flat_map(|going| &going.asks);
        let first = clocks.chain(answers).chain(runs.filter_map(Ask::due)).min();
        first.map(Duration)
    }

    /// What a run that goes on waits for: several things where uses of actions go on side by
    /// side, and nothing where no run has this number. Known once [`Rules::next_output`] has
    /// nothing more.
    #[must_use]
    pub fn awaited(&self, run: u64) -> Vec<Awaited> {
        let of_run = self.awaits().filter(|(of, _)| *of == run);
        of_run.map(|(_, awaited)| awaited).collect()
    }

    /// What each run that goes on waits for, with the number of the run, in the order in
    /// which the runs began: [`Rules::awaited`] of all of them. A host that looks at the time
    /// itself whether facts have changed finds here whether a run waits for a value. Known
    /// once [`Rules::next_output`] has nothing more.
    pub fn awaits(&self) -> impl Iterator<Item = (u64, Awaited)> {
        self.going.iter().flat_map(|going| {
            going.asks.iter().map(|ask| {
                let awaited = match ask.waits {
                    Waits::Time { at } => Awaited::Time(Duration(at)),
                    Waits::Until { limit, .. } => Awaited::Until(Duration(limit)),
                    Waits::Call { number, .. } => Awaited::Call(number),
                    Waits::Element { stream, .. } => Awaited::Element(stream),
                    Waits::Use { number } => Awaited::Use(number),
                };
                (going.id, awaited)
            })
        })
    }

    /// Whether the rules were ended, and every run that goes on is being ended: what the
    /// host waits for by then is only what their deferred steps do. A host gives them a
    /// time, and says [`End::AtOnce`] after it. Known once [`Rules::next_output`] has
    /// nothing more.
    #[must_use]
    pub fn leaves_runs(&self) -> bool {
        let waits = |rule: &Ruled| !rule.waiting.is_empty() || rule.next.is_some();
        self.ending.is_some()
            && !self.going.is_empty()
            && self.going.iter().all(|going| going.ending)
            && !self.rules.iter().any(waits)
    }

    /// Whether the rules were ended, and no run goes on. Known once
    /// [`Rules::next_output`] has nothing more.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.ending.is_some() && self.going.is_empty() && self.todo.is_empty()
    }

    /// The most units that any one run has counted toward the limit of the place, and the
    /// most calls: of the runs that have ended, and of those that go on.
    #[must_use]
    pub fn most_spent(&self) -> Spent {
        let mut most = self.spent;
        for going in &self.going {
            more_of(&mut most, going.run.spent());
        }
        most
    }

    /// The most units that the `when` of a rule has counted for one event, toward the limit
    /// of the place. `None` where no event came to a rule that has a `when`.
    ///
    /// A run that waits with `held` or `every` looks at the `when` of its rule again: that is
    /// work of the run, and is in [`Rules::most_spent`].
    #[must_use]
    pub fn most_looked(&self) -> Option<u64> {
        // A condition counts at least its event.
        (self.looked != 0).then_some(self.looked)
    }

    /// An event came. Gives whether it is answered with [`Output::Answer`]: where it is
    /// awaited and takes an answer.
    ///
    /// Where the end of a run was told as well, and [`Rules::next_output`] was not asked
    /// since, what waited for that end goes on first. The condition of its rule may then be
    /// looked at twice for this event, and the facts in it be asked for once more.
    ///
    /// # Errors
    ///
    /// Where the place has no such event. Nothing is set off then.
    pub fn event(&mut self, came: Occurrence, now: Now) -> Result<bool, NoEvent> {
        let Some(event) = self.host.event_named(&came.name) else {
            return Err(NoEvent(came.name));
        };
        let event = (came.awaited && event.takes_answers()).then(|| event.clone());
        self.tells(now);
        let number = event.map(|event| {
            self.asks += 1;
            let asked = Asked::new(self.asks, came.id.clone(), event, self.now.passed.0);
            self.asked.push(asked);
            self.asks
        });
        // An action has no events, so none is for it.
        let named = self.naming(&came.name);
        let event = Pending {
            name: came.name,
            fields: came.fields,
            id: came.id,
            asked: number,
        };
        if came.rules.is_none() && self.ending.is_none() {
            // What was due before the event is done before it.
            self.todo.push_back(Todo::Due);
            let rules = self.named[named].iter().map(|at| at.0);
            self.todo.extend(Self::sets_off(rules, event));
            return Ok(number.is_some());
        }
        let named = &self.named[named];
        let mut rules: Vec<usize> = match came.rules {
            Some(mut rules) => {
                rules.retain(|rule| named.binary_search_by_key(rule, |at| at.0).is_ok());
                rules.sort_unstable();
                rules.dedup();
                rules
            }
            None => named.iter().map(|at| at.0).collect(),
        };
        if self.ending.is_some() {
            for rule in rules.drain(..) {
                self.misses(number, rule, Why::Late);
            }
        }
        self.todo.push_back(Todo::Due);
        self.todo.extend(Self::sets_off(rules.into_iter(), event));
        Ok(number.is_some())
    }

    /// Starts an action that a file gives, and gives the number of its run. The run is worked
    /// through as that of a rule is: it stands in the state where it waits, asks for calls
    /// that outlast the host, and is ended with the others or by [`Rules::stop`]. Any number
    /// of runs of one action go on beside one another, and how many is for the host to
    /// bound. [`Output::Ended`] says what the action gave.
    ///
    /// An argument that the action does not take, and one that is missing, fail the run with
    /// `bad_arguments` before its first step.
    ///
    /// # Errors
    ///
    /// Where there is no such file or action, and once the host ends. Nothing is begun then.
    pub fn start(&mut self, start: Start, now: Now) -> Result<u64, NotStarted> {
        let Start {
            file: name,
            action,
            args,
            id: called,
        } = start;
        if self.ending.is_some() {
            return Err(NotStarted::Ends);
        }
        let Some(file) = self.files.iter().position(|file| file.name == name) else {
            return Err(NotStarted::NoFile(name));
        };
        let Some(run) = self.files[file].loaded.start(&action, args) else {
            return Err(NotStarted::NoAction { file: name, action });
        };
        let Some(rule) = self.place_of(file, &action) else {
            return Err(NotStarted::NoAction { file: name, action });
        };
        self.tells(now);
        let id = self.joins(rule, run, called, Value::None, None);
        // What was due before is done before its first step.
        self.todo.push_back(Todo::Due);
        self.todo.push_back(Todo::Goes {
            run: id,
            answer: None,
            deferred: false,
        });
        Ok(id)
    }

    /// Ends one run, of an action or of a rule, as `restart` ends one: what it waits for is
    /// given up, and it leaves its blocks with their deferred steps, whose calls the host
    /// still does. It has ended then as [`Ended::Stopped`], or as [`Ended::Failed`] where a
    /// deferred step failed: what was to be tidied up may be left, and the host is told. A host that does not wait for
    /// such a call says of it that it failed. A number of no run is passed over, and so is
    /// that of a run which is being ended already.
    ///
    /// A run that computes and asks for nothing is ended by the word of the host,
    /// [`Setup::stop_at`].
    pub fn stop(&mut self, run: u64, now: Now) {
        self.tells(now);
        // What a run waits for that was read is said before the run ends.
        let is_it = |todo: &Todo| matches!(todo, Todo::Awaits { run: of, .. } if *of == run);
        if let Some(at) = self.todo.iter().position(is_it)
            && let Some(Todo::Awaits { ticket, .. }) = self.todo.remove(at)
        {
            self.first -= usize::from(at < self.first);
            self.says_what_is_awaited(run, ticket, None);
        }
        self.ends(run);
        if !matches!(self.todo.back(), Some(Todo::Due)) {
            self.todo.push_back(Todo::Due);
        }
    }

    /// Whether an event waits for its answer, named as the host calls it.
    #[must_use]
    pub fn awaits_answer(&self, event: &Value) -> bool {
        self.asked.iter().any(|asked| asked.is_called(event))
    }

    /// The answer to an event is not needed any more, as where whoever asked has gone. The
    /// event is named as the host calls it, [`Occurrence::id`]. It is answered with nothing
    /// at once, and what is done for that answer alone is ended: the runs that it set off, of
    /// rules that may answer ([`RuleHead::may_answer`]), end as [`Rules::stop`] ends one, and
    /// where it waits for the turn of such a rule it waits no longer. Every other rule goes
    /// on. Gives whether there was such an event: one that is answered by now, or that never
    /// came, is passed over.
    pub fn cancel(&mut self, event: &Value, now: Now) -> bool {
        let Some(at) = self.asked.iter().position(|asked| asked.is_called(event)) else {
            return false;
        };
        self.tells(now);
        let asked = self.asked.remove(at);
        let number = asked.number;
        self.out.push_back(Output::Answer {
            event: event.clone(),
            name: asked.name().to_owned(),
            number,
            answer: None,
            missed: Missed::default(),
        });
        let (told_of, of) = (&self.told_of, Some(number));
        let answers = |rule: usize| told_of[rule].head.may_answer;
        let stays = |todo: &Todo| match todo {
            Todo::Look { rule, event } => event.asked != of || !answers(*rule),
            _ => true,
        };
        // No look stands among what goes before the rest, so `first` stays as it is.
        self.todo.retain(stays);
        for (at, rule) in self.rules.iter_mut().enumerate() {
            if answers(at) {
                let is_it =
                    |turn: &Turn| matches!(turn, Turn::Event(event, _) if event.asked == of);
                rule.waiting.retain(|turn| !is_it(turn));
                rule.next.take_if(|turn| is_it(turn));
            }
        }
        let going = self.going.iter();
        let going = going.filter(|going| going.asked == of && answers(going.rule));
        let runs: Vec<u64> = going.map(|going| going.id).collect();
        for run in runs {
            self.ends(run);
        }
        self.todo.push_back(Todo::Due);
        true
    }

    /// A run is ended before what else is to be worked through, after those that are ended
    /// already. One that is being ended is passed over.
    fn ends(&mut self, run: u64) {
        if self.gives_up_what_it_asked(run) {
            self.todo.insert(self.first, Todo::Ends(run));
            self.first += 1;
        }
    }

    /// The call under this number has ended, with what the action gave or with its
    /// failure. A number that no run waits for is passed over.
    pub fn call_ended(&mut self, number: u64, how: Fallible<Value>, now: Now) {
        self.host_answers(is_call(number), reply_of(how), now);
    }

    /// The use apart under this number has ended: with [`Reply::Gave`] and what it gave, with
    /// [`Reply::Failed`], with [`Reply::Stopped`] where it ended with `stop`, which ends the
    /// run, or with [`Reply::Ended`] where the host ended it ([`Output::EndUse`]). What
    /// comes from another thread is written out for that, as [`Sent`](cotl_core::Sent). A
    /// number that no run waits for is passed over.
    pub fn use_ended(&mut self, number: u64, how: Reply, now: Now) {
        let is_it = |waits: &Waits| matches!(waits, Waits::Use { number: of } if *of == number);
        self.host_answers(is_it, how, now);
    }

    /// The next element of a stream, which was asked for under this number, or `None`
    /// where the stream has ended. After that, and after a failure, the stream is over.
    /// A number that no run waits for is passed over.
    pub fn next_element(&mut self, number: u64, element: Fallible<Option<Value>>, now: Now) {
        let reply = match element {
            Ok(Some(element)) => Reply::Gave(element),
            Ok(None) => Reply::Ended,
            Err(failure) => Reply::Failed(failure),
        };
        let is_it =
            |waits: &Waits| matches!(waits, Waits::Element { number: of, .. } if *of == number);
        self.host_answers(is_it, reply, now);
    }

    /// When a wait for a value looks again by the time alone: with every other one.
    fn looks_next(&mut self) -> Option<i64> {
        let (every, now) = (self.look_every?, self.now.passed.0);
        if self.next_look <= now {
            self.next_look = now.saturating_add(every);
        }
        Some(self.next_look)
    }

    /// Facts have changed: each `wait until` and each `held` looks at what it waits for.
    pub fn facts_changed(&mut self, now: Now) {
        self.tells(now);
        // The time to the next look begins with this one.
        self.next_look = self.now.passed.0;
        for ask in self.going.iter_mut().flat_map(|going| &mut going.asks) {
            if let Waits::Until { look, .. } = &mut ask.waits {
                *look = Some(self.now.passed.0);
            }
        }
        self.todo.push_back(Todo::Due);
    }

    /// Nothing came, and the time has gone on.
    pub fn time_passed(&mut self, now: Now) {
        self.tells(now);
        self.todo.push_back(Todo::Due);
    }

    /// The host could not keep the state of this file. The state is given once more, as
    /// it is by then, after the next thing that the host tells. A call that stood behind
    /// the state with a ticket is taken back: it is not said, and its step fails with
    /// `refused`.
    pub fn not_kept(&mut self, file: &str) {
        self.is_not_kept(file, |ticket| ticket.is_some());
    }

    /// As [`Rules::not_kept`], for a host that does nothing behind a state which it could not
    /// keep: each call of the file that stands behind it is taken back, and its step fails
    /// with `refused`.
    pub fn not_kept_and_refused(&mut self, file: &str) {
        self.is_not_kept(file, |_| true);
    }

    fn is_not_kept(&mut self, file: &str, takes_back: impl Fn(&Option<String>) -> bool) {
        let Some(store) = store(&mut self.stores, file) else {
            return;
        };
        store.kept.failed = true;
        let mut back = Vec::new();
        for output in &self.out {
            match output {
                // What stands behind another state of the file is kept with that one.
                Output::Keep { file: of, .. } if **of == *file => break,
                Output::Call {
                    number,
                    run,
                    ticket,
                    ..
                } if takes_back(ticket) && self.is_of_file(*run, file) => back.push(*number),
                _ => {}
            }
        }
        for number in back {
            is_not_said(&mut self.out, number);
            let failure = Failure::new(
                FailureCode::Refused,
                "the action was not begun, since the host could not keep the run",
            );
            self.answers(is_call(number), Reply::Failed(failure));
        }
    }

    /// Whether the rule of this run stands in the file.
    fn is_of_file(&self, run: u64, file: &str) -> bool {
        let going = self.going.iter().find(|going| going.id == run);
        going.is_some_and(|going| *self.told_of[going.rule].file == *file)
    }

    /// The host holds something for this run that ends with the run, as a program that a
    /// call of it started, or holds nothing any more. Such a run is not kept where it
    /// waits: the next host would not have what it goes on with. The host says so before
    /// it says that the call has ended. Where the run waits for a call with a ticket, the
    /// next state is without the run, and the call goes on as one without a ticket.
    pub fn holds(&mut self, run: u64, holds: bool) {
        let Some(mut going) = self.takes(run) else {
            return;
        };
        going.holds = holds;
        if holds && going.asks.iter().any(|ask| ask.number().is_some()) {
            self.is_kept_no_longer(&mut going);
        }
        self.puts_back(going);
    }

    /// The host ends: no event sets off a rule any more. Runs are ended by leaving their
    /// blocks, each with its deferred steps, whose calls the host still does, until
    /// [`Rules::is_over`]. Said once more, with more to end, it ends that as well: so a
    /// host that will not wait longer says [`End::AtOnce`]. A run that stands in the
    /// state is no longer here, and is not ended by that.
    ///
    /// The call that a run waits for which stands in the state is not given up. The host
    /// notes its answer for the next one.
    pub fn end(&mut self, how: End, now: Now) {
        self.tells(now);
        self.ending = Some(how);
        let mut unseen = Vec::new();
        self.todo.retain(|todo| match todo {
            Todo::Look { rule, event } => {
                unseen.push((event.asked, *rule));
                false
            }
            Todo::Clock(_) => false,
            _ => true,
        });
        for (asked, rule) in unseen {
            self.misses(asked, rule, Why::Late);
        }
        self.first = 0;
        if how == End::AsTheyWait {
            return;
        }
        // What a run waits for that was read is said before the run ends or stands.
        let mut unsaid = Vec::new();
        self.todo.retain_mut(|todo| match todo {
            Todo::Awaits { run, ticket } => {
                unsaid.push((*run, std::mem::take(ticket)));
                false
            }
            _ => true,
        });
        for (run, ticket) in unsaid {
            self.says_what_is_awaited(run, ticket, None);
        }
        for at in 0..self.rules.len() {
            self.lets_the_next_go(at);
        }
        let ids: Vec<(u64, bool)> = self.going.iter().map(|run| (run.id, run.kept)).collect();
        let mut ends = Vec::new();
        for (id, kept) in ids {
            if how == End::AtOnce {
                self.is_let_go(id, Ended::Stopped);
            } else if kept && how == End::WaitingStand {
                self.is_let_go(id, Ended::Stands);
            } else if self.gives_up_what_it_asked(id) {
                ends.push(Todo::Ends(id));
            }
        }
        self.stands_first(ends);
    }

    /// Puts these before everything else that is to be worked through, in their order.
    fn stands_first(
        &mut self,
        todo: impl IntoIterator<Item = Todo, IntoIter: DoubleEndedIterator>,
    ) {
        for todo in todo.into_iter().rev() {
            self.todo.push_front(todo);
        }
    }

    /// What waits its turn begins a run, where the `mode` lets one begin by now.
    #[inline]
    fn lets_the_next_begin(&mut self, at: usize) {
        let rule = &self.rules[at];
        if !rule.waiting.is_empty() || rule.next.is_some() {
            self.has_the_next_begin(at);
        }
    }

    /// The same where an event waits, which is seldom.
    #[inline(never)]
    fn has_the_next_begin(&mut self, at: usize) {
        let rule = &mut self.rules[at];
        if !rule.has_room() {
            return;
        }
        match rule.next.take().or_else(|| rule.waiting.pop_front()) {
            Some(Turn::Event(event, during)) => self.begins_in_a_row(at, &event, None, during),
            Some(Turn::Joined(name)) => {
                let joining = rule.joining.as_mut();
                if let Some((event, listed, during)) = joining.and_then(|all| all.takes(&name)) {
                    self.begins_in_a_row(at, &event, Some(listed), during);
                }
            }
            None => {}
        }
    }

    /// The events that wait for the end of a run of this rule are let go.
    fn lets_the_next_go(&mut self, at: usize) {
        let rule = &mut self.rules[at];
        let turns: Vec<_> = rule.waiting.drain(..).chain(rule.next.take()).collect();
        if let Some(joining) = &mut rule.joining {
            joining.lets_go();
        }
        for turn in turns {
            if let Turn::Event(event, _) = turn {
                self.closes(event.asked, at, Err(Why::Busy));
            }
        }
    }

    /// A run is no longer one of this host, and does nothing more.
    fn is_let_go(&mut self, id: u64, how: Ended) {
        let Some(mut going) = self.takes(id) else {
            return;
        };
        if !matches!(how, Ended::Stands) {
            self.is_kept_no_longer(&mut going);
        }
        self.has_ended(going, how, Value::None);
    }

    /// Gives up what a run that is ended waits for, but for the calls of a deferred step
    /// that it is in already. Whether the run is still to be told: not where it is being
    /// ended already.
    fn gives_up_what_it_asked(&mut self, id: u64) -> bool {
        let Some(going) = self.going.iter_mut().find(|going| going.id == id) else {
            return false;
        };
        if std::mem::replace(&mut going.ending, true) {
            return false;
        }
        let out = &mut self.out;
        going.asks.retain(|ask| {
            let stays = is_awaited_at_the_end(&ask.waits);
            if let Waits::Use { number } = ask.waits {
                out.push_back(Output::EndUse { number });
            }
            if let Some(number) = ask.number().filter(|_| !stays) {
                gives_up(out, number);
            }
            stays
        });
        going.turn = false;
        // What was answered by now is of things that the run gives up here.
        let stays = |todo: &Todo| match todo {
            Todo::Goes {
                run,
                answer,
                deferred,
            } => *run != id || (answer.is_some() && *deferred),
            _ => true,
        };
        let told = self.todo.iter().take(self.first);
        self.first = told.filter(|todo| stays(todo)).count();
        self.todo.retain(stays);
        true
    }

    /// Notes the time of something that the host tells. A state that it could not keep
    /// is due again.
    fn tells(&mut self, now: Now) {
        self.now = Now {
            passed: self.now.passed.max(now.passed),
            wall: now.wall,
        };
        for Store { kept, .. } in &mut self.stores {
            kept.changed |= std::mem::take(&mut kept.failed);
        }
        for going in &mut self.going {
            going.looked = 0;
            let Some(until) = going.until else { continue };
            let ends = self.now.passed_at(until);
            for ask in &mut going.asks {
                if let Waits::Time { at: end } | Waits::Until { limit: end, .. } = &mut ask.waits {
                    *end = ends;
                }
            }
        }
    }

    /// Once everything that the host told is worked through: the next run of a rule
    /// begins whose run has ended, and the states are given that have changed. Whether
    /// there was nothing of that.
    fn is_at_rest(&mut self) -> bool {
        if !self.freed.is_empty() {
            let at = self.freed.remove(0);
            self.lets_the_next_begin(at);
            return false;
        }
        if self.ending == Some(End::AsTheyWait) {
            let asks = |going: &Going| going.asks.iter().any(|ask| ask.number().is_some());
            let waits = |going: &Going| !going.ending && (going.kept || !asks(going));
            let run = self.going.iter().find(|going| waits(going));
            if let Some((id, rule, kept)) = run.map(|run| (run.id, run.rule, run.kept)) {
                if kept {
                    self.lets_the_next_go(rule);
                    self.is_let_go(id, Ended::Stands);
                } else if self.gives_up_what_it_asked(id) {
                    self.todo.push_back(Todo::Ends(id));
                }
                return false;
            }
        }
        self.gives_states();
        self.out.is_empty()
    }

    /// Gives the host each state that has changed since it was last given.
    fn gives_states(&mut self) {
        for Store { file, kept } in &mut self.stores {
            if std::mem::take(&mut kept.changed) && !self.worked_out {
                self.out.push_back(Output::Keep {
                    file: file.clone(),
                    state: kept.state(),
                });
            }
        }
    }

    fn works_through(&mut self, todo: Todo, facts: &mut dyn RuleFacts) {
        match todo {
            Todo::Awaits { run, ticket } => self.says_what_is_awaited(run, ticket, Some(facts)),
            Todo::Due => self.finds_what_is_due(),
            Todo::Clock(at) => {
                let (event, _, rules) = &self.clocks[at];
                let mut fields = Record::default();
                fields.set("time".into(), Value::Time(self.now.wall));
                let event = Pending {
                    name: event.clone(),
                    fields,
                    id: Value::None,
                    asked: None,
                };
                let looks: Vec<Todo> = Self::sets_off(rules.iter().copied(), event).collect();
                self.stands_first(looks);
            }
            Todo::Late(number) => self.settles(number),
            Todo::Over { run, ask } => self.wait_is_over(run, ask, facts),
            Todo::Look { rule, event } => self.looks(rule, &event, facts),
            Todo::Looked(asked) => {
                // In the order in which they began, as runs go on.
                let mut ended = std::mem::take(&mut self.restarts);
                ended.sort_unstable();
                ended.retain(|id| self.gives_up_what_it_asked(*id));
                for going in &mut self.going {
                    going.restarted |= ended.binary_search(&going.id).is_ok();
                }
                self.stands_first(ended.into_iter().map(Todo::Ends).collect::<Vec<_>>());
                if let Some(number) = asked {
                    if let Some(asked) = self.asked.iter_mut().find(|asked| asked.number == number)
                    {
                        asked.looked = true;
                    }
                    self.settles(number);
                }
            }
            Todo::Goes { run, answer, .. } => {
                let Some(mut going) = self.takes(run) else {
                    return;
                };
                going.turn = false;
                self.goes(going, answer, None, facts);
            }
            Todo::Ends(run) => {
                let Some(mut going) = self.takes(run) else {
                    return;
                };
                let zone = self.zone.clone();
                let (run, mut desk) = self.at_work(&mut going, &mut *facts);
                let needs = run.end(&mut desk, &*zone);
                self.goes_through(going, needs, None, facts);
                self.lets_waits_look();
            }
            Todo::Looks => {
                let Some((run, ask)) = self.looks.pop_front() else {
                    return;
                };
                if self.may_look(run, ask) {
                    self.wait_is_over(run, ask, facts);
                }
                self.lets_waits_look();
            }
        }
    }

    /// Finds what is due by now, what was due first before the others.
    fn finds_what_is_due(&mut self) {
        let now = self.now;
        let mut due = Vec::new();
        if self.ending.is_none() {
            for (at, (_, clock, _)) in self.clocks.iter_mut().enumerate() {
                let when = clock.due(now);
                if clock.came(now, &*self.zone) {
                    // Where the zone is another by now, it was reckoned for a later time.
                    due.push((when.min(now.passed.0), Todo::Clock(at)));
                }
            }
        }
        for asked in &self.asked {
            due.extend(asked.until.map(|until| (until, Todo::Late(asked.number))));
        }
        for going in &self.going {
            let asks = going.asks.iter();
            due.extend(asks.filter_map(|ask| {
                let (run, ask, when) = (going.id, ask.id, ask.due()?);
                Some((when, Todo::Over { run, ask }))
            }));
        }
        due.retain(|(when, _)| *when <= now.passed.0);
        // What is due at the same moment stays in the order from above.
        due.sort_by_key(|(when, _)| *when);
        self.stands_first(due.into_iter().map(|(_, todo)| todo));
    }

    /// Answers a run whose wait is over, or that is to look again at what it waits for.
    fn wait_is_over(&mut self, id: u64, ask: u32, facts: &mut dyn RuleFacts) {
        // What was due before it may have ended the run.
        let Some(mut going) = self.takes(id) else {
            return;
        };
        let Some(at) = going.asks.iter().position(|of| of.id == ask) else {
            self.puts_back(going);
            return;
        };
        let (reply, runs) = match going.asks.remove(at).waits {
            Waits::Until { limit, .. } if limit <= self.now.passed.0 => (Reply::AtLimit, None),
            Waits::Until { limit, .. } => (Reply::Go, Some(limit)),
            _ => (Reply::Go, None),
        };
        self.goes(going, Some((ask, reply)), runs, facts);
    }

    /// Answers the run that waits for this of the host.
    fn host_answers(&mut self, is_it: impl Fn(&Waits) -> bool, reply: Reply, now: Now) {
        self.tells(now);
        self.answers(is_it, reply);
        // The answer was there before the time that comes with it.
        if !matches!(self.todo.back(), Some(Todo::Due)) {
            self.todo.push_back(Todo::Due);
        }
    }

    fn answers(&mut self, is_it: impl Fn(&Waits) -> bool, reply: Reply) {
        let mut going = self.going.iter_mut();
        let found = going.find_map(|going| {
            let at = going.asks.iter().position(|ask| is_it(&ask.waits))?;
            Some((going, at))
        });
        if let Some((going, at)) = found {
            let ask = going.asks.remove(at);
            if let (Waits::Element { stream, .. }, Reply::Ended | Reply::Failed(_)) =
                (&ask.waits, &reply)
            {
                // The stream is over, and is not closed.
                going.streams.retain(|(_, of)| of != stream);
            }
            let run = going.id;
            // With this answer it has the turn that it would have had without one.
            if std::mem::take(&mut going.turn) {
                let is_it = |todo: &Todo| matches!(todo, Todo::Goes { run: of, answer: None, .. } if *of == run);
                if let Some(at) = self.todo.iter().position(is_it) {
                    self.todo.remove(at);
                }
            }
            let goes = Todo::Goes {
                run,
                answer: Some((ask.id, reply)),
                deferred: is_awaited_at_the_end(&ask.waits),
            };
            // The run goes on before what the host has not come to yet. One that was
            // ended is told so before it has an answer, and what it set lets others look.
            let before = self.todo.iter();
            let before = before.take_while(|todo| matches!(todo, Todo::Ends(_) | Todo::Looks));
            let ends = |todo: &Todo| matches!(todo, Todo::Ends(of) if *of == run);
            let told = self.todo.iter().position(ends).map_or(0, |at| at + 1);
            let at = self.first.max(before.count()).max(told);
            self.todo.insert(at, goes);
            self.first = at + 1;
        }
    }

    /// Takes a run out of the row of those that go on, to go on with it.
    fn takes(&mut self, id: u64) -> Option<Box<Going>> {
        let at = self.going.iter().position(|going| going.id == id)?;
        Some(self.going.remove(at))
    }

    /// Puts a run that waits into the row, at the place of its number.
    fn puts_back(&mut self, going: Box<Going>) {
        let at = self.going.partition_point(|other| other.id < going.id);
        self.going.insert(at, going);
    }

    /// What sets rules off by an event: a look at each, in the order of the files and of
    /// the lines.
    fn sets_off(rules: impl Iterator<Item = usize>, event: Pending) -> impl Iterator<Item = Todo> {
        let asked = event.asked;
        let event = Rc::new(event);
        let looks = rules.map(move |rule| Todo::Look {
            rule,
            event: event.clone(),
        });
        looks.chain([Todo::Looked(asked)])
    }

    /// Sets a rule off by an event where its condition holds, as its `mode` says.
    fn looks(&mut self, at: usize, event: &Rc<Pending>, facts: &mut dyn RuleFacts) {
        let Ruled { file, of, .. } = self.rules[at];
        let Of::Rule(number) = of else { return };
        let mut desk = Desk {
            by: Asker {
                rule: at,
                run: None,
            },
            facts,
            stores: &mut self.stores,
            most: self.most,
            // No condition has a use of an action.
            is_kept: false,
            gives_states: false,
        };
        let loaded = &self.files[file].loaded;
        let (name, zone) = (Some(event.name.as_str()), &*self.zone);
        let mut noting = None;
        let facts: &mut dyn Facts = if self.says_why_not {
            noting.insert(Noting::new(loaded, &mut desk))
        } else {
            &mut desk
        };
        let most = &mut self.looked;
        match loaded.look(number, name, &event.fields, facts, zone, most) {
            None => {}
            Some(Ok(true)) => self.sets_off_as_it_may(at, event),
            Some(Ok(false)) => {
                if let Some(noting) = noting {
                    let (read, more) = noting.read(zone);
                    self.is_not_set_off(at, event, WhyNot::Condition { read, more });
                }
            }
            Some(Err(failure)) => {
                self.misses(event.asked, at, Why::Failed);
                self.out.push_back(Output::ConditionFailed {
                    rule: at,
                    event: event.id.clone(),
                    failure,
                });
            }
        }
    }

    /// An event whose condition holds sets the rule off, or waits, or is passed over, as the
    /// `mode` says.
    #[inline(never)]
    fn sets_off_as_it_may(&mut self, at: usize, event: &Rc<Pending>) {
        let rule = &mut self.rules[at];
        // An event does not begin a run past one that waits for the end of the last.
        if rule.has_room() && rule.waiting.is_empty() && rule.next.is_none() {
            if let Some(joining) = &rule.joining {
                // With `parallel` another run may go on.
                let during = joining.during(&rule.going);
                self.begins_in_a_row(at, event, None, during);
            } else {
                self.begins(at, event);
            }
            return;
        }
        if rule.joining.is_some() && self.is_joined(at, event) {
            return;
        }
        // A host may tell the end of a run and this event before it asks for the output. What
        // waited for that end begins first, and then the event is looked at, as if it had been
        // told by itself. With `restart` it is the event that is next.
        let rule = &self.rules[at];
        if !matches!(rule.mode, Mode::Restart) && rule.has_room() {
            let event = event.clone();
            self.stands_first([Todo::Look { rule: at, event }]);
            self.lets_the_next_begin(at);
            return;
        }
        let rule = &mut self.rules[at];
        let why = match rule.mode {
            Mode::Single => WhyNot::GoesOn,
            Mode::Parallel(most) => WhyNot::Parallel(most),
            Mode::Queue(most) => {
                if rule.queued() < most as usize {
                    let joining = rule.joining.as_ref();
                    let during = joining.and_then(|joining| joining.during(&rule.going));
                    let turn = Turn::Event(Pending::clone(event), during);
                    rule.waiting.push_back(turn);
                    self.opens(event.asked, at);
                    WhyNot::Waits
                } else {
                    WhyNot::Full(most)
                }
            }
            Mode::Restart => {
                let next = Turn::Event(Pending::clone(event), None);
                let before = rule.next.replace(next);
                // It is ended once every condition was looked at.
                self.restarts.extend(&rule.going);
                self.opens(event.asked, at);
                if let Some(Turn::Event(before, _)) = before {
                    self.is_not_set_off(at, &before, WhyNot::Overtaken);
                    self.closes(before.asked, at, Err(Why::Busy));
                }
                return;
            }
        };
        if !matches!(why, WhyNot::Waits) {
            self.misses(event.asked, at, Why::Busy);
        }
        self.is_not_set_off(at, event, why);
    }

    /// What the runs of a rule with `restart` were given by events that gather, where they
    /// are ended for the next event. A run that is being ended already hands nothing on: it
    /// has done so, or it is the host that ends it.
    fn given_to_the_ended(&self, at: usize) -> Vec<(Pending, Gathered)> {
        let rule = &self.rules[at];
        let (Mode::Restart, Some(joining)) = (rule.mode, &rule.joining) else {
            return Vec::new();
        };
        let ended = self.going.iter();
        let ended = ended.filter(|going| going.rule == at && !going.ending);
        let given = ended.filter_map(|going| {
            let (name, fields) = cotl_core::tools::event_of(&going.run)?;
            let listed = joining.listed_by(name.as_str(), fields)?;
            let event = Pending {
                name: name.as_str().to_owned(),
                fields: fields.clone(),
                id: going.event.clone(),
                asked: None,
            };
            Some((event, listed))
        });
        given.collect()
    }

    /// Joins an event that gathers to those of its name that wait, where the `mode` would
    /// pass it over. With `restart`, what the run was given that is ended for an event waits
    /// as well. Whether nothing is left to do for the event.
    #[inline(never)]
    fn is_joined(&mut self, at: usize, event: &Pending) -> bool {
        let ended = self.given_to_the_ended(at);
        let rule = &mut self.rules[at];
        let queued = rule.queued();
        let Some(joining) = rule.joining.as_deref_mut() else {
            return false;
        };
        let listed = joining.listed_by(&event.name, &event.fields);
        let during = joining.during(&rule.going);
        let turn = || Turn::Joined(event.name.clone());
        let is_its = |of: &Turn| matches!(of, Turn::Joined(name) if *name == event.name);
        let passed;
        match (rule.mode, listed) {
            (Mode::Restart, listed) => {
                let before = rule.next.take();
                for (event, listed) in ended {
                    let name = event.name.clone();
                    // It is handed on, and did not come while a run went on.
                    if joining.joins(event, listed, None) {
                        rule.waiting.push_back(Turn::Joined(name));
                    }
                }
                passed = match before {
                    Some(Turn::Joined(name)) => {
                        let event = joining.event(&name).cloned();
                        rule.waiting.push_back(Turn::Joined(name));
                        event.map(|event| (event, WhyNot::Joined))
                    }
                    Some(Turn::Event(event, _)) => Some((event, WhyNot::Overtaken)),
                    None => None,
                };
                rule.next = Some(match listed {
                    Some(listed) => {
                        joining.joins(event.clone(), listed, during);
                        rule.waiting.retain(|of| !is_its(of));
                        turn()
                    }
                    None => Turn::Event(event.clone(), None),
                });
                self.restarts.extend(&rule.going);
            }
            (_, None) => return false,
            (Mode::Queue(most), Some(_)) if queued < most as usize && !joining.has(&event.name) => {
                return false;
            }
            (_, Some(listed)) => {
                if joining.joins(event.clone(), listed, during) {
                    rule.waiting.push_back(turn());
                }
                passed = Some((event.clone(), WhyNot::Joined));
            }
        }
        let (full, most) = (joining.says_full(), joining.most());
        if let Mode::Restart = rule.mode {
            self.opens(event.asked, at);
        }
        if let Some((event, why)) = passed {
            self.is_not_set_off(at, &event, why);
            self.closes(event.asked, at, Err(Why::Busy));
        }
        for _ in 0..full {
            self.out.push_back(Output::Overfull { rule: at, most });
        }
        true
    }

    /// Begins the run of a rule, and says it where the rule seems to set itself off: given
    /// what is joined to the event, and the run that went on when it came.
    #[inline(never)]
    fn begins_in_a_row(
        &mut self,
        at: usize,
        event: &Pending,
        joined: Option<Gathered>,
        during: Option<Rc<InARow>>,
    ) {
        let Some(joining) = &mut self.rules[at].joining else {
            self.begins(at, event);
            return;
        };
        let listed = joined.or_else(|| joining.listed_by(&event.name, &event.fields));
        let row = joining.in_a_row(listed, during.as_deref());
        if let Some(elements) = row.as_ref().and_then(|row| joining.circles(row)) {
            self.out.push_back(Output::Circles { rule: at, elements });
        }
        let run = self.begins(at, event);
        let rule = &mut self.rules[at];
        if let (Some(run), Some(row), Some(joining)) = (run, row, &mut rule.joining) {
            joining.begun(run, row, &rule.going);
        }
    }

    /// Tells a host that asked for it why an event did not set off a rule.
    fn is_not_set_off(&mut self, rule: usize, event: &Pending, why: WhyNot) {
        if self.says_why_not {
            self.out.push_back(Output::NotSetOff {
                rule,
                event: event.id.clone(),
                why,
            });
        }
    }

    /// Begins the run of a rule, which goes on before anything else. Gives its number.
    fn begins(&mut self, at: usize, event: &Pending) -> Option<u64> {
        let Ruled { file, of, .. } = self.rules[at];
        self.opens(event.asked, at);
        let loaded = &self.files[file].loaded;
        let run = match of {
            Of::Rule(rule) => loaded.set_off(rule, Some(&event.name), event.fields.clone()),
            Of::Action => None,
        };
        let Some(run) = run else {
            self.closes(event.asked, at, Ok(None));
            return None;
        };
        let id = self.joins(at, run, Value::None, event.id.clone(), event.asked);
        self.has_its_turn(id);
        Some(id)
    }

    /// A run that has just begun is one of those that go on. Gives its number.
    fn joins(
        &mut self,
        rule: usize,
        run: Run,
        called: Value,
        event: Value,
        asked: Option<u64>,
    ) -> u64 {
        self.runs += 1;
        let id = self.runs;
        let of = &mut self.rules[rule];
        of.going.push(id);
        let noted = match of.joining {
            Some(_) => event.clone(),
            None => Value::None,
        };
        self.out.push_back(Output::Began {
            run: id,
            rule,
            event,
            goes_on: false,
            id: called.clone(),
        });
        // Most runs ask for one thing at a time. The room for it is made before the run is put
        // together, which is then done where it stays.
        let asks = Vec::with_capacity(1);
        let mut going = Box::new(Going {
            id,
            rule,
            called,
            event: noted,
            run,
            asks,
            until: None,
            streams: Vec::new(),
            asked,
            began: false,
            kept: false,
            ending: false,
            restarted: false,
            turn: true,
            holds: false,
            looked: 0,
        });
        // A run is large. What is done to it is done here, where it stays, so it is moved once.
        if let Some(word) = &self.stop {
            going.run.stop_at(word.clone());
        }
        if self.apart > 0 {
            going.run.apart_within_limits(self.apart);
        }
        self.going.push(going);
        id
    }

    /// A run goes on before anything else, once the host did what stands before that.
    fn has_its_turn(&mut self, run: u64) {
        self.todo.push_front(Todo::Goes {
            run,
            answer: None,
            deferred: false,
        });
    }

    /// A run, and the facts as it reads them.
    fn at_work<'w>(
        &'w mut self,
        going: &'w mut Going,
        facts: &'w mut dyn RuleFacts,
    ) -> (&'w mut Run, Desk<'w>) {
        let desk = Desk {
            by: going.asker(),
            facts,
            stores: &mut self.stores,
            most: self.most,
            is_kept: going.kept,
            gives_states: !self.worked_out,
        };
        (&mut going.run, desk)
    }

    /// Goes on with a run, with the answer to what it asked where there is one. `runs`
    /// is the limit of the `wait until` that looks again, which runs already.
    fn goes(
        &mut self,
        mut going: Box<Going>,
        answer: Option<(u32, Reply)>,
        runs: Option<i64>,
        facts: &mut dyn RuleFacts,
    ) {
        let zone = self.zone.clone();
        let (run, mut desk) = self.at_work(&mut going, &mut *facts);
        let needs = run.go(answer, &mut desk, &*zone);
        self.goes_through(going, needs, runs, facts);
        self.lets_waits_look();
    }

    /// Does what a run needs, up to where it asks the host for something, waits, or has
    /// ended. A run that asked has its next turn once the host has taken that.
    fn goes_through(
        &mut self,
        mut going: Box<Going>,
        mut needs: Needs,
        mut runs: Option<i64>,
        facts: &mut dyn RuleFacts,
    ) {
        let zone = self.zone.clone();
        loop {
            if going.run.is_stopped() && !going.ending {
                self.found_the_word(&mut going);
            }
            let answer = match self.does(&mut going, needs, runs.take(), &mut *facts) {
                Next::Goes(answer) => answer,
                Next::Asked => {
                    going.turn = true;
                    self.has_its_turn(going.id);
                    self.puts_back(going);
                    return;
                }
                Next::Waits => {
                    self.puts_back(going);
                    return;
                }
                Next::Ended(how, gave) => {
                    self.has_ended(going, how, gave);
                    return;
                }
            };
            let (run, mut desk) = self.at_work(&mut going, &mut *facts);
            needs = run.go(answer, &mut desk, &*zone);
        }
    }

    /// Does one thing that a run needs.
    fn does(
        &mut self,
        going: &mut Going,
        needs: Needs,
        runs: Option<i64>,
        facts: &mut dyn RuleFacts,
    ) -> Next {
        let now = self.now.passed.0;
        let waits = matches!(
            needs,
            Needs::Wait { .. } | Needs::Until { .. } | Needs::Answers
        );
        let before = self.out.len();
        if !waits {
            self.is_kept_no_longer(going);
        }
        match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                let outlasts = facts.outlasts(going.asker(), &action, &args);
                let ticket = match self.is_kept_at_a_call(going, outlasts) {
                    Ok(ticket) => ticket,
                    Err(failure) => return Next::Goes(Some((id, Reply::Failed(failure)))),
                };
                let number = self.next_number();
                going.asks.push(Ask {
                    id,
                    waits: Waits::Call { number, deferred },
                });
                self.gives_states();
                debug_assert!(
                    !(self.out.iter()).any(|output| matches!(output, Output::Call { .. })),
                    "a call stands before another one"
                );
                // Where a state stands before the call, the host was not asked for it, as
                // `Desk::act` says.
                self.asks_later = !outlasts && self.out.len() > before;
                self.out.push_back(Output::Call {
                    number,
                    run: going.id,
                    action,
                    args,
                    at,
                    deferred,
                    ticket,
                });
                Next::Asked
            }
            // The steps of an `every` are worked out once.
            Needs::Wait { again: true, .. } if self.worked_out => {
                Next::Ended(Ended::Done, Value::None)
            }
            Needs::Wait { id, time, .. } if time.0 <= 0 || self.worked_out => {
                Next::Goes(Some((id, Reply::Go)))
            }
            Needs::Wait { id, time, .. } => {
                going.began = true;
                going.until = None;
                let at = now.saturating_add(time.0);
                going.asks.push(Ask {
                    id,
                    waits: Waits::Time { at },
                });
                Next::Goes(None)
            }
            Needs::Until { id, .. } if self.worked_out => Next::Goes(Some((id, Reply::AtLimit))),
            Needs::Until {
                id, limit, again, ..
            } => {
                let running = runs.filter(|_| again);
                // A step that looks again waits as it did.
                if running.is_none() {
                    going.began = true;
                    going.until = None;
                }
                let limit = running.unwrap_or(now.saturating_add(limit.0));
                if limit <= now {
                    Next::Goes(Some((id, Reply::AtLimit)))
                } else {
                    let look = self.looks_next();
                    going.asks.push(Ask {
                        id,
                        waits: Waits::Until { limit, look },
                    });
                    Next::Goes(None)
                }
            }
            Needs::Next {
                id, stream, opens, ..
            } => {
                if let Some((fact, args)) = opens {
                    let number = self.next_number();
                    going.streams.push((stream, number));
                    self.out.push_back(Output::Open {
                        stream: number,
                        run: going.id,
                        fact,
                        args,
                    });
                }
                let of = going.streams.iter().find(|(of, _)| *of == stream);
                match of.map(|(_, number)| *number) {
                    Some(stream) => {
                        let number = self.next_number();
                        going.asks.push(Ask {
                            id,
                            waits: Waits::Element { number, stream },
                        });
                        self.out.push_back(Output::Next { number, stream });
                        Next::Asked
                    }
                    // A stream that is over gives nothing more.
                    None => Next::Goes(Some((id, Reply::Ended))),
                }
            }
            Needs::Close { id, stream, .. } => {
                let of = going.streams.iter().position(|(of, _)| *of == stream);
                if let Some(at) = of {
                    let (_, stream) = going.streams.remove(at);
                    self.out.push_back(Output::Close { stream });
                }
                Next::Goes(Some((id, Reply::Go)))
            }
            Needs::Use { id, of, .. } => {
                let number = self.next_number();
                going.asks.push(Ask {
                    id,
                    waits: Waits::Use { number },
                });
                self.gives_states();
                self.out.push_back(Output::Use {
                    number,
                    run: going.id,
                    of,
                });
                Next::Asked
            }
            Needs::Answers => match self.is_kept(going) {
                Ok(()) => Next::Waits,
                Err((id, failure)) => Next::Goes(Some((id, Reply::Failed(failure)))),
            },
            Needs::Done(gave) => Next::Ended(Ended::Done, gave),
            // The failure is that of the word, and nothing failed.
            Needs::Failed(_) if going.run.is_stopped() => Next::Ended(Ended::Stopped, Value::None),
            Needs::Failed(failure) => Next::Ended(Ended::Failed(failure), Value::None),
            Needs::Stopped => Next::Ended(Ended::Stopped, Value::None),
        }
    }

    /// A run that found the word of the host set leaves its blocks already, and is not
    /// told once more that it is ended. It awaits what it had asked still: each of that is
    /// given up, and answered so.
    fn found_the_word(&mut self, going: &mut Going) {
        going.ending = true;
        let mut goes = Vec::new();
        for ask in std::mem::take(&mut going.asks) {
            let reply = match ask.waits {
                // The host ends it, and the run awaits that.
                Waits::Use { number } => {
                    self.out.push_back(Output::EndUse { number });
                    going.asks.push(ask);
                    continue;
                }
                Waits::Time { .. } => Reply::Go,
                Waits::Until { .. } => Reply::AtLimit,
                Waits::Element { stream, .. } => {
                    going.streams.retain(|(_, of)| *of != stream);
                    self.out.push_back(Output::Close { stream });
                    Reply::Ended
                }
                Waits::Call { .. } => Reply::Failed(Failure::new(
                    FailureCode::Refused,
                    "the run was ended before the action was done",
                )),
            };
            if let Some(number) = ask.number() {
                gives_up(&mut self.out, number);
            }
            goes.push(Todo::Goes {
                run: going.id,
                answer: Some((ask.id, reply)),
                deferred: true,
            });
        }
        self.stands_first(goes);
    }

    fn next_number(&mut self) -> u64 {
        self.asked_host += 1;
        self.asked_host
    }

    /// Keeps a run that has begun to wait, where it waits for a time and for nothing
    /// else. One that would make the state more than the place keeps does not wait: the
    /// failure is what its step ends with.
    fn is_kept(&mut self, going: &mut Going) -> Result<(), (u32, Box<Failure>)> {
        if !std::mem::take(&mut going.began) {
            return Ok(());
        }
        // Where it waited before is no longer where it is.
        self.is_kept_no_longer(going);
        let file = &self.files[self.rules[going.rule].file];
        let Some(store) = store(&mut self.stores, &file.name) else {
            return Ok(());
        };
        let [ask] = going.asks.as_slice() else {
            return Ok(());
        };
        let ends = match ask.waits {
            Waits::Time { at } => at,
            Waits::Until { limit, .. } => limit,
            Waits::Call { .. } | Waits::Element { .. } | Waits::Use { .. } => return Ok(()),
        };
        if going.holds {
            return Ok(());
        }
        // Nothing is written of a run that is being ended, or that goes through a stream.
        let Some(written) = going.run.written() else {
            return Ok(());
        };
        let left = ends.saturating_sub(self.now.passed.0);
        let at = self.now.wall.micros().saturating_add(left);
        let whole = whole_run(&file.hashes, &going.called, written, ("at", Value::Int(at)));
        let ask = ask.id;
        match store.kept.waits(going.id, whole, self.most) {
            Ok(()) => {
                going.kept = true;
                Ok(())
            }
            Err(failure) => {
                going.asks.clear();
                Err((ask, failure))
            }
        }
    }

    /// Keeps a run at a call that outlasts the host, before the call is said, and gives
    /// the call its ticket. `None` where the call does not, or the run cannot be kept
    /// here. A run that would make the state more than the place keeps fails instead.
    fn is_kept_at_a_call(&mut self, going: &mut Going, outlasts: bool) -> Fallible<Option<String>> {
        // The next host could not say the answer of an event that this one was asked for.
        let owes = |asked: &Asked| Some(asked.number) == going.asked;
        if !outlasts || going.holds || self.worked_out || self.asked.iter().any(owes) {
            return Ok(None);
        }
        let file = &self.files[self.rules[going.rule].file];
        let Some(store) = store(&mut self.stores, &file.name) else {
            return Ok(None);
        };
        // Nothing is written of a run that is being ended, that goes through a stream, or
        // whose calls are beside one another.
        let Some(written) = going.run.written() else {
            return Ok(None);
        };
        let ticket = store.kept.waits_for_a_call(
            going.id,
            &file.name,
            self.now.wall.micros(),
            |ticket| {
                let waits = ("ticket", Value::text(ticket));
                whole_run(&file.hashes, &going.called, written, waits)
            },
            self.most,
        )?;
        going.kept = true;
        going.until = None;
        Ok(Some(ticket))
    }

    /// A run goes on from where it was kept.
    fn is_kept_no_longer(&mut self, going: &mut Going) {
        if std::mem::take(&mut going.kept) {
            let file = &self.files[self.rules[going.rule].file];
            if let Some(store) = store(&mut self.stores, &file.name) {
                store.kept.goes_on(going.id);
            }
        }
    }

    /// A run has ended, with what it gave: that of an action is told, and that of a rule is its
    /// answer to the event.
    fn has_ended(&mut self, mut going: Box<Going>, how: Ended, gave: Value) {
        more_of(&mut self.spent, going.run.spent());
        for ask in going.asks.drain(..) {
            let Some(number) = ask.number() else { continue };
            // A use apart is of no other host, whatever becomes of the run.
            if matches!(how, Ended::Stands) && !matches!(ask.waits, Waits::Use { .. }) {
                // The next host begins what this one has not taken yet.
                is_not_said(&mut self.out, number);
            } else {
                gives_up(&mut self.out, number);
            }
        }
        for (_, stream) in going.streams.drain(..) {
            self.out.push_back(Output::Close { stream });
        }
        let (id, rule) = (going.id, going.rule);
        let (answer, gave) = match self.rules[rule].of {
            Of::Rule(_) => (answer_of(&gave).ok().flatten().cloned(), Value::None),
            Of::Action => (None, gave),
        };
        let judged = match (&how, answer) {
            (_, Some(answer)) => Ok(Some(answer)),
            (Ended::Done, None) => Ok(None),
            (_, None) if going.restarted => Err(Why::Busy),
            (Ended::Failed(_), None) => Err(Why::Failed),
            (Ended::Stopped | Ended::Stands, None) => Err(Why::Late),
        };
        let run = id;
        self.out.push_back(Output::Ended {
            run,
            rule,
            how,
            gave,
        });
        self.rules[rule].going.retain(|of| *of != id);
        self.freed.push(rule);
        self.closes(going.asked, rule, judged);
    }

    /// Notes that a rule may still answer an event.
    fn opens(&mut self, asked: Option<u64>, rule: usize) {
        let asked = asked.and_then(|of| self.asked.iter_mut().find(|asked| asked.number == of));
        if let Some(asked) = asked.filter(|asked| !asked.open.contains(&rule)) {
            asked.open.push(rule);
        }
    }

    /// Notes that a rule which may answer an event gives no judgement of it.
    fn misses(&mut self, asked: Option<u64>, rule: usize, why: Why) {
        if !self.told_of[rule].head.may_answer {
            return;
        }
        let asked = asked.and_then(|of| self.asked.iter_mut().find(|asked| asked.number == of));
        if let Some(asked) = asked {
            asked.misses(why);
        }
    }

    /// Notes what a rule answered to an event, that it answers nothing, or why it gave no
    /// judgement.
    fn closes(&mut self, asked: Option<u64>, rule: usize, judged: Result<Option<Record>, Why>) {
        let Some(number) = asked else { return };
        let answer = judged.unwrap_or_else(|why| {
            self.misses(asked, rule, why);
            None
        });
        let Some(asked) = self.asked.iter_mut().find(|asked| asked.number == number) else {
            return;
        };
        asked.open.retain(|open| *open != rule);
        asked.gave.extend(answer.map(|answer| (rule, answer)));
        self.settles(number);
    }

    /// Answers an event whose answer is known.
    fn settles(&mut self, number: u64) {
        let now = self.now.passed.0;
        let known = |asked: &Asked| asked.number == number && asked.is_known(now);
        let Some(at) = self.asked.iter().position(known) else {
            return;
        };
        for rule in self.asked[at].is_without() {
            let mut going = self.going.iter();
            let going = going.find(|going| going.rule == rule && going.asked == Some(number));
            let is_late = going.is_some_and(|going| !going.restarted);
            self.misses(
                Some(number),
                rule,
                if is_late { Why::Late } else { Why::Busy },
            );
        }
        let asked = self.asked.remove(at);
        let name = asked.name().to_owned();
        let (event, answer, missed) = asked.answer();
        self.gives_states();
        self.out.push_back(Output::Answer {
            event,
            name,
            number,
            answer,
            missed,
        });
    }
}

/// A run as it stands in the state of its file, with what it waits for: the time `at`
/// which that ends, or the `ticket` of a call. That of an action has beside it what the host
/// calls it, where it does.
fn whole_run(hashes: &Value, called: &Value, written: Record, waits: (&str, Value)) -> Value {
    let mut whole = Record::default();
    whole.set(waits.0.into(), waits.1);
    if !matches!(called, Value::None) {
        whole.set("id".into(), called.clone());
    }
    whole.set("files".into(), hashes.clone());
    whole.set("run".into(), Value::Record(written));
    Value::Record(whole)
}

/// What the host called a run that stands in a state.
fn called_in(whole: &Value) -> Value {
    match whole {
        Value::Record(whole) => whole.get_str("id").cloned().unwrap_or(Value::None),
        _ => Value::None,
    }
}

/// Whether a file gives an action of this name.
fn gives(file: &Read, action: &str) -> bool {
    file.loaded.actions().any(|name| name == action)
}

/// Whether a run awaits this after it was told to end: a call of a deferred step that it is in,
/// and a use apart, which the host ends and says so.
fn is_awaited_at_the_end(waits: &Waits) -> bool {
    matches!(
        waits,
        Waits::Call { deferred: true, .. } | Waits::Use { .. }
    )
}

fn is_call(number: u64) -> impl Fn(&Waits) -> bool {
    move |waits| matches!(waits, Waits::Call { number: of, .. } if *of == number)
}

/// Takes what a run counted into the most of each that a run did.
fn more_of(most: &mut Spent, run: Spent) {
    most.units = most.units.max(run.units);
    most.calls = most.calls.max(run.calls);
}

/// What an action gave, or its failure, as a run takes it.
fn reply_of(how: Fallible<Value>) -> Reply {
    how.map_or_else(Reply::Failed, Reply::Gave)
}

/// Takes back a call that the host has not taken yet.
fn is_not_said(out: &mut VecDeque<Output>, number: u64) {
    out.retain(|output| !matches!(output, Output::Call { number: of, .. } if *of == number));
}

/// What was asked under a number is not waited for any more. A host that has not taken
/// it yet never hears of it.
fn gives_up(out: &mut VecDeque<Output>, number: u64) {
    let is_it = |output: &Output| match output {
        Output::Call { number: of, .. }
        | Output::Awaits { number: of, .. }
        | Output::Use { number: of, .. }
        | Output::Next { number: of, .. } => *of == number,
        _ => false,
    };
    match out.iter().position(is_it) {
        Some(at) => {
            out.remove(at);
        }
        None => out.push_back(Output::GiveUp { number }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::{Ahead, Pack, Place};

    struct Nothing;

    impl Facts for Nothing {
        fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
            Ok(Value::None)
        }
    }

    impl Files for Nothing {
        fn used(&mut self, _: &str, _: &str) -> Result<cotl_core::Used, cotl_core::UseError> {
            Err(cotl_core::UseError::new("no file"))
        }
    }

    /// A run whose calls end at once has one turn to come, however many they are.
    #[test]
    fn a_loop_of_calls_holds_no_more_the_longer_it_goes_on() {
        let place = r#"{"place": "t", "level": 2, "packs": ["t"], "units": 100000, "calls": 1000}"#;
        let pack = r#"{"pack": "t", "version": 0,
            "actions": [{"name": "note", "params": {"type": "object"}}],
            "events": [{"name": "came", "fields": {"type": "object"}}]}"#;
        let place = Place::from_json(place).expect("the place");
        let pack = Pack::from_json(pack).expect("the pack");
        let now = Now {
            passed: Duration(0),
            wall: cotl_core::Time::FIRST,
        };
        let file = Source {
            name: "/a.cotl",
            text: "on came { for i in range(200) { note } }",
        };
        let host = Host::new(place, vec![pack]).expect("the host");
        let (files, states) = (&mut Nothing, &mut |_: &str| Ok(None));
        let setup = Setup::new(host, Ahead(0), files, states);
        let mut rules = Rules::new(&[file], setup, now).expect("the rules");
        let came = Occurrence::new("came", Record::default());
        rules.event(came, now).expect("an event");
        let (mut calls, mut most) = (0, 0);
        while let Some(output) = rules.next_output(&mut Nothing) {
            if let Output::Call { number, .. } = output {
                calls += 1;
                rules.call_ended(number, Ok(Value::None), now);
                most = most.max(rules.todo.len());
            }
        }
        assert_eq!(calls, 200);
        assert!(most <= 4, "{most} things to be worked through");
    }
}

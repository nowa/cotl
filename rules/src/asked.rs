//! The events that wait for an answer of the rules (RFC 0019, "Events and rules").

use cotl_core::{Event, Record, Value};

/// How many of the rules that may answer an event gave no judgement of it, when its answer
/// was said. Nobody of them had something against it or for it: they did not get to say so.
/// Each rule is counted once at the most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Missed {
    /// The rules that began no run for the event because of their `mode`, or whose run was
    /// ended by `mode restart` for a later event. So are those in whose `queue` it still
    /// waited, or for whose turn with `restart`.
    pub busy: u32,
    /// The rules whose `when` failed, or whose run ended as failed.
    pub failed: u32,
    /// The rules whose run had begun and had not ended: at the time by which the event is
    /// answered, or when the host ended it.
    pub late: u32,
}

/// Why a rule gave no judgement, one of the numbers of [`Missed`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum Why {
    Busy,
    Failed,
    Late,
}

/// An event that takes an answer, until the answer is said.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) number: u64,
    /// What the host calls it.
    id: Value,
    event: Event,
    /// The time that has passed when the answer is said whatever came.
    pub(crate) until: Option<i64>,
    /// Whether each rule that the event is for has been looked at.
    pub(crate) looked: bool,
    /// The rules whose runs go on or wait their turn, by their places in the order of
    /// the files and of the lines.
    pub(crate) open: Vec<usize>,
    /// What the runs that have ended answered, each with the place of its rule.
    pub(crate) gave: Vec<(usize, Record)>,
    /// How many of the rules that may answer gave no judgement.
    missed: Missed,
}

impl Asked {
    /// The event, whose answer is due by what its pack says, counted from now.
    pub(crate) fn new(number: u64, id: Value, event: Event, now: i64) -> Self {
        // A time that no number of microseconds holds is no limit.
        let within = event.within().map(|seconds| (seconds * 1e6).round());
        let within = within.filter(|micros| (0.0..9e18).contains(micros));
        Self {
            number,
            id,
            event,
            until: within.and_then(|within| now.checked_add(within as i64)),
            looked: false,
            open: Vec::new(),
            gave: Vec::new(),
            missed: Missed::default(),
        }
    }

    /// The name of the event.
    pub(crate) fn name(&self) -> &str {
        self.event.name()
    }

    /// Whether the host calls the event so.
    pub(crate) fn is_called(&self, id: &Value) -> bool {
        self.id.equals(id)
    }

    /// Notes that a rule gives no judgement of the event. Each says so once: where it is
    /// looked at and is not set off, where its run or its turn is over, or where it is open
    /// when the answer is said.
    pub(crate) fn misses(&mut self, why: Why) {
        *match why {
            Why::Busy => &mut self.missed.busy,
            Why::Failed => &mut self.missed.failed,
            Why::Late => &mut self.missed.late,
        } += 1;
    }

    /// Whether the answer is known: at its time whatever came, once an answer decides,
    /// and once every rule was looked at and none is open.
    pub(crate) fn is_known(&self, now: i64) -> bool {
        self.until.is_some_and(|until| until <= now)
            || self.is_decided()
            || (self.looked && self.open.is_empty())
    }

    /// The rules of which the answer has nothing once it is known: those that are open at its
    /// time. Where an answer decides, what they would give does not change it.
    pub(crate) fn is_without(&self) -> Vec<usize> {
        if self.is_decided() {
            Vec::new()
        } else {
            self.open.clone()
        }
    }

    /// Whether what the rules gave so far is the event's answer whatever the others
    /// give: an answer that decides by its name; or, where the first rule that answers
    /// has the event, an answer with every rule before it ended.
    fn is_decided(&self) -> bool {
        if self
            .gave
            .iter()
            .any(|(_, answer)| self.event.decides(answer))
        {
            return true;
        }
        let first = self.gave.iter().map(|(place, _)| *place).min();
        self.event.takes_the_first()
            && first.is_some_and(|first| self.open.iter().all(|open| *open > first))
    }

    /// What the host calls the event, its answer, which is what its pack makes of what the
    /// rules gave, and how many rules gave no judgement.
    pub(crate) fn answer(mut self) -> (Value, Option<Record>, Missed) {
        let places = self.gave.iter().map(|(place, answer)| (*place, answer));
        let place = self.event.joined(places);
        let at = self.gave.iter().position(|(of, _)| Some(*of) == place);
        let answer = at.map(|at| self.gave.swap_remove(at).1);
        (self.id, answer, self.missed)
    }
}

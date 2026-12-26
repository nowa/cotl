//! The events that wait for an answer of the rules (RFC 0019, "Events and rules").

use cotl_core::{Event, Record, Value};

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
        }
    }

    /// Whether the answer is known: at its time whatever came, once an answer decides,
    /// and once every rule was looked at and none is open.
    pub(crate) fn is_known(&self, now: i64) -> bool {
        self.until.is_some_and(|until| until <= now)
            || self.is_decided()
            || (self.looked && self.open.is_empty())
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

    /// What the host calls the event, and its answer: what its pack makes of what the
    /// rules gave.
    pub(crate) fn answer(mut self) -> (Value, Option<Record>) {
        let places = self.gave.iter().map(|(place, answer)| (*place, answer));
        let place = self.event.joined(places);
        let at = self.gave.iter().position(|(of, _)| Some(*of) == place);
        (self.id, at.map(|at| self.gave.swap_remove(at).1))
    }
}

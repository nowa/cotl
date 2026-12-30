//! What the events list that wait for a run of their rule to end, joined to one event for
//! each name (RFC 0017, "Packs": `gathers`).

use std::rc::Rc;

use cotl_core::tools::Gathered;
use cotl_core::{Host, Record, RuleHead, Text, Value};

use crate::rules::Pending;

/// How many runs in a row are set off by the same before the host says so.
const CIRCLES: u32 = 5;

/// What a rule has of which an event gathers.
#[derive(Debug)]
pub(crate) struct Joining {
    /// The events of the rule that gather, each with the field in which it does.
    of: Vec<(String, Text)>,
    /// How many elements wait for one name at the most.
    most: u64,
    /// The events that wait, one for each name.
    waits: Vec<Joined>,
    /// The runs that go on, each with its place in a row, and those that have ended since the
    /// last began.
    runs: Vec<(u64, Rc<InARow>)>,
    /// Whether it was said that the rule seems to set itself off. Then no rows are noted.
    circles: bool,
}

/// A run, as one of a row: each was set off by the same, by an event that came while the one
/// before went on.
#[derive(Debug)]
pub(crate) struct InARow {
    /// What the event of the run listed.
    listed: Gathered,
    /// How many runs of the row stand before it.
    before: u32,
}

/// An event that waits, with what those of its name list that are joined to it.
#[derive(Debug)]
struct Joined {
    event: Pending,
    listed: Gathered,
    /// The run that went on when the event came, as [`Joining::during`] has it.
    during: Option<Rc<InARow>>,
    /// Whether it was said that not all of them has room.
    said: bool,
}

impl Joining {
    /// That of a rule, where one of its events gathers.
    pub(crate) fn of(host: &Host, head: &RuleHead) -> Option<Box<Self>> {
        let mut of: Vec<(String, Text)> = Vec::new();
        for watched in &head.events {
            let event = host.event_named(&watched.event);
            if let Some(field) = event.and_then(|event| event.gathers())
                && !of.iter().any(|(name, _)| *name == watched.event)
            {
                of.push((watched.event.clone(), field.into()));
            }
        }
        (!of.is_empty()).then(|| {
            Box::new(Self {
                of,
                most: host.place().limits().list,
                waits: Vec::new(),
                runs: Vec::new(),
                circles: false,
            })
        })
    }

    /// The most elements that wait for one name.
    pub(crate) const fn most(&self) -> u64 {
        self.most
    }

    /// How many events wait.
    pub(crate) fn waiting(&self) -> usize {
        self.waits.len()
    }

    /// Whether an event of this name waits.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.event(name).is_some()
    }

    /// The event of this name that waits.
    pub(crate) fn event(&self, name: &str) -> Option<&Pending> {
        let mut waits = self.waits.iter().map(|waits| &waits.event);
        waits.find(|event| event.name == name)
    }

    /// What an event lists, where it gathers.
    pub(crate) fn listed_by(&self, name: &str, fields: &Record) -> Option<Gathered> {
        let (_, field) = self.of.iter().find(|(of, _)| of == name)?;
        let mut listed = Gathered::default();
        if let Some(of) = fields.get(field) {
            listed.add(of, self.most);
        }
        Some(listed)
    }

    /// Joins an event to the one of its name that waits, and lets it wait where there is
    /// none, with the run that went on when it came. Whether it is the first.
    pub(crate) fn joins(
        &mut self,
        event: Pending,
        listed: Gathered,
        during: Option<Rc<InARow>>,
    ) -> bool {
        let same = |waits: &&mut Joined| waits.event.name == event.name;
        if let Some(waits) = self.waits.iter_mut().find(same) {
            waits.event = event;
            waits.listed.join(listed, self.most);
            waits.during = during;
            return false;
        }
        self.waits.push(Joined {
            event,
            listed,
            during,
            said: false,
        });
        true
    }

    /// The event of this name that waits, with what is joined to it in its field, that for
    /// itself, and the run that went on when the last of them came.
    pub(crate) fn takes(&mut self, name: &str) -> Option<(Pending, Gathered, Option<Rc<InARow>>)> {
        let is_it = |waits: &Joined| waits.event.name == name;
        let at = self.waits.iter().position(is_it)?;
        let mut waits = self.waits.remove(at);
        if let Some((_, field)) = self.of.iter().find(|(of, _)| of == name) {
            waits.event.fields.set(field.clone(), waits.listed.list());
        }
        Some((waits.event, waits.listed, waits.during))
    }

    /// No event waits any more.
    pub(crate) fn lets_go(&mut self) {
        self.waits.clear();
    }

    /// How many events wait for which not all had room, and of which this was not said.
    pub(crate) fn says_full(&mut self) -> usize {
        let mut full = 0;
        for waits in &mut self.waits {
            if waits.listed.is_full() && !std::mem::replace(&mut waits.said, true) {
                full += 1;
            }
        }
        full
    }

    /// The run that goes on as an event comes, given the runs of the rule from the first that
    /// began. Of several it is that one: whichever run it is that made the event, the row is
    /// at least so long.
    pub(crate) fn during(&self, going: &[u64]) -> Option<Rc<InARow>> {
        let first = going.first()?;
        let run = self.runs.iter().find(|(run, _)| run == first);
        run.map(|(_, row)| row.clone())
    }

    /// The place in a row of a run that an event sets off, where it gathers: with what it
    /// lists, and the run that went on when it came.
    pub(crate) fn in_a_row(
        &self,
        listed: Option<Gathered>,
        during: Option<&InARow>,
    ) -> Option<Rc<InARow>> {
        let listed = listed.filter(|_| !self.circles)?;
        let last = during.filter(|last| listed.are_those_of(&last.listed));
        let before = last.map_or(0, |last| last.before + 1);
        Some(Rc::new(InARow { listed, before }))
    }

    /// What set off so many runs in a row that the rule seems to set itself off, where that
    /// was not said yet.
    pub(crate) fn circles(&mut self, row: &InARow) -> Option<Value> {
        if row.before < CIRCLES || std::mem::replace(&mut self.circles, true) {
            return None;
        }
        self.runs.clear();
        Some(row.listed.list())
    }

    /// A run has begun. The others that go on are given, from the first that began: those that
    /// have ended are let go here, so that a rule of which no event gathers has nothing to do
    /// for this at the end of a run.
    pub(crate) fn begun(&mut self, run: u64, row: Rc<InARow>, going: &[u64]) {
        self.runs.retain(|(of, _)| going.binary_search(of).is_ok());
        if !self.circles {
            self.runs.push((run, row));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CIRCLES, Joining};
    use cotl_core::Value;
    use cotl_core::tools::Gathered;

    fn joining() -> Joining {
        Joining {
            of: Vec::new(),
            most: 10,
            waits: Vec::new(),
            runs: Vec::new(),
            circles: false,
        }
    }

    fn listed() -> Gathered {
        let mut listed = Gathered::default();
        listed.add(&Value::list(vec![Value::Int(1)]), 10);
        listed
    }

    #[test]
    fn a_run_that_has_ended_is_noted_no_longer() {
        let mut of = joining();
        for run in 1..=100 {
            let row = of.in_a_row(Some(listed()), None).expect("a place");
            // The one before goes on still, and those before it have ended.
            of.begun(run, row, &[run - 1, run]);
            assert!(of.runs.len() <= 2, "{:?}", of.runs);
        }
    }

    #[test]
    fn nothing_is_noted_once_it_was_said() {
        let mut of = joining();
        for run in 0..=u64::from(CIRCLES) {
            let during = of.during(&[run.wrapping_sub(1)]);
            let row = of
                .in_a_row(Some(listed()), during.as_deref())
                .expect("a place");
            assert_eq!(of.circles(&row).is_some(), run == u64::from(CIRCLES));
            of.begun(run, row, &[run]);
        }
        assert!(of.runs.is_empty());
        assert!(of.in_a_row(Some(listed()), None).is_none());
    }
}

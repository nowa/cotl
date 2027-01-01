//! What a run may still count, where uses of it go on in other threads (RFC 0017, "The
//! language: steps", the limits of a run with uses apart).
//!
//! The run and its uses draw on one purse: the units and the calls that the place gives the
//! run. Units are drawn a part at a time, so that a count costs what it costs without a purse,
//! and what is left of a part goes back whenever the one that drew it asks its host for
//! something, and when it ends. A call is drawn before it is made, so there are never more of
//! them than the place lets.
//!
//! Who finds the purse empty waits while another one still holds a part, of which something may
//! come back. Where nobody does, all of it is spent, and the run has reached its limit: as it
//! would have with its uses in turns, since what each of them counts is the same. From then on
//! there is the tenth that the deferred steps have, of the run and of its uses together.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::failure::StopWord;

/// The most units of a part. That many are worth about a millisecond of computing, so the lock
/// is taken seldom, and who waits for a part to come back does not wait long.
const PART: u64 = 1 << 17;

/// A part is no more than what is left divided by this, so that the last units are not all with
/// one use while the others wait for it.
const SHARES: u64 = 16;

/// How long one waits before it looks at the word of its host once more.
const LOOK: Duration = Duration::from_millis(10);

/// What is left of the units and the calls that the steps have together, or the deferred steps
/// of a run that has reached a limit. What has no limit has [`u64::MAX`] of it, which no run
/// comes to the end of.
#[derive(Debug, Default)]
struct Pot {
    /// The units that nobody has drawn.
    units: u64,
    /// The units of the parts that were drawn, and are neither counted nor given back.
    out: u64,
    /// The units that were counted.
    counted: u64,
    calls: u64,
    called: u64,
}

impl Pot {
    fn new((units, calls): (u64, u64)) -> Self {
        Self {
            units,
            calls,
            ..Self::default()
        }
    }

    /// Takes so many units for one that draws them.
    fn lends(&mut self, units: u64) {
        self.units -= units;
        self.out += units;
    }

    /// A part comes back, of which so many units were not counted.
    fn takes_back(&mut self, part: u64, left: u64) {
        self.out -= part;
        self.counted = self.counted.saturating_add(part - left);
        self.units += left;
    }
}

/// Which of its limits a run has reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reached {
    Units,
    Calls,
}

#[derive(Debug)]
struct State {
    /// What the steps have, and what the deferred steps have once the run is over.
    pots: [Pot; 2],
    /// The limit that the run has reached: the first one, which every use that is over says.
    over: Option<Reached>,
}

#[derive(Debug)]
struct Inner {
    /// The most units and calls that the place gives the run.
    most: (u64, u64),
    state: Mutex<State>,
    /// Something came back, or the run is over.
    came: Condvar,
}

/// The units and the calls that a run and its uses in other threads have together.
#[derive(Clone, Debug)]
pub(crate) struct Purse(Arc<Inner>);

/// The same purse, and not one with as much in it.
impl PartialEq for Purse {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What was counted through a purse, and what it has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Left {
    /// The units that were counted.
    pub(crate) counted: u64,
    pub(crate) called: u64,
    /// The calls that are left.
    pub(crate) calls: u64,
}

/// Why nothing was drawn.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Spent {
    /// All is spent.
    All,
    /// Another use, or the run, has reached a limit before.
    Before,
    /// The host has ended the run.
    Stopped,
}

/// The tenth of a limit, and a whole one where the tenth is a part of one: a place that lets a
/// run make any call lets its deferred steps make one.
pub(crate) fn tenth(most: Option<u64>) -> Option<u64> {
    most.map(|most| most.div_ceil(10))
}

impl Purse {
    /// The purse of a run whose place gives it the most of both, where it may still count so
    /// many.
    pub(crate) fn new(most: (Option<u64>, Option<u64>), left: (u64, u64)) -> Self {
        let whole = |most: Option<u64>| most.unwrap_or(u64::MAX);
        let deferred = (whole(tenth(most.0)), whole(tenth(most.1)));
        Self(Arc::new(Inner {
            most: (whole(most.0), whole(most.1)),
            state: Mutex::new(State {
                pots: [Pot::new(left), Pot::new(deferred)],
                over: None,
            }),
            came: Condvar::new(),
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The most units that the steps have together, or the deferred steps.
    pub(crate) fn most_units(&self, deferred: bool) -> u64 {
        match deferred {
            false => self.0.most.0,
            true => tenth(Some(self.0.most.0)).unwrap_or(u64::MAX),
        }
    }

    /// Draws `need` units at least, for one that has counted all of the part that it drew
    /// before.
    pub(crate) fn draw(
        &self,
        deferred: bool,
        part: u64,
        need: u64,
        stop: Option<&StopWord>,
    ) -> Result<u64, Spent> {
        let mut state = self.state();
        state.pots[usize::from(deferred)].takes_back(part, 0);
        loop {
            if state.over.is_some() && !deferred {
                return Err(Spent::Before);
            }
            let pot = &mut state.pots[usize::from(deferred)];
            if pot.units >= need {
                let part = PART.min(pot.units / SHARES).max(need);
                pot.lends(part);
                return Ok(part);
            }
            if pot.out == 0 {
                // What is left is less than the next step takes: it is past the limit.
                let rest = std::mem::take(&mut pot.units);
                pot.counted = pot.counted.saturating_add(rest);
                if !deferred {
                    state.over = Some(Reached::Units);
                }
                drop(state);
                self.0.came.notify_all();
                return Err(Spent::All);
            }
            if stop.is_some_and(StopWord::is_set) {
                return Err(Spent::Stopped);
            }
            let waited = self.0.came.wait_timeout(state, LOOK);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Whether so many units are left that nobody has drawn.
    pub(crate) fn has(&self, deferred: bool, units: u64) -> bool {
        self.state().pots[usize::from(deferred)].units >= units
    }

    /// A part comes back, of which so many units were not counted.
    pub(crate) fn give_back(&self, deferred: bool, part: u64, left: u64) {
        self.state().pots[usize::from(deferred)].takes_back(part, left);
        self.0.came.notify_all();
    }

    /// Draws a call. `false` where none is left: the run has reached its limit then. What a
    /// deferred step makes is of the tenth once the run is over.
    pub(crate) fn call(&self, deferred: bool, put_off: bool) -> bool {
        let mut state = self.state();
        let deferred = deferred || (put_off && state.over.is_some());
        if state.over.is_some() && !deferred {
            return false;
        }
        let pot = &mut state.pots[usize::from(deferred)];
        if pot.calls == 0 {
            if !deferred {
                state.over = Some(Reached::Calls);
            }
            drop(state);
            self.0.came.notify_all();
            return false;
        }
        pot.calls -= 1;
        pot.called += 1;
        true
    }

    /// Whether the run has reached a limit.
    pub(crate) fn is_over(&self) -> bool {
        self.reached().is_some()
    }

    /// The limit that the run has reached.
    pub(crate) fn reached(&self) -> Option<Reached> {
        self.state().over
    }

    /// The most calls that the place gives the run.
    pub(crate) fn most_calls(&self) -> u64 {
        self.0.most.1
    }

    /// What was counted, for the run once all its uses have ended: by its steps, and by its
    /// deferred steps where it has reached a limit.
    pub(crate) fn settled(&self) -> (Left, Option<Left>) {
        let state = self.state();
        let of = |pot: &Pot| Left {
            counted: pot.counted,
            called: pot.called,
            calls: pot.calls,
        };
        let [steps, deferred] = &state.pots;
        debug_assert_eq!((steps.out, deferred.out), (0, 0), "a part is still out");
        (of(steps), state.over.map(|_| of(deferred)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use super::{Left, Purse, Spent};
    use crate::failure::{StopWord, Work};
    use crate::pack::Limits;

    /// A use that finds nothing waits while another one has a part: what that one gives back is
    /// there for it, and nobody has reached a limit.
    #[test]
    fn who_finds_nothing_waits_for_what_others_give_back() {
        let purse = Purse::new((Some(100), None), (100, u64::MAX));
        assert_eq!(purse.draw(false, 0, 60, None), Ok(60));
        assert_eq!(purse.draw(false, 0, 40, None), Ok(40));
        let another = purse.clone();
        let waits = std::thread::spawn(move || another.draw(false, 0, 10, None));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waits.is_finished(), "40 and 60 are with others");
        purse.give_back(false, 60, 30);
        assert_eq!(waits.join().expect("the thread"), Ok(10));
        assert!(!purse.is_over());

        // One that waits looks at the word of its host.
        static WORD: AtomicBool = AtomicBool::new(true);
        let word = StopWord::from(&WORD);
        assert_eq!(purse.draw(false, 10, 21, Some(&word)), Err(Spent::Stopped));
        assert!(!purse.is_over());

        // Once nobody has a part, what is left is too little for good.
        purse.give_back(false, 40, 0);
        assert_eq!(purse.draw(false, 0, 21, None), Err(Spent::All));
        assert!(purse.is_over());
        let (steps, deferred) = purse.settled();
        let counted = |left: Left| (left.counted, left.called);
        assert_eq!(counted(steps), (100, 0));
        assert_eq!(deferred.map(counted), Some((0, 0)));
    }

    /// Once one of them has reached a limit, a deferred step of another one makes its calls out
    /// of the tenth, though it has a part of the units from before.
    #[test]
    fn a_call_of_a_deferred_step_is_of_the_tenth() {
        let purse = Purse::new((None, Some(1)), (u64::MAX, 1));
        assert!(purse.call(false, false));
        assert!(!purse.call(false, false), "there was one");
        assert!(!purse.call(false, false));
        assert!(purse.call(false, true));
        assert!(!purse.call(false, true), "the tenth of one is one");
        let (steps, deferred) = purse.settled();
        assert_eq!(steps.called, 1);
        assert_eq!(deferred.map(|left| left.called), Some(1));
    }

    /// A use that makes a call after another one has spent the units says so, and not that the
    /// calls are spent: what it had of the units it gave back before.
    #[test]
    fn a_call_says_the_units_where_these_are_spent() {
        let purse = Purse::new((Some(100), Some(8)), (100, 8));
        let limits = Limits::default();
        let mut work = Work::new(None, limits);
        work.draws_on(purse.clone(), false);
        let mut other = Work::new(None, limits);
        other.draws_on(purse.clone(), false);
        assert!(other.count(101).is_err());
        assert!(!work.draws_a_call());
        let says = work.has_no_call(8).message;
        assert_eq!(&*says, "the work passed the limit of 100 units");
        // The calls are what a deferred step is short of.
        work.puts_off(true);
        let says = work.has_no_call(8).message;
        assert_eq!(&*says, "the run passed the limit of 8 calls");
    }

    /// Work that is let go in the middle, as where its thread breaks down, holds nobody up.
    #[test]
    fn work_that_is_let_go_has_spent_its_part() {
        let purse = Purse::new((Some(100), None), (100, u64::MAX));
        let mut work = Work::new(None, Limits::default());
        work.draws_on(purse.clone(), false);
        assert!(work.count(1).is_ok());
        let drawn = 100 - purse.state().pots[0].units;
        assert!(drawn > 0);
        drop(work);
        assert_eq!(purse.settled().0.counted, drawn);
    }
}

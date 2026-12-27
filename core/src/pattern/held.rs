//! What the patterns of a file keep from one use to the next, within one bound.
//!
//! When a file is loaded, a pattern is read and nothing more is kept of it than its text.
//! Its instructions are made at its first use, and its automaton once some text was looked
//! at. Either can be made again at any time. So where the patterns of a file, with those of
//! the files that it uses, would hold more together than they may, all but the one in use
//! let go of what they have, and they begin anew.
//!
//! What is in use is taken out and put back, and is not borrowed: nothing here can be
//! asked for a second time while it is in somebody's hands.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use super::Code;
use super::automaton::Automaton;
use crate::CHECKS;

/// How much of the texts that a pattern is asked about the matcher looks at before the
/// automaton is made. Until then making it would cost more than it saves. A build that
/// checks itself makes it at once, so that every test holds the two against each other.
const MADE_BEHIND: usize = if CHECKS { 0 } else { 512 };

/// The same after the automaton gave a text up: making one again and again for nothing is
/// to cost little beside what the matcher takes.
const MADE_AGAIN_BEHIND: usize = if CHECKS { 0 } else { 1 << 18 };

/// The most bytes that the instructions and the automata of the patterns of a file, and of
/// the files that it uses, hold together. One automaton alone holds up to some 400 KB, and
/// a file has room for tens of thousands of patterns.
const MOST_HELD: usize = 16 << 20;

/// What some patterns hold together, in bytes, and the most that they may.
#[derive(Clone)]
pub(crate) struct Together(Rc<All>);

struct All {
    bytes: Cell<usize>,
    most: usize,
    /// Those that hold something, and some that are gone.
    holding: RefCell<Vec<Weak<Held>>>,
}

impl Default for Together {
    fn default() -> Self {
        Self::up_to(MOST_HELD)
    }
}

impl Together {
    pub(super) fn up_to(most: usize) -> Self {
        Self(Rc::new(All {
            bytes: Cell::new(0),
            most,
            holding: RefCell::default(),
        }))
    }

    /// One holds so many bytes now. Where that is too much with what the others hold, they
    /// let go of it. `false` where it is too much alone: then it is to hold nothing.
    fn holds(&self, one: &Rc<Held>, bytes: usize) -> bool {
        let all = &*self.0;
        let held = one.bytes.get();
        let (mut others, mut listed) = (all.bytes.get() - held, held > 0);
        if others + bytes > all.most {
            for other in all.holding.take() {
                if let Some(other) = other.upgrade()
                    && !Rc::ptr_eq(&other, one)
                {
                    other.let_go();
                }
            }
            (others, listed) = (0, false);
        }
        let fits = bytes <= all.most;
        let bytes = if fits { bytes } else { 0 };
        one.bytes.set(bytes);
        all.bytes.set(others + bytes);
        if bytes > 0 && !listed {
            let mut holding = all.holding.borrow_mut();
            if holding.len() == holding.capacity() {
                // Those that are gone make room, so that the list is at most in proportion
                // to the most patterns that there were at once.
                holding.retain(|held| held.strong_count() > 0);
                let live = holding.len();
                holding.reserve(live + 1);
            }
            holding.push(Rc::downgrade(one));
        }
        fits
    }

    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        self.0.bytes.get()
    }

    #[cfg(test)]
    pub(super) fn listed(&self) -> usize {
        self.0.holding.borrow().len()
    }

    #[cfg(test)]
    pub(super) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What one pattern holds.
pub(super) struct Held {
    code: RefCell<Option<Rc<Code>>>,
    /// The automaton goes on with what it learned from one text to the next.
    automaton: Cell<Option<Box<Automaton>>>,
    /// How much more the matcher looks at before the automaton is made. `None` where there
    /// is one, and for a pattern that can have none.
    until: Cell<Option<usize>>,
    /// The bytes of the two, as they are counted in `together`.
    bytes: Cell<usize>,
    together: Together,
}

impl Held {
    /// Nothing is made yet.
    pub(super) fn within(together: Together) -> Rc<Self> {
        Rc::new(Self {
            code: RefCell::default(),
            automaton: Cell::default(),
            until: Cell::new(Some(MADE_BEHIND)),
            bytes: Cell::new(0),
            together,
        })
    }

    /// The same for another pattern of these: what was learned stays with the pattern that
    /// learned it.
    pub(super) fn beside(&self) -> Rc<Self> {
        Self::within(self.together.clone())
    }

    #[inline]
    pub(super) fn code(&self) -> Option<Rc<Code>> {
        self.code.borrow().clone()
    }

    /// Keeps the instructions, which were made just now.
    pub(super) fn keep_code(self: &Rc<Self>, code: &Rc<Code>) {
        if self.together.holds(self, code.bytes()) {
            *self.code.borrow_mut() = Some(code.clone());
        }
    }

    /// Takes the automaton out, for one use.
    #[inline]
    pub(super) fn take(&self) -> Option<Box<Automaton>> {
        self.automaton.take()
    }

    /// Whether the automaton is to be made before a text of so many bytes is looked at.
    #[inline]
    pub(super) fn is_due(&self, bytes: usize) -> bool {
        let Some(until) = self.until.get() else {
            return false;
        };
        // A use costs something for an empty text too.
        let until = until.checked_sub(bytes + 16);
        self.until.set(until);
        until.is_none()
    }

    /// Puts the automaton back, which may have grown.
    #[inline]
    pub(super) fn put(self: &Rc<Self>, mut automaton: Box<Automaton>) {
        if automaton.has_grown() && !self.has_room_for(&mut automaton) {
            return;
        }
        self.automaton.set(Some(automaton));
    }

    #[cold]
    #[inline(never)]
    fn has_room_for(self: &Rc<Self>, automaton: &mut Automaton) -> bool {
        let fits = self.together.holds(self, automaton.settled());
        if !fits {
            *self.code.borrow_mut() = None;
            self.until.set(Some(MADE_AGAIN_BEHIND));
        }
        fits
    }

    /// The automaton gave a text up, and is let go. The matcher looks at a while of texts
    /// before there is another.
    #[cold]
    pub(super) fn gave_up(self: &Rc<Self>) {
        let code = self.code.borrow().as_ref().map_or(0, |code| code.bytes());
        self.together.holds(self, code);
        self.until.set(Some(MADE_AGAIN_BEHIND));
    }

    /// Lets go of everything, for another that needs the room.
    fn let_go(&self) {
        *self.code.borrow_mut() = None;
        if self.automaton.take().is_some() {
            self.until.set(Some(MADE_BEHIND));
        }
        self.bytes.set(0);
    }
}

#[cfg(test)]
impl Held {
    /// Whether it has instructions, and whether it has an automaton.
    pub(super) fn has(&self) -> (bool, bool) {
        let automaton = self.automaton.take();
        let has = (self.code.borrow().is_some(), automaton.is_some());
        self.automaton.set(automaton);
        has
    }

    /// What it holds, by its own count.
    pub(super) fn weighs(&self) -> usize {
        let automaton = self.automaton.take();
        let code = self.code.borrow().as_ref().map_or(0, |code| code.bytes());
        let bytes = automaton
            .as_ref()
            .map_or(code, |automaton| automaton.bytes());
        self.automaton.set(automaton);
        bytes
    }

    pub(super) fn bytes(&self) -> usize {
        self.bytes.get()
    }

    pub(super) fn together(&self) -> &Together {
        &self.together
    }

    /// Has the automaton made at the next use.
    pub(super) fn due_now(&self) {
        self.until.set(Some(0));
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let all = &self.together.0.bytes;
        all.set(all.get() - self.bytes.get());
    }
}

impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Held")
    }
}

//! The values of a list each once: those that `unique` and `group` have seen, and those that
//! several events list while a run of their rule goes on (RFC 0017, "Packs": `gathers`).

use std::borrow::Borrow;

use crate::failure::{Fallible, Work};
use crate::tables::Hashed;
use crate::{Limits, Value, ops};

/// The values that were seen, each once, found by its hash.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seen {
    /// For each hash, the place of the first value that has it.
    first: Hashed<usize>,
    /// For each value, the place of the next one that has its hash.
    next: Vec<Option<usize>>,
}

impl Seen {
    /// The place of a value among those that were seen, and whether it is new there.
    /// Hashing it counts all of it. Comparing it with one of the same hash is not
    /// counted again: that is at most as much work, and two values of one hash that
    /// are not equal are met about never.
    pub(crate) fn place(
        &mut self,
        key: &Value,
        all: &[&Value],
        work: &mut Work,
    ) -> Fallible<(usize, bool)> {
        let hash = key.hash_deep(work)?;
        self.place_of(hash, key, all)
    }

    /// The same for a value whose hash is known.
    fn place_of<V: Borrow<Value>>(
        &mut self,
        hash: u64,
        key: &Value,
        all: &[V],
    ) -> Fallible<(usize, bool)> {
        let new = all.len();
        let mut at = *self.first.entry(hash).or_insert(new);
        if at != new {
            let mut free = Work::new(None, Limits::default());
            loop {
                if ops::equal(key, all[at].borrow(), &mut free)? {
                    return Ok((at, false));
                }
                match self.next[at] {
                    Some(next) => at = next,
                    None => break,
                }
            }
            self.next[at] = Some(new);
        }
        self.next.push(None);
        Ok((new, true))
    }

    /// The place of a value among those that were seen.
    pub(crate) fn find(&self, key: &Value, all: &[Value]) -> Option<usize> {
        let mut at = hash_of(key).and_then(|hash| self.first.get(&hash)).copied();
        while let Some(place) = at {
            if all[place].equals(key) {
                return at;
            }
            at = self.next[place];
        }
        None
    }
}

impl Seen {
    /// Adds a value to those that were seen, where it is not among them, and says its place
    /// where it is.
    pub(crate) fn add(&mut self, key: Value, all: &mut Vec<Value>) -> Option<usize> {
        match self.place_of(hash_of(&key)?, &key, all) {
            Ok((_, true)) => {
                all.push(key);
                None
            }
            Ok((at, false)) => Some(at),
            Err(_) => None,
        }
    }
}

/// The hash of a value, which counts for no use of the language. There is always one, since
/// the work has no bound.
fn hash_of(value: &Value) -> Option<u64> {
    value
        .hash_deep(&mut Work::new(None, Limits::default()))
        .ok()
}

/// The elements of lists, each once and in the order in which they came.
#[derive(Clone, Debug, Default)]
pub struct Gathered {
    elements: Vec<Value>,
    seen: Seen,
    /// Whether an element had no room.
    full: bool,
}

impl Gathered {
    /// Adds the elements of a list that are not there yet, up to so many in all. A value
    /// that is no list has none.
    pub fn add(&mut self, of: &Value, most: u64) {
        if let Value::List(list) = of {
            for element in list.iter() {
                self.takes(element, most);
            }
        }
    }

    /// Adds the elements of another, up to so many in all.
    pub fn join(&mut self, other: Self, most: u64) {
        for element in &other.elements {
            self.takes(element, most);
        }
        self.full |= other.full;
    }

    /// Whether an element had no room.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.full
    }

    /// Whether these are the elements of the other, in any order.
    #[must_use]
    pub fn are_those_of(&self, other: &Self) -> bool {
        let is_there = |element| other.seen.find(element, &other.elements).is_some();
        self.elements.len() == other.elements.len() && self.elements.iter().all(is_there)
    }

    /// Them as a list.
    #[must_use]
    pub fn list(&self) -> Value {
        Value::list(self.elements.clone())
    }

    /// Takes an element that is not there yet, where there is room for it.
    fn takes(&mut self, element: &Value, most: u64) {
        if self.elements.len() as u64 >= most {
            self.full |= self.seen.find(element, &self.elements).is_none();
            return;
        }
        self.seen.add(element.clone(), &mut self.elements);
    }
}

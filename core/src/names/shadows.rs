//! The names of steps that stand in the way of one outside of their block (RFC 0017, "The
//! language: steps"). `let` and `as` always give a new name, to the end of their block. Where
//! the name is there already, outside of the block, that one stays as it was, and a text that
//! means to change it does nothing, or goes round a `while` for ever.

use super::{Finder, Local};
use crate::finding::{Code, Found};
use crate::span::Span;
use crate::tables::HashMap;
use crate::tree::Word;

/// A name that an inner block gave while it was there outside.
#[derive(Clone, Copy, Debug)]
struct Shadow<'a> {
    name: &'a Word,
    /// Where the word `let` begins. None for an `as`.
    of_let: Option<u32>,
    /// Whether `set` may change the name outside.
    settable: bool,
}

/// What the condition of an open `while` reads of the names outside, each with its slot.
#[derive(Debug, Default)]
struct Loop<'a> {
    reads: HashMap<&'a str, Read<'a>>,
    /// The names that nothing has read, whose loop may still turn out to be told of.
    unread: Vec<Shadow<'a>>,
}

#[derive(Debug)]
struct Read<'a> {
    slot: u32,
    /// Whether the steps of the loop `set` it.
    set: bool,
    /// The first name of the loop that stands in its way.
    hidden_by: Option<Shadow<'a>>,
}

/// The names of the steps that stand in the way of one outside of their block.
#[derive(Debug, Default)]
pub(super) struct Shadows<'a> {
    /// Those that nothing has read so far, by their slots.
    unread: HashMap<u32, Shadow<'a>>,
    /// The `while`s that are open, the innermost last.
    loops: Vec<Loop<'a>>,
    /// The slots that there were as a condition began: it is being read.
    condition: Option<u32>,
    /// Whether the name that was given last was there before.
    pub(super) is_again: bool,
}

impl<'a> Shadows<'a> {
    /// Whether there is a name that nothing has read so far.
    pub(super) fn has_unread(&self) -> bool {
        !self.unread.is_empty()
    }

    /// A name of the steps is read.
    pub(super) fn read(&mut self, word: &'a str, slot: u32) {
        if !self.unread.is_empty() {
            self.unread.remove(&slot);
        }
        if let Some(outside) = self.condition
            && slot < outside
            && let Some(of) = self.loops.last_mut()
        {
            let (set, hidden_by) = (false, None);
            let read = Read {
                slot,
                set,
                hidden_by,
            };
            of.reads.entry(word).or_insert(read);
        }
    }

    /// A name of the steps is changed.
    pub(super) fn set(&mut self, word: &str, slot: u32) {
        self.unread.remove(&slot);
        for of in &mut self.loops {
            if let Some(read) = of.reads.get_mut(word)
                && read.slot == slot
            {
                read.set = true;
            }
        }
    }

    /// The condition of a `while` begins, with so many slots before it.
    pub(super) fn condition(&mut self, slots: u32) {
        self.loops.push(Loop::default());
        self.condition = Some(slots);
    }

    /// The condition has ended, and the steps of the `while` begin.
    pub(super) fn turns(&mut self) {
        self.condition = None;
    }
}

impl<'a> Finder<'a> {
    /// A `let` or an `as` has given a name, with this slot.
    pub(super) fn shadow_begins(&mut self, name: &'a Word, slot: u32, of_let: Option<u32>) {
        // Nearly every name is a new one, and a file without a `keep` asks nothing more.
        if !self.shadows.is_again && self.keeps.is_empty() {
            return;
        }
        let word = &*name.text;
        // Nobody is meant to read such a name.
        if word.starts_with('_') {
            return;
        }
        let begun = self.scopes.last().map_or(0, |(begun, _)| *begun);
        let given = self.locals.get(word).map_or(&[][..], |given| given);
        let given = &given[..given.len().saturating_sub(1)];
        let outside = given.partition_point(|(_, slot)| *slot < begun);
        if let [.., (_, before)] = given[outside..] {
            // The block gave it before: it is a name of the block, and its last use says more.
            self.shadows.unread.remove(&before);
        }
        let outside = given[..outside].last().copied();
        let settable = match outside {
            Some((how, _)) => matches!(how, Local::Let | Local::As),
            None => self.keeps.contains(word) && !self.in_function,
        };
        let shadow = Shadow {
            name,
            of_let,
            settable,
        };
        if settable {
            self.shadows.unread.insert(slot, shadow);
        }
        if let Some((_, slot)) = outside {
            for of in &mut self.shadows.loops {
                if let Some(read) = of.reads.get_mut(word)
                    && read.slot == slot
                    && read.hidden_by.is_none()
                {
                    read.hidden_by = Some(shadow);
                }
            }
        }
    }

    /// The block of a name has ended.
    pub(super) fn shadow_ends(&mut self, slot: u32) {
        if let Some(shadow) = self.shadows.unread.remove(&slot) {
            self.unread(shadow);
        }
    }

    /// Says that nothing reads a name, unless the condition of a `while` around it reads the one
    /// outside: what is wrong is said of the loop then, where the loop does not `set` it.
    fn unread(&mut self, shadow: Shadow<'a>) {
        let word = &*shadow.name.text;
        let of_loop = |of: &&mut Loop<'_>| of.reads.contains_key(word);
        if let Some(of) = self.shadows.loops.iter_mut().rev().find(of_loop) {
            return of.unread.push(shadow);
        }
        let given = if shadow.of_let.is_some() { "let" } else { "as" };
        let message = format!(
            "`{given} {word}` gives a new name that ends with its block, and nothing reads it: the `{word}` outside stays as it was"
        );
        self.shadowed(shadow, message);
    }

    /// The steps of a `while` have ended.
    pub(super) fn shadows_of_loop(&mut self) {
        let Some(of) = self.shadows.loops.pop() else {
            return;
        };
        let hidden = of.reads.iter().filter(|(_, read)| !read.set);
        let mut hidden: Vec<(&str, Shadow<'a>)> = hidden
            .filter_map(|(word, read)| Some((*word, read.hidden_by?)))
            .collect();
        hidden.sort_unstable_by_key(|(_, shadow)| shadow.name.span.start);
        for (word, shadow) in &hidden {
            // A loop around this one that reads the name too is told of no second time.
            for around in &mut self.shadows.loops {
                around.reads.remove(word);
            }
            let given = if shadow.of_let.is_some() { "let" } else { "as" };
            let message = format!(
                "the condition of this `while` reads the `{word}` outside, and `{given} {word}` gives a new name that ends with its block: the condition never sees it"
            );
            self.shadowed(*shadow, message);
        }
        for shadow in of.unread {
            if !hidden.iter().any(|(word, _)| **word == *shadow.name.text) {
                self.unread(shadow);
            }
        }
    }

    fn shadowed(&mut self, shadow: Shadow<'a>, message: String) {
        let word = &*shadow.name.text;
        let found = match (shadow.settable, shadow.of_let) {
            (true, Some(start)) => {
                let end = start + "let".len() as u32;
                let hint = format!("`set {word} = VALUE` changes the one outside");
                let found = Found::warning(Code::Shadowed, Span { start, end }, message);
                found.hint(hint).fix("set")
            }
            (true, None) => {
                let hint = format!(
                    "with another name after `as`, `set {word} = NAME` behind the step changes the one outside"
                );
                Found::warning(Code::Shadowed, shadow.name.span, message).hint(hint)
            }
            (false, _) => {
                let hint = format!(
                    "`let NAME = {word}` before the `while` gives a name that `set` changes, and that the condition can read"
                );
                Found::warning(Code::Shadowed, shadow.name.span, message).hint(hint)
            }
        };
        self.report(found);
    }
}

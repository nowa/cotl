//! Where the characters of a text stand among its bytes.
//!
//! A file counts the places of a text in characters, and a text lies in UTF-8, where a
//! character has from one byte to four. So a place is found by going through the text, and a
//! file that goes through a long text from place to place would take a time in proportion to
//! the square of its length, which its units would not tell. For a long text that is not
//! ASCII it is written down once how many characters begin before every so many bytes, and a
//! place is found from the nearest of those.

use std::cell::{Cell, RefCell};

/// How many bytes lie between two of the places that are written down: what goes from the
/// nearest of them goes through no more. The numbers take 0.4% of what the text takes.
const STEP: usize = 1024;

/// How many characters begin before each [`STEP`] bytes of a text: the first number is of
/// the first so many bytes, the second of twice as many.
///
/// What is put at the end of the text moves no character. So the numbers that are there stay,
/// and those of what came are added when a place is asked for.
type Numbers = Vec<u32>;

/// Which [`Numbers`] are those of a text, counted from 1, and 0 while it has none. Few texts
/// have some, and each text holds this: it takes 4 bytes, where a pointer takes 8.
#[derive(Debug, Default)]
pub(crate) struct Index(Cell<u32>);

/// The numbers of the texts of this thread, which no text leaves.
#[derive(Default)]
struct All {
    numbers: Vec<Numbers>,
    /// Those that no text has any more.
    free: Vec<u32>,
}

thread_local! {
    static ALL: RefCell<All> = RefCell::default();
}

/// Whether a character begins with this byte.
fn begins(byte: u8) -> bool {
    byte & 0b1100_0000 != 0b1000_0000
}

/// How many characters begin in these bytes.
fn beginnings(bytes: &[u8]) -> usize {
    // A sum in a byte is worked out for many bytes side by side.
    let of = |some: &[u8]| usize::from(some.iter().map(|&byte| u8::from(begins(byte))).sum::<u8>());
    bytes.chunks(usize::from(u8::MAX)).map(of).sum()
}

/// Whether the places of a text are written down: a short one is gone through at once, and
/// one that has more characters than the numbers count is longer than any host allows.
fn are_kept(text: &str) -> bool {
    text.len() >= STEP && u32::try_from(text.len()).is_ok()
}

impl Index {
    /// How many characters begin before a byte of the text, which is at the beginning of one
    /// or at the end.
    pub(crate) fn number_of(&self, text: &str, byte: usize) -> usize {
        let whole = byte / STEP;
        let before = match whole.checked_sub(1).filter(|_| are_kept(text)) {
            Some(last) => self.with(text, |numbers| numbers[last] as usize),
            None if are_kept(text) => 0,
            None => return beginnings(&text.as_bytes()[..byte]),
        };
        before + beginnings(&text.as_bytes()[whole * STEP..byte])
    }

    /// The byte at which the character with a number begins, counted from 0, or the end of the
    /// text where there are not so many.
    pub(crate) fn byte_of(&self, text: &str, number: usize) -> usize {
        // The last of the places before it, and how many characters begin before that.
        let (mut from, before) = match are_kept(text) {
            true => self.with(text, |numbers| {
                let whole = numbers.partition_point(|&before| before as usize <= number);
                let before = whole.checked_sub(1).map_or(0, |last| numbers[last]);
                (whole * STEP, before as usize)
            }),
            false => (0, 0),
        };
        let mut left = number - before;
        for some in text.as_bytes()[from..].chunks(64) {
            let begin = beginnings(some);
            if begin > left {
                let mut at = some.iter().enumerate().filter(|(_, byte)| begins(**byte));
                return at.nth(left).map_or(text.len(), |(at, _)| from + at);
            }
            left -= begin;
            from += some.len();
        }
        text.len()
    }

    /// Asks the numbers of the text, which go up to its end.
    fn with<R>(&self, text: &str, ask: impl FnOnce(&Numbers) -> R) -> R {
        ALL.with_borrow_mut(|all| {
            if self.0.get() == 0 {
                self.0.set(all.free.pop().unwrap_or_else(|| {
                    all.numbers.push(Numbers::new());
                    // A text that has numbers is longer than what they take here.
                    all.numbers.len() as u32
                }));
            }
            let numbers = &mut all.numbers[self.0.get() as usize - 1];
            let mut before = numbers.last().copied().unwrap_or(0);
            for some in text.as_bytes()[numbers.len() * STEP..]
                .as_chunks::<STEP>()
                .0
            {
                // No more than the step.
                before += beginnings(some) as u32;
                numbers.push(before);
            }
            ask(numbers)
        })
    }

    /// Which numbers it has, if it has some.
    #[cfg(test)]
    pub(crate) fn number(&self) -> Option<u32> {
        Some(self.0.get()).filter(|number| *number != 0)
    }
}

/// Lets go of the numbers of a text. At the end of a thread they may be gone before the text is.
///
/// Nothing unwinds through a function of the C interface. So whatever drops a text need not be
/// ready for that, which takes six instructions of each, and few texts come here.
#[cold]
#[inline(never)]
extern "C" fn let_go(number: u32) {
    let _ = ALL.try_with(|all| {
        let all = &mut *all.borrow_mut();
        all.numbers[number as usize - 1] = Numbers::new();
        all.free.push(number);
        // Where no text has any, the thread keeps nothing of the most that there were.
        if all.free.len() == all.numbers.len() {
            *all = All::default();
        }
    });
}

impl Drop for Index {
    #[inline]
    fn drop(&mut self) {
        if self.0.get() != 0 {
            let_go(self.0.get());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texts whose characters have one byte to four, the places that are written down in the
    /// middle of some of them.
    fn texts() -> Vec<String> {
        let mut texts = vec![String::new(), "é".to_owned(), "日本語".to_owned()];
        for of in ["é", "a日", "ab🎉c", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaé"] {
            for bytes in [STEP - 1, STEP, STEP + 1, 3 * STEP, 5 * STEP + 700] {
                texts.push(of.repeat(bytes / of.len() + 1));
            }
        }
        texts
    }

    #[test]
    fn a_place_is_where_a_plain_count_finds_it() {
        for text in texts() {
            let index = Index::default();
            let bytes: Vec<usize> = (text.char_indices().map(|(byte, _)| byte))
                .chain([text.len()])
                .collect();
            for (number, &byte) in bytes.iter().enumerate() {
                assert_eq!(index.byte_of(&text, number), byte);
                assert_eq!(index.number_of(&text, byte), number);
            }
            assert_eq!(index.byte_of(&text, bytes.len()), text.len());
            assert_eq!(index.byte_of(&text, usize::MAX), text.len());
            assert_eq!(index.number().is_some(), text.len() >= STEP);
        }
    }

    #[test]
    fn what_comes_at_the_end_is_added_to_the_places() {
        let index = Index::default();
        let mut text = String::new();
        for turn in 0..2000 {
            text.push_str(["é", "a", "日本", "🎉"][turn % 4]);
            let count = text.chars().count();
            assert_eq!(index.number_of(&text, text.len()), count);
            let last = text.char_indices().last().map(|(byte, _)| byte);
            assert_eq!(Some(index.byte_of(&text, count - 1)), last);
        }
        let numbers = index.with(&text, |numbers| numbers.len());
        assert_eq!(numbers, text.len() / STEP);
    }

    /// What was counted once is not counted again, however often a place is asked for: a number
    /// that is wrong in the table stays so.
    #[test]
    fn the_places_of_a_text_are_counted_once() {
        let index = Index::default();
        let text = "é".repeat(4 * STEP);
        assert_eq!(index.number_of(&text, 3 * STEP), 3 * STEP / 2);
        let place = index.number().expect("numbers") as usize - 1;
        ALL.with_borrow_mut(|all| all.numbers[place][2] += 7);
        assert_eq!(index.number_of(&text, 3 * STEP), 3 * STEP / 2 + 7);
        assert_eq!(index.with(&text, Vec::len), 8);
    }

    /// The numbers of a text that is gone are gone, and their place is taken by the next. It
    /// is held in a thread of its own, which has no other texts.
    #[test]
    fn a_text_has_numbers_of_its_own_and_leaves_none() {
        let done = std::thread::spawn(numbers_come_and_go).join();
        done.expect("the numbers are as they should be");
    }

    fn numbers_come_and_go() {
        let (one, other) = ("é".repeat(STEP), "日".repeat(STEP));
        let held = |index: &Index, text: &str| index.with(text, Vec::len);
        let first = Index::default();
        assert_eq!(first.number_of(&one, one.len()), STEP);
        let place = first.number();
        for _ in 0..3 {
            let second = Index::default();
            assert_eq!(second.byte_of(&other, 700), 2100);
            assert_ne!(second.number(), place);
            assert_eq!((held(&first, &one), held(&second, &other)), (2, 3));
        }
        let held_by_all = || {
            ALL.with_borrow(|all| {
                let numbers = all.numbers.iter().map(Vec::capacity).sum::<usize>();
                (all.numbers.len(), all.free.len(), numbers)
            })
        };
        let (of_texts, free, numbers) = held_by_all();
        assert_eq!((of_texts, free, (2..=4).contains(&numbers)), (2, 1, true));
        drop(first);
        assert_eq!(held_by_all(), (0, 0, 0));
        let third = Index::default();
        assert_eq!(third.number_of(&other, 2100), 700);
        assert_eq!(held(&third, &other), 3);
    }
}

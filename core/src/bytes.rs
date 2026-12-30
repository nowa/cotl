//! Bytes, a kind of value (RFC 0017, "The language: values"): how they are held, and how
//! some are sought among others.
//!
//! Bytes are shared by a count of their holders, as a text is. A part that `slice` takes of
//! them shares what it was taken from, where it is longer than [`SHORT`]: a reader takes
//! what is left again and again, and a copy each time would take the square of the whole.
//! A part of a part is one of the whole, so there is one step from any bytes to where they
//! lie.
//!
//! What leaves a run holds its own bytes alone: a part is copied then, once for all that
//! hold it, and what it was taken from is let go. That counts the length of the part, which
//! `slice` did not: a run that hands out one long part after another copies each.

use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

/// A part of bytes that has no more than so many is copied and not shared: that takes no
/// longer than to share it, and it does not hold on to what it was taken from. As many are
/// one unit where bytes are gone through.
pub(crate) const SHORT: usize = 64;

/// A sequence of bytes, shared by its holders.
// Without any there is nothing to hold.
#[derive(Clone, Default)]
pub struct Bytes(Option<Rc<Held>>);

#[derive(Default)]
struct Held {
    /// The bytes, where they are its own. Once they are there they stay as they are for as
    /// long as they have more than one holder.
    own: OnceCell<Vec<u8>>,
    /// What they are a part of, until they are their own.
    part: RefCell<Option<Part>>,
    /// How many there are.
    len: usize,
    /// Whether they were handed over between a run and its host.
    handed: Cell<bool>,
}

/// To let a value go is a few instructions at each place where that is done, for as long as
/// they are few. With those of one more shared kind they would be too many, and a call at
/// each place, for every value of every kind. So bytes are let go in a function of their own.
impl Drop for Bytes {
    #[inline(always)]
    fn drop(&mut self) {
        let_go(self.0.take());
    }
}

#[inline(never)]
fn let_go(held: Option<Rc<Held>>) {
    drop(held);
}

/// A part of the bytes of another, which are its own.
#[derive(Clone)]
struct Part {
    of: Bytes,
    from: usize,
}

/// Bytes that are read where they lie.
pub(crate) enum Reading<'a> {
    Own(&'a [u8]),
    Part(PartRead),
}

pub(crate) struct PartRead {
    part: Part,
    len: usize,
}

impl Deref for Reading<'_> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Own(own) => own,
            Self::Part(PartRead { part, len }) => {
                let of = part.of.0.as_ref().and_then(|of| of.own.get());
                let own = of.map_or(&[][..], Vec::as_slice);
                own.get(part.from..part.from + len).unwrap_or(&[])
            }
        }
    }
}

impl Bytes {
    /// These bytes.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        let own = bytes.into();
        if own.is_empty() {
            return Self(None);
        }
        Self(Some(Rc::new(Held {
            len: own.len(),
            own: OnceCell::from(own),
            part: RefCell::new(None),
            handed: Cell::new(false),
        })))
    }

    /// The bytes. What a host was given are its own, and are read where they lie.
    pub fn as_slice(&self) -> &[u8] {
        let Some(held) = &self.0 else {
            return &[];
        };
        let own = held.own.get_or_init(|| held.reading_part().to_vec());
        // Whoever still reads the part holds what it was taken from.
        held.part.take();
        own
    }

    /// The bytes, to read them now: a part is not copied for that.
    pub(crate) fn reading(&self) -> Reading<'_> {
        let Some(held) = &self.0 else {
            return Reading::Own(&[]);
        };
        match held.own.get() {
            Some(own) => Reading::Own(own),
            None => held.reading_part(),
        }
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |held| held.len)
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bytes from one place up to another, both within them. A short part is copied, and
    /// a longer one shares these.
    pub(crate) fn part(&self, from: usize, to: usize) -> Self {
        let len = to.saturating_sub(from);
        if len <= SHORT {
            return Self::new(self.reading().get(from..to).unwrap_or(&[]));
        }
        if len == self.len() {
            return self.clone();
        }
        let of_a_part = self.0.as_ref().and_then(|held| match held.own.get() {
            Some(_) => None,
            None => held.part.borrow().clone(),
        });
        let part = match of_a_part {
            Some(part) => Part {
                from: part.from + from,
                of: part.of,
            },
            None => Part {
                of: self.clone(),
                from,
            },
        };
        Self(Some(Rc::new(Held {
            own: OnceCell::new(),
            part: RefCell::new(Some(part)),
            len,
            handed: Cell::new(false),
        })))
    }

    /// Whether this is the only holder of the bytes and they are its own, so that they may be
    /// changed in place. What was handed over between a run and its host is held by the host.
    pub(crate) fn is_alone(&self) -> bool {
        (self.0.as_ref()).is_none_or(|held| {
            Rc::strong_count(held) == 1 && held.own.get().is_some() && !held.handed.get()
        })
    }

    /// Puts bytes at the end: in place where this is the only holder, and in bytes of its own
    /// otherwise.
    pub fn push(&mut self, more: &[u8]) {
        if let Some(held) = self.0.as_mut().and_then(Rc::get_mut)
            && let Some(own) = held.own.get_mut()
        {
            own.extend_from_slice(more);
            held.len = own.len();
            held.handed.set(false);
            return;
        }
        let mut whole = Vec::with_capacity(self.len() + more.len());
        whole.extend_from_slice(&self.reading());
        whole.extend_from_slice(more);
        *self = Self::new(whole);
    }

    /// Says of the bytes that they were handed over between a run and its host. A part is
    /// its own from here on, for all of its holders.
    pub(crate) fn hand_over(&self) {
        self.as_slice();
        if let Some(held) = &self.0 {
            held.handed.set(true);
        }
    }

    /// Whether they are a part of others, and are not their own yet.
    pub(crate) fn is_part(&self) -> bool {
        self.0.as_ref().is_some_and(|held| held.own.get().is_none())
    }

    /// Where the bytes lie, if they have more holders than one.
    pub(crate) fn shared_place(&self) -> Option<usize> {
        let held = self.0.as_ref()?;
        (Rc::strong_count(held) > 1).then_some(Rc::as_ptr(held) as usize)
    }
}

impl Held {
    fn reading_part(&self) -> Reading<'_> {
        match &*self.part.borrow() {
            Some(part) => Reading::Part(PartRead {
                part: part.clone(),
                len: self.len,
            }),
            None => Reading::Own(&[]),
        }
    }
}

impl PartialEq for Bytes {
    fn eq(&self, other: &Self) -> bool {
        let one = match (&self.0, &other.0) {
            (Some(one), Some(other)) => Rc::ptr_eq(one, other),
            _ => false,
        };
        one || *self.reading() == *other.reading()
    }
}

impl Eq for Bytes {}

impl std::hash::Hash for Bytes {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.reading().hash(state);
    }
}

/// As a file writes them.
impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("x\"")?;
        for byte in &*self.reading() {
            write!(f, "{byte:02x}")?;
        }
        f.write_str("\"")
    }
}

/// Bytes that are sought among others, in a time in proportion to both together, whatever
/// they are, and with no table beside them. A plain search takes the one times the other:
/// for half a megabyte of zeros with a one behind them, among a megabyte of zeros, that is
/// a minute.
///
/// It is the way of Crochemore and Perrin, "Two-way string-matching" (1991). What is sought
/// is cut in two at a place where no shorter shift than its period can fit. Its end is held
/// against the others first, from the cut on, and then its front.
pub(crate) struct Sought<'a> {
    sought: &'a [u8],
    /// Where it is cut.
    cut: usize,
    /// How far to go on where the end fits and the front does not.
    step: usize,
    /// How much of the front is known to fit after such a step: what repeats within it.
    known: usize,
}

impl<'a> Sought<'a> {
    pub(crate) fn new(sought: &'a [u8]) -> Self {
        let up = greatest_end(sought, |a, b| a > b);
        let down = greatest_end(sought, |a, b| a < b);
        let (cut, period) = if up.0 > down.0 { up } else { down };
        // The period of the end is that of all of it where the front is there once more.
        let repeats = sought.get(period..period + cut) == Some(&sought[..cut]);
        let (step, known) = if repeats {
            (period, sought.len() - period)
        } else {
            (cut.max(sought.len() - cut) + 1, 0)
        };
        Self {
            sought,
            cut,
            step,
            known,
        }
    }

    /// The first place from `from` on at which they stand. Nothing is sought at once.
    pub(crate) fn first_in(&self, among: &[u8], from: usize) -> Option<usize> {
        let (sought, cut) = (self.sought, self.cut);
        let last = among.len().checked_sub(sought.len())?;
        let Some(&first) = sought.get(cut) else {
            return (from <= last).then_some(from);
        };
        let (mut at, mut known) = (from, 0);
        while at <= last {
            if known <= cut {
                // The byte behind the cut comes first, and is found many at a time.
                let next = at + place_of(first, among.get(at + cut..last + cut + 1)?)?;
                if next > at {
                    (at, known) = (next, 0);
                }
            }
            let end = known.max(cut);
            let same = |at_sought: &usize| sought[*at_sought] == among[at + at_sought];
            if let Some(other) = (end..sought.len()).find(|at| !same(at)) {
                (at, known) = (at + other - cut + 1, 0);
                continue;
            }
            if (known..cut).rev().all(|at| same(&at)) {
                return Some(at);
            }
            (at, known) = (at + self.step, self.known);
        }
        None
    }
}

/// The place of a byte among others.
fn place_of(byte: u8, among: &[u8]) -> Option<usize> {
    // Whether one is among so many is worked out for all of them side by side.
    let mut before = 0;
    for some in among.chunks(32) {
        if some.iter().fold(false, |found, one| found | (*one == byte)) {
            return some
                .iter()
                .position(|one| *one == byte)
                .map(|at| before + at);
        }
        before += some.len();
    }
    None
}

/// The place where the greatest end of a row of bytes begins, by an order of the bytes, and
/// the period of that end.
fn greatest_end(row: &[u8], is_greater: impl Fn(u8, u8) -> bool) -> (usize, usize) {
    let (mut begins, mut other, mut same, mut period) = (0, 1, 0, 1);
    while let Some(&next) = row.get(other + same) {
        let held = row[begins + same];
        if next == held {
            // One further within the period, or on to the next.
            if same + 1 == period {
                (other, same) = (other + period, 0);
            } else {
                same += 1;
            }
        } else if is_greater(next, held) {
            // The other end is the greater one.
            (begins, other, same, period) = (other, other + 1, 0, 1);
        } else {
            // It is the smaller one, and so is each that begins before the difference.
            other += same + 1;
            (same, period) = (0, other - begins);
        }
    }
    (begins, period)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(count: usize) -> Bytes {
        Bytes::new((0..count).map(|at| at as u8).collect::<Vec<_>>())
    }

    fn held(bytes: &Bytes) -> &Rc<Held> {
        bytes.0.as_ref().expect("some bytes")
    }

    #[test]
    fn a_part_shares_what_it_was_taken_from_and_a_short_one_does_not() {
        let whole = some(1000);
        let part = whole.part(100, 900);
        assert_eq!(
            whole.shared_place(),
            Some(Rc::as_ptr(held(&whole)) as usize)
        );
        assert_eq!((part.len(), part.reading()[0]), (800, 100));
        // A part of a part is one of the whole.
        let inner = part.part(10, 790);
        let of = held(&inner).part.borrow().clone().expect("a part");
        assert!(Rc::ptr_eq(held(&of.of), held(&whole)));
        assert_eq!((of.from, inner.len()), (110, 780));
        assert_eq!(*inner.reading(), whole.reading()[110..890]);
        drop((part, inner, of));
        assert_eq!(whole.shared_place(), None);
        let short = whole.part(3, 3 + SHORT);
        assert_eq!(whole.shared_place(), None);
        assert_eq!(*short.reading(), whole.reading()[3..67]);
        assert!(short.is_alone());
        // The whole of it is the same bytes, and nothing is nothing.
        assert!(Rc::ptr_eq(held(&whole.part(0, 1000)), held(&whole)));
        assert!(whole.part(5, 5).is_empty());
    }

    #[test]
    fn what_is_handed_over_holds_its_own_alone() {
        let whole = some(1000);
        let part = whole.part(100, 900);
        let same = part.clone();
        let inner = part.part(10, 790);
        part.hand_over();
        drop(inner);
        // Both holders of the part have let go of the whole.
        assert_eq!(whole.shared_place(), None);
        assert_eq!(same.as_slice(), &whole.as_slice()[100..900]);
        assert_eq!(same, part);
        drop(same);
        assert!(!part.is_alone());
    }

    #[test]
    fn what_is_put_at_the_end_changes_no_other_holder() {
        let mut whole = some(100);
        let before = held(&whole).own.get().map(Vec::len);
        whole.push(&[1, 2]);
        assert_eq!((before, whole.len()), (Some(100), 102));
        let mut other = whole.clone();
        other.push(&[3]);
        assert_eq!((whole.len(), other.len()), (102, 103));
        assert!(whole.is_alone() && other.is_alone());
        // A part becomes its own, and what it was taken from stays as it is.
        let mut part = whole.part(0, 90);
        assert!(!part.is_alone() && !whole.is_alone());
        part.push(&[9]);
        assert_eq!((whole.len(), part.len(), part.reading()[90]), (102, 91, 9));
        assert!(whole.is_alone() && part.is_alone());
        assert_eq!(part.reading()[..90], whole.reading()[..90]);
        // Without any there is nothing that another could hold.
        let (mut none, other) = (Bytes::default(), Bytes::new([]));
        assert!(none.is_alone() && !none.is_part() && none == other);
        none.push(&[7]);
        assert_eq!((none.as_slice(), other.as_slice()), (&[7][..], &[][..]));
    }

    #[test]
    fn bytes_are_equal_and_hashed_by_what_they_are() {
        let whole = some(300);
        let part = whole.part(0, 256);
        let own = some(256);
        assert_eq!(part, own);
        assert_ne!(part, whole);
        let hash = |bytes: &Bytes| {
            use std::hash::{Hash as _, Hasher as _};
            let mut state = std::hash::DefaultHasher::new();
            bytes.hash(&mut state);
            state.finish()
        };
        assert_eq!(hash(&part), hash(&own));
        assert_eq!(format!("{:?}", Bytes::new([0, 255, 16])), "x\"00ff10\"");
    }

    /// Every row of two letters that is sought and every one of up to so many in which it is
    /// sought, from each place: the same as a plain search.
    #[test]
    fn what_is_sought_is_found_where_a_plain_search_finds_it() {
        fn rows(most: u32) -> impl Iterator<Item = Vec<u8>> {
            let of = |len: u32| (0..1u32 << len).map(move |row| (len, row));
            (0..=most)
                .flat_map(of)
                .map(|(len, row)| (0..len).map(|at| (row >> at & 1) as u8).collect())
        }
        for sought in rows(7) {
            let search = Sought::new(&sought);
            for among in rows(11) {
                for from in [0, 1, among.len() / 2, among.len(), among.len() + 1] {
                    let plain = (from..=among.len())
                        .find(|at| among.get(*at..*at + sought.len()) == Some(&sought[..]));
                    let found = search.first_in(&among, from);
                    assert_eq!(found, plain, "{sought:?} in {among:?} from {from}");
                }
            }
        }
    }

    /// Longer rows, of which some repeat, and with the byte behind the cut far away.
    #[test]
    fn a_long_row_is_found_as_well() {
        let mut state = 7u64;
        let mut next = |below: usize| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize % below
        };
        let mut found_some = 0;
        for _ in 0..3_000 {
            let (letters, unit) = (1 + next(3), 1 + next(9));
            let unit: Vec<u8> = (0..unit).map(|_| next(letters) as u8).collect();
            let mut among: Vec<u8> = unit.iter().copied().cycle().take(next(400)).collect();
            for _ in 0..next(4) {
                let at = next(among.len() + 1);
                among.insert(at, next(4) as u8);
            }
            let from = next(among.len() + 1);
            let sought = among[from..from + next(among.len() - from + 1)].to_vec();
            let begins = next(among.len() + 1);
            let plain = (begins..=among.len())
                .find(|at| among.get(*at..*at + sought.len()) == Some(&sought[..]));
            assert_eq!(Sought::new(&sought).first_in(&among, begins), plain);
            found_some += usize::from(plain.is_some());
        }
        assert!(found_some > 1_000, "{found_some}");
    }

    /// The two shapes for which a plain search takes the one times the other, 2^38 steps.
    #[test]
    fn a_search_takes_the_time_of_what_is_gone_through() {
        let among = vec![0; 1 << 20];
        let mut sought = vec![0; 1 << 19];
        sought.push(1);
        assert_eq!(Sought::new(&sought).first_in(&among, 0), None);
        sought.rotate_right(1);
        assert_eq!(Sought::new(&sought).first_in(&among, 0), None);
        sought.rotate_right(1 << 18);
        assert_eq!(Sought::new(&sought).first_in(&among, 0), None);
        assert_eq!(Sought::new(&among[..1 << 19]).first_in(&among, 9), Some(9));
    }
}

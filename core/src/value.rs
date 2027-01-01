//! The values of the language (RFC 0017, "The language: values").
//!
//! A value is 16 bytes, and every kind of it holds nothing or one word that is a whole
//! number or a pointer: a value is then a pair of words to the compiler, which reads and
//! writes it as two words and hands it on in two registers. One byte in one kind, or a
//! number with a point held as such, would make every value a block of memory. So a
//! `bool` takes a word, and a `num` is held as the bits of its number. A text, bytes, a list
//! and a record are shared by a count of their holders, which is not safe between
//! threads, and are changed in place while they have one holder.
//!
//! Lists and records may stand inside one another as deep as a file makes them. So
//! nothing here goes through a value by a call inside a call for each level: a value is
//! let go, and two are compared, with a list of what is still to do, and a deep value
//! cannot end the stack of the host.

use crate::tables::{HashSet, Keys};
use std::borrow::Borrow;
use std::cell::{Cell, OnceCell};
use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};
use std::iter::{FusedIterator, Zip};
use std::rc::Rc;

use crate::bytes::Bytes;
use crate::failure::{Failure, FailureCode, Work};
use crate::json::Json;
use crate::pack::Limits;
use crate::places::Index;

/// A value.
#[derive(Clone, Debug, Default)]
pub enum Value {
    /// Nothing.
    #[default]
    None,
    /// `true` or `false`.
    Bool(Truth),
    /// A whole number of 64 bits with a sign.
    Int(i64),
    /// A number of 64 bits with a point.
    Num(Num),
    /// A length of time.
    Duration(Duration),
    /// A moment.
    Time(Time),
    /// A sequence of Unicode characters.
    Text(Text),
    /// A sequence of bytes.
    Bytes(Bytes),
    /// Values in an order.
    List(List),
    /// Fields with names, in the order in which they were written.
    Record(Record),
}

/// What a `bool` is inside a value: a word, as every other kind is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i64)]
pub enum Truth {
    /// `false`
    No = 0,
    /// `true`
    Yes = 1,
}

/// What a `num` is inside a value: a number of 64 bits with a point that is finite, and
/// with one zero. So two `num`s that are equal are written the same, and no operation
/// has to ask whether it was handed something that is no number.
///
/// It is held as the 64 bits of that number, and not as the number: the word of every
/// kind of a value is then of one sort. Two numbers that are finite, with one zero, are
/// equal where their bits are.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Num(u64);

impl std::fmt::Debug for Num {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Num").field(&self.get()).finish()
    }
}

impl PartialOrd for Num {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Num {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.get().total_cmp(&other.get())
    }
}

impl Num {
    /// The `num` of a number, or nothing where the number is not finite. A zero with a
    /// minus is the zero.
    pub fn new(number: f64) -> Option<Self> {
        number
            .is_finite()
            .then_some(Self((if number == 0.0 { 0.0 } else { number }).to_bits()))
    }

    /// The `num` of an `int`: the nearest that a `num` holds.
    pub const fn of(int: i64) -> Self {
        Self((int as f64).to_bits())
    }

    /// The number.
    pub const fn get(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// The number without its sign.
    pub const fn abs(self) -> Self {
        Self(self.get().abs().to_bits())
    }
}

/// A length of time, in whole microseconds: the units of the language are written
/// exactly, and 290,000 years fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Duration(pub i64);

/// A moment, in whole microseconds from the start of 1970 in UTC, within the years
/// that RFC 3339 writes, 0000 to 9999. No other moment is a `Time`: [`Time::at`] makes
/// one and gives none outside those years, so every time is written as a text that is
/// read back as the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(pub(crate) i64);

/// The kinds of a value, as `kind(x)` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `none`
    None,
    /// `bool`
    Bool,
    /// `int`
    Int,
    /// `num`
    Num,
    /// `duration`
    Duration,
    /// `time`
    Time,
    /// `text`
    Text,
    /// `bytes`
    Bytes,
    /// `list`
    List,
    /// `record`
    Record,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 10] = [
        Self::None,
        Self::Bool,
        Self::Int,
        Self::Num,
        Self::Duration,
        Self::Time,
        Self::Text,
        Self::Bytes,
        Self::List,
        Self::Record,
    ];

    /// The name of the kind.
    // One table of the names for all who call it: see `Kind::with_article`.
    #[inline(never)]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Num => "num",
            Self::Duration => "duration",
            Self::Time => "time",
            Self::Text => "text",
            Self::Bytes => "bytes",
            Self::List => "list",
            Self::Record => "record",
        }
    }

    /// The name of the kind as a message says it: `a text`, `an int`, `bytes`, and `none`.
    // Where it is built into its callers, each has a table of the names of its own, and the
    // loader of the system sets every pointer in it at every start.
    #[inline(never)]
    pub const fn with_article(self) -> &'static str {
        match self {
            Self::None => "`none`",
            Self::Bool => "a bool",
            Self::Int => "an int",
            Self::Num => "a num",
            Self::Duration => "a duration",
            Self::Time => "a time",
            Self::Text => "a text",
            Self::Bytes => "bytes",
            Self::List => "a list",
            Self::Record => "a record",
        }
    }
}

/// A kind is written as its name, the word that `kind(x)` gives.
impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Value {
    /// `true` or `false` as a value.
    pub const fn bool(truth: bool) -> Self {
        Self::Bool(if truth { Truth::Yes } else { Truth::No })
    }

    /// A number with a point as a value, or nothing where it is not finite.
    pub fn num(number: f64) -> Option<Self> {
        Num::new(number).map(Self::Num)
    }

    /// A text as a value.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(Text::new(text))
    }

    /// Bytes as a value.
    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self::Bytes(Bytes::new(bytes))
    }

    /// A list as a value.
    pub fn list(values: Vec<Self>) -> Self {
        Self::List(List::new(values))
    }

    /// The kind of the value.
    pub const fn kind(&self) -> Kind {
        match self {
            Self::None => Kind::None,
            Self::Bool(_) => Kind::Bool,
            Self::Int(_) => Kind::Int,
            Self::Num(_) => Kind::Num,
            Self::Duration(_) => Kind::Duration,
            Self::Time(_) => Kind::Time,
            Self::Text(_) => Kind::Text,
            Self::Bytes(_) => Kind::Bytes,
            Self::List(_) => Kind::List,
            Self::Record(_) => Kind::Record,
        }
    }

    /// Whether the value holds, as a condition: it does unless it is `none`, `false`,
    /// 0, an empty text, no bytes, an empty list or an empty record.
    pub fn holds(&self) -> bool {
        match self {
            Self::None => false,
            Self::Bool(truth) => *truth == Truth::Yes,
            Self::Int(int) => *int != 0,
            Self::Num(num) => num.get() != 0.0,
            Self::Duration(_) | Self::Time(_) => true,
            Self::Text(text) => !text.is_empty(),
            Self::Bytes(bytes) => !bytes.is_empty(),
            Self::List(list) => !list.is_empty(),
            Self::Record(record) => !record.is_empty(),
        }
    }

    /// Whether two values are equal, where the work of comparing them is not counted:
    /// [`crate::ops::equal`] is this with its units.
    pub fn equals(&self, other: &Self) -> bool {
        let mut free = Work::new(None, Limits::default());
        crate::ops::equal(self, other, &mut free).unwrap_or(false)
    }

    /// Whether two values that hold no other value are equal. Values of two kinds are
    /// not, except an `int` and a `num` of the same size.
    pub(crate) fn same_plain(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::Int(int), Self::Num(num)) | (Self::Num(num), Self::Int(int)) => {
                same_size(*int, num.get())
            }
            (Self::Duration(a), Self::Duration(b)) => a == b,
            (Self::Time(a), Self::Time(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            _ => false,
        }
    }

    /// A value from JSON: an object is a record, an array a list, `null` is `none`. It
    /// counts as what makes the value: the texts in it, and the elements and the fields
    /// of its lists and its records, none of which is larger than it may be. What was
    /// read as JSON is 64 deep at most.
    pub(crate) fn of_json(json: &Json, work: &mut Work) -> crate::failure::Fallible<Self> {
        Ok(match json {
            Json::Null => Self::None,
            Json::Bool(truth) => Self::bool(*truth),
            Json::Int(int) => Self::Int(*int),
            Json::Num(num) => Self::num(*num).ok_or_else(|| {
                Failure::by_language(
                    FailureCode::OutOfRange,
                    "a number of the JSON is past the range of a num",
                )
            })?,
            Json::Text(text) => {
                work.make_text(text.len())?;
                Self::text(text.as_str())
            }
            Json::List(values) => {
                work.make_list(values.len())?;
                let mut list = Vec::with_capacity(values.len());
                for value in values {
                    list.push(Self::of_json(value, work)?);
                }
                Self::list(list)
            }
            Json::Object(fields) => {
                work.make_list(fields.len())?;
                let mut record = Record::default();
                for (name, value) in fields {
                    work.make_text(name.len())?;
                    record.set(Text::new(name.as_str()), Self::of_json(value, work)?);
                }
                Self::Record(record)
            }
        })
    }
}

/// Whether an `int` and a `num` are of the same size.
fn same_size(int: i64, num: f64) -> bool {
    // A `num` that is whole and within the range of an `int` is compared as one, so
    // that no `int` is rounded on the way.
    num.fract() == 0.0 && num >= -(2f64.powi(63)) && num < 2f64.powi(63) && num as i64 == int
}

impl Duration {
    /// The microseconds of a millisecond.
    pub const MILLISECOND: i64 = 1_000;
    /// The microseconds of a second.
    pub const SECOND: i64 = 1_000_000;
    /// The microseconds of a minute.
    pub const MINUTE: i64 = 60 * Self::SECOND;
    /// The microseconds of an hour.
    pub const HOUR: i64 = 60 * Self::MINUTE;
    /// The microseconds of a day.
    pub const DAY: i64 = 24 * Self::HOUR;
}

/// Mixes a number into a hash, so that the order of what is mixed in counts.
const fn mixed(hash: u64, with: u64) -> u64 {
    let mut mixed = (hash ^ with).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed ^= mixed >> 32;
    mixed = mixed.wrapping_mul(0xd6e8_feb8_6659_fd93);
    mixed ^ (mixed >> 32)
}

/// What is still to hash of a value that holds others.
enum Hashed<'a> {
    /// The elements that are left, and the hash of those before them.
    List(std::slice::Iter<'a, Value>, u64),
    /// The fields that are left, the sum of the hashes of those before them, and the
    /// hash of the name whose value is being hashed.
    Record(RecordIter<'a>, u64, u64),
}

impl Value {
    /// A hash of the value and of all that it holds: two values that are equal have
    /// one hash, and it differs from one run of a program to the next. It counts each
    /// element and each field that it goes through, and the bytes of each text and of bytes.
    // Each of its two uses holds it: a call takes 20 instructions more for each element of
    // `unique` and `group`.
    #[inline(always)]
    pub(crate) fn hash_deep(&self, work: &mut Work) -> crate::failure::Fallible<u64> {
        thread_local! {
            static KEY: Keys = Keys::default();
        }
        let plain = |kind: u64, bits: u64| KEY.with(|key| key.hash_one((kind, bits)));
        let mut open: Vec<Hashed<'_>> = Vec::new();
        let mut value = self;
        loop {
            // The hash of this value, or `None` where it is opened first.
            let mut hash = match value {
                Self::None => Some(plain(0, 0)),
                Self::Bool(truth) => Some(plain(1, *truth as u64)),
                Self::Int(int) => Some(plain(2, *int as u64)),
                // A `num` of the size of an `int` is equal to it, and has its hash.
                Self::Num(num) => {
                    let num = num.get();
                    let whole =
                        num.fract() == 0.0 && num >= -(2f64.powi(63)) && num < 2f64.powi(63);
                    Some(if whole {
                        plain(2, num as i64 as u64)
                    } else {
                        plain(3, num.to_bits())
                    })
                }
                Self::Duration(duration) => Some(plain(4, duration.0 as u64)),
                Self::Time(time) => Some(plain(5, time.0 as u64)),
                Self::Text(text) => {
                    work.through_text(text.len())?;
                    Some(mixed(6, text.hash()))
                }
                Self::Bytes(bytes) => {
                    work.through_text(bytes.len())?;
                    Some(mixed(9, KEY.with(|key| key.hash_one(bytes))))
                }
                Self::List(list) => {
                    open.push(Hashed::List(list.iter(), mixed(7, list.len() as u64)));
                    None
                }
                Self::Record(record) => {
                    open.push(Hashed::Record(
                        record.iter(),
                        mixed(8, record.len() as u64),
                        0,
                    ));
                    None
                }
            };
            // Hands a hash to what holds its value, and takes the next value from there.
            loop {
                match open.last_mut() {
                    None => return Ok(hash.expect("a value that holds no other has its hash")),
                    Some(Hashed::List(elements, so_far)) => {
                        if let Some(of_element) = hash.take() {
                            *so_far = mixed(*so_far, of_element);
                        }
                        if let Some(element) = elements.next() {
                            work.count(1)?;
                            value = element;
                            break;
                        }
                        hash = Some(*so_far);
                    }
                    Some(Hashed::Record(fields, sum, of_name)) => {
                        // The fields are summed, so that their order does not count.
                        if let Some(of_value) = hash.take() {
                            *sum = sum.wrapping_add(mixed(*of_name, of_value));
                        }
                        if let Some((name, of_field)) = fields.next() {
                            work.count(1)?;
                            *of_name = name.hash();
                            value = of_field;
                            break;
                        }
                        hash = Some(mixed(9, *sum));
                    }
                }
                open.pop();
            }
        }
    }
}

impl Value {
    /// Counts a value as what made it counts: the bytes of the texts in it, and the
    /// elements and the fields of the lists and the records in it. So a fact that is
    /// read counts what it gives.
    ///
    /// The elements of a list and the fields of a record are counted in their order,
    /// and what one of them holds inside after them, the last such first. Only a list
    /// or a record inside another waits its turn, so a text or a list of texts is
    /// counted with no memory taken.
    #[inline]
    pub(crate) fn count_made(&self, work: &mut Work) -> crate::failure::Fallible<()> {
        match self {
            Self::Text(text) => work.make_text(text.len()),
            Self::Bytes(_) | Self::List(_) | Self::Record(_) => self.count_inside(work),
            _ => Ok(()),
        }
    }

    /// Where a text, a list or a record lies that has more holders than one: two
    /// values with the same place are one value, held twice. `None` for a value that
    /// nothing else holds, and for one that no count of holders shares.
    pub(crate) fn shared_place(&self) -> Option<usize> {
        match self {
            Self::Text(text) => text.shared_place(),
            Self::Bytes(bytes) => bytes.shared_place(),
            Self::List(list) => list.shared_place(),
            Self::Record(record) => record.shared_place(),
            _ => None,
        }
    }

    /// Counts a value as [`Value::count_made`] does, but for a list or a record that
    /// stands in it more than once, which is counted once, as what made the value
    /// made it once. A value that a run of the same file hands back, with lists
    /// inside lists that it shares, is so held to the sizes of values in a time that
    /// follows what it holds, and not what it would be written out as.
    pub(crate) fn count_made_once(&self, work: &mut Work) -> crate::failure::Fallible<()> {
        let mut seen: HashSet<usize> = HashSet::default();
        let mut pending: Vec<&Self> = vec![self];
        while let Some(value) = pending.pop() {
            if matches!(value, Self::List(_) | Self::Record(_))
                && let Some(place) = value.shared_place()
                && !seen.insert(place)
            {
                continue;
            }
            let holds = |inside: &&Self| {
                matches!(
                    inside,
                    Self::Text(_) | Self::Bytes(_) | Self::List(_) | Self::Record(_)
                )
            };
            match value {
                Self::Text(text) => work.make_text(text.len())?,
                Self::Bytes(bytes) => work.make_text(bytes.len())?,
                Self::List(list) => {
                    work.make_list(list.len())?;
                    pending.extend(list.iter().filter(holds));
                }
                Self::Record(record) => {
                    work.make_list(record.len())?;
                    pending.extend(record.iter().map(|(_, field)| field).filter(holds));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// What [`Value::count_made_once`] counts for a value that is within these limits.
    pub(crate) fn units_made(&self, limits: crate::pack::Limits) -> u64 {
        let mut free = Work::new(None, limits);
        // A value that a run made is within its limits.
        let _ = self.count_made_once(&mut free);
        free.units()
    }

    /// Whether the value is one that several may hold, and so has a word on that it was handed
    /// over: a text, bytes, a list or a record.
    #[inline(always)]
    pub(crate) fn is_shared(&self) -> bool {
        matches!(
            self,
            Self::Text(_) | Self::Bytes(_) | Self::List(_) | Self::Record(_)
        )
    }

    /// Says of the value that it was handed over between the run and its host, and so of
    /// all that it holds: see [`Handed`]. What was handed over before is not gone through
    /// again, since all that it holds was handed over with it, so a value that a host
    /// keeps, and gives again and again, is gone through once.
    #[inline]
    pub(crate) fn hand_over(&self) {
        match self {
            Self::Text(text) => text.0.marks.set_handed(true),
            Self::Bytes(bytes) => bytes.hand_over(),
            Self::List(list) if list.0.handed.0.get() => {}
            Self::Record(record) if record.0.handed.0.get() => {}
            Self::List(_) | Self::Record(_) => self.hand_over_inside(),
            _ => {}
        }
    }

    #[inline(never)]
    fn hand_over_inside(&self) {
        let mut pending: Vec<&Self> = Vec::new();
        let mut next = Some(self);
        while let Some(value) = next {
            let held = match value {
                Self::List(list) if !list.0.handed.0.replace(true) => {
                    list.0.counted.forget();
                    if let (None, Some(parts)) = (list.0.values.get(), &list.0.parts) {
                        let read = parts.places.iter().filter_map(|part| part.text.get());
                        read.for_each(|text| text.0.marks.set_handed(true));
                    }
                    list.0.values.get().map(Vec::as_slice)
                }
                Self::Record(record) if !record.0.handed.0.replace(true) => {
                    record.0.counted.forget();
                    // A name is a text that `keys` gives.
                    let names = record.0.names.all.iter();
                    names.for_each(|name| name.0.marks.set_handed(true));
                    Some(record.0.values.as_slice())
                }
                _ => None,
            };
            for value in held.unwrap_or_default() {
                match value {
                    Self::Text(text) => text.0.marks.set_handed(true),
                    Self::Bytes(bytes) => bytes.hand_over(),
                    Self::List(_) | Self::Record(_) => pending.push(value),
                    _ => {}
                }
            }
            next = pending.pop();
        }
    }

    /// Counts a list or a record that was made, with what it holds. One that was handed
    /// over is gone through once, however often a host gives it.
    #[inline(never)]
    fn count_inside(&self, work: &mut Work) -> crate::failure::Fallible<()> {
        let counted = match self {
            Self::List(list) if list.0.handed.0.get() => &list.0.counted,
            Self::Record(record) if record.0.handed.0.get() => &record.0.counted,
            _ => return self.count_all(work).map(|_| ()),
        };
        if counted.fits(work.limits()) && work.count_within(counted.units.get().into()) {
            return Ok(());
        }
        let before = work.units();
        let longest = self.count_all(work)?;
        counted.keep(work.units() - before, longest);
        Ok(())
    }

    /// Counts everything that a value holds, and gives how long the longest text in it is,
    /// and the longest list or record.
    fn count_all(&self, work: &mut Work) -> crate::failure::Fallible<Longest> {
        let mut pending: Vec<&Self> = Vec::new();
        let mut value = self;
        let mut longest = Longest::default();
        loop {
            match value {
                Self::Text(text) => longest.text(text.len(), work)?,
                Self::Bytes(bytes) => longest.text(bytes.len(), work)?,
                Self::List(list) => {
                    longest.list(list.len(), work)?;
                    for element in list {
                        match element {
                            Self::Text(text) => longest.text(text.len(), work)?,
                            Self::Bytes(bytes) => longest.text(bytes.len(), work)?,
                            Self::List(_) | Self::Record(_) => pending.push(element),
                            _ => {}
                        }
                    }
                }
                Self::Record(record) => {
                    longest.list(record.len(), work)?;
                    for (_, field) in record.iter() {
                        match field {
                            Self::Text(text) => longest.text(text.len(), work)?,
                            Self::Bytes(bytes) => longest.text(bytes.len(), work)?,
                            Self::List(_) | Self::Record(_) => pending.push(field),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            match pending.pop() {
                Some(inside) => value = inside,
                None => return Ok(longest),
            }
        }
    }
}

/// Puts a value into a place, and lets go of the one that was there.
#[inline(always)]
pub(crate) fn put(place: &mut Value, value: Value) {
    let_go(std::mem::replace(place, value));
}

/// Empties a place. It is a call, for where the place seldom holds something: so what lets
/// a value go is not written out inside the loop of the engine.
#[inline(never)]
pub(crate) fn empty(place: &mut Value) {
    put(place, Value::None);
}

/// Lets a value go: a word that holds nothing, or one holder less of what others may hold.
///
/// The compiler makes the same of a value that is dropped, and puts it inside what drops one
/// for as long as it is short. With `bytes` it is not, and each value that is put into a place
/// would take a call. Where many values are let go, it is written out here, with the call for
/// `bytes` alone.
#[inline(always)]
pub(crate) fn let_go(value: Value) {
    match value {
        Value::Text(text) => drop(text),
        Value::List(list) => drop(list),
        Value::Record(record) => drop(record),
        Value::Bytes(bytes) => drop(bytes),
        plain => std::mem::forget(plain),
    }
}

/// Lets each of some values go. The room that they had stays.
pub(crate) fn let_all_go(values: &mut Vec<Value>) {
    values.drain(..).for_each(let_go);
}

/// So many places that hold nothing yet. `vec![Value::None; count]` goes through the copy of a
/// value for each of them.
pub(crate) fn places(count: usize) -> Vec<Value> {
    std::iter::repeat_with(|| Value::None).take(count).collect()
}

/// Lets values go without a call inside a call for each level of them: what a value
/// held alone is put on the same list, and what something else still holds stays.
fn release(pending: &mut Vec<Value>) {
    loop {
        // Texts are the most common in a list, and stand one behind another there.
        while let Some(text @ Value::Text(_)) =
            pending.pop_if(|value| matches!(value, Value::Text(_)))
        {
            let_go(text);
        }
        match pending.pop() {
            Some(Value::List(list)) => {
                if let Ok(mut elements) = Rc::try_unwrap(list.0)
                    && let Some(values) = elements.values.get_mut()
                {
                    pending.append(values);
                }
            }
            Some(Value::Record(record)) => {
                if let Ok(mut fields) = Rc::try_unwrap(record.0) {
                    pending.append(&mut fields.values);
                }
            }
            Some(other) => let_go(other),
            None => return,
        }
    }
}

/// The key that the hashes of the texts of this thread are made with. It differs from
/// one run of a program to the next, so that no one can write names that all fall in
/// one place of a record.
fn hash_of(text: &str) -> u64 {
    thread_local! {
        static KEY: Keys = Keys::default();
    }
    // 0 says that the hash has not been worked out.
    KEY.with(|key| key.hash_one(text)).max(1)
}

/// Whether a value was handed over between a run and its host, by either of them. The
/// host may hold it from then on, and the run cannot see whether it does. So such a value
/// is taken as held, whatever the host does: what a change of it counts follows from the
/// text of the file, and is the same at every host (RFC 0017, "The language: limits").
/// A copy is of whoever made it, and was handed to nobody.
#[derive(Default)]
struct Handed(Cell<bool>);

/// Two values that hold the same are written the same, wherever each has been.
impl fmt::Debug for Handed {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("_")
    }
}

impl Clone for Handed {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// How long the longest text of a value is, or the longest bytes, and its longest list or
/// record.
#[derive(Clone, Copy, Default)]
struct Longest {
    text: usize,
    list: usize,
}

impl Longest {
    #[inline]
    fn text(&mut self, bytes: usize, work: &mut Work) -> crate::failure::Fallible<()> {
        self.text = self.text.max(bytes);
        work.make_text(bytes)
    }

    #[inline]
    fn list(&mut self, elements: usize, work: &mut Work) -> crate::failure::Fallible<()> {
        self.list = self.list.max(elements);
        work.make_list(elements)
    }
}

/// What it took to count a list or a record that was handed over, with everything in it.
/// Such a value is not changed where it lies as long as it says that it was handed over,
/// so what a host gives again and again, as an event to a thousand rules, is gone through
/// once.
#[derive(Default)]
struct Counted {
    /// The units, and 0 where they are not known.
    units: Cell<u32>,
    /// The longest text, and the longest list or record, each as the power of two that is
    /// no less: a limit that is less than that is held against the value itself.
    text: Cell<u8>,
    list: Cell<u8>,
}

impl Counted {
    fn forget(&self) {
        self.units.set(0);
    }

    fn keep(&self, units: u64, longest: Longest) {
        let power = |most: usize| {
            most.checked_next_power_of_two()
                .map(|most| most.ilog2() as u8)
        };
        if let (Ok(units), Some(text), Some(list)) = (
            u32::try_from(units),
            power(longest.text),
            power(longest.list),
        ) {
            self.units.set(units);
            self.text.set(text);
            self.list.set(list);
        }
    }

    /// Whether the units are known, and nothing in the value is past the limits.
    fn fits(&self, limits: Limits) -> bool {
        let within = |limit: u64, power: &Cell<u8>| limit >> power.get() != 0;
        self.units.get() != 0 && within(limits.text, &self.text) && within(limits.list, &self.list)
    }
}

impl fmt::Debug for Counted {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("_")
    }
}

/// A copy is handed to nobody, and may be changed.
impl Clone for Counted {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// A text: a sequence of Unicode characters, shared by its holders.
#[derive(Clone, Debug, Default)]
pub struct Text(Rc<Characters>);

#[derive(Debug, Default)]
struct Characters {
    text: String,
    /// The hash of the text once it has been worked out, and 0 before.
    hash: Cell<u64>,
    marks: Marks,
    /// Where its characters stand, once a place in it was asked for, of a long text that is
    /// not ASCII.
    places: Index,
}

/// A copy of the characters is a text of its own, which no list of parts holds and which was
/// handed to nobody.
impl Clone for Characters {
    fn clone(&self) -> Self {
        let copy = Self {
            text: self.text.clone(),
            hash: self.hash.clone(),
            ..Self::default()
        };
        copy.marks.set_ascii(self.marks.ascii());
        copy
    }
}

/// Three things that are known of a text, in 4 bytes: whether it was handed over ([`Handed`]),
/// whether it is ASCII, once that was asked, and how many of its holders are lists of its
/// parts. Such a list is no holder that a file can see, and is not counted where the text is
/// asked whether it is alone.
#[derive(Default)]
struct Marks(Cell<u32>);

impl Marks {
    const HANDED: u32 = 1;
    const ASKED: u32 = 2;
    const ASCII: u32 = 4;
    /// One list of parts. There is room for half a billion of them.
    const LENT: u32 = 8;

    fn set_handed(&self, handed: bool) {
        let others = self.0.get() & !Self::HANDED;
        self.0.set(others | (u32::from(handed) * Self::HANDED));
    }

    fn ascii(&self) -> Option<bool> {
        let marks = self.0.get();
        (marks & Self::ASKED != 0).then_some(marks & Self::ASCII != 0)
    }

    fn set_ascii(&self, ascii: Option<bool>) {
        let others = self.0.get() & !(Self::ASKED | Self::ASCII);
        self.0.set(match ascii {
            None => others,
            Some(false) => others | Self::ASKED,
            Some(true) => others | Self::ASKED | Self::ASCII,
        });
    }

    /// Whether so many of its holders are lists of its parts, and it was handed to nobody.
    /// Each `+=` asks this, so it is one comparison.
    fn has_lists_alone(&self, holders: usize) -> bool {
        let but_ascii = self.0.get() & !(Self::ASKED | Self::ASCII);
        holders * Self::LENT as usize == but_ascii as usize
    }

    /// What more characters at the end leave of it, in a text that nothing else holds. Of most
    /// texts nothing is known, and then nothing changes.
    fn grow(&self, more: &str) {
        if self.0.get() & (Self::HANDED | Self::ASCII) != 0 {
            self.change(more);
        }
    }

    fn change(&self, more: &str) {
        if self.0.get() & Self::ASCII != 0 && !more.is_ascii() {
            self.set_ascii(Some(false));
        }
        self.set_handed(false);
    }

    fn lend(&self) {
        self.0.set(self.0.get() + Self::LENT);
    }

    fn give_back(&self) {
        self.0.set(self.0.get() - Self::LENT);
    }
}

/// Two texts of the same characters are written the same, wherever each has been.
impl fmt::Debug for Marks {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("_")
    }
}

impl Text {
    /// A text of these characters.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        // The room is made first, and the text is put into it. `Rc::new` would put the whole
        // together beside it and copy that, 10 instructions more for each text.
        let mut made = Self::default();
        if let Some(characters) = Rc::get_mut(&mut made.0) {
            characters.text = text;
        }
        made
    }

    /// Its characters.
    pub fn as_str(&self) -> &str {
        &self.0.text
    }

    /// Whether it has no character.
    pub fn is_empty(&self) -> bool {
        self.0.text.is_empty()
    }

    /// How many bytes it has, in UTF-8.
    pub fn len(&self) -> usize {
        self.0.text.len()
    }

    /// Whether each of its characters is one byte, which is looked at once.
    fn is_ascii(&self) -> bool {
        self.0.marks.ascii().unwrap_or_else(|| {
            let ascii = self.0.text.is_ascii();
            self.0.marks.set_ascii(Some(ascii));
            ascii
        })
    }

    /// How many characters it has.
    pub(crate) fn characters(&self) -> usize {
        self.number_of(self.len())
    }

    /// How many of its characters begin before a byte, which is at the beginning of one or at
    /// the end.
    pub(crate) fn number_of(&self, byte: usize) -> usize {
        match self.is_ascii() {
            true => byte,
            false => self.0.places.number_of(&self.0.text, byte),
        }
    }

    /// The byte at which the character with this number begins, or the end where there are
    /// not so many.
    pub(crate) fn byte_of(&self, number: usize) -> usize {
        match self.is_ascii() {
            true => number.min(self.len()),
            false => self.0.places.byte_of(&self.0.text, number),
        }
    }

    /// Its hash, which is worked out once and kept.
    fn hash(&self) -> u64 {
        match self.0.hash.get() {
            0 => {
                let hash = hash_of(&self.0.text);
                self.0.hash.set(hash);
                hash
            }
            hash => hash,
        }
    }

    /// Whether this is the only holder of the text, so that it may be changed in place.
    /// A list of its parts that `split` or `lines` gave is not counted: a file cannot
    /// see that such a list holds the text, so what a change counts must not turn on it.
    /// A text that was handed over between a run and its host is held by the host.
    pub(crate) fn is_alone(&self) -> bool {
        self.0.marks.has_lists_alone(Rc::strong_count(&self.0) - 1)
    }

    /// A text without characters that has room for so many bytes.
    pub(crate) fn with_room(bytes: usize) -> Self {
        Self::new(String::with_capacity(bytes))
    }

    /// The characters of a text that is put together, to add to at its end and nowhere else:
    /// the places that are known of it stay.
    pub(crate) fn characters_mut(&mut self) -> &mut String {
        let characters = Rc::make_mut(&mut self.0);
        characters.hash.set(0);
        // Nothing else holds it, and so no list of its parts does.
        characters.marks.0.set(0);
        &mut characters.text
    }

    /// Puts characters at its end: in place where this is its only holder, and in a
    /// text of its own otherwise. Where only lists of its parts hold it beside this
    /// holder, it is copied as well, once: they keep the text as it was.
    pub fn push_str(&mut self, more: &str) {
        let characters = Rc::make_mut(&mut self.0);
        characters.text.push_str(more);
        // What is known to be ASCII is not gone through again: a file may ask for a place
        // behind each piece that it puts there, and count the piece alone.
        characters.marks.grow(more);
        characters.hash.set(0);
    }

    /// Whether two texts lie in one place, and so are equal without a look at them.
    fn same_place(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Where the text lies, if it has more holders than one.
    fn shared_place(&self) -> Option<usize> {
        (Rc::strong_count(&self.0) > 1).then_some(Rc::as_ptr(&self.0) as usize)
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.same_place(other) || same(self.0.text.as_bytes(), other.0.text.as_bytes())
    }
}

/// Whether two rows of bytes are the same. Names and words are short, and are compared here
/// by their first and their last bytes, which for a short one are all of them.
#[inline]
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    fn ends<const N: usize>(a: &[u8], b: &[u8]) -> bool {
        a.first_chunk::<N>() == b.first_chunk::<N>() && a.last_chunk::<N>() == b.last_chunk::<N>()
    }
    a.len() == b.len()
        && match a.len() {
            0 => true,
            1..4 => ends::<1>(a, b) && a[a.len() / 2] == b[b.len() / 2],
            4..8 => ends::<4>(a, b),
            8..=16 => ends::<8>(a, b),
            _ => a == b,
        }
}

impl Eq for Text {}

/// A text is hashed by the hash that it keeps, so a table of texts hashes each of them
/// once however often it is looked for.
impl Hash for Text {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash());
    }
}

impl PartialOrd for Text {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Two texts are ordered by their characters, which the order of their bytes in UTF-8 is.
impl Ord for Text {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.text.cmp(&other.0.text)
    }
}

/// A text as it is, for what a message says of one.
impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// A list: values in an order, shared by its holders.
#[derive(Clone, Debug, Default)]
pub struct List(Rc<Elements>);

/// The elements of a list, which are let go without a call for each level of them.
///
/// A list of the parts of a text, as `split` and `lines` give one, holds the text and
/// where each part lies in it, and makes no text for a part before the part is read. A
/// part that was read keeps its text: every read of it gives that text, and the list
/// holds it as a list holds any element. The values of all the parts are made together
/// the first time that something asks for them all. Most often a few of many parts are
/// read.
#[derive(Clone, Debug, Default)]
struct Elements {
    /// The values, once they are made. A list that has neither them nor parts is empty.
    values: OnceCell<Vec<Value>>,
    /// The text and its parts, until the list is changed.
    parts: Option<Parts>,
    handed: Handed,
    counted: Counted,
}

impl Drop for Elements {
    fn drop(&mut self) {
        if let Some(values) = self.values.get_mut() {
            release(values);
        }
    }
}

/// A part of a text: where it lies in the text, from one byte up to another that are
/// both ends of characters, and its own text once it was read.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    from: u32,
    to: u32,
    text: OnceCell<Text>,
}

impl Part {
    /// The part of a text that lies from one byte up to another. Where the two are too
    /// large to be written in 32 bits each, the part is made a text at once.
    pub(crate) fn at(from: usize, to: usize, whole: &str) -> Self {
        match (u32::try_from(from), u32::try_from(to)) {
            (Ok(from), Ok(to)) => Self {
                from,
                to,
                text: OnceCell::new(),
            },
            _ => Self::made(&whole[from..to]),
        }
    }

    /// A piece of a text as a part of it. One that is not some of the bytes of the text
    /// itself is made a text at once.
    pub(crate) fn of(piece: &str, whole: &str) -> Self {
        match whole.substr_range(piece) {
            Some(place) => Self::at(place.start, place.end, whole),
            None => Self::made(piece),
        }
    }

    fn made(piece: &str) -> Self {
        Self {
            from: 0,
            to: 0,
            text: OnceCell::from(Text::new(piece)),
        }
    }
}

/// A text and its parts.
#[derive(Debug)]
struct Parts {
    whole: Text,
    places: Vec<Part>,
}

impl Parts {
    fn new(whole: Text, places: Vec<Part>) -> Self {
        whole.0.marks.lend();
        Self { whole, places }
    }

    /// The text of a part, which is made the first time that the part is read, and
    /// kept. So a part that is read twice is one text, with the list and each that
    /// read it as its holders, as an element of any list is. The text of a list that
    /// was handed over was handed over with it.
    fn text<'a>(&'a self, part: &'a Part, handed: bool) -> &'a Text {
        part.text.get_or_init(|| {
            let text = Text::new(&self.whole.as_str()[part.from as usize..part.to as usize]);
            text.0.marks.set_handed(handed);
            text
        })
    }

    fn values(&self, handed: bool) -> Vec<Value> {
        let texts = self.places.iter().map(|part| self.text(part, handed));
        texts.map(|text| Value::Text(text.clone())).collect()
    }
}

impl Clone for Parts {
    fn clone(&self) -> Self {
        Self::new(self.whole.clone(), self.places.clone())
    }
}

impl Drop for Parts {
    fn drop(&mut self) {
        self.whole.0.marks.give_back();
    }
}

impl List {
    /// A list of these values.
    pub fn new(values: Vec<Value>) -> Self {
        Self(Rc::new(Elements {
            values: OnceCell::from(values),
            parts: None,
            handed: Handed::default(),
            counted: Counted::default(),
        }))
    }

    /// The parts of a text as a list.
    pub(crate) fn of_parts(whole: Text, places: Vec<Part>) -> Self {
        Self(Rc::new(Elements {
            values: OnceCell::new(),
            parts: Some(Parts::new(whole, places)),
            handed: Handed::default(),
            counted: Counted::default(),
        }))
    }

    /// Whether two lists are one, held twice.
    #[cfg(test)]
    pub(crate) fn is_the_same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// How many elements it has.
    #[inline]
    pub fn len(&self) -> usize {
        match (self.0.values.get(), &self.0.parts) {
            (Some(values), _) => values.len(),
            (None, Some(parts)) => parts.places.len(),
            (None, None) => 0,
        }
    }

    /// Whether it has no element.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The element at a place, where the list has it. In a list of parts this makes
    /// the text of that part, and of no other.
    #[inline]
    pub fn get(&self, at: usize) -> Option<Value> {
        match self.0.values.get() {
            Some(values) => values.get(at).cloned(),
            None => self.part(at),
        }
    }

    /// The element at a place of a list whose values are not made: the text of a part.
    #[inline(never)]
    fn part(&self, at: usize) -> Option<Value> {
        let parts = self.0.parts.as_ref()?;
        let part = parts.places.get(at)?;
        Some(Value::Text(parts.text(part, self.0.handed.0.get()).clone()))
    }

    /// The element at a place of a list whose values are made.
    #[inline]
    pub(crate) fn made_at(&self, at: usize) -> Option<&Value> {
        self.0.values.get()?.get(at)
    }

    /// The characters of the element at a place, where the list has it and it is a
    /// text. In a list of parts no text is made for the part.
    pub(crate) fn text_at(&self, at: usize) -> Option<&str> {
        match self.0.values.get() {
            Some(values) => match values.get(at)? {
                Value::Text(text) => Some(text.as_str()),
                _ => None,
            },
            None => {
                let parts = self.0.parts.as_ref()?;
                let part = parts.places.get(at)?;
                Some(match part.text.get() {
                    Some(text) => text.as_str(),
                    None => &parts.whole.as_str()[part.from as usize..part.to as usize],
                })
            }
        }
    }

    /// Its elements.
    pub fn as_slice(&self) -> &[Value] {
        (self.0.values).get_or_init(|| {
            let handed = self.0.handed.0.get();
            (self.0.parts.as_ref()).map_or_else(Vec::new, |parts| parts.values(handed))
        })
    }

    /// Its elements, in order.
    pub fn iter(&self) -> std::slice::Iter<'_, Value> {
        self.as_slice().iter()
    }

    /// Whether this is the only holder of the list, so that it may be changed in place. A
    /// list that was handed over between a run and its host is held by the host.
    pub(crate) fn is_alone(&self) -> bool {
        Rc::strong_count(&self.0) == 1 && !self.0.handed.0.get()
    }

    /// Where the list lies, if it has more holders than one.
    fn shared_place(&self) -> Option<usize> {
        (Rc::strong_count(&self.0) > 1).then_some(Rc::as_ptr(&self.0) as usize)
    }

    /// The elements to change: those of the list itself where this is its only holder,
    /// and those of a list of its own otherwise.
    #[inline]
    pub fn change(&mut self) -> &mut Vec<Value> {
        if self.0.parts.is_some() || self.0.values.get().is_none() {
            self.settle();
        }
        if !self.is_alone() {
            self.part_ways();
        }
        (Rc::get_mut(&mut self.0).and_then(|elements| elements.values.get_mut())).expect(
            "the values of a list are made before it is changed, and it has one holder then",
        )
    }

    /// The elements to change as they lie, where they can be: this is the only holder
    /// of the list, and its values are made.
    #[inline]
    pub(crate) fn alone_mut(&mut self) -> Option<&mut Vec<Value>> {
        let elements = Rc::get_mut(&mut self.0)?;
        if elements.parts.is_some() || elements.handed.0.get() {
            return None;
        }
        elements.values.get_mut()
    }

    /// Makes this holder's list a list of its own, with the same elements. Where nothing
    /// holds it any more but this one, it is one as it lies, handed over or not.
    #[cold]
    #[inline(never)]
    fn part_ways(&mut self) {
        Rc::make_mut(&mut self.0).handed.0.set(false);
    }

    /// Gives a list of parts its values where it lies, so that every holder of the list
    /// has the same texts for its elements, as the holders of any list have. After
    /// that this holder's list holds the text no longer. An empty list gets its array.
    #[cold]
    fn settle(&mut self) {
        self.as_slice();
        Rc::make_mut(&mut self.0).parts = None;
    }
}

impl<'a> IntoIterator for &'a List {
    type Item = &'a Value;
    type IntoIter = std::slice::Iter<'a, Value>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The fields of a record, each with its name, in the order in which they were
/// written: what [`Record::iter`] gives.
#[derive(Clone, Debug)]
pub struct RecordIter<'a>(Zip<std::slice::Iter<'a, Text>, std::slice::Iter<'a, Value>>);

impl<'a> Iterator for RecordIter<'a> {
    type Item = (&'a Text, &'a Value);

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for RecordIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back()
    }
}

impl ExactSizeIterator for RecordIter<'_> {}

impl FusedIterator for RecordIter<'_> {}

impl<'a> IntoIterator for &'a Record {
    type Item = (&'a Text, &'a Value);
    type IntoIter = RecordIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A record: fields with names, in the order in which they were written, shared by its
/// holders.
#[derive(Clone, Debug, Default)]
pub struct Record(Rc<Fields>);

/// How many fields a record has before its names are also kept in a table: fewer are
/// found sooner by going through them.
const FEW: usize = 8;

#[derive(Clone, Debug, Default)]
struct Fields {
    names: Held,
    /// As many as there are names.
    values: Vec<Value>,
    handed: Handed,
    counted: Counted,
}

/// The names of the fields of a record, in their order, each once.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names {
    all: Vec<Text>,
    /// Where each name is, once there are more than a few. A name is hashed by the hash
    /// that its text keeps, and two names that lie in one place are equal before their
    /// bytes are compared.
    places: Option<Places>,
}

/// Who holds the names of a record. A record that is put together field by field has them
/// for itself, with nothing to follow and no memory of their own. Records that one place
/// of a file makes, or that are read from the rows of one text, hold them together, and
/// take the memory of their values alone. A record that is given one more field has names
/// of its own from then on.
#[derive(Clone)]
enum Held {
    Alone(Names),
    Together(Rc<Names>),
}

/// Two records that are the same are shown the same, whoever holds the names.
impl fmt::Debug for Held {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, out)
    }
}

impl Default for Held {
    fn default() -> Self {
        Self::Alone(Names::default())
    }
}

impl std::ops::Deref for Held {
    type Target = Names;

    #[inline]
    fn deref(&self) -> &Names {
        match self {
            Self::Alone(names) => names,
            Self::Together(names) => names,
        }
    }
}

impl Held {
    /// The names to change: those of this record alone.
    fn own(&mut self) -> &mut Names {
        if let Self::Together(names) = self {
            *self = Self::Alone(Rc::unwrap_or_clone(std::mem::take(names)));
        }
        match self {
            Self::Alone(names) => names,
            Self::Together(names) => Rc::make_mut(names),
        }
    }
}

/// The table of a record's names. Its hasher gives back the hash that a text keeps,
/// which is made with the keys of the build.
#[expect(
    clippy::disallowed_types,
    reason = "the hasher gives back a hash that was made with the keys of the build, so the fuzzer's build fixes this table too"
)]
type Places = std::collections::HashMap<Text, u32, BuildHasherDefault<Kept>>;

/// A name as the table of a record's names looks for it: by the hash that a text
/// keeps, and then by its characters. A text is one, and so are characters that are no
/// text yet: a field is found by a `&str` without a text being made of it.
trait Name {
    /// The hash that a text of these characters keeps.
    fn kept(&self) -> u64;

    /// The characters.
    fn characters(&self) -> &str;
}

impl Name for Text {
    fn kept(&self) -> u64 {
        self.hash()
    }

    fn characters(&self) -> &str {
        self.as_str()
    }
}

/// Characters that are looked for, with the hash that a text of them would keep.
struct Sought<'a> {
    hash: u64,
    characters: &'a str,
}

impl Name for Sought<'_> {
    fn kept(&self) -> u64 {
        self.hash
    }

    fn characters(&self) -> &str {
        self.characters
    }
}

/// A text is lent as a name. A name is hashed and compared as a text is: by the hash
/// that the text keeps, and by its characters.
impl<'a> Borrow<dyn Name + 'a> for Text {
    fn borrow(&self) -> &(dyn Name + 'a) {
        self
    }
}

impl Hash for dyn Name + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.kept());
    }
}

impl PartialEq for dyn Name + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.characters() == other.characters()
    }
}

impl Eq for dyn Name + '_ {}

/// A hasher that gives back the hash that a text keeps, or any that was made before.
#[derive(Default)]
pub(crate) struct Kept(u64);

impl Hasher for Kept {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
        }
    }

    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

impl Drop for Fields {
    fn drop(&mut self) {
        release(&mut self.values);
    }
}

/// Where a use of a field by its name found it last. Records of one kind have it there as a
/// rule, whether they hold their names together or not.
#[derive(Debug, Default)]
pub(crate) struct FieldAt(Cell<u32>);

impl Record {
    /// The value of a field, looked for first where the use found it last.
    #[inline]
    pub(crate) fn get_at(&self, name: &Text, last: &FieldAt) -> Option<&Value> {
        let at = last.0.get() as usize;
        if self.0.names.all.get(at).is_some_and(|own| own == name) {
            return self.0.values.get(at);
        }
        self.find_at(name, last)
    }

    #[inline(never)]
    fn find_at(&self, name: &Text, last: &FieldAt) -> Option<&Value> {
        let at = self.0.place(name)?;
        last.0.set(at as u32);
        self.0.values.get(at)
    }
}

impl Names {
    /// Names, of which none stands twice.
    pub(crate) fn of(names: impl IntoIterator<Item = Text>) -> Rc<Self> {
        let mut all = Self::default();
        names.into_iter().for_each(|name| all.add(name));
        Rc::new(all)
    }

    pub(crate) fn as_slice(&self) -> &[Text] {
        &self.all
    }

    /// The first so many of the names.
    pub(crate) fn first(&self, count: usize) -> Self {
        let mut first = Self::default();
        self.all
            .iter()
            .take(count)
            .for_each(|name| first.add(name.clone()));
        first
    }

    fn place(&self, name: &Text) -> Option<usize> {
        match &self.places {
            Some(places) => places.get(name).map(|at| *at as usize),
            None => self.all.iter().position(|own| own == name),
        }
    }

    /// Where a name is, by its characters. No text is made of them.
    pub(crate) fn place_of(&self, name: &str) -> Option<usize> {
        match &self.places {
            Some(places) => {
                let sought = Sought {
                    hash: hash_of(name),
                    characters: name,
                };
                places.get(&sought as &dyn Name).map(|at| *at as usize)
            }
            None => self.all.iter().position(|own| own.as_str() == name),
        }
    }

    /// The names, in their order.
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Text> {
        self.all.iter()
    }

    /// Puts a name at the end that is not among them.
    pub(crate) fn add(&mut self, name: Text) {
        let at = self.all.len();
        if let Some(places) = &mut self.places {
            places.insert(name.clone(), at as u32);
        } else if at >= FEW {
            let names = self.all.iter().chain([&name]);
            let places = names
                .enumerate()
                .map(|(at, name)| (name.clone(), at as u32));
            self.places = Some(places.collect());
        }
        self.all.push(name);
    }
}

impl Fields {
    fn place(&self, name: &Text) -> Option<usize> {
        self.names.place(name)
    }

    /// Adds a field that the record does not have, at its end.
    fn add(&mut self, name: Text, value: Value) {
        self.names.own().add(name);
        self.values.push(value);
    }
}

/// Hands values out of a run to its host, together. Bytes in them that are a part of others
/// are copied for that, and count as a text that is made: `slice` counted one unit for them,
/// however many they are. All of them are counted before any is copied. So what passes the
/// limit is not made, and stays in the run as it was: a deferred step may still use it.
#[inline]
pub(crate) fn hand_out<'v>(
    values: impl Iterator<Item = &'v Value> + Clone,
    work: &mut Work,
) -> crate::failure::Fallible<()> {
    if work.has_parts() {
        let mut leaving = Leaving::default();
        (values.clone()).try_for_each(|value| leaving.count(value, work))?;
    }
    values.for_each(Value::hand_over);
    Ok(())
}

/// The values that leave a run together, while the parts of bytes in them are counted: each
/// part once, however often it stands there.
#[derive(Default)]
pub(crate) struct Leaving {
    /// Where that lies which has more holders than one, and was gone through.
    seen: HashSet<usize>,
}

impl Leaving {
    #[cold]
    #[inline(never)]
    pub(crate) fn count(&mut self, value: &Value, work: &mut Work) -> crate::failure::Fallible<()> {
        let mut pending: Vec<&Value> = Vec::new();
        let mut next = Some(value);
        while let Some(value) = next {
            let held: &[Value] = match value {
                Value::Bytes(bytes) if bytes.is_part() && self.is_new(value) => {
                    work.through_text(bytes.len())?;
                    &[]
                }
                // What was handed over before holds no part any more. A list whose values
                // are not made yet is one of texts.
                Value::List(list) if !list.0.handed.0.get() && self.is_new(value) => {
                    list.0.values.get().map_or(&[], Vec::as_slice)
                }
                Value::Record(record) if !record.0.handed.0.get() && self.is_new(value) => {
                    &record.0.values
                }
                _ => &[],
            };
            pending.extend(held.iter().filter(|value| match value {
                Value::Bytes(bytes) => bytes.is_part(),
                other => matches!(other, Value::List(_) | Value::Record(_)),
            }));
            next = pending.pop();
        }
        Ok(())
    }

    fn is_new(&mut self, value: &Value) -> bool {
        let place = value.shared_place();
        place.is_none_or(|place| self.seen.insert(place))
    }
}

/// What a run came to, as its host takes it: bytes in it that are a part of others are
/// copied, and count, so that they hold nothing but their own.
#[inline]
pub(crate) fn out_of_a_run(
    came: crate::failure::Fallible<Value>,
    work: &mut Work,
) -> crate::failure::Fallible<Value> {
    if !work.has_parts() {
        return came;
    }
    let held = match &came {
        Ok(value) => value,
        Err(failure) => &failure.result,
    };
    hand_out(std::iter::once(held), work)?;
    came
}

impl Record {
    /// A record with names that it holds together with others, and as many values.
    pub(crate) fn of_names(names: Rc<Names>, values: Vec<Value>) -> Self {
        // The names are of the data, so no message has them.
        debug_assert_eq!(names.all.len(), values.len());
        Self(Rc::new(Fields {
            names: Held::Together(names),
            values,
            handed: Handed::default(),
            counted: Counted::default(),
        }))
    }

    /// The same record, with names that others can hold together with it.
    pub(crate) fn sharing(self) -> Self {
        Self::of_names(self.names(), self.0.values.clone())
    }

    /// A record with the names of this one, and as many values of its own.
    pub(crate) fn like(&self, values: Vec<Value>) -> Self {
        Self::of_names(self.names(), values)
    }

    /// Whether it has these names and no others, in this order.
    pub(crate) fn has_names(&self, names: &Rc<Names>) -> bool {
        match &self.0.names {
            Held::Together(held) if Rc::ptr_eq(held, names) => true,
            held => held.all == names.all,
        }
    }

    /// Whether it holds these names together with others.
    #[cfg(test)]
    pub(crate) fn holds_names(&self, names: &Rc<Names>) -> bool {
        matches!(&self.0.names, Held::Together(held) if Rc::ptr_eq(held, names))
    }

    /// Its names, for others to hold.
    pub(crate) fn names(&self) -> Rc<Names> {
        match &self.0.names {
            Held::Together(names) => names.clone(),
            Held::Alone(names) => Rc::new(names.clone()),
        }
    }

    /// The same, to look at.
    #[inline]
    pub(crate) fn names_held(&self) -> &Names {
        &self.0.names
    }

    /// The values of its fields, in the order of its names.
    pub(crate) fn values_held(&self) -> &[Value] {
        &self.0.values
    }

    /// Says of each field that it was handed over between the run and its host: see
    /// [`Handed`].
    pub(crate) fn hand_over(&self) {
        self.0.values.iter().for_each(Value::hand_over);
    }

    /// The same of what goes from the run to its host: see [`hand_out`].
    #[inline]
    pub(crate) fn hand_out(&self, work: &mut Work) -> crate::failure::Fallible<()> {
        hand_out(self.0.values.iter(), work)
    }

    /// How many fields it has.
    pub fn len(&self) -> usize {
        self.0.names.all.len()
    }

    /// Whether it has no field.
    pub fn is_empty(&self) -> bool {
        self.0.names.all.is_empty()
    }

    /// The value of a field, where the record has it.
    pub fn get(&self, name: &Text) -> Option<&Value> {
        self.0.place(name).map(|at| &self.0.values[at])
    }

    /// The value of a field by the characters of its name. No text is made of them.
    pub fn get_str(&self, name: &str) -> Option<&Value> {
        let at = self.0.names.place_of(name)?;
        Some(&self.0.values[at])
    }

    /// The field at a place in the order in which they were written, where the
    /// record has that many.
    pub(crate) fn field(&self, at: usize) -> Option<(&Text, &Value)> {
        Some((self.0.names.all.get(at)?, self.0.values.get(at)?))
    }

    /// Its fields, in the order in which they were written.
    pub fn iter(&self) -> RecordIter<'_> {
        RecordIter(self.0.names.all.iter().zip(self.0.values.iter()))
    }

    /// Whether this is the only holder of the record, so that it may be changed in place.
    /// A record that was handed over between a run and its host is held by the host.
    pub(crate) fn is_alone(&self) -> bool {
        Rc::strong_count(&self.0) == 1 && !self.0.handed.0.get()
    }

    /// Its fields to change: those of the record itself where this is its only holder,
    /// and those of a record of its own otherwise, which was handed to nobody.
    #[inline]
    fn fields(&mut self) -> &mut Fields {
        let fields = Rc::make_mut(&mut self.0);
        fields.handed.0.set(false);
        fields
    }

    /// Where the record lies, if it has more holders than one.
    fn shared_place(&self) -> Option<usize> {
        (Rc::strong_count(&self.0) > 1).then_some(Rc::as_ptr(&self.0) as usize)
    }

    /// Gives a field a value: the field is changed where the record has it, and added
    /// at the end where it has not. In place where this is the record's only holder,
    /// and in a record of its own otherwise.
    pub fn set(&mut self, name: Text, value: Value) {
        let fields = self.fields();
        match fields.place(&name) {
            Some(at) => fields.values[at] = value,
            None => fields.add(name, value),
        }
    }

    /// Where a field is among the fields, where the record has it.
    pub(crate) fn place(&self, name: &Text) -> Option<usize> {
        self.0.place(name)
    }

    /// The value of the field at a place.
    pub(crate) fn value(&self, at: usize) -> &Value {
        &self.0.values[at]
    }

    /// The value of the field at a place to change: in place where this is the record's
    /// only holder, and in a record of its own otherwise.
    pub(crate) fn value_mut(&mut self, at: usize) -> &mut Value {
        &mut self.fields().values[at]
    }

    /// Adds a field that the record does not have, at its end.
    pub(crate) fn add(&mut self, name: Text, value: Value) {
        self.fields().add(name, value);
    }

    /// The value of a field to change, where the record has it: in place where this is
    /// the record's only holder, and in a record of its own otherwise.
    pub fn change(&mut self, name: &Text) -> Option<&mut Value> {
        let at = self.0.place(name)?;
        Some(&mut self.fields().values[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text takes 40 bytes beside its characters, and what is known of its places stays
    /// while something is put at its end, in a text that nothing else holds.
    #[test]
    fn what_is_known_of_a_text_stays_while_it_grows() {
        assert!(size_of::<Characters>() <= 40);
        let known = |text: &Text| (text.0.marks.ascii(), text.0.places.number());
        let mut text = Text::new("a".repeat(5000));
        assert_eq!(known(&text), (None, None));
        assert_eq!((text.characters(), text.byte_of(4999)), (5000, 4999));
        assert_eq!(known(&text), (Some(true), None));
        text.push_str("b");
        assert_eq!(known(&text), (Some(true), None));
        text.push_str("é");
        assert_eq!(known(&text), (Some(false), None));
        assert_eq!((text.characters(), text.byte_of(5002)), (5002, 5003));
        let before = known(&text);
        assert!(before.1.is_some());
        text.push_str("日");
        assert_eq!(known(&text), before);
        assert_eq!((text.characters(), text.number_of(5003)), (5003, 5002));
        // A copy has none of them yet, and changes nothing of the other.
        let mut other = text.clone();
        other.push_str("c");
        assert_eq!(known(&other), (Some(false), None));
        assert_eq!((other.characters(), text.characters()), (5004, 5003));
        assert_eq!(known(&text), before);
        // Another is put together in place, and is asked anew what it has.
        text.characters_mut().push('d');
        assert_eq!(known(&text), (None, before.1));
        assert_eq!(text.characters(), 5004);
    }

    fn num(number: f64) -> Value {
        Value::num(number).expect("a number that is finite")
    }

    #[test]
    fn a_value_is_16_bytes() {
        assert_eq!(size_of::<Value>(), 16);
        assert_eq!(size_of::<Option<Value>>(), 16);
    }

    #[test]
    fn what_holds() {
        let empty = [
            Value::None,
            Value::bool(false),
            Value::Int(0),
            num(0.0),
            Value::text(""),
            Value::list(Vec::new()),
            Value::Record(Record::default()),
        ];
        assert!(empty.iter().all(|value| !value.holds()));
        let mut record = Record::default();
        record.set("a".into(), Value::None);
        let full = [
            Value::bool(true),
            Value::Int(-1),
            num(0.5),
            Value::text(" "),
            Value::list(vec![Value::None]),
            Value::Record(record),
            Value::Duration(Duration(0)),
            Value::Time(Time(0)),
        ];
        assert!(full.iter().all(Value::holds));
    }

    #[test]
    fn a_num_is_finite_and_has_one_zero() {
        for none in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Num::new(none).is_none());
            assert!(Value::num(none).is_none());
        }
        let zero = Num::new(-0.0).unwrap().get();
        assert!(zero == 0.0 && zero.is_sign_positive());
        assert_eq!(Num::new(-1.5).unwrap().get(), -1.5);
        assert_eq!(Num::new(f64::MAX).unwrap().get(), f64::MAX);
        // The smallest number that is not zero stays what it is.
        assert_eq!(Num::new(-5e-324).unwrap().get(), -5e-324);
    }

    #[test]
    fn values_of_two_kinds_are_not_equal_but_an_int_and_a_num_of_one_size() {
        assert!(Value::Int(2).equals(&num(2.0)));
        assert!(num(2.0).equals(&Value::Int(2)));
        assert!(!Value::Int(2).equals(&num(2.5)));
        assert!(!Value::Int(i64::MAX).equals(&num(i64::MAX as f64)));
        assert!(Value::Int(i64::MIN).equals(&num(i64::MIN as f64)));
        assert!(!Value::Int(0).equals(&Value::bool(false)));
        assert!(!Value::text("1").equals(&Value::Int(1)));
        assert!(!Value::None.equals(&Value::text("")));
        let list =
            |values: &[i64]| Value::list(values.iter().map(|int| Value::Int(*int)).collect());
        assert!(list(&[1, 2]).equals(&list(&[1, 2])));
        assert!(!list(&[1, 2]).equals(&list(&[2, 1])));
        assert!(!list(&[1]).equals(&list(&[1, 1])));
    }

    fn record(fields: &[(&str, i64)]) -> Record {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set((*name).into(), Value::Int(*value));
        }
        record
    }

    #[test]
    fn a_record_keeps_the_order_of_its_fields_and_finds_them_by_name() {
        let mut small = record(&[("b", 1), ("a", 2)]);
        let names = |record: &Record| -> Vec<String> {
            record
                .iter()
                .map(|(name, _)| name.as_str().to_owned())
                .collect()
        };
        assert_eq!(names(&small), ["b", "a"]);
        small.set("b".into(), Value::Int(3));
        small.set("c".into(), Value::Int(4));
        assert_eq!(names(&small), ["b", "a", "c"]);
        assert!(
            small
                .get(&"b".into())
                .is_some_and(|value| value.equals(&Value::Int(3)))
        );
        assert!(small.get_str("z").is_none());
        // With more than a few fields the names are also kept in a table.
        let mut large = Record::default();
        for at in 0..1000 {
            large.set(Text::new(format!("f{at}")), Value::Int(at));
        }
        assert_eq!(large.len(), 1000);
        large.set("f7".into(), Value::Int(-7));
        assert_eq!(large.len(), 1000);
        assert!(
            large
                .get_str("f7")
                .is_some_and(|value| value.equals(&Value::Int(-7)))
        );
        assert!(
            large
                .get(&"f999".into())
                .is_some_and(|value| value.equals(&Value::Int(999)))
        );
        assert!(large.get_str("f1000").is_none());
        assert_eq!(names(&large)[998], "f998");
        // Two records are equal by their fields, in whatever order.
        let (one, other) = (record(&[("a", 1), ("b", 2)]), record(&[("b", 2), ("a", 1)]));
        assert!(Value::Record(one.clone()).equals(&Value::Record(other)));
        assert!(!Value::Record(one).equals(&Value::Record(record(&[("a", 1), ("b", 3)]))));
    }

    #[test]
    fn a_field_is_found_by_its_characters_as_by_a_text_of_them() {
        // Fewer fields than the table of names begins at, as many, and more.
        for fields in [0, 1, FEW - 1, FEW, FEW + 1, 300] {
            let mut record = Record::default();
            for at in 0..fields {
                record.set(Text::new(format!("f{at}")), Value::Int(at as i64));
            }
            for at in 0..fields {
                let name = format!("f{at}");
                let by_text = record.get(&Text::new(name.as_str())).expect("by a text");
                let by_characters = record.get_str(&name).expect("by characters");
                assert!(
                    by_characters.equals(&Value::Int(at as i64)),
                    "{name} of {fields}"
                );
                // It is the one value of the record, and no other that is equal to it.
                assert!(std::ptr::eq(by_text, by_characters), "{name} of {fields}");
            }
            // A name that no field has: none, a part of one, one with more, the next.
            for absent in ["", "f", "g0", "f0 ", &format!("f{fields}")] {
                assert!(record.get_str(absent).is_none(), "{absent:?} of {fields}");
            }
        }
    }

    #[test]
    fn the_fields_of_a_record_are_gone_through_from_either_end() {
        let fields = record(&[("b", 1), ("a", 2), ("c", 3)]);
        let iter = fields.iter();
        assert_eq!(iter.len(), 3);
        let back: Vec<&str> = iter.clone().rev().map(|(name, _)| name.as_str()).collect();
        assert_eq!(back, ["c", "a", "b"]);
        // A record is gone through as it stands, with `for`.
        let mut seen = Vec::new();
        for (name, value) in &fields {
            let wanted = Value::Int(seen.len() as i64 + 1);
            seen.push((name.as_str(), value.equals(&wanted)));
        }
        assert_eq!(seen, [("b", true), ("a", true), ("c", true)]);
        // One from each end, and what is left between them.
        let mut iter = fields.iter();
        let (first, last) = (iter.next().unwrap(), iter.next_back().unwrap());
        assert_eq!(
            (first.0.as_str(), last.0.as_str(), iter.len()),
            ("b", "c", 1)
        );
        // After its end it gives nothing more, from either end.
        assert_eq!(iter.by_ref().count(), 1);
        assert!(iter.next().is_none() && iter.next_back().is_none());
    }

    #[test]
    fn what_is_equal_has_one_hash_and_is_one_key_of_a_table() {
        // The two zeros of a number are one number, and so one key.
        let (zero, minus) = (Num::new(0.0).unwrap(), Num::new(-0.0).unwrap());
        let keys = Keys::default();
        assert_eq!(zero, minus);
        assert_eq!(keys.hash_one(zero), keys.hash_one(minus));
        let mut set = HashSet::default();
        assert!(set.insert((zero, Duration(5), Time(7), Truth::Yes, Kind::Int)));
        assert!(!set.insert((minus, Duration(5), Time(7), Truth::Yes, Kind::Int)));
        assert!(set.insert((minus, Duration(6), Time(7), Truth::Yes, Kind::Int)));
    }

    #[test]
    fn what_has_one_holder_is_changed_in_place_and_what_has_more_is_not() {
        let mut list = List::new(vec![Value::Int(1)]);
        let before = list.as_slice().as_ptr();
        list.change()[0] = Value::Int(2);
        assert_eq!(list.as_slice().as_ptr(), before);
        let held = list.clone();
        assert!(!list.is_alone());
        list.change().push(Value::Int(3));
        assert_eq!((held.len(), list.len()), (1, 2));
        let mut text = Text::new("a");
        let held = text.clone();
        text.push_str("b");
        assert_eq!((held.as_str(), text.as_str()), ("a", "ab"));
        let mut one = record(&[("a", 1)]);
        let held = one.clone();
        one.set("a".into(), Value::Int(2));
        assert!(
            held.get_str("a")
                .is_some_and(|value| value.equals(&Value::Int(1)))
        );
        assert!(
            one.get_str("a")
                .is_some_and(|value| value.equals(&Value::Int(2)))
        );
    }

    #[test]
    fn a_text_that_is_changed_is_found_by_its_new_name() {
        let mut name = Text::new("a");
        let mut large = Record::default();
        for at in 0..20 {
            large.set(Text::new(format!("f{at}")), Value::Int(at));
        }
        large.set(name.clone(), Value::Int(-1));
        // The hash that the text kept was of its old characters.
        name.push_str("b");
        assert!(large.get(&name).is_none());
        assert!(large.get_str("a").is_some());
        large.set(name.clone(), Value::Int(-2));
        assert!(
            large
                .get(&name)
                .is_some_and(|value| value.equals(&Value::Int(-2)))
        );
    }

    #[test]
    fn a_value_from_json() {
        let json = Json::read(r#"{"a": [1, 2.5, "x", null, true], "b": {"c": {}}}"#).unwrap();
        let mut work = Work::new(None, Limits::default());
        let value = Value::of_json(&json, &mut work).unwrap();
        // Two fields, five elements, one field and a text, and the names of three fields.
        assert_eq!(work.units(), 2 + 5 + 1 + 1 + 3);
        let mut small = Work::new(
            None,
            Limits {
                list: 4,
                ..Limits::default()
            },
        );
        assert_eq!(
            Value::of_json(&json, &mut small).unwrap_err().code.as_str(),
            "limit"
        );
        let Value::Record(record) = &value else {
            panic!("{value:?}")
        };
        assert_eq!(record.len(), 2);
        let Some(Value::List(list)) = record.get_str("a") else {
            panic!("{value:?}")
        };
        let kinds: Vec<&str> = list.iter().map(|value| value.kind().as_str()).collect();
        assert_eq!(kinds, ["int", "num", "text", "none", "bool"]);
    }

    /// A list that holds a list, and so on, as deep as asked.
    fn deep(levels: usize) -> Value {
        let mut value = Value::Int(1);
        for level in 0..levels {
            value = if level % 2 == 0 {
                Value::list(vec![value])
            } else {
                let mut record = Record::default();
                record.set("in".into(), value);
                Value::Record(record)
            };
        }
        value
    }

    #[test]
    fn equal_values_have_one_hash() {
        let hash = |value: &Value| {
            value
                .hash_deep(&mut Work::new(None, Limits::default()))
                .unwrap()
        };
        let list =
            |values: &[i64]| Value::list(values.iter().map(|int| Value::Int(*int)).collect());
        assert_eq!(hash(&Value::Int(2)), hash(&num(2.0)));
        assert_eq!(hash(&num(0.0)), hash(&num(-0.0)));
        assert_ne!(hash(&Value::Int(2)), hash(&num(2.5)));
        assert_ne!(hash(&Value::Int(0)), hash(&Value::None));
        assert_ne!(hash(&Value::Int(1)), hash(&Value::bool(true)));
        assert_ne!(hash(&Value::Int(5)), hash(&Value::Duration(Duration(5))));
        assert_eq!(
            hash(&Value::text("ab")),
            hash(&Value::text(String::from("a") + "b"))
        );
        assert_ne!(hash(&Value::text("ab")), hash(&Value::text("ba")));
        assert_eq!(hash(&list(&[1, 2])), hash(&list(&[1, 2])));
        assert_ne!(hash(&list(&[1, 2])), hash(&list(&[2, 1])));
        assert_ne!(hash(&list(&[])), hash(&Value::Record(Record::default())));
        assert_ne!(
            hash(&Value::list(vec![list(&[1]), list(&[])])),
            hash(&Value::list(vec![list(&[]), list(&[1])]))
        );
        // The fields of a record in whatever order.
        let (one, other) = (record(&[("a", 1), ("b", 2)]), record(&[("b", 2), ("a", 1)]));
        assert_eq!(
            hash(&Value::Record(one.clone())),
            hash(&Value::Record(other))
        );
        assert_ne!(
            hash(&Value::Record(one)),
            hash(&Value::Record(record(&[("a", 2), ("b", 1)])))
        );
        // What is counted: each element, and the bytes of each text.
        let mut work = Work::new(None, Limits::default());
        Value::list(vec![Value::text("a".repeat(65)), list(&[1, 2])])
            .hash_deep(&mut work)
            .unwrap();
        assert_eq!(work.units(), 2 + 2 + 2);
    }

    #[test]
    fn a_value_a_million_deep_is_compared_and_let_go() {
        // Either would end the stack of the thread with a call for each level.
        let (one, other) = (deep(1_000_000), deep(1_000_000));
        assert!(one.equals(&other));
        assert!(!one.equals(&deep(999_998)));
        let mut work = Work::new(None, Limits::default());
        assert_eq!(
            one.hash_deep(&mut work).unwrap(),
            other.hash_deep(&mut work).unwrap()
        );
        let held = one.clone();
        drop(one);
        assert!(held.equals(&other));
    }

    #[test]
    fn what_was_handed_over_is_counted_the_same_every_time() {
        let long = "x".repeat(100);
        let value = || {
            let mut inside = Record::default();
            inside.set(Text::new("name"), Value::text(&*long));
            let row = Value::list(vec![Value::Record(inside), Value::Int(1), Value::Int(2)]);
            Value::list(vec![row.clone(), row, Value::text("y")])
        };
        let counted = |value: &Value, units: Option<u64>, limits: Limits| {
            let mut work = Work::new(units, limits);
            let failure = value.count_made(&mut work).err();
            (failure.map(|failure| failure.message.clone()), work.units())
        };
        let of = |text: u64, list: u64| Limits {
            text,
            list,
            ..Limits::default()
        };
        // 3 + 1, and twice 3 + 1 + 2.
        let units = 16;
        let mine = value();
        let handed = value();
        handed.hand_over();
        for limits in [
            of(1000, 1000),
            of(100, 3),
            of(128, 4),
            of(127, 4),
            of(128, 3),
        ] {
            for most in [None, Some(units), Some(units - 1), Some(3), Some(0)] {
                let wanted = counted(&mine, most, limits);
                assert_eq!(wanted.0.is_none(), most.is_none_or(|most| most >= units));
                for _ in 0..3 {
                    assert_eq!(counted(&handed, most, limits), wanted, "{most:?}");
                }
            }
        }
        // A limit that something in it is past, also after it was counted within others.
        for limits in [of(99, 1000), of(1000, 2), of(1, 1)] {
            let wanted = counted(&mine, None, limits);
            assert!(wanted.0.is_some());
            assert_eq!(counted(&handed, None, limits), wanted);
        }
        // One that is changed after that is another.
        let Value::List(mut list) = handed.clone() else {
            unreachable!("it is a list");
        };
        drop(handed);
        list.change().push(Value::Int(3));
        let more = Value::List(list);
        assert_eq!(counted(&more, None, of(1000, 1000)).1, units + 1);
        more.hand_over();
        assert_eq!(counted(&more, None, of(1000, 1000)).1, units + 1);
        assert_eq!(counted(&more, None, of(1000, 1000)).1, units + 1);
    }
}

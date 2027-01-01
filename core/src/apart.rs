//! What goes from one run to another: a use of an action of the file that a host does
//! apart from the run, and the value or the failure that comes back (RFC 0017, "The
//! language: steps", a call for each element with `parallel`).
//!
//! A text, a list and a record are shared by a count of their holders, which is not
//! safe between threads, so no value leaves the thread that made it. What leaves is
//! the value written out: its pieces in a row, each a number or a text of its own. A
//! row holds nothing that anything else holds, so it may be handed to another thread,
//! or written to another process, and the value is made of it again there.
//!
//! The row is flat, since a value may be as deep as a file can make it: it is written
//! out, made again and let go without a call inside a call for each level.
//!
//! A text, a list or a record that the value holds in more than one place is written
//! once, and named where it comes again. So a row is as long as what the value holds
//! in memory, and not as what it would be written as: a list that holds another list
//! twice, thirty times over, is thirty lists and not a thousand million. What is made
//! of the row shares as the value did.
//!
//! For another process the row is written as bytes, and read from them. The bytes are
//! read by the program that wrote them, so their form is no one else's to rely on, but
//! nothing is taken on trust: bytes that are cut short or are not such a row are read
//! as nothing, and no count in them makes room before what it counts has come.

use crate::tables::HashMap;
use std::collections::hash_map::Entry;
use std::ops::Deref;

use crate::about::{About, By};
use crate::failure::{Failure, FailureCode};
use crate::purse::Purse;
use crate::span::Origin;
use crate::value::{Duration, Num, Record, Text, Time, Truth, Value};

/// One piece of a value that is written out, with its text, or with that of the value.
#[derive(Clone, Debug, PartialEq)]
enum Piece<T = Box<str>, B = Box<[u8]>> {
    None,
    Bool(Truth),
    Int(i64),
    Num(Num),
    Duration(Duration),
    Time(Time),
    Text(T),
    Bytes(B),
    /// A list of so many elements, which follow.
    List(usize),
    /// A record of so many fields, which follow: each as its name, and then its value.
    Record(usize),
    /// The name of a field.
    Name(T),
    /// The value that follows has more holders than one: it is kept, under the next
    /// number, for where it comes again.
    Kept,
    /// The value that was kept under this number, once more.
    Again(u32),
}

/// A value written out on its own: it holds nothing that another value holds, and may
/// go where a value may not.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent(Vec<Piece>);

/// What is still to write out.
enum Left<'a> {
    Value(&'a Value),
    Name(&'a Text),
}

/// A list or a record that is being made again, with how many of its elements or its
/// fields are still to come, and the number that it is kept under where it is kept.
enum Open {
    List(Vec<Value>, usize, Option<usize>),
    Record(Record, usize, Option<Text>, Option<usize>),
}

/// Writes a whole number as its eight bytes.
fn put(out: &mut Vec<u8>, number: u64) {
    out.extend_from_slice(&number.to_le_bytes());
}

/// Writes a text as its length and its bytes.
fn put_text(out: &mut Vec<u8>, text: &str) {
    put(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

/// Takes a byte from the front of what is left.
fn take_byte(bytes: &mut &[u8]) -> Option<u8> {
    let (first, rest) = bytes.split_first()?;
    *bytes = rest;
    Some(*first)
}

/// Takes a whole number from the front of what is left.
fn take(bytes: &mut &[u8]) -> Option<u64> {
    let (number, rest) = bytes.split_first_chunk::<8>()?;
    *bytes = rest;
    Some(u64::from_le_bytes(*number))
}

/// Takes a text from the front of what is left.
fn take_text(bytes: &mut &[u8]) -> Option<Box<str>> {
    let length = usize::try_from(take(bytes)?).ok()?;
    let (text, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    std::str::from_utf8(text).ok().map(Into::into)
}

impl<T: AsRef<str>, B: Deref<Target = [u8]>> Piece<T, B> {
    /// Writes the piece as bytes, after what `out` holds. A piece that is bytes itself is
    /// told to `of_bytes`, which costs the others nothing.
    fn write(&self, out: &mut Vec<u8>, of_bytes: impl FnOnce()) {
        match self {
            Self::None => out.push(0),
            Self::Bool(truth) => out.extend([1, *truth as u8]),
            Self::Int(int) => {
                out.push(2);
                put(out, *int as u64);
            }
            Self::Num(num) => {
                out.push(3);
                put(out, num.get().to_bits());
            }
            Self::Duration(duration) => {
                out.push(4);
                put(out, duration.0 as u64);
            }
            Self::Time(time) => {
                out.push(5);
                put(out, time.0 as u64);
            }
            Self::Text(text) => {
                out.push(6);
                put_text(out, text.as_ref());
            }
            Self::List(count) => {
                out.push(7);
                put(out, *count as u64);
            }
            Self::Record(count) => {
                out.push(8);
                put(out, *count as u64);
            }
            Self::Name(name) => {
                out.push(9);
                put_text(out, name.as_ref());
            }
            Self::Bytes(bytes) => {
                of_bytes();
                out.push(12);
                put(out, bytes.len() as u64);
                out.extend_from_slice(bytes);
            }
            Self::Kept => out.push(10),
            Self::Again(number) => {
                out.push(11);
                put(out, u64::from(*number));
            }
        }
    }
}

/// Goes through a value, and gives its pieces in their order. Bytes are lent for the
/// one call, so that no piece holds what has to be let go.
fn pieces_of<'a>(value: &'a Value, mut to: impl FnMut(Piece<&'a str, &[u8]>)) {
    // The numbers of the values that are kept, by where each lies. Only what has more
    // holders than one is looked up: nothing else can come twice.
    let mut kept: HashMap<usize, u32> = HashMap::default();
    let mut left = vec![Left::Value(value)];
    while let Some(next) = left.pop() {
        let value = match next {
            Left::Name(name) => {
                to(Piece::Name(name.as_str()));
                continue;
            }
            Left::Value(value) => value,
        };
        if let Some(place) = value.shared_place() {
            let next = kept.len() as u32;
            match kept.entry(place) {
                Entry::Occupied(number) => {
                    to(Piece::Again(*number.get()));
                    continue;
                }
                Entry::Vacant(free) => {
                    free.insert(next);
                    to(Piece::Kept);
                }
            }
        }
        to(match value {
            Value::None => Piece::None,
            Value::Bool(truth) => Piece::Bool(*truth),
            Value::Int(int) => Piece::Int(*int),
            Value::Num(num) => Piece::Num(*num),
            Value::Duration(duration) => Piece::Duration(*duration),
            Value::Time(time) => Piece::Time(*time),
            Value::Text(text) => Piece::Text(text.as_str()),
            Value::Bytes(bytes) => {
                to(Piece::Bytes(&*bytes.reading()));
                continue;
            }
            Value::List(list) => {
                // The last is put down first, so that the first is taken next.
                left.extend(list.iter().rev().map(Left::Value));
                Piece::List(list.len())
            }
            Value::Record(record) => {
                let from = left.len();
                for (name, value) in record.iter() {
                    left.push(Left::Name(name));
                    left.push(Left::Value(value));
                }
                left[from..].reverse();
                Piece::Record(record.len())
            }
        });
    }
}

impl Sent {
    /// Writes the row as bytes, after what `out` holds.
    pub fn write(&self, out: &mut Vec<u8>) {
        put(out, self.0.len() as u64);
        for piece in &self.0 {
            piece.write(out, || ());
        }
    }

    /// Writes a value as [`Sent::write`] writes what [`Sent::of`] makes of it, to the same
    /// bytes, but without a copy of each text and each name between.
    pub(crate) fn write_of(value: &Value, out: &mut Vec<u8>) -> bool {
        let start = out.len();
        // How many pieces there are is known behind the last.
        put(out, 0);
        let mut count = 0u64;
        let mut has_bytes = false;
        pieces_of(value, |piece| {
            piece.write(out, || has_bytes = true);
            count += 1;
        });
        out[start..start + 8].copy_from_slice(&count.to_le_bytes());
        has_bytes
    }

    /// Reads a row from the front of the bytes, and leaves what follows it. `None`
    /// where the bytes are no row that [`Sent::write`] wrote.
    pub fn read(bytes: &mut &[u8]) -> Option<Self> {
        let count = usize::try_from(take(bytes)?).ok()?;
        // Each piece is a byte at least: a count past what is left is no row.
        if count > bytes.len() {
            return None;
        }
        let mut pieces = Vec::with_capacity(count);
        // How many values the row has kept so far: only those come again.
        let mut kept = 0u64;
        for _ in 0..count {
            pieces.push(match take_byte(bytes)? {
                0 => Piece::None,
                1 => Piece::Bool(match take_byte(bytes)? {
                    0 => Truth::No,
                    1 => Truth::Yes,
                    _ => return None,
                }),
                2 => Piece::Int(take(bytes)? as i64),
                3 => Piece::Num(Num::new(f64::from_bits(take(bytes)?))?),
                4 => Piece::Duration(Duration(take(bytes)? as i64)),
                5 => Piece::Time(Time::at(take(bytes)? as i64)?),
                6 => Piece::Text(take_text(bytes)?),
                7 => Piece::List(usize::try_from(take(bytes)?).ok()?),
                8 => Piece::Record(usize::try_from(take(bytes)?).ok()?),
                9 => Piece::Name(take_text(bytes)?),
                10 => {
                    kept += 1;
                    Piece::Kept
                }
                11 => {
                    let number = take(bytes)?;
                    if number >= kept {
                        return None;
                    }
                    Piece::Again(u32::try_from(number).ok()?)
                }
                12 => {
                    let length = usize::try_from(take(bytes)?).ok()?;
                    let (own, rest) = bytes.split_at_checked(length)?;
                    *bytes = rest;
                    Piece::Bytes(own.into())
                }
                _ => return None,
            });
        }
        Some(Self(pieces))
    }

    /// Writes a value out.
    pub fn of(value: &Value) -> Self {
        let mut pieces = Vec::new();
        pieces_of(value, |piece| {
            pieces.push(match piece {
                Piece::Text(text) => Piece::Text(text.into()),
                Piece::Bytes(bytes) => Piece::Bytes(bytes.into()),
                Piece::Name(name) => Piece::Name(name.into()),
                Piece::None => Piece::None,
                Piece::Bool(truth) => Piece::Bool(truth),
                Piece::Int(int) => Piece::Int(int),
                Piece::Num(num) => Piece::Num(num),
                Piece::Duration(duration) => Piece::Duration(duration),
                Piece::Time(time) => Piece::Time(time),
                Piece::List(count) => Piece::List(count),
                Piece::Record(count) => Piece::Record(count),
                Piece::Kept => Piece::Kept,
                Piece::Again(number) => Piece::Again(number),
            });
        });
        Self(pieces)
    }

    /// What it takes to write the row, or to make the value again, in units of a run.
    pub(crate) fn units(&self) -> u64 {
        let of = |piece: &Piece| match piece {
            Piece::Text(text) | Piece::Name(text) => text.len(),
            Piece::Bytes(bytes) => bytes.len(),
            _ => 0,
        };
        self.0.iter().map(|piece| 1 + of(piece) as u64 / 64).sum()
    }

    /// Makes the value again.
    pub fn into_value(self) -> Value {
        let pieces = self.0.len();
        let mut open: Vec<Open> = Vec::new();
        // The values that are kept, by their numbers: each from when it is whole.
        let mut kept: Vec<Option<Value>> = Vec::new();
        // Whether the value that comes next is kept.
        let mut keeps = false;
        for piece in self.0 {
            // The number under which the value that begins here is kept, if it is.
            let mut number = |kept: &mut Vec<Option<Value>>| {
                std::mem::take(&mut keeps).then(|| {
                    kept.push(None);
                    kept.len() - 1
                })
            };
            let mut value = match piece {
                Piece::None => Value::None,
                Piece::Bool(truth) => Value::Bool(truth),
                Piece::Int(int) => Value::Int(int),
                Piece::Num(num) => Value::Num(num),
                Piece::Duration(duration) => Value::Duration(duration),
                Piece::Time(time) => Value::Time(time),
                Piece::Text(text) => Value::text(String::from(text)),
                Piece::Bytes(bytes) => Value::bytes(bytes),
                Piece::List(0) => Value::list(Vec::new()),
                Piece::Record(0) => Value::Record(Record::default()),
                Piece::List(count) => {
                    // A count that was read makes no more room than a row has pieces.
                    let room = Vec::with_capacity(count.min(pieces));
                    open.push(Open::List(room, count, number(&mut kept)));
                    continue;
                }
                Piece::Record(count) => {
                    let under = number(&mut kept);
                    open.push(Open::Record(Record::default(), count, None, under));
                    continue;
                }
                Piece::Name(name) => {
                    if let Some(Open::Record(_, _, next, _)) = open.last_mut() {
                        *next = Some(Text::new(String::from(name)));
                    }
                    continue;
                }
                Piece::Kept => {
                    keeps = true;
                    continue;
                }
                // One that is not whole yet would hold itself, which no value does:
                // such a row was not written by this crate, and has nothing there.
                Piece::Again(number) => {
                    let again = kept.get(number as usize).cloned().flatten();
                    again.unwrap_or(Value::None)
                }
            };
            // A value that is whole at once is kept here.
            if let Some(under) = number(&mut kept) {
                kept[under] = Some(value.clone());
            }
            // The value is the next of what is open, and what has all of its own is
            // the next of what is open around it.
            loop {
                let full = match open.last_mut() {
                    None => return value,
                    Some(Open::List(values, left, _)) => {
                        values.push(value);
                        *left -= 1;
                        *left == 0
                    }
                    Some(Open::Record(record, left, name, _)) => {
                        record.set(name.take().unwrap_or_else(|| Text::new("")), value);
                        *left -= 1;
                        *left == 0
                    }
                };
                if !full {
                    break;
                }
                let (whole, under) = match open.pop() {
                    Some(Open::List(values, _, under)) => (Value::list(values), under),
                    Some(Open::Record(record, _, _, under)) => (Value::Record(record), under),
                    None => return Value::None,
                };
                if let Some(under) = under {
                    kept[under] = Some(whole.clone());
                }
                value = whole;
            }
        }
        Value::None
    }
}

impl From<&Value> for Sent {
    /// Writes the value out, as [`Sent::of`] does.
    fn from(value: &Value) -> Self {
        Self::of(value)
    }
}

impl From<Sent> for Value {
    /// Makes the value again, as [`Sent::into_value`] does.
    fn from(sent: Sent) -> Self {
        sent.into_value()
    }
}

/// A failure written out on its own, as [`Sent`] is a value.
#[derive(Clone, Debug, PartialEq)]
pub struct SentFailure {
    code: Box<str>,
    message: Box<str>,
    result: Sent,
    is_final: bool,
    at: Option<(Box<str>, u32)>,
    by: By,
    about: Option<Box<About>>,
}

impl SentFailure {
    /// Writes a failure out.
    pub fn of(failure: &Failure) -> Self {
        Self {
            code: failure.code.as_str().into(),
            message: failure.message.as_str().into(),
            result: Sent::of(&failure.result),
            is_final: failure.is_final,
            at: failure.at.as_ref().map(|at| ((*at.file).into(), at.line)),
            by: failure.by,
            about: failure.about.clone(),
        }
    }

    /// Writes the failure as bytes, after what `out` holds.
    pub fn write(&self, out: &mut Vec<u8>) {
        put_text(out, &self.code);
        put_text(out, &self.message);
        self.result.write(out);
        out.push(u8::from(self.is_final));
        match &self.at {
            None => out.push(0),
            Some((file, line)) => {
                out.push(1);
                put_text(out, file);
                put(out, u64::from(*line));
            }
        }
        out.push(self.by as u8);
        // No parts are written as an empty text.
        let about = self.about.as_ref().map(|about| about.to_json());
        put_text(out, about.as_deref().unwrap_or_default());
    }

    /// Reads a failure from the front of the bytes, and leaves what follows it.
    pub fn read(bytes: &mut &[u8]) -> Option<Self> {
        Some(Self {
            code: take_text(bytes)?,
            message: take_text(bytes)?,
            result: Sent::read(bytes)?,
            is_final: take_byte(bytes)? != 0,
            at: match take_byte(bytes)? {
                0 => None,
                _ => Some((take_text(bytes)?, u32::try_from(take(bytes)?).ok()?)),
            },
            by: *By::ALL.get(usize::from(take_byte(bytes)?))?,
            about: match &*take_text(bytes)? {
                "" => None,
                about => Some(Box::new(About::read(about)?)),
            },
        })
    }

    /// Makes the failure again.
    pub fn into_failure(self) -> Box<Failure> {
        let mut failure = Failure::new(FailureCode::named(&self.code), String::from(self.message));
        failure.result = self.result.into_value();
        failure.is_final = self.is_final;
        failure.at = self.at.map(|(file, line)| Origin {
            file: (*file).into(),
            line,
        });
        failure.by = self.by;
        failure.about = self.about;
        failure
    }
}

impl From<&Failure> for SentFailure {
    /// Writes the failure out, as [`SentFailure::of`] does.
    fn from(failure: &Failure) -> Self {
        Self::of(failure)
    }
}

impl From<SentFailure> for Box<Failure> {
    /// Makes the failure again, as [`SentFailure::into_failure`] does.
    fn from(sent: SentFailure) -> Self {
        sent.into_failure()
    }
}

/// A use of an action of the file that a host does apart from the run that asked for
/// it: which action, and its arguments, written out. [`crate::Loaded::start_apart`]
/// begins a run of it, where the same files were loaded at the same place.
#[derive(Clone, Debug, PartialEq)]
pub struct UseApart {
    /// The file that has the action, by its number among those that were loaded
    /// together, and the number of the action in it.
    pub(crate) form: u32,
    pub(crate) action: u32,
    /// How deep the action stands in the run that asked.
    pub(crate) depth: u32,
    /// How many uses of calls for each element go on at a time inside it: its share
    /// of the `parallel` of the place.
    pub(crate) room: u32,
    /// What its parameters are given, in their order.
    pub(crate) given: Vec<Sent>,
    /// What the run and its uses in other threads have together of the units and the calls of
    /// the place, where it limits either.
    pub(crate) purse: Option<Purse>,
}

impl UseApart {
    /// Writes the use as bytes, after what `out` holds. A use that counts together with the
    /// run that asked for it, [`crate::Run::apart_within_limits`], is done in the process of
    /// that run: what is written of it is read as nothing.
    pub fn write(&self, out: &mut Vec<u8>) {
        if self.purse.is_some() {
            put(out, u64::MAX);
            return;
        }
        for number in [self.form, self.action, self.depth, self.room] {
            put(out, u64::from(number));
        }
        put(out, self.given.len() as u64);
        for given in &self.given {
            given.write(out);
        }
    }

    /// Reads a use from the front of the bytes, and leaves what follows it.
    pub fn read(bytes: &mut &[u8]) -> Option<Self> {
        let mut number = || u32::try_from(take(bytes)?).ok();
        let (form, action, depth, room) = (number()?, number()?, number()?, number()?);
        let count = usize::try_from(take(bytes)?).ok()?;
        if count > bytes.len() {
            return None;
        }
        let mut given = Vec::with_capacity(count);
        for _ in 0..count {
            given.push(Sent::read(bytes)?);
        }
        Some(Self {
            form,
            action,
            depth,
            room,
            given,
            purse: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::same;
    use crate::failure::Work;

    fn record(fields: Vec<(&str, Value)>) -> Value {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set(name.into(), value);
        }
        Value::Record(record)
    }

    /// The bytes of a value. They are the same whether its pieces are copied between or not,
    /// and stand behind what was there.
    fn bytes_of(value: &Value) -> Vec<u8> {
        let (mut copied, mut straight) = (b"before".to_vec(), b"before".to_vec());
        Sent::of(value).write(&mut copied);
        Sent::write_of(value, &mut straight);
        assert!(straight == copied, "{value:?}");
        straight.split_off(b"before".len())
    }

    #[test]
    fn a_value_that_is_written_out_is_made_again() {
        let values = vec![
            Value::None,
            Value::bool(true),
            Value::Int(-7),
            Value::num(1.5).unwrap(),
            Value::Duration(Duration(90)),
            Value::text("the ☃"),
            Value::list(vec![]),
            record(vec![]),
            Value::list(vec![Value::Int(1), Value::list(vec![]), Value::text("")]),
            record(vec![
                (
                    "a",
                    Value::list(vec![record(vec![("b", Value::None)]), Value::Int(2)]),
                ),
                ("", record(vec![])),
                ("c d", Value::text("e")),
            ]),
        ];
        let mut all = Vec::new();
        for value in &values {
            let sent = Sent::of(value);
            assert!(
                same(&sent.clone().into_value(), value),
                "{value:?} by {sent:?}"
            );
            // As bytes as well, alone and one after another.
            let bytes = bytes_of(value);
            let mut left = bytes.as_slice();
            assert_eq!(Sent::read(&mut left), Some(sent.clone()));
            assert!(left.is_empty());
            sent.write(&mut all);
            // What is cut short is no row.
            for cut in 0..bytes.len() {
                assert_eq!(Sent::read(&mut &bytes[..cut]), None, "{value:?} at {cut}");
            }
        }
        let mut left = all.as_slice();
        for value in &values {
            let read = Sent::read(&mut left).expect("a row");
            assert!(same(&read.into_value(), value));
        }
        assert!(left.is_empty());
    }

    #[test]
    fn bytes_that_are_no_row_are_read_as_nothing() {
        // A count with nothing after it, a piece of no kind, a number that is none,
        // a time out of its years, and a text that is not UTF-8.
        let mut huge = Vec::new();
        put(&mut huge, u64::MAX);
        let none: [&[u8]; 5] = [
            &huge,
            &[1, 0, 0, 0, 0, 0, 0, 0, 77],
            &[1, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0xf8, 0x7f],
            &[1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0x7f],
            &[1, 0, 0, 0, 0, 0, 0, 0, 6, 1, 0, 0, 0, 0, 0, 0, 0, 0xff],
        ];
        for bytes in none {
            assert_eq!(Sent::read(&mut &bytes[..]), None, "{bytes:?}");
        }
        // A list that says more elements than follow is made with those that do.
        let mut short = Vec::new();
        put(&mut short, 2);
        short.push(7);
        put(&mut short, u64::MAX >> 1);
        short.extend([2, 5, 0, 0, 0, 0, 0, 0, 0]);
        let read = Sent::read(&mut short.as_slice()).expect("a row");
        assert!(same(&read.into_value(), &Value::None));
    }

    #[test]
    fn a_value_and_a_failure_are_written_out_and_made_again_by_the_conversions() {
        let value = Value::list(vec![Value::text("a"), Value::Int(4)]);
        let sent = Sent::from(&value);
        assert_eq!(sent, Sent::of(&value));
        assert!(same(&Value::from(sent), &value));
        let mut failure = Failure::new(FailureCode::NotThere, "the list has no element 4");
        failure.result = Value::Int(3);
        let sent = SentFailure::from(&*failure);
        assert_eq!(sent, SentFailure::of(&failure));
        let again: Box<Failure> = sent.into();
        assert_eq!(again.to_string(), "not_there: the list has no element 4");
        assert!(same(&again.result, &Value::Int(3)));
        assert_eq!((again.by, &again.about), (failure.by, &None));
        // Of a limit it is said who gave it, and of what number.
        let limit = Failure::of_limit("kept", 1024, "a value takes more than that");
        let again = SentFailure::of(&limit).into_failure();
        assert_ne!(limit.by, failure.by);
        assert!(limit.about.is_some());
        assert_eq!((again.by, again.about), (limit.by, limit.about));
    }

    #[test]
    fn a_use_and_a_failure_are_written_as_bytes_and_read() {
        let of = UseApart {
            form: 2,
            action: 7,
            depth: 3,
            room: 16,
            given: vec![Sent::of(&Value::text("a")), Sent::of(&Value::Int(4))],
            purse: None,
        };
        let mut bytes = Vec::new();
        of.write(&mut bytes);
        let mut failure = Failure::new(FailureCode::Other("exit".into()), "it ended with 3");
        failure.result = record(vec![("exit_status", Value::Int(3))]);
        failure.at = Some(Origin {
            file: "a.cotl".into(),
            line: 4,
        });
        let sent = SentFailure::of(&failure);
        sent.write(&mut bytes);
        let mut left = bytes.as_slice();
        assert_eq!(UseApart::read(&mut left), Some(of));
        assert_eq!(SentFailure::read(&mut left), Some(sent));
        assert!(left.is_empty());
        for cut in 0..bytes.len() {
            let mut left = &bytes[..cut];
            let read = UseApart::read(&mut left).and_then(|_| SentFailure::read(&mut left));
            assert_eq!(read, None, "at {cut}");
        }
    }

    #[test]
    fn a_value_a_million_deep_is_written_out_and_made_again() {
        let mut value = Value::list(vec![Value::Int(1)]);
        for _ in 0..1_000_000 {
            value = Value::list(vec![value, Value::None]);
        }
        let again = Sent::read(&mut bytes_of(&value).as_slice()).expect("a row");
        assert!(same(&again.into_value(), &value));
    }

    /// A list that holds the list before it twice, so many times over.
    fn doubled(times: usize) -> Value {
        let mut value = Value::text("a");
        for _ in 0..times {
            value = Value::list(vec![value.clone(), value]);
        }
        value
    }

    #[test]
    fn what_a_value_holds_twice_is_written_once() {
        // Sixty lists, each of the one before it twice: written as a tree that
        // would be more pieces than a machine has bytes.
        let value = doubled(60);
        let sent = Sent::of(&value);
        assert!(sent.0.len() < 400, "{} pieces", sent.0.len());
        let bytes = bytes_of(&value);
        assert!(bytes.len() < 4000, "{} bytes", bytes.len());
        assert_eq!(Sent::read(&mut bytes.as_slice()), Some(sent.clone()));
        // What is made again shares as the value did: it is written out the same.
        let again = sent.clone().into_value();
        assert_eq!(Sent::of(&again).0.len(), sent.0.len());
        // And it is counted once for each list that it holds.
        let mut work = Work::new(Some(10_000), crate::pack::Limits::default());
        assert!(again.count_made_once(&mut work).is_ok());
        assert!(work.units() < 1000, "{}", work.units());
        // A smaller one is the same value, looked at whole.
        let small = doubled(12);
        assert!(same(&Sent::of(&small).into_value(), &small));

        // A text that many places hold is written once as well, and a record keeps
        // what it shares.
        let shared = Value::text("x".repeat(1000));
        let list = Value::list(vec![shared.clone(); 1000]);
        let both = record(vec![("a", list.clone()), ("b", list), ("c", shared)]);
        let bytes = bytes_of(&both);
        assert!(bytes.len() < 20_000, "{} bytes", bytes.len());
        let read = Sent::read(&mut bytes.as_slice()).expect("a row");
        assert!(same(&read.into_value(), &both));
    }

    #[test]
    fn a_row_that_names_what_it_has_not_kept_is_no_row() {
        // A list of two: a text that is kept, and that text again.
        let text = Value::text("a");
        let sent = Sent::of(&Value::list(vec![text.clone(), text]));
        assert_eq!(
            sent.0,
            vec![
                Piece::List(2),
                Piece::Kept,
                Piece::Text("a".into()),
                Piece::Again(0)
            ]
        );
        let mut bytes = Vec::new();
        sent.write(&mut bytes);
        // The number of what comes again, one further than what was kept.
        let at = bytes.len() - 8;
        bytes[at] = 1;
        assert_eq!(Sent::read(&mut bytes.as_slice()), None);
        // A list that names itself has nothing there: no value holds itself.
        let own = Sent(vec![
            Piece::Kept,
            Piece::List(2),
            Piece::Again(0),
            Piece::Int(1),
        ]);
        let made = own.into_value();
        assert!(same(&made, &Value::list(vec![Value::None, Value::Int(1)])));
    }

    #[test]
    fn what_is_written_out_goes_to_another_thread() {
        let mut failure = Failure::new(FailureCode::Other("exit".into()), "it ended with 3");
        failure.result = record(vec![("exit_status", Value::Int(3))]);
        failure.at = Some(Origin {
            file: "a.cotl".into(),
            line: 4,
        });
        let sent = (Sent::of(&Value::text("over")), SentFailure::of(&failure));
        let came = std::thread::spawn(move || {
            let (value, failure) = sent;
            let failure = failure.into_failure();
            (Sent::of(&value.into_value()), SentFailure::of(&failure))
        })
        .join()
        .unwrap();
        assert!(same(&came.0.into_value(), &Value::text("over")));
        assert!(crate::check::same_failure(&came.1.into_failure(), &failure));
    }
}

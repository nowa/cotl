//! What the operators do with values (RFC 0017, "The language: values").
//!
//! Each is a plain function over values. It counts the units that depend on what it is
//! given: the bytes of a text that it goes through or makes, and the elements that it
//! goes through. The unit of the operation itself is counted by what runs it, so that
//! the engine and the reference count one way.
//!
//! A `num` is always a number: an operation that would give one that is none, or one
//! without an end, fails with `out_of_range`. So two equal values stay equal, every
//! two numbers have an order, and every `num` is written as JSON.

use std::cmp::Ordering;
use std::fmt::Write as _;

use crate::about::About;
use crate::bytes::{Bytes, Sought};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short, wrong_kind_of};
use crate::functions::{KindSet, write_hex};
use crate::time::{self, Ahead, Zone};
use crate::value::{Duration, Kind, List, Record, RecordIter, Text, Time, Value};

#[cold]
fn wrong_kind(given: &[&Value], message: String) -> Box<Failure> {
    crate::failure::wrong_kind(given, message)
}

#[cold]
fn not_there(message: String) -> Box<Failure> {
    Failure::by_language(FailureCode::NotThere, message)
}

#[cold]
fn out_of_range(message: &str) -> Box<Failure> {
    Failure::by_language(FailureCode::OutOfRange, message)
}

/// The two kinds of a pair, for a message: `a text and an int`.
fn kinds(a: &Value, b: &Value) -> String {
    format!(
        "{} and {}",
        a.kind().with_article(),
        b.kind().with_article()
    )
}

/// Where a place lies in something of a length: from 0, and from the end when negative.
pub(crate) fn place(at: i64, length: usize) -> Option<usize> {
    let from_start = if at < 0 {
        at.checked_add(i64::try_from(length).ok()?)?
    } else {
        at
    };
    usize::try_from(from_start).ok().filter(|at| *at < length)
}

/// The character of a text at a place, from 0, and from the end when negative.
fn character(text: &str, at: i64) -> Option<char> {
    if text.is_ascii() {
        return place(at, text.len()).map(|at| char::from(text.as_bytes()[at]));
    }
    if at < 0 {
        text.chars()
            .rev()
            .nth(usize::try_from(at.checked_neg()? - 1).ok()?)
    } else {
        text.chars().nth(usize::try_from(at).ok()?)
    }
}

/// The failure of a part that is not there, with the name of the field where the text of
/// the file writes it: `written` says that `key` is of the text.
#[cold]
pub(crate) fn part_not_there(
    failure: Box<Failure>,
    base: &Value,
    key: &Value,
    written: bool,
) -> Box<Failure> {
    match (base, key) {
        (Value::Record(_) | Value::Time(_), Value::Text(name))
            if written && failure.code == FailureCode::NotThere =>
        {
            failure.about(About::named(name.as_str()))
        }
        _ => failure,
    }
}

/// `a[k]` and `a.name`: the field of a record or of a time, or the element of a list or
/// the character of a text at that place.
pub fn index(base: &Value, key: &Value, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    match (base, key) {
        (Value::Record(record), Value::Text(name)) => match record.get(name) {
            Some(value) => Ok(value.clone()),
            None => Err(not_there(format!(
                "the record has no field `{}`",
                in_short(name.as_str())
            ))),
        },
        (Value::List(list), Value::Int(at)) => {
            match place(*at, list.len()).and_then(|at| list.get(at)) {
                Some(value) => Ok(value),
                None => Err(not_there(format!(
                    "the list has {} elements, and none at {at}",
                    list.len()
                ))),
            }
        }
        (Value::Text(text), Value::Int(at)) => {
            work.through_text(text.len())?;
            match character(text.as_str(), *at) {
                Some(character) => Ok(Value::text(character.to_string())),
                None => Err(not_there(format!("the text has no character at {at}"))),
            }
        }
        (Value::Bytes(bytes), Value::Int(at)) => byte_at(bytes, *at),
        (Value::Time(moment), Value::Text(name)) => match time::field(*moment, name.as_str(), zone)
        {
            Some(field) => Ok(Value::Int(field)),
            None => Err(not_there(format!(
                "a time has the fields {}, and no `{}`",
                time::FIELDS.map(|field| format!("`{field}`")).join(", "),
                name.as_str()
            ))),
        },
        (Value::None, _) => Err(not_there("a part of `none` was asked for".to_owned())),
        _ => Err(wrong_kind(
            &[base, key],
            format!(
                "a record has fields by their names, and a list, a text and bytes have places by whole numbers: {} was asked for {}{}",
                base.kind().with_article(),
                key.kind().with_article(),
                match (base, key) {
                    (Value::List(_) | Value::Text(_) | Value::Bytes(_), Value::Text(name))
                        if matches!(name.as_str(), "length" | "size" | "count") =>
                    {
                        ", and `len(x)` gives how many it has"
                    }
                    _ => "",
                }
            ),
        )),
    }
}

/// What is still to compare of two values that hold others.
enum Pair<'a> {
    Lists(std::iter::Zip<std::slice::Iter<'a, Value>, std::slice::Iter<'a, Value>>),
    Records(RecordIter<'a>, &'a Record),
}

/// `a == b`, with what going through the two counts: the shorter of two texts, and each
/// element or field that is compared, up to the first that differs. Two lists or two
/// records of different sizes differ without a look inside them.
#[inline]
pub fn equal(a: &Value, b: &Value, work: &mut Work) -> Fallible<bool> {
    // Two values that hold no others are compared at once, and open nothing.
    match (a, b) {
        (Value::Text(a), Value::Text(b)) => {
            work.through_text(a.len().min(b.len()))?;
            Ok(a == b)
        }
        (Value::Bytes(a), Value::Bytes(b)) => equal_bytes(a, b, work),
        (Value::List(_), Value::List(_)) | (Value::Record(_), Value::Record(_)) => {
            equal_inside(a, b, work)
        }
        _ => Ok(a.same_plain(b)),
    }
}

// What the operators do with bytes is a function of its own for each. Inside the others it
// would make them larger, and each `a + b` of two texts would take more instructions.

/// `a == b` for bytes, which count as two texts do.
#[inline(never)]
fn equal_bytes(a: &Bytes, b: &Bytes, work: &mut Work) -> Fallible<bool> {
    work.through_text(a.len().min(b.len()))?;
    Ok(a == b)
}

/// `bytes[at]`: the byte as a number.
#[inline(never)]
fn byte_at(bytes: &Bytes, at: i64) -> Fallible<Value> {
    match place(at, bytes.len()) {
        Some(at) => Ok(Value::Int(bytes.reading()[at].into())),
        None => Err(not_there(format!(
            "there are {} bytes, and none at {at}",
            bytes.len()
        ))),
    }
}

/// The first place at which a part stands among bytes. What is longer than they are cannot
/// stand there, and is not gone through.
pub(crate) fn place_of_part(part: &[u8], among: &[u8]) -> Option<usize> {
    if part.len() > among.len() {
        return None;
    }
    Sought::new(part).first_in(among, 0)
}

/// `part in bytes`.
#[inline(never)]
fn within_bytes(part: &Bytes, bytes: &Bytes, work: &mut Work) -> Fallible<bool> {
    work.through_text(bytes.len())?;
    Ok(place_of_part(&part.reading(), &bytes.reading()).is_some())
}

/// `bytes starts part`, and `bytes ends part` with `at_end`.
#[inline(never)]
fn starts_bytes(bytes: &Bytes, part: &Bytes, at_end: bool, work: &mut Work) -> Fallible<bool> {
    let Some(from) = bytes.len().checked_sub(part.len()) else {
        return Ok(false);
    };
    work.through_text(part.len())?;
    let from = if at_end { from } else { 0 };
    Ok(bytes.reading()[from..from + part.len()] == *part.reading())
}

/// `a + b` of bytes.
#[inline(never)]
fn add_bytes(a: &Bytes, b: &Bytes, work: &mut Work) -> Fallible<Value> {
    work.make_text(a.len() + b.len())?;
    Ok(Value::bytes([&*a.reading(), &*b.reading()].concat()))
}

/// `set bytes += more`.
#[inline(never)]
fn push_bytes(bytes: &mut Bytes, more: &Bytes, work: &mut Work) -> Fallible<()> {
    let whole = bytes.len() + more.len();
    work.text_fits(whole)?;
    work.through_text(if bytes.is_alone() { more.len() } else { whole })?;
    bytes.push(&more.reading());
    Ok(())
}

/// `a == b` for two lists or two records, with what they hold.
#[inline(never)]
fn equal_inside(a: &Value, b: &Value, work: &mut Work) -> Fallible<bool> {
    // The lists and the records that are open, the outermost first. They are kept
    // here, and not in calls inside one another, so that two values may be as deep as
    // a file can make them.
    let mut open: Vec<Pair<'_>> = Vec::new();
    let (mut a, mut b) = (a, b);
    loop {
        match (a, b) {
            (Value::Text(a), Value::Text(b)) => {
                work.through_text(a.len().min(b.len()))?;
                if a != b {
                    return Ok(false);
                }
            }
            (Value::Bytes(a), Value::Bytes(b)) => {
                if !equal_bytes(a, b, work)? {
                    return Ok(false);
                }
            }
            (Value::List(a), Value::List(b)) => {
                if a.len() != b.len() {
                    return Ok(false);
                }
                open.push(Pair::Lists(a.iter().zip(b.iter())));
            }
            (Value::Record(a), Value::Record(b)) => {
                if a.len() != b.len() {
                    return Ok(false);
                }
                open.push(Pair::Records(a.iter(), b));
            }
            _ => {
                if !a.same_plain(b) {
                    return Ok(false);
                }
            }
        }
        // The next two to compare: of the innermost that still has some.
        loop {
            let next = match open.last_mut() {
                None => return Ok(true),
                Some(Pair::Lists(elements)) => elements.next().map(|(a, b)| (a, Some(b))),
                Some(Pair::Records(fields, other)) => {
                    fields.next().map(|(name, a)| (a, other.get(name)))
                }
            };
            match next {
                None => {
                    open.pop();
                }
                Some((_, None)) => return Ok(false),
                Some((next_a, Some(next_b))) => {
                    work.count(1)?;
                    (a, b) = (next_a, next_b);
                    break;
                }
            }
        }
    }
}

fn as_num(value: &Value) -> f64 {
    match value {
        Value::Int(int) => *int as f64,
        Value::Num(num) => num.get(),
        _ => f64::NAN,
    }
}

/// The order of an `int` and a `num`, by their sizes: no `int` is rounded on the way.
fn int_to_num(int: i64, num: f64) -> Ordering {
    // Past the range of an `int`, the `num` is the larger or the smaller without a look.
    if num >= 2f64.powi(63) {
        return Ordering::Less;
    }
    if num < -(2f64.powi(63)) {
        return Ordering::Greater;
    }
    // Within it, the whole part of the `num` is an `int`, and the rest decides a tie.
    let whole = num.trunc();
    int.cmp(&(whole as i64))
        .then_with(|| 0.0.partial_cmp(&(num - whole)).unwrap_or(Ordering::Equal))
}

/// The order of two values, where they have one: two numbers, two texts by their
/// characters, two durations or two times.
pub(crate) fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    Some(match (a, b) {
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Num(a), Value::Num(b)) => a.cmp(b),
        (Value::Int(int), Value::Num(num)) => int_to_num(*int, num.get()),
        (Value::Num(num), Value::Int(int)) => int_to_num(*int, num.get()).reverse(),
        (Value::Text(a), Value::Text(b)) => a.cmp(b),
        (Value::Duration(a), Value::Duration(b)) => a.cmp(b),
        (Value::Time(a), Value::Time(b)) => a.cmp(b),
        _ => return None,
    })
}

/// The order of two values: of two numbers, two texts by their characters, two
/// durations or two times. It fails when the kinds differ.
pub fn order(a: &Value, b: &Value, work: &mut Work) -> Fallible<Ordering> {
    if let (Value::Text(a), Value::Text(b)) = (a, b) {
        work.through_text(a.len().min(b.len()))?;
    }
    compare(a, b).ok_or_else(|| {
        wrong_kind(&[a, b], format!(
            "two numbers, two texts, two durations or two times have an order, and these are {}",
            kinds(a, b)
        ))
    })
}

/// The first place at which one of these elements is equal to what is sought. Each that is
/// looked at counts one, beside what comparing it counts.
pub(crate) fn first_of(
    sought: &Value,
    among: &[Value],
    work: &mut Work,
) -> Fallible<Option<usize>> {
    match sought {
        Value::Text(sought) => first_text(sought, among, work),
        _ => first_equal(sought, among, work),
    }
}

/// The same of a text, which is compared here.
// Each of its uses holds it: a call takes 29 instructions more for each `in` of a list.
#[inline(always)]
fn first_text(sought: &Text, among: &[Value], work: &mut Work) -> Fallible<Option<usize>> {
    // Where the element stands is reckoned once it is found: one who asks whether it is there
    // counts no places.
    let mut left = among.iter();
    while let Some(element) = left.next() {
        work.count(1)?;
        if let Value::Text(element) = element {
            work.through_text(sought.len().min(element.len()))?;
            if sought == element {
                return Ok(Some(among.len() - left.len() - 1));
            }
        }
    }
    Ok(None)
}

/// The same of any value.
fn first_equal(sought: &Value, among: &[Value], work: &mut Work) -> Fallible<Option<usize>> {
    for (at, element) in among.iter().enumerate() {
        work.count(1)?;
        if equal(sought, element, work)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// `a in b`: whether `a` is an element of the list, a key of the record, or a part of
/// the text.
pub fn within(a: &Value, b: &Value, work: &mut Work) -> Fallible<bool> {
    match (a, b) {
        (Value::Text(a), Value::List(list)) => Ok(first_text(a, list.as_slice(), work)?.is_some()),
        (_, Value::List(list)) => Ok(first_equal(a, list.as_slice(), work)?.is_some()),
        (Value::Text(name), Value::Record(record)) => Ok(record.get(name).is_some()),
        (_, Value::Record(_)) => Ok(false),
        (Value::Text(part), Value::Text(text)) => {
            work.through_text(text.len())?;
            Ok(text.as_str().contains(part.as_str()))
        }
        (Value::Bytes(part), Value::Bytes(bytes)) => within_bytes(part, bytes, work),
        _ => Err(wrong_kind(
            &[a, b],
            format!(
                "`in` asks a list for an element, a record for a key, and a text or bytes for a part of them: {} was asked for {}",
                b.kind().with_article(),
                a.kind().with_article()
            ),
        )),
    }
}

/// `a starts b`, and `a ends b` with `at_end`: whether the text begins or ends with the
/// text, or the list with the list.
pub fn starts(a: &Value, b: &Value, at_end: bool, work: &mut Work) -> Fallible<bool> {
    match (a, b) {
        (Value::Text(text), Value::Text(part)) => {
            work.through_text(text.len().min(part.len()))?;
            Ok(if at_end {
                text.as_str().ends_with(part.as_str())
            } else {
                text.as_str().starts_with(part.as_str())
            })
        }
        (Value::Bytes(bytes), Value::Bytes(part)) => starts_bytes(bytes, part, at_end, work),
        (Value::List(list), Value::List(part)) => {
            let Some(from) = list.len().checked_sub(part.len()) else {
                return Ok(false);
            };
            let same = if at_end {
                &list.as_slice()[from..]
            } else {
                &list.as_slice()[..part.len()]
            };
            for (a, b) in same.iter().zip(part.iter()) {
                work.count(1)?;
                if !equal(a, b, work)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => {
            let word = if at_end { "ends" } else { "starts" };
            Err(wrong_kind(
                &[a, b],
                format!(
                    "`{word}` takes two texts, two lists or bytes on both sides, and these are {}",
                    kinds(a, b)
                ),
            ))
        }
    }
}

/// A pattern with stars, as the right side of `matches` reads a text.
#[derive(Clone, Debug)]
pub struct Stars {
    parts: Vec<Star>,
    /// The length of the pattern, in characters: what the units of a text are
    /// multiplied by.
    length: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Star {
    /// A character that stands for itself.
    One(char),
    /// `?`: one character other than `/`.
    Any,
    /// `*`: any run of characters other than `/`.
    Run,
    /// `**`: any run of characters.
    LongRun,
}

impl Stars {
    /// The pattern that a text is.
    pub fn new(pattern: &str) -> Self {
        let mut parts = Vec::new();
        let mut characters = pattern.chars().peekable();
        let mut length = 0;
        while let Some(character) = characters.next() {
            length += 1;
            parts.push(match character {
                '?' => Star::Any,
                '*' if characters.peek() == Some(&'*') => {
                    while characters.next_if_eq(&'*').is_some() {
                        length += 1;
                    }
                    Star::LongRun
                }
                '*' => Star::Run,
                other => Star::One(other),
            });
        }
        Self { parts, length }
    }

    /// Whether the whole of a text fits the pattern. The units of the text, which are one
    /// for an empty text, are multiplied by the length of the pattern, and the time is at
    /// most in proportion to the one times the other.
    pub fn fits(&self, text: &str, work: &mut Work) -> Fallible<bool> {
        let blocks = (text.len() as u64).div_ceil(64).max(1);
        work.count(blocks.saturating_mul(self.length))?;
        let parts = &self.parts;
        // Every place of the pattern that the text read so far may have reached.
        let mut reached = vec![false; parts.len() + 1];
        let mut next = vec![false; parts.len() + 1];
        // A run takes nothing as well, so the place after it is reached with it.
        let runs = |reached: &mut [bool]| {
            for at in 0..parts.len() {
                if reached[at] && matches!(parts[at], Star::Run | Star::LongRun) {
                    reached[at + 1] = true;
                }
            }
        };
        reached[0] = true;
        runs(&mut reached);
        for character in text.chars() {
            next.fill(false);
            let mut any = false;
            for at in 0..parts.len() {
                if !reached[at] {
                    continue;
                }
                let to = match parts[at] {
                    Star::One(one) if one == character => at + 1,
                    Star::Any if character != '/' => at + 1,
                    Star::Run if character != '/' => at,
                    Star::LongRun => at,
                    _ => continue,
                };
                next[to] = true;
                any = true;
            }
            if !any {
                return Ok(false);
            }
            runs(&mut next);
            std::mem::swap(&mut reached, &mut next);
        }
        Ok(reached[parts.len()])
    }
}

/// `a matches b` with a text on the right: a pattern with stars that the whole of `a`
/// must fit.
pub fn matches_stars(a: &Value, pattern: &Stars, work: &mut Work) -> Fallible<bool> {
    match a {
        Value::Text(text) => pattern.fits(text.as_str(), work),
        other => Err(wrong_kind_of(
            other,
            KindSet::one(Kind::Text),
            format!(
                "`matches` takes a text on its left, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

/// A `num` that an operation gave, where it is a number.
#[inline]
fn num_of(given: f64) -> Fallible<Value> {
    Value::num(given).ok_or_else(|| out_of_range("the number is past what a num holds"))
}

fn duration(micros: Option<i64>) -> Fallible<Value> {
    micros
        .map(|micros| Value::Duration(Duration(micros)))
        .ok_or_else(|| out_of_range("the duration is past what a duration holds"))
}

fn moment(micros: Option<i64>) -> Fallible<Value> {
    micros
        .and_then(Time::at)
        .map(Value::Time)
        .ok_or_else(|| out_of_range("the time is before the year 0000 or after the year 9999"))
}

/// `a + b`: the sum of two numbers; two texts, bytes or two lists joined; a time or a duration
/// moved by a duration.
pub fn add(a: &Value, b: &Value, work: &mut Work) -> Fallible<Value> {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_add(*b)
            .map(Value::Int)
            .ok_or_else(|| out_of_range("the sum is past the range of an int")),
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => {
            num_of(as_num(a) + as_num(b))
        }
        (Value::Text(a), Value::Text(b)) => {
            work.make_text(a.len() + b.len())?;
            let mut joined = String::with_capacity(a.len() + b.len());
            joined.push_str(a.as_str());
            joined.push_str(b.as_str());
            Ok(Value::text(joined))
        }
        (Value::Bytes(a), Value::Bytes(b)) => add_bytes(a, b, work),
        (Value::List(a), Value::List(b)) => {
            work.make_list(a.len() + b.len())?;
            let mut joined = Vec::with_capacity(a.len() + b.len());
            joined.extend(a.iter().cloned());
            joined.extend(b.iter().cloned());
            Ok(Value::list(joined))
        }
        (Value::Duration(a), Value::Duration(b)) => duration(a.0.checked_add(b.0)),
        (Value::Time(a), Value::Duration(b)) | (Value::Duration(b), Value::Time(a)) => {
            moment(a.0.checked_add(b.0))
        }
        _ => Err(wrong_kind(
            &[a, b],
            format!(
                "`+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are {}",
                kinds(a, b)
            ),
        )),
    }
}

/// `set NAME += VALUE`: the value with something put at its end. A text, bytes and a list are
/// changed in place where the name is their only holder. What is added is counted, and
/// the rest of the value only where something else still holds it.
pub fn add_to(target: &mut Value, more: &Value, work: &mut Work) -> Fallible<()> {
    match (&mut *target, more) {
        (Value::Text(text), Value::Text(more)) => {
            let whole = text.len() + more.len();
            work.text_fits(whole)?;
            work.through_text(if text.is_alone() { more.len() } else { whole })?;
            text.push_str(more.as_str());
        }
        (Value::Bytes(bytes), Value::Bytes(more)) => push_bytes(bytes, more, work)?,
        (Value::List(list), Value::List(more)) => {
            let whole = list.len() + more.len();
            work.list_fits(whole)?;
            work.count(if list.is_alone() { more.len() } else { whole } as u64)?;
            list.change().extend(more.iter().cloned());
        }
        _ => *target = add(target, more, work)?,
    }
    Ok(())
}

/// `set NAME[KEY] = VALUE` and `set NAME.FIELD = VALUE`: gives a value another value
/// at one place, which may lie deeper. In a record the field is changed, or added at
/// the end where it is not there; in a list the element must be there. With `add`,
/// what is at the place gets the value at its end, or is added to, and must be there.
/// A list or a record on the way is changed in place where the name is its only
/// holder, and is copied first where something else holds it: its elements are
/// counted then. The places together are one operation, and `+=` is one.
///
/// The places are gone along in a loop, so a value may be as deep as a file can make
/// it.
pub fn put(
    target: &mut Value,
    places: &[Value],
    value: &Value,
    add: bool,
    work: &mut Work,
) -> Fallible<()> {
    work.count(u64::from(!places.is_empty()) + u64::from(add))?;
    let (mut target, mut places) = (target, places);
    loop {
        let Some((place, deeper)) = places.split_first() else {
            if add {
                return add_to(target, value, work);
            }
            *target = value.clone();
            return Ok(());
        };
        target = match (target, place) {
            (Value::Record(record), Value::Text(name)) => {
                if !record.is_alone() {
                    work.count(record.len() as u64)?;
                }
                // The field is looked for once, and changed where it was found.
                let Some(at) = record.place(name) else {
                    if !deeper.is_empty() || add {
                        return Err(not_there(format!(
                            "the record has no field `{}`",
                            in_short(name.as_str())
                        )));
                    }
                    work.list_fits(record.len() + 1)?;
                    record.add(name.clone(), value.clone());
                    return Ok(());
                };
                record.value_mut(at)
            }
            (Value::List(list), Value::Int(at)) => {
                let length = list.len() as i64;
                let from_start = if *at < 0 { at + length } else { *at };
                if from_start < 0 || from_start >= length {
                    return Err(not_there(format!(
                        "the list has {length} elements, and none at the place {at}"
                    )));
                }
                if !list.is_alone() {
                    work.count(list.len() as u64)?;
                }
                &mut list.change()[from_start as usize]
            }
            (Value::None, _) => {
                return Err(not_there(
                    "`none` has no place that `set` could change".to_owned(),
                ));
            }
            (target, place) => {
                return Err(wrong_kind(
                    &[target, place],
                    format!(
                        "`set` changes a field of a record by its name, or an element of a list by its place: these are {}",
                        kinds(target, place)
                    ),
                ));
            }
        };
        places = deeper;
    }
}

/// `a - b`: as in arithmetic. Two times give a duration, and a time or a duration less
/// a duration is moved back by it.
pub fn subtract(a: &Value, b: &Value) -> Fallible<Value> {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_sub(*b)
            .map(Value::Int)
            .ok_or_else(|| out_of_range("the difference is past the range of an int")),
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => {
            num_of(as_num(a) - as_num(b))
        }
        (Value::Time(a), Value::Time(b)) => duration(a.0.checked_sub(b.0)),
        (Value::Time(a), Value::Duration(b)) => moment(a.0.checked_sub(b.0)),
        (Value::Duration(a), Value::Duration(b)) => duration(a.0.checked_sub(b.0)),
        _ => Err(wrong_kind(
            &[a, b],
            format!(
                "`-` takes two numbers, two times, or a time or a duration and a duration: these are {}",
                kinds(a, b)
            ),
        )),
    }
}

/// A number as whole microseconds, where a duration holds it. The half of a microsecond
/// goes away from 0.
fn whole(micros: f64) -> Option<i64> {
    let rounded = micros.round();
    (rounded >= -(2f64.powi(63)) && rounded < 2f64.powi(63)).then_some(rounded as i64)
}

/// A duration times a number.
fn scaled(of: Duration, by: &Value) -> Fallible<Value> {
    duration(match by {
        Value::Int(by) => of.0.checked_mul(*by),
        _ => whole(of.0 as f64 * as_num(by)),
    })
}

/// `a * b`: as in arithmetic. A duration times a number is a duration.
pub fn multiply(a: &Value, b: &Value) -> Fallible<Value> {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => a
            .checked_mul(*b)
            .map(Value::Int)
            .ok_or_else(|| out_of_range("the product is past the range of an int")),
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => {
            num_of(as_num(a) * as_num(b))
        }
        (Value::Duration(of), by @ (Value::Int(_) | Value::Num(_)))
        | (by @ (Value::Int(_) | Value::Num(_)), Value::Duration(of)) => scaled(*of, by),
        _ => Err(wrong_kind(
            &[a, b],
            format!(
                "`*` takes two numbers, or a duration and a number: these are {}",
                kinds(a, b)
            ),
        )),
    }
}

/// `a / b`: a `num`. A duration divided by a number is a duration, and a duration
/// divided by a duration is a `num`. A division by 0 fails.
pub fn divide(a: &Value, b: &Value) -> Fallible<Value> {
    let by_zero = || out_of_range("a division by 0");
    match (a, b) {
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => match as_num(b) {
            0.0 => Err(by_zero()),
            by => num_of(as_num(a) / by),
        },
        (Value::Duration(of), Value::Int(_) | Value::Num(_)) => match as_num(b) {
            0.0 => Err(by_zero()),
            by => duration(whole(of.0 as f64 / by)),
        },
        (Value::Duration(a), Value::Duration(b)) => match b.0 {
            0 => Err(by_zero()),
            by => num_of(a.0 as f64 / by as f64),
        },
        _ => Err(wrong_kind(
            &[a, b],
            format!(
                "`/` takes two numbers, a duration and a number, or two durations: these are {}",
                kinds(a, b)
            ),
        )),
    }
}

/// `a % b` of two ints, and none where `b` is 0.
#[inline]
pub(crate) fn rest_of_ints(a: i64, b: i64) -> Option<i64> {
    if b == 0 {
        return None;
    }
    // The least `int` divided by -1 leaves nothing.
    let rest = a.checked_rem(b).unwrap_or(0);
    Some(if rest != 0 && (rest < 0) != (b < 0) {
        rest + b
    } else {
        rest
    })
}

/// `a % b`: what a division leaves, with the sign of what divides: `-1 % 5` is 4, so
/// that a place in a ring is found for a number below 0 as for one above.
pub fn remainder(a: &Value, b: &Value) -> Fallible<Value> {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => match rest_of_ints(*a, *b) {
            Some(rest) => Ok(Value::Int(rest)),
            None => Err(out_of_range("a division by 0")),
        },
        (Value::Int(_) | Value::Num(_), Value::Int(_) | Value::Num(_)) => {
            let (a, b) = (as_num(a), as_num(b));
            if b == 0.0 {
                return Err(out_of_range("a division by 0"));
            }
            let rest = a % b;
            num_of(if rest != 0.0 && (rest < 0.0) != (b < 0.0) {
                rest + b
            } else {
                rest
            })
        }
        _ => Err(wrong_kind(
            &[a, b],
            format!("`%` takes two numbers, and these are {}", kinds(a, b)),
        )),
    }
}

/// `-a`: a number or a duration with the other sign.
pub fn negative(a: &Value) -> Fallible<Value> {
    match a {
        Value::Int(int) => int
            .checked_neg()
            .map(Value::Int)
            .ok_or_else(|| out_of_range("the least int has no int of the other sign")),
        Value::Num(num) => num_of(-num.get()),
        Value::Duration(of) => duration(of.0.checked_neg()),
        other => Err(wrong_kind_of(
            other,
            KindSet::NUMBER.with(KindSet::one(Kind::Duration)),
            format!(
                "`-` before a value takes a number or a duration, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

/// The list that a search, a list or a record that is built, or a `for` goes through.
pub fn elements<'a>(list: &'a Value, what: &str) -> Fallible<&'a List> {
    match list {
        Value::List(list) => Ok(list),
        other => Err(wrong_kind_of(
            other,
            KindSet::one(Kind::List),
            format!(
                "{what} goes through a list, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

/// How many digits a `num` has after its point when all of it is written out. A `num`
/// is a whole number times a power of 2, and the lowest bit that is set in it decides.
pub(crate) fn digits_after_point(num: f64) -> usize {
    let bits = num.to_bits();
    let (exponent, fraction) = (((bits >> 52) & 0x7ff) as i64, bits & ((1 << 52) - 1));
    let (whole, power) = if exponent == 0 {
        (fraction, -1074)
    } else {
        (fraction | 1 << 52, exponent - 1075)
    };
    let lowest = power + i64::from(whole.trailing_zeros());
    usize::try_from(-lowest).unwrap_or(0)
}

/// The digits of a number that is not below 0, and the power of ten of the first of
/// them: the fewest digits that are read back as the same number, of those the nearest
/// to it, and of two that are as near the one whose last digit is even. Every language
/// that writes a number so agrees on all of this but the last, which the standard
/// library decides otherwise.
pub(crate) fn shortest(given: f64) -> (String, i32) {
    let written = format!("{given:e}");
    let (digits, power) = written.split_once('e').unwrap_or((&written, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let mut digits: String = digits.chars().filter(|digit| *digit != '.').collect();
    // Two shortest ones are as near where the number, written out whole, has one digit
    // more than they have, and that digit is 5. A number with so few digits has few
    // after its point and is not large, so the others are not written out.
    let after_point = digits_after_point(given);
    if after_point <= 26 && given < 1e40 {
        let whole = format!("{given:.after_point$}");
        let all: String = whole.chars().filter(|digit| *digit != '.').collect();
        let all = all.trim_start_matches('0').trim_end_matches('0');
        if all.len() == digits.len() + 1 && all.ends_with('5') {
            let below = &all[..digits.len()];
            let last = below.as_bytes()[below.len() - 1];
            let even = if last.is_multiple_of(2) {
                Some(below.to_owned())
            } else if last == b'9' {
                // The one above would be shorter, and it was not taken.
                None
            } else {
                let mut above = below.as_bytes().to_vec();
                above[below.len() - 1] += 1;
                String::from_utf8(above).ok()
            };
            // At a power of 2 the numbers below lie closer, and one of the two may be
            // read back as another number.
            let reads_back = |digits: &str| {
                let written = format!("{}.{}e{power}", &digits[..1], &digits[1..]);
                written.parse::<f64>() == Ok(given)
            };
            if let Some(even) = even.filter(|even| *even != digits && reads_back(even)) {
                digits = even;
            }
        }
    }
    (digits, power)
}

/// Writes a `num` in the fewest digits that are read back as the same `num`, laid out
/// as ECMAScript lays a number out, and with a point where it is whole: all of its
/// digits from 0.000001 up to 1e21, as `3.0` and `0.00001`, and an exponent outside
/// that, as `1e+21` and `1.5e-7`.
pub(crate) fn write_num(given: f64, out: &mut String) {
    let (digits, power) = shortest(given.abs());
    let (first, rest) = digits.split_at(1);
    if given < 0.0 {
        out.push('-');
    }
    match power {
        0..=20 => {
            // The digits before the point, with zeros where the number has no more.
            let before = power as usize;
            out.push_str(first);
            out.push_str(&rest[..before.min(rest.len())]);
            out.extend(std::iter::repeat_n('0', before.saturating_sub(rest.len())));
            out.push('.');
            out.push_str(
                rest.get(before..)
                    .filter(|after| !after.is_empty())
                    .unwrap_or("0"),
            );
        }
        -6..=-1 => {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', power.unsigned_abs() as usize - 1));
            out.push_str(first);
            out.push_str(rest);
        }
        _ => {
            out.push_str(first);
            if !rest.is_empty() {
                out.push('.');
                out.push_str(rest);
            }
            let _ = write!(out, "e{}{}", if power < 0 { '-' } else { '+' }, power.abs());
        }
    }
}

/// Writes a duration as the language writes one: in the largest of its units of which
/// it is a whole number, as `90m` and `1500ms`, and with a point where it has a part of
/// a millisecond.
pub(crate) fn write_duration(given: Duration, out: &mut String) {
    let micros = given.0;
    let units = [
        ("d", Duration::DAY),
        ("h", Duration::HOUR),
        ("m", Duration::MINUTE),
        ("s", Duration::SECOND),
        ("ms", Duration::MILLISECOND),
    ];
    if micros == 0 {
        out.push_str("0s");
    } else if let Some((unit, size)) = units.iter().find(|(_, size)| micros % size == 0) {
        let _ = write!(out, "{}{unit}", micros / size);
    } else {
        let (size, sign) = (micros.unsigned_abs(), if micros < 0 { "-" } else { "" });
        let part = format!("{:03}", size % 1000);
        let _ = write!(
            out,
            "{sign}{}.{}ms",
            size / 1000,
            part.trim_end_matches('0')
        );
    }
}

/// Writes a whole number in decimal.
pub(crate) fn write_int(int: i64, out: &mut String) {
    let mut left = int.unsigned_abs();
    let mut digits = ['0'; 20];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = char::from(b'0' + (left % 10) as u8);
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if int < 0 {
        out.push('-');
    }
    out.extend(&digits[at..]);
}

/// Writes a value as text, as `f"{x}"` and `text(x)` give it: a text as it is, a
/// number in decimal, `true` and `false`, a duration as the language writes one, and a
/// time as RFC 3339 writes it in the zone of the host. A list, a record and `none`
/// fail: `json.text` writes them. Bytes fail too: what writes them says how.
pub fn show(value: &Value, zone: &dyn Zone, out: &mut String) -> Fallible<()> {
    match value {
        Value::Text(text) => out.push_str(text.as_str()),
        Value::Int(int) => write_int(*int, out),
        Value::Num(num) => write_num(num.get(), out),
        Value::Bool(_) => out.push_str(if value.holds() { "true" } else { "false" }),
        Value::Duration(given) => write_duration(*given, out),
        Value::Time(moment) => time::write(*moment, zone, out),
        // The same bytes are written in several ways, and the author says which.
        Value::Bytes(_) => {
            return Err(wrong_kind_of(
                value,
                KindSet::SHOWN,
                "bytes are not written as text: `utf8.decode`, `hex.encode` or `base64.encode` gives a text of them".to_owned(),
            ));
        }
        Value::None | Value::List(_) | Value::Record(_) => {
            return Err(wrong_kind_of(
                value,
                KindSet::SHOWN,
                format!(
                    "{} is not written as text: `json.text` writes it, and `??` or `or` gives a text in the place of `none`",
                    value.kind().with_article()
                ),
            ));
        }
    }
    Ok(())
}

/// Puts white space before each later line of what stands in a text from `begins` on, as a
/// text block does for a value of several lines. An empty line gets none.
pub(crate) fn align(out: &mut String, begins: usize, white: &str, work: &Work) -> Fallible<()> {
    let (_, lines) = out[begins..].split_once('\n').unwrap_or_default();
    let held = |line: &&str| !matches!(*line, "" | "\n");
    // A short value may have as many lines as a text has room for: they are counted first.
    let many = lines.split_inclusive('\n').filter(held).count();
    if many == 0 {
        return Ok(());
    }
    let long = (out.len() as u64).saturating_add((many as u64).saturating_mul(white.len() as u64));
    work.text_fits(usize::try_from(long).unwrap_or(usize::MAX))?;
    let lines = lines.to_owned();
    out.truncate(out.len() - lines.len());
    out.reserve(lines.len() + many * white.len());
    for line in lines.split_inclusive('\n') {
        if held(&line) {
            out.push_str(white);
        }
        out.push_str(line);
    }
    Ok(())
}

/// Writes a value as a file writes one, so that what is written, read as a value,
/// gives the value again: `none`, a text in double quotes with its escapes, a list in
/// square brackets and a record in braces. A time has no written form of its own and
/// is the use of `time.parse` that gives it, in UTC, and a `num` too large or too
/// small to be written in decimal is the use of `num` on its text.
///
/// What is written is one line, and has no character that a terminal acts on: a
/// control character of a text is written by its number.
pub fn write(value: &Value, out: &mut String) {
    write_most(value, out, usize::MAX);
}

/// A list or a record that is being written, with the number of its next element.
enum Writing<'v> {
    List(&'v List, usize),
    Record(&'v Record, usize),
}

/// Writes a value as [`write()`] does, up to so many bytes: a value that is longer is
/// cut there, and `…` stands for the rest of it. Whether the value was written whole.
///
/// A value whose parts are held more than once is as long as all that it holds,
/// which may be more than any memory: what writes a value that a file made, for a
/// person to read, gives a number here.
pub fn write_most(value: &Value, out: &mut String, most: usize) -> bool {
    let begins = out.len();
    // The lists and the records that are open, the outermost first. They are kept
    // here, and not in calls inside one another, so that a value may be as deep as a
    // file can make it.
    let mut open: Vec<Writing<'_>> = Vec::new();
    let mut value = value;
    loop {
        match value {
            Value::List(list) => {
                out.push('[');
                open.push(Writing::List(list, 0));
            }
            Value::Record(record) => {
                out.push('{');
                open.push(Writing::Record(record, 0));
            }
            // No more is written of bytes than is looked at.
            Value::Bytes(bytes) => write_bytes(bytes, most, out),
            plain => write_plain(plain, out),
        }
        // The next value to write: of the innermost that still has some.
        loop {
            if out.len() - begins > most {
                let mut cut = begins + most;
                while !out.is_char_boundary(cut) {
                    cut -= 1;
                }
                out.truncate(cut);
                out.push('…');
                return false;
            }
            match open.last_mut() {
                None => return true,
                Some(Writing::List(list, at)) => {
                    let list = *list;
                    if *at >= list.len() {
                        out.push(']');
                        open.pop();
                        continue;
                    }
                    if *at > 0 {
                        out.push_str(", ");
                    }
                    *at += 1;
                    // A text is written where it lies: a list of parts makes no
                    // text for it, and none for its others.
                    if let Some(text) = list.text_at(*at - 1) {
                        write_text(text, out);
                        continue;
                    }
                    let Some(element) = list.as_slice().get(*at - 1) else {
                        continue;
                    };
                    value = element;
                    break;
                }
                Some(Writing::Record(record, at)) => {
                    let record = *record;
                    let Some((name, field)) = record.field(*at) else {
                        out.push('}');
                        open.pop();
                        continue;
                    };
                    if *at > 0 {
                        out.push_str(", ");
                    }
                    *at += 1;
                    write_name(name.as_str(), out);
                    out.push_str(": ");
                    value = field;
                    break;
                }
            }
        }
    }
}

/// Writes a value that holds no others.
fn write_plain(value: &Value, out: &mut String) {
    match value {
        Value::None => out.push_str("none"),
        Value::Bool(_) => out.push_str(if value.holds() { "true" } else { "false" }),
        Value::Int(int) => {
            let _ = write!(out, "{int}");
        }
        Value::Num(num) => {
            let mut decimal = String::new();
            write_num(num.get(), &mut decimal);
            if decimal.contains('e') {
                let _ = write!(out, "num(\"{decimal}\")");
            } else {
                out.push_str(&decimal);
            }
        }
        Value::Duration(given) => write_duration(*given, out),
        Value::Time(moment) => {
            out.push_str("time.parse(\"");
            time::write(*moment, &Ahead(0), out);
            out.push_str("\")");
        }
        Value::Text(text) => write_text(text.as_str(), out),
        Value::Bytes(bytes) => write_bytes(bytes, usize::MAX, out),
        Value::List(_) | Value::Record(_) => {}
    }
}

/// Bytes in hexadecimal digits, as `x"89504e47"`: more than `most` of them where there are
/// more, and then not all.
fn write_bytes(bytes: &Bytes, most: usize, out: &mut String) {
    let bytes = bytes.reading();
    out.push_str("x\"");
    write_hex(&bytes[..bytes.len().min((most / 2).saturating_add(1))], out);
    out.push('"');
}

/// The name of a field, in quotes where it is no plain word.
pub(crate) fn write_name(name: &str, out: &mut String) {
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if plain {
        out.push_str(name);
    } else {
        write_text(name, out);
    }
}

/// A field of what stands before it: `.name`, or `["a name"]` where it is no plain word.
pub(crate) fn write_field(name: &str, out: &mut String) {
    let before = out.len();
    out.push('.');
    write_name(name, out);
    if out[before + 1..].starts_with('"') {
        out.replace_range(before..=before, "[");
        out.push(']');
    }
}

/// A text in double quotes, with the escapes that the reader knows.
fn write_text(text: &str, out: &mut String) {
    out.push('"');
    write_inside(text, false, out);
    out.push('"');
}

/// What stands between the quotes of a text, or of an `f"…"`, in which a brace that is
/// a character of the text is written twice.
pub(crate) fn write_inside(text: &str, with_values: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '{' if with_values => out.push_str("{{"),
            '}' if with_values => out.push_str("}}"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Limits;

    fn free() -> Work {
        Work::new(None, Limits::default())
    }

    fn num(number: f64) -> Value {
        Value::num(number).expect("a number that is finite")
    }

    fn text(text: &str) -> Value {
        Value::text(text)
    }

    fn texts(of: &[&str]) -> Value {
        Value::list(of.iter().map(|one| text(one)).collect())
    }

    fn ints(of: &[i64]) -> Value {
        Value::list(of.iter().map(|one| Value::Int(*one)).collect())
    }

    fn record(fields: &[(&str, Value)]) -> Value {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set((*name).into(), value.clone());
        }
        Value::Record(record)
    }

    fn minutes(of: i64) -> Value {
        Value::Duration(Duration(of * Duration::MINUTE))
    }

    fn code<T: std::fmt::Debug>(failed: Fallible<T>) -> String {
        failed.expect_err("a failure").code.as_str().to_owned()
    }

    fn same(a: &Value, b: &Value) -> bool {
        equal(a, b, &mut free()).unwrap()
    }

    /// The length of a list is a field in other languages.
    #[test]
    fn a_length_that_is_asked_for_as_a_field_names_the_function() {
        let (zone, mut work) = (Ahead(0), free());
        let mut said = |base: &Value, key: Value| {
            let failed = index(base, &key, &zone, &mut work).expect_err("a failure");
            (failed.code.as_str().to_owned(), failed.message)
        };
        for name in ["length", "size", "count"] {
            for (base, kind) in [(ints(&[1, 2]), "a list"), (text("ab"), "a text")] {
                let (code, message) = said(&base, text(name));
                assert_eq!(code, "wrong_kind");
                let end =
                    format!(": {kind} was asked for a text, and `len(x)` gives how many it has");
                assert!(message.ends_with(&end), "{message}");
            }
        }
        // Another name, and a value that has no length or has fields of its own.
        for (base, key) in [
            (ints(&[1, 2]), text("width")),
            (Value::Int(1), text("length")),
            (record(&[]), text("length")),
            (record(&[]), Value::Int(0)),
        ] {
            let (_, message) = said(&base, key);
            assert!(!message.contains("len(x)"), "{message}");
        }
    }

    #[test]
    fn a_field_an_element_and_a_character() {
        let (zone, mut work) = (Ahead(0), free());
        let mut at = |base: &Value, key: Value| index(base, &key, &zone, &mut work);
        let job = texts(&["zsh", "nvim"]);
        assert!(same(&at(&job, Value::Int(0)).unwrap(), &text("zsh")));
        assert!(same(&at(&job, Value::Int(-1)).unwrap(), &text("nvim")));
        assert_eq!(code(at(&job, Value::Int(5))), "not_there");
        assert_eq!(code(at(&job, Value::Int(-3))), "not_there");
        assert_eq!(code(at(&job, Value::Int(i64::MIN))), "not_there");
        assert_eq!(code(at(&job, text("first"))), "wrong_kind");
        let event = record(&[("session", Value::Int(3))]);
        assert!(same(&at(&event, text("session")).unwrap(), &Value::Int(3)));
        assert_eq!(code(at(&event, text("pane"))), "not_there");
        assert_eq!(code(at(&event, Value::Int(0))), "wrong_kind");
        assert!(same(
            &at(&text("naïve"), Value::Int(2)).unwrap(),
            &text("ï")
        ));
        assert!(same(
            &at(&text("naïve"), Value::Int(-1)).unwrap(),
            &text("e")
        ));
        assert!(same(&at(&text("abc"), Value::Int(-3)).unwrap(), &text("a")));
        assert_eq!(code(at(&text("naïve"), Value::Int(5))), "not_there");
        assert_eq!(code(at(&text("abc"), Value::Int(-4))), "not_there");
        assert_eq!(code(at(&Value::None, text("a"))), "not_there");
        assert_eq!(code(at(&Value::Int(1), Value::Int(0))), "wrong_kind");
        let moment = Value::Time(Time(0));
        assert!(same(&at(&moment, text("year")).unwrap(), &Value::Int(1970)));
        assert!(same(&at(&moment, text("weekday")).unwrap(), &Value::Int(4)));
        assert_eq!(code(at(&moment, text("zone"))), "not_there");
    }

    #[test]
    fn what_is_equal() {
        assert!(same(&Value::Int(2), &num(2.0)));
        assert!(!same(&Value::Int(1), &Value::bool(true)));
        assert!(!same(&text(""), &Value::None));
        assert!(same(
            &minutes(60),
            &Value::Duration(Duration(Duration::HOUR))
        ));
        let one = record(&[("a", ints(&[1, 2])), ("b", text("x"))]);
        let other = record(&[("b", text("x")), ("a", ints(&[1, 2]))]);
        assert!(same(&one, &other));
        assert!(!same(
            &one,
            &record(&[("a", ints(&[1, 3])), ("b", text("x"))])
        ));
        assert!(!same(
            &one,
            &record(&[("a", ints(&[1, 2])), ("c", text("x"))])
        ));
        assert!(!same(&ints(&[1, 2]), &ints(&[1, 2, 3])));
        assert!(same(
            &Value::list(vec![one.clone(), ints(&[])]),
            &Value::list(vec![other, ints(&[])])
        ));
        // What is counted: the shorter of two texts, and each element that is compared.
        let mut work = free();
        equal(&text(&"a".repeat(65)), &text(&"a".repeat(200)), &mut work).unwrap();
        assert_eq!(work.units(), 2);
        let mut work = free();
        assert!(!equal(&ints(&[1, 2, 3, 4]), &ints(&[1, 9, 3, 4]), &mut work).unwrap());
        assert_eq!(work.units(), 2);
        let mut work = Work::new(Some(3), Limits::default());
        assert_eq!(
            code(equal(&ints(&[1, 2, 3, 4]), &ints(&[1, 2, 3, 4]), &mut work)),
            "limit"
        );
    }

    #[test]
    fn the_order_of_two_values() {
        let mut work = free();
        let mut order = |a: &Value, b: &Value| order(a, b, &mut work);
        assert_eq!(order(&Value::Int(1), &num(1.5)).unwrap(), Ordering::Less);
        assert_eq!(order(&num(2.0), &Value::Int(2)).unwrap(), Ordering::Equal);
        // An `int` that a `num` cannot hold exactly is not rounded on the way.
        assert_eq!(
            order(&Value::Int(i64::MAX), &num(i64::MAX as f64)).unwrap(),
            Ordering::Less
        );
        assert_eq!(
            order(
                &Value::Int(9_007_199_254_740_993),
                &num(9_007_199_254_740_992.0)
            )
            .unwrap(),
            Ordering::Greater
        );
        assert_eq!(order(&num(-0.5), &Value::Int(0)).unwrap(), Ordering::Less);
        assert_eq!(order(&Value::Int(-1), &num(-0.5)).unwrap(), Ordering::Less);
        assert_eq!(order(&text("a"), &text("b")).unwrap(), Ordering::Less);
        assert_eq!(order(&text("Z"), &text("a")).unwrap(), Ordering::Less);
        assert_eq!(order(&text("ab"), &text("a")).unwrap(), Ordering::Greater);
        assert_eq!(order(&minutes(1), &minutes(2)).unwrap(), Ordering::Less);
        assert_eq!(
            order(&Value::Time(Time(5)), &Value::Time(Time(5))).unwrap(),
            Ordering::Equal
        );
        assert_eq!(code(order(&text("1"), &Value::Int(1))), "wrong_kind");
        assert_eq!(code(order(&Value::None, &Value::None)), "not_there");
        assert_eq!(code(order(&minutes(1), &Value::Int(60))), "wrong_kind");
        assert_eq!(code(order(&ints(&[1]), &ints(&[2]))), "wrong_kind");
    }

    #[test]
    fn what_is_in_what_and_what_begins_with_what() {
        let mut work = free();
        let job = texts(&["zsh", "nvim"]);
        assert!(within(&text("nvim"), &job, &mut work).unwrap());
        assert!(!within(&text("vim"), &job, &mut work).unwrap());
        assert!(within(&text("vim"), &text("nvim"), &mut work).unwrap());
        assert!(within(&text(""), &text(""), &mut work).unwrap());
        assert!(within(&num(2.0), &ints(&[1, 2]), &mut work).unwrap());
        let event = record(&[("session", Value::Int(3))]);
        assert!(within(&text("session"), &event, &mut work).unwrap());
        assert!(!within(&text("pane"), &event, &mut work).unwrap());
        assert!(!within(&Value::Int(3), &event, &mut work).unwrap());
        assert_eq!(
            code(within(&Value::Int(1), &text("1"), &mut work)),
            "wrong_kind"
        );
        assert_eq!(
            code(within(&text("a"), &Value::None, &mut work)),
            "not_there"
        );
        let folder = text("/srv/app/api");
        assert!(starts(&folder, &text("/srv/"), false, &mut work).unwrap());
        assert!(!starts(&folder, &text("/srv/"), true, &mut work).unwrap());
        assert!(starts(&folder, &text("api"), true, &mut work).unwrap());
        assert!(starts(&folder, &text(""), false, &mut work).unwrap());
        let words = texts(&["git", "push", "-f"]);
        assert!(starts(&words, &texts(&["git", "push"]), false, &mut work).unwrap());
        assert!(!starts(&words, &texts(&["git", "pull"]), false, &mut work).unwrap());
        assert!(starts(&words, &texts(&["push", "-f"]), true, &mut work).unwrap());
        assert!(
            !starts(
                &words,
                &texts(&["a", "git", "push", "-f"]),
                false,
                &mut work
            )
            .unwrap()
        );
        assert!(starts(&words, &texts(&[]), true, &mut work).unwrap());
        assert_eq!(
            code(starts(&folder, &words, false, &mut work)),
            "wrong_kind"
        );
    }

    #[test]
    fn a_pattern_with_stars() {
        let fits = |text: &str, pattern: &str| Stars::new(pattern).fits(text, &mut free()).unwrap();
        assert!(fits("/srv/app/api", "/srv/*/api"));
        assert!(!fits("/srv/app/api", "/srv/*"));
        assert!(fits("/srv/app/api", "/srv/**"));
        assert!(fits("/srv/app/api", "**/api"));
        assert!(fits("/srv/app/api", "/srv/a?p/*"));
        assert!(!fits("/srv/app/api", "/srv?app/api"));
        assert!(!fits("/srv/app/api", "/srv/app"));
        assert!(!fits("/srv/app", "/srv/app/api"));
        assert!(fits("", ""));
        assert!(fits("", "*"));
        assert!(fits("", "**"));
        assert!(!fits("", "?"));
        assert!(!fits("a", ""));
        assert!(fits("main.rs", "*.rs"));
        assert!(!fits("src/main.rs", "*.rs"));
        assert!(fits("src/main.rs", "**.rs"));
        assert!(fits("src/a/b/main.rs", "src/**/*.rs"));
        assert!(fits("naïve", "na?ve"));
        assert!(fits("a*b", "a*b"));
        assert!(fits("aXbXb", "a*b"));
        assert!(fits("abcabcabd", "*abd"));
        assert!(fits("a/b", "a***b"));
        // The units of the text, times the length of the pattern.
        let mut work = free();
        Stars::new("/srv/***")
            .fits(&"a".repeat(130), &mut work)
            .unwrap();
        assert_eq!(work.units(), 3 * 8);
        assert_eq!(
            code(matches_stars(&Value::Int(1), &Stars::new("*"), &mut free())),
            "wrong_kind"
        );
        // A text of many stars is read in time in proportion to the two lengths.
        let (long, stars) = ("a".repeat(20_000), "*a".repeat(500));
        assert!(Stars::new(&stars).fits(&long, &mut free()).unwrap());
        assert!(!Stars::new(&(stars + "b")).fits(&long, &mut free()).unwrap());
    }

    #[test]
    fn sums_and_what_is_past_the_range() {
        let mut work = free();
        assert!(same(
            &add(&Value::Int(1), &Value::Int(2), &mut work).unwrap(),
            &Value::Int(3)
        ));
        assert_eq!(
            add(&Value::Int(1), &num(0.5), &mut work)
                .unwrap()
                .kind()
                .as_str(),
            "num"
        );
        assert_eq!(
            code(add(&Value::Int(i64::MAX), &Value::Int(1), &mut work)),
            "out_of_range"
        );
        assert_eq!(
            code(add(&num(f64::MAX), &num(f64::MAX), &mut work)),
            "out_of_range"
        );
        assert!(same(
            &add(&text("a"), &text("b"), &mut work).unwrap(),
            &text("ab")
        ));
        assert!(same(
            &add(&ints(&[1]), &ints(&[2]), &mut work).unwrap(),
            &ints(&[1, 2])
        ));
        assert_eq!(
            code(add(&text("a"), &Value::Int(1), &mut work)),
            "wrong_kind"
        );
        assert_eq!(
            code(add(&Value::None, &Value::None, &mut work)),
            "not_there"
        );
        assert!(same(
            &add(&minutes(30), &minutes(30), &mut work).unwrap(),
            &minutes(60)
        ));
        let later = add(&Value::Time(Time(0)), &minutes(1), &mut work).unwrap();
        assert!(same(&later, &Value::Time(Time(Duration::MINUTE))));
        assert!(same(
            &add(&minutes(1), &Value::Time(Time(0)), &mut work).unwrap(),
            &later
        ));
        assert_eq!(
            code(add(&Value::Time(Time::LAST), &minutes(1), &mut work)),
            "out_of_range"
        );
        assert_eq!(
            code(add(&Value::Time(Time(0)), &Value::Time(Time(0)), &mut work)),
            "wrong_kind"
        );
        assert!(same(
            &subtract(&later, &Value::Time(Time(0))).unwrap(),
            &minutes(1)
        ));
        assert!(same(
            &subtract(&later, &minutes(1)).unwrap(),
            &Value::Time(Time(0))
        ));
        assert!(same(
            &subtract(&minutes(3), &minutes(1)).unwrap(),
            &minutes(2)
        ));
        assert_eq!(
            code(subtract(&Value::Int(i64::MIN), &Value::Int(1))),
            "out_of_range"
        );
        assert_eq!(code(subtract(&minutes(1), &later)), "wrong_kind");
        assert_eq!(code(subtract(&text("ab"), &text("b"))), "wrong_kind");
        // A text and a list over the limit of the place.
        let mut small = Work::new(
            None,
            Limits {
                text: 4,
                list: 3,
                ..Limits::default()
            },
        );
        assert!(add(&text("ab"), &text("cd"), &mut small).is_ok());
        assert_eq!(code(add(&text("ab"), &text("cde"), &mut small)), "limit");
        assert_eq!(
            code(add(&ints(&[1, 2]), &ints(&[3, 4]), &mut small)),
            "limit"
        );
    }

    #[test]
    fn products_and_divisions() {
        assert!(same(
            &multiply(&Value::Int(2), &minutes(30)).unwrap(),
            &Value::Duration(Duration(Duration::HOUR))
        ));
        assert!(same(
            &multiply(&minutes(30), &num(0.5)).unwrap(),
            &minutes(15)
        ));
        assert!(same(
            &multiply(&Value::Int(6), &Value::Int(7)).unwrap(),
            &Value::Int(42)
        ));
        assert_eq!(
            multiply(&Value::Int(6), &num(0.5)).unwrap().kind().as_str(),
            "num"
        );
        assert_eq!(
            code(multiply(&Value::Int(i64::MAX), &Value::Int(2))),
            "out_of_range"
        );
        assert_eq!(code(multiply(&num(1e200), &num(1e200))), "out_of_range");
        assert_eq!(code(multiply(&minutes(1), &minutes(1))), "wrong_kind");
        assert_eq!(
            code(multiply(
                &minutes(i64::MAX / Duration::MINUTE),
                &Value::Int(2)
            )),
            "out_of_range"
        );
        assert_eq!(code(multiply(&minutes(1), &num(1e300))), "out_of_range");
        assert_eq!(code(multiply(&text("a"), &Value::Int(3))), "wrong_kind");
        // `/` gives a `num`, whatever it divides.
        let half = divide(&Value::Int(6), &Value::Int(2)).unwrap();
        assert!(matches!(half, Value::Num(num) if num.get() == 3.0));
        assert!(same(
            &divide(&minutes(60), &Value::Int(4)).unwrap(),
            &minutes(15)
        ));
        assert!(
            matches!(divide(&minutes(90), &minutes(60)).unwrap(), Value::Num(num) if num.get() == 1.5)
        );
        assert_eq!(code(divide(&Value::Int(1), &Value::Int(0))), "out_of_range");
        assert_eq!(code(divide(&num(1.0), &num(-0.0))), "out_of_range");
        assert_eq!(code(divide(&minutes(1), &Value::Int(0))), "out_of_range");
        assert_eq!(
            code(divide(&minutes(1), &Value::Duration(Duration(0)))),
            "out_of_range"
        );
        assert_eq!(code(divide(&Value::Int(1), &minutes(1))), "wrong_kind");
        assert_eq!(code(divide(&minutes(1), &num(1e-300))), "out_of_range");
        // What a division leaves has the sign of what divides.
        let rest = |a: i64, b: i64| remainder(&Value::Int(a), &Value::Int(b));
        assert!(same(&rest(7, 5).unwrap(), &Value::Int(2)));
        assert!(same(&rest(-1, 5).unwrap(), &Value::Int(4)));
        assert!(same(&rest(1, -5).unwrap(), &Value::Int(-4)));
        assert!(same(&rest(-7, -5).unwrap(), &Value::Int(-2)));
        assert!(same(&rest(10, 5).unwrap(), &Value::Int(0)));
        assert!(same(&rest(i64::MIN, -1).unwrap(), &Value::Int(0)));
        assert_eq!(code(rest(1, 0)), "out_of_range");
        assert!(
            matches!(remainder(&num(-0.5), &Value::Int(2)).unwrap(), Value::Num(num) if num.get() == 1.5)
        );
        assert_eq!(code(remainder(&num(1.0), &num(0.0))), "out_of_range");
        assert_eq!(code(remainder(&minutes(1), &Value::Int(2))), "wrong_kind");
        assert!(same(&negative(&Value::Int(3)).unwrap(), &Value::Int(-3)));
        assert!(same(&negative(&minutes(3)).unwrap(), &minutes(-3)));
        assert_eq!(code(negative(&Value::Int(i64::MIN))), "out_of_range");
        assert_eq!(code(negative(&text("a"))), "wrong_kind");
    }

    #[test]
    fn something_put_at_the_end_of_a_value() {
        // With one holder the value is changed in place, and what is added is counted.
        let mut work = free();
        let mut log = text(&"a".repeat(640));
        add_to(&mut log, &text("b"), &mut work).unwrap();
        assert_eq!(work.units(), 1);
        // With another holder the whole is counted, and the other keeps what it had.
        let held = log.clone();
        add_to(&mut log, &text("c"), &mut work).unwrap();
        assert_eq!(work.units(), 1 + 11);
        let (Value::Text(held), Value::Text(log)) = (&held, &log) else {
            panic!()
        };
        assert_eq!((held.len(), log.len()), (641, 642));
        let mut work = free();
        let mut done = ints(&[1, 2, 3]);
        add_to(&mut done, &ints(&[4]), &mut work).unwrap();
        assert_eq!(work.units(), 1);
        let held = done.clone();
        add_to(&mut done, &ints(&[5]), &mut work).unwrap();
        assert_eq!(work.units(), 1 + 5);
        assert!(same(&held, &ints(&[1, 2, 3, 4])) && same(&done, &ints(&[1, 2, 3, 4, 5])));
        // A number is added to, and another kind fails as `+` does.
        let mut total = Value::Int(1);
        add_to(&mut total, &Value::Int(2), &mut work).unwrap();
        assert!(same(&total, &Value::Int(3)));
        assert_eq!(
            code(add_to(&mut total, &text("a"), &mut work)),
            "wrong_kind"
        );
        assert!(same(&total, &Value::Int(3)));
        // The limit is of the whole text, however little is added.
        let mut small = Work::new(
            None,
            Limits {
                text: 4,
                list: 3,
                ..Limits::default()
            },
        );
        let mut full = text("abcd");
        assert_eq!(code(add_to(&mut full, &text("e"), &mut small)), "limit");
        let mut full = ints(&[1, 2, 3]);
        assert_eq!(code(add_to(&mut full, &ints(&[4]), &mut small)), "limit");
        assert!(same(&full, &ints(&[1, 2, 3])));
    }

    #[test]
    fn a_num_is_laid_out_as_another_language_lays_it_out() {
        use crate::json::Json;
        let mut compared = 0;
        for line in include_str!("../tests/nums.jsonl").lines() {
            let case = Json::read(line).expect(line);
            let (Some(Json::Text(bits)), Some(Json::Text(theirs))) =
                (case.get("bits"), case.get("text"))
            else {
                panic!("{line}")
            };
            let number = f64::from_bits(u64::from_str_radix(bits, 16).expect(line));
            let mut ours = String::new();
            write_num(number, &mut ours);
            // A whole number keeps its point here, and is written without one there.
            let whole = !theirs.contains(['.', 'e']);
            let wanted = if whole {
                format!("{theirs}.0")
            } else {
                theirs.clone()
            };
            assert_eq!(ours, wanted, "{bits}");
            assert_eq!(ours.parse::<f64>().unwrap(), number, "{bits}");
            compared += 1;
        }
        assert_eq!(compared, 5582);
    }

    #[test]
    fn a_value_written_as_text() {
        let shown = |value: Value| {
            let mut out = String::new();
            show(&value, &Ahead(8 * 3600), &mut out).map(|()| out)
        };
        assert_eq!(shown(text("a b")).unwrap(), "a b");
        assert_eq!(shown(Value::Int(-12)).unwrap(), "-12");
        assert_eq!(shown(Value::bool(true)).unwrap(), "true");
        assert_eq!(shown(Value::bool(false)).unwrap(), "false");
        // A `num` keeps its point, and is read back as what it was.
        for (number, written) in [
            (3.0, "3.0"),
            (0.5, "0.5"),
            (-0.0, "0.0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e15, "1000000000000000.0"),
            (123_456_789.25, "123456789.25"),
            (-2.5, "-2.5"),
            (120.0, "120.0"),
            (1.25e3, "1250.0"),
            (0.1, "0.1"),
            (0.001_25, "0.00125"),
            // All of its digits from 0.000001 up to 1e21, and an exponent outside that.
            (0.000_01, "0.00001"),
            (0.000_001, "0.000001"),
            (0.000_001_5, "0.0000015"),
            (-0.000_001, "-0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (9.999_999e-7, "9.999999e-7"),
            (-1.5e-7, "-1.5e-7"),
            (5e-324, "5e-324"),
            (1e16, "10000000000000000.0"),
            (1e20, "100000000000000000000.0"),
            (123_456_789_012_345_680_000.0, "123456789012345680000.0"),
            (999_999_999_999_999_900_000.0, "999999999999999900000.0"),
            (1e21, "1e+21"),
            (-1.5e21, "-1.5e+21"),
            (1e300, "1e+300"),
            (f64::MAX, "1.7976931348623157e+308"),
        ] {
            assert_eq!(shown(num(number)).unwrap(), written);
            assert_eq!(written.parse::<f64>().unwrap(), number);
        }
        for (micros, written) in [
            (0, "0s"),
            (Duration::HOUR, "1h"),
            (90 * Duration::MINUTE, "90m"),
            (36 * Duration::HOUR, "36h"),
            (2 * Duration::DAY, "2d"),
            (1_500_000, "1500ms"),
            (-5 * Duration::MINUTE, "-5m"),
            (1_500, "1.5ms"),
            (-1, "-0.001ms"),
            (333_333, "333.333ms"),
        ] {
            assert_eq!(shown(Value::Duration(Duration(micros))).unwrap(), written);
        }
        assert_eq!(
            shown(Value::Time(Time(0))).unwrap(),
            "1970-01-01T08:00:00+08:00"
        );
        assert_eq!(code(shown(Value::None)), "not_there");
        assert_eq!(code(shown(ints(&[1]))), "wrong_kind");
        assert_eq!(code(shown(record(&[]))), "wrong_kind");
    }
}

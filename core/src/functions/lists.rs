//! The functions of lists and of records: `min`, `max`, `sum`, `sort`, `reverse`,
//! `unique`, `flat`, `range`, `keys`, `values`, `merge` and `group`.
//!
//! Where a function takes `by`, it works on a list of keys, one for each element: the
//! values of the field that `by` names, or what the function that was written there gave
//! for each element, which is computed before this is used. So nothing here calls back
//! into what runs a file.

use std::cmp::Ordering;

use super::given::{Given, push};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::gathered::Seen;
use crate::ops;
use crate::time::Zone;
use crate::value::{FieldAt, List, Names, Record, Text, Value};

/// The keys that `by` gives for the elements of a list: `None` where there is no `by`,
/// so that each element is its own key.
pub(super) enum Keys<'a> {
    /// The elements themselves.
    Own,
    /// What a function gave for each element.
    Given(&'a List),
    /// The values of a field of each element, by its name: `"user.id"`.
    Field(Vec<Value>),
}

impl<'a> Keys<'a> {
    /// The keys of a use: those that were computed for it, or those that the argument
    /// `by` at a place names.
    pub(super) fn of(
        given: &Given<'a>,
        list: &List,
        by: usize,
        computed: Option<&'a List>,
        zone: &dyn Zone,
        work: &mut Work,
    ) -> Fallible<Self> {
        if let Some(keys) = computed {
            if keys.len() != list.len() {
                return Err(given.fail(
                    FailureCode::WrongKind,
                    "there is not one key for each element",
                ));
            }
            return Ok(Self::Given(keys));
        }
        match given.value(by) {
            Value::None => Ok(Self::Own),
            Value::Text(field) => {
                // Each name, with where the elements before had it.
                let names: Vec<(Text, FieldAt)> = (field.as_str().split('.'))
                    .map(|name| (Text::new(name), FieldAt::default()))
                    .collect();
                let mut keys = Vec::with_capacity(list.len());
                for element in list {
                    work.count(1)?;
                    let mut key = element.clone();
                    for (name, last) in &names {
                        let found = match &key {
                            Value::Record(record) => record.get_at(name, last).cloned(),
                            _ => None,
                        };
                        key = match found {
                            Some(value) => value,
                            None => ops::index(&key, &Value::Text(name.clone()), zone, work)?,
                        };
                    }
                    keys.push(key);
                }
                Ok(Self::Field(keys))
            }
            _ => Err(given.wrong(by, "the name of a field, or a function")),
        }
    }

    fn of_list<'s>(&'s self, list: &'s List) -> &'s [Value] {
        match self {
            Self::Own => list.as_slice(),
            Self::Given(keys) => keys.as_slice(),
            Self::Field(keys) => keys,
        }
    }
}

/// What has an order among its own: numbers, texts, durations and times.
fn ordered(value: &Value) -> Option<u8> {
    match value {
        Value::Int(_) | Value::Num(_) => Some(0),
        Value::Text(_) => Some(1),
        Value::Duration(_) => Some(2),
        Value::Time(_) => Some(3),
        _ => None,
    }
}

/// Fails unless every key has an order with every other, and counts going through
/// them so many times: each key, and the bytes of each text.
fn all_ordered(given: &Given<'_>, keys: &[Value], times: u64, work: &mut Work) -> Fallible<()> {
    let mut first: Option<&Value> = None;
    for key in keys {
        let bytes = if let Value::Text(text) = key {
            text.len()
        } else {
            0
        };
        work.count(times.saturating_mul(1 + (bytes as u64).div_ceil(64)))?;
        let message = match (ordered(key), first) {
            (None, _) => format!(
                "{} {} no order: numbers, texts, durations and times have one among their own",
                key.kind().with_article(),
                if matches!(key, Value::Bytes(_)) {
                    "have"
                } else {
                    "has"
                }
            ),
            (class, Some(first)) if class != ordered(first) => format!(
                "the list holds {} and {}, which have no order with one another",
                first.kind().with_article(),
                key.kind().with_article()
            ),
            _ => {
                first = first.or(Some(key));
                continue;
            }
        };
        return Err(given.fail(FailureCode::WrongKind, &message));
    }
    Ok(())
}

fn before(a: &Value, b: &Value) -> Ordering {
    ops::compare(a, b).unwrap_or(Ordering::Equal)
}

/// `min` and `max`: the least or the greatest element, or the element whose key is. Of
/// several, the first.
pub(super) fn least(
    given: &Given<'_>,
    computed: Option<&List>,
    greatest: bool,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    let list = given.list(0)?;
    let keys = Keys::of(given, list, 1, computed, zone, work)?;
    let keys = keys.of_list(list);
    all_ordered(given, keys, 1, work)?;
    let mut best: Option<usize> = None;
    for (at, key) in keys.iter().enumerate() {
        let better = best.is_none_or(|best| {
            let order = before(key, &keys[best]);
            if greatest {
                order == Ordering::Greater
            } else {
                order == Ordering::Less
            }
        });
        if better {
            best = Some(at);
        }
    }
    match best {
        Some(at) => Ok(list.as_slice()[at].clone()),
        None => Err(given.fail(FailureCode::NotThere, "the list is empty")),
    }
}

/// `clamp`: a value where it lies from `low` to `high`, and else the nearer of the two.
///
/// The three are compared as they are, and what is given is made a `num` behind that, where
/// one of them is: an `int` past 2^53 may be nearest to a `num` that is another number.
pub(super) fn clamp(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let takes = "a number, a text, a duration or a time";
    let of = [0, 1, 2].map(|at| given.value(at));
    for (at, value) in of.iter().enumerate() {
        if ordered(value).is_none() {
            return Err(given.wrong(at, takes));
        }
    }
    let [x, low, high] = of;
    for other in [low, high] {
        if ordered(x) != ordered(other) {
            return Err(given.fail(
                FailureCode::WrongKind,
                &format!(
                    "{} and {} have no order with one another",
                    x.kind().with_article(),
                    other.kind().with_article()
                ),
            ));
        }
    }
    if let (Value::Text(x), Value::Text(low), Value::Text(high)) = (x, low, high) {
        work.through_text(x.len().max(low.len()).max(high.len()))?;
    }
    if before(low, high) == Ordering::Greater {
        return Err(given.fail(
            FailureCode::OutOfRange,
            "`low` is above `high`, so nothing lies between them",
        ));
    }
    let nearest = if before(x, low) == Ordering::Less {
        low
    } else if before(x, high) == Ordering::Greater {
        high
    } else {
        x
    };
    match nearest {
        Value::Int(int) if of.iter().any(|value| matches!(value, Value::Num(_))) => {
            // Each `int` is in the range of a `num`.
            Value::num(*int as f64)
                .ok_or_else(|| given.fail(FailureCode::OutOfRange, "the number is past its range"))
        }
        nearest => Ok(nearest.clone()),
    }
}

pub(super) fn sum(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    let mut sum = Value::Int(0);
    for element in list {
        work.count(1)?;
        if !matches!(element, Value::Int(_) | Value::Num(_)) {
            return Err(given.fail(
                FailureCode::WrongKind,
                &format!(
                    "the list holds {}, and a sum is of numbers",
                    element.kind().with_article()
                ),
            ));
        }
        sum = ops::add(&sum, element, work)?;
    }
    Ok(sum)
}

/// `sort`: the list in the order of its elements or of their keys, the greatest first
/// with `down`. Elements whose keys are equal keep the order that they had.
pub(super) fn sort(
    given: &Given<'_>,
    computed: Option<&List>,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    let list = given.list(0)?;
    let down = given.value(2).holds();
    let keys = Keys::of(given, list, 1, computed, zone, work)?;
    let keys = keys.of_list(list);
    // A sort compares each element about as many times as its count has binary digits.
    let times = u64::from(usize::BITS - list.len().saturating_sub(1).leading_zeros()).max(1);
    all_ordered(given, keys, times, work)?;
    let in_order = |order: Ordering| if down { order.reverse() } else { order };
    let elements = list.as_slice();
    // Whole numbers, durations and times are sorted by the numbers that they are. All keys
    // are of one kind here, or of the two kinds of number.
    let whole = |key: &Value| match key {
        Value::Int(number) => Some(*number),
        Value::Duration(length) => Some(length.0),
        Value::Time(moment) => Some(moment.0),
        _ => None,
    };
    let with_number = keys.iter().zip(elements);
    let with_number = with_number.map(|(key, element)| Some((whole(key)?, element)));
    let sorted = if let Some(mut all) = with_number.collect::<Option<Vec<_>>>() {
        all.sort_by(|(a, _), (b, _)| in_order(a.cmp(b)));
        all.into_iter()
            .map(|(_, element)| element.clone())
            .collect()
    } else {
        let mut all: Vec<_> = keys.iter().zip(elements).collect();
        all.sort_by(|(a, _), (b, _)| in_order(before(a, b)));
        all.into_iter()
            .map(|(_, element)| element.clone())
            .collect()
    };
    Ok(Value::list(sorted))
}

pub(super) fn reverse(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    work.make_list(list.len())?;
    Ok(Value::list(list.iter().rev().cloned().collect()))
}

/// `unique`: the list without the elements that are equal to an earlier one, or whose
/// key is.
pub(super) fn unique(
    given: &Given<'_>,
    computed: Option<&List>,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    let list = given.list(0)?;
    let keys = Keys::of(given, list, 1, computed, zone, work)?;
    let keys = keys.of_list(list);
    let (mut seen, mut firsts, mut kept) = (Seen::default(), Vec::new(), Vec::new());
    for (element, key) in list.iter().zip(keys) {
        work.count(1)?;
        if seen.place(key, &firsts, work)?.1 {
            firsts.push(key);
            kept.push(element.clone());
        }
    }
    Ok(Value::list(kept))
}

/// `entries`: a list of `{key, value}`, one for each field of a record, in the order
/// of the fields.
pub(super) fn entries(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let record = given.record(0)?;
    work.make_list(record.len())?;
    work.count(record.len() as u64)?;
    let names = Names::of(["key", "value"].map(Text::from));
    let entries = record.iter().map(|(name, value)| {
        let values = vec![Value::Text(name.clone()), value.clone()];
        Value::Record(Record::of_names(names.clone(), values))
    });
    Ok(Value::list(entries.collect()))
}

/// `group`: a list of `{key, items}`, in the order in which each key first came.
pub(super) fn group(
    given: &Given<'_>,
    computed: Option<&List>,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    let list = given.list(0)?;
    if computed.is_none() && matches!(given.value(1), Value::None) {
        return Err(given.wrong(1, "the name of a field, or a function"));
    }
    let keys = Keys::of(given, list, 1, computed, zone, work)?;
    let keys = keys.of_list(list);
    let (mut seen, mut firsts, mut groups) =
        (Seen::default(), Vec::new(), Vec::<Vec<Value>>::new());
    for (element, key) in list.iter().zip(keys) {
        work.count(1)?;
        let (at, new) = seen.place(key, &firsts, work)?;
        if new {
            firsts.push(key);
            groups.push(Vec::new());
        }
        groups[at].push(element.clone());
    }
    let names = Names::of(["key", "items"].map(Text::from));
    let groups = firsts.into_iter().zip(groups).map(|(key, items)| {
        let values = vec![key.clone(), Value::list(items)];
        Value::Record(Record::of_names(names.clone(), values))
    });
    Ok(Value::list(groups.collect()))
}

pub(super) fn flat(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    let mut opened = Vec::new();
    for element in list {
        match element {
            Value::List(inner) => {
                work.list_fits(opened.len() + inner.len())?;
                work.count(1 + inner.len() as u64)?;
                opened.extend(inner.iter().cloned());
            }
            other => push(&mut opened, other.clone(), work)?,
        }
    }
    Ok(Value::list(opened))
}

/// The whole numbers that `range` gives. A loop that is written over a `range` counts them
/// itself, and no list of them is made.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Numbers {
    pub(crate) from: i64,
    pub(crate) step: i64,
    pub(crate) count: usize,
}

impl Numbers {
    /// What `range` is given, held to what it takes. It counts what the list of them counts,
    /// and fails where that has more elements than a list may have.
    pub(super) fn of(given: &Given<'_>, work: &mut Work) -> Fallible<Self> {
        let (from, to) = match given.may_int(1)? {
            Some(to) => (given.int(0)?, to),
            None => (0, given.int(0)?),
        };
        let step = given.may_int(2)?.unwrap_or(1);
        if step == 0 {
            return Err(given.fail(FailureCode::OutOfRange, "a step of 0 comes nowhere"));
        }
        let count = if (from < to) == (step > 0) {
            from.abs_diff(to).div_ceil(step.unsigned_abs())
        } else {
            0
        };
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        work.make_list(count)?;
        Ok(Self { from, step, count })
    }

    /// The number at a place that is less than their count: it is an `int`, though what is
    /// computed on the way to it may be past one.
    pub(crate) const fn at(&self, place: usize) -> i64 {
        self.from.wrapping_add(self.step.wrapping_mul(place as i64))
    }

    /// The list of them.
    pub(crate) fn listed(&self) -> List {
        List::new((0..self.count).map(|at| Value::Int(self.at(at))).collect())
    }
}

/// `range(to)` and `range(from, to, step?)`: the whole numbers from one up to another,
/// or down to it with a step below 0, the last left out.
pub(super) fn range(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::List(Numbers::of(given, work)?.listed()))
}

pub(super) fn keys(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let record = given.record(0)?;
    work.make_list(record.len())?;
    Ok(Value::list(
        record
            .iter()
            .map(|(name, _)| Value::Text(name.clone()))
            .collect(),
    ))
}

pub(super) fn values(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let record = given.record(0)?;
    work.make_list(record.len())?;
    Ok(Value::list(
        record.iter().map(|(_, value)| value.clone()).collect(),
    ))
}

pub(super) fn merge(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (first, second) = (given.record(0)?, given.record(1)?);
    work.count(first.len() as u64 + second.len() as u64)?;
    let mut merged = first.clone();
    for (name, value) in second.iter() {
        merged.set(name.clone(), value.clone());
        work.list_fits(merged.len())?;
    }
    Ok(Value::Record(merged))
}

/// The record itself where it has none of the names.
pub(super) fn without(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let record = given.record(0)?;
    let names = match given.value(1) {
        Value::List(names) => names.as_slice(),
        name => std::slice::from_ref(name),
    };
    work.count(record.len() as u64 + names.len() as u64)?;
    let mut left_out = vec![false; record.len()];
    for name in names {
        let Value::Text(name) = name else {
            return Err(given.wrong(1, "a name, or a list of names"));
        };
        if let Some(at) = record.place(name) {
            left_out[at] = true;
        }
    }
    if !left_out.contains(&true) {
        return Ok(Value::Record(record.clone()));
    }
    let mut left = Record::default();
    for ((name, value), is_left_out) in record.iter().zip(left_out) {
        if !is_left_out {
            left.add(name.clone(), value.clone());
        }
    }
    Ok(Value::Record(left))
}

/// The failure of a function that takes `by` and was given keys though it takes none.
pub(super) fn no_keys(given: &Given<'_>) -> Box<Failure> {
    given.fail(FailureCode::WrongKind, "it takes no function")
}

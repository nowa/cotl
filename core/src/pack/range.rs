//! The least and the greatest that a schema takes: of a number, `minimum` and
//! `maximum`, and of the count of the elements of a list, `minItems` and `maxItems`
//! (RFC 0017, "Packs").

use super::{Node, Read};
use crate::failure::in_short;
use crate::json::Json;
use crate::ops::compare;
use crate::value::{Duration, Value};
use std::cmp::Ordering;

/// The numbers from one to another, both among them. One of the two may be open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Range {
    least: Option<Json>,
    greatest: Option<Json>,
}

impl Range {
    /// Between the two, each a number, or nothing where both are open.
    pub(crate) fn between([least, greatest]: [Option<Json>; 2]) -> Option<Box<Self>> {
        let is_open = least.is_none() && greatest.is_none();
        (!is_open).then(|| Box::new(Self { least, greatest }))
    }

    /// Its two ends, as [`Self::between`] takes them.
    pub(crate) const fn ends(&self) -> [Option<&Json>; 2] {
        [self.least.as_ref(), self.greatest.as_ref()]
    }

    /// What a schema writes with `minimum` and `maximum`.
    pub(super) fn of_number(schema: &Node<'_, '_>) -> Read<Option<Box<Self>>> {
        let number = |node: &Node<'_, '_>| match node.value {
            Json::Int(_) | Json::Num(_) => Ok(node.value.clone()),
            _ => node.expected("a number"),
        };
        Self::read(schema, "minimum", "maximum", number)
    }

    /// What a schema writes with `minItems` and `maxItems`.
    pub(super) fn of_count(schema: &Node<'_, '_>) -> Read<Option<Box<Self>>> {
        let count = |node: &Node<'_, '_>| Ok(Json::Int(node.count()? as i64));
        let range = Self::read(schema, "minItems", "maxItems", count)?;
        // No list has fewer elements than none, so this end says nothing.
        Ok(range.and_then(|range| {
            let least = range.least.filter(|least| *least != Json::Int(0));
            Self::between([least, range.greatest])
        }))
    }

    fn read(
        schema: &Node<'_, '_>,
        least: &str,
        greatest: &str,
        end: impl Fn(&Node<'_, '_>) -> Read<Json>,
    ) -> Read<Option<Box<Self>>> {
        let read = |word| schema.get(word).map(|node| end(&node)).transpose();
        let range = Self::between([read(least)?, read(greatest)?]);
        if let Some(range) = &range
            && let [Some(low), Some(high)] = range.ends()
            && compare(&number(low), &number(high)) == Some(Ordering::Greater)
        {
            return schema.fail(format!(
                "no value is in the range: `{least}` is {}, and `{greatest}` is {}",
                shown(low),
                shown(high)
            ));
        }
        Ok(range)
    }

    /// Whether a value lies outside the range. A duration is as many seconds, and what is
    /// no number lies outside none.
    pub(crate) fn leaves_out(&self, value: &Value) -> bool {
        let is = |end: &Option<Json>, side| {
            let end = end.as_ref();
            end.is_some_and(|end| against(value, &number(end)) == Some(side))
        };
        is(&self.least, Ordering::Less) || is(&self.greatest, Ordering::Greater)
    }

    /// Whether a list with so many elements lies outside it.
    pub(crate) fn leaves_out_count(&self, count: usize) -> bool {
        self.leaves_out(&Value::Int(i64::try_from(count).unwrap_or(i64::MAX)))
    }

    /// What is said of a value that it leaves out, which `shown` writes: `is from 1 to
    /// 255, and this is 300`. It is the same where the value is written and where it is
    /// computed.
    pub(crate) fn said_of(&self, value: &Value, shown: &str) -> String {
        let taken = match value {
            Value::Duration(_) => self.words_with("second"),
            _ => self.words(),
        };
        format!("is {taken}, and this is {}", in_short(shown))
    }

    /// What is said of a list with so many elements that it leaves out: `has 1 or more
    /// elements, and this has none`.
    pub(crate) fn said_of_count(&self, count: usize) -> String {
        let taken = self.words_with("element");
        match count {
            0 => format!("has {taken}, and this has none"),
            _ => format!("has {taken}, and this has {count}"),
        }
    }

    /// What is in it, in words: `from 1 to 255`, `1 or more`, `at most 255`, or the
    /// one number that it has.
    pub(crate) fn words(&self) -> String {
        match self.ends() {
            [Some(least), Some(greatest)] if least == greatest => shown(least),
            [Some(least), Some(greatest)] => {
                format!("from {} to {}", shown(least), shown(greatest))
            }
            [Some(least), None] => format!("{} or more", shown(least)),
            [None, Some(greatest)] => format!("at most {}", shown(greatest)),
            [None, None] => "any".to_owned(),
        }
    }

    /// [`Self::words`] with what is counted, which `one` names, as `element`.
    fn words_with(&self, one: &str) -> String {
        let ends_at_one = self.greatest == Some(Json::Int(1));
        let is_one = ends_at_one && (self.least.is_none() || self.least == self.greatest);
        format!("{} {one}{}", self.words(), if is_one { "" } else { "s" })
    }
}

/// An end of a range as a value. The reader took nothing but numbers.
fn number(end: &Json) -> Value {
    match end {
        Json::Int(int) => Value::Int(*int),
        Json::Num(num) => Value::num(*num).unwrap_or(Value::None),
        _ => Value::None,
    }
}

/// The order of a value and a number. A duration stands with the number of its seconds,
/// which against a whole number is not rounded.
fn against(value: &Value, number: &Value) -> Option<Ordering> {
    match (value, number) {
        (Value::Duration(Duration(micros)), Value::Int(seconds)) => {
            let seconds = i128::from(*seconds) * i128::from(Duration::SECOND);
            Some(i128::from(*micros).cmp(&seconds))
        }
        (Value::Duration(Duration(micros)), Value::Num(_)) => compare(
            &Value::num(*micros as f64 / Duration::SECOND as f64)?,
            number,
        ),
        _ => compare(value, number),
    }
}

fn shown(number: &Json) -> String {
    let mut out = String::new();
    number.write(&mut out);
    out
}

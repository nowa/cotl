//! The values that a type of a file or the schema of a pack names, one of which a value is
//! to be: `"open" | "closed"`, and `enum` and `const` of a schema.
//!
//! A type may name as many as its file has room for, and a value is held against them each
//! time that it is read, for which no unit is counted. So many texts have an order to be
//! looked up by, and a message names a few of them.

use std::ops::Deref;
use std::sync::Arc;

use crate::failure::Work;
use crate::functions::read_base64;
use crate::json::Json;
use crate::ops;
use crate::pack::Limits;
use crate::value::Value;

/// So many texts are gone through one by one.
const FEW: usize = 16;
/// How many of the values stand in a message.
const SHOWN: usize = 12;
/// The most bytes of each of them there.
const LONGEST: usize = 100;

/// The values, in the order in which they are named.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OneOf {
    /// Shared with the parts of an error, which have all of them.
    values: Arc<[Json]>,
    /// Their places where there are more than [`FEW`]: first those that are no texts, and
    /// then the texts in their order.
    sorted: Vec<u32>,
}

impl Deref for OneOf {
    type Target = [Json];

    fn deref(&self) -> &[Json] {
        &self.values
    }
}

const fn text_of(json: &Json) -> Option<&str> {
    match json {
        Json::Text(text) => Some(text.as_str()),
        _ => None,
    }
}

impl OneOf {
    pub(crate) fn new(values: Vec<Json>) -> Self {
        let mut sorted = Vec::new();
        if values.len() > FEW {
            // The places in a file are counted in a `u32`, and each value takes more than one.
            sorted.extend((0..).zip(&values).map(|(at, _): (u32, _)| at));
            sorted
                .sort_by(|a, b| text_of(&values[*a as usize]).cmp(&text_of(&values[*b as usize])));
        }
        let values = values.into();
        Self { values, sorted }
    }

    /// The same with `none` beside them.
    pub(crate) fn with_none(&self) -> Self {
        let none = [Json::Null];
        Self::new(self.iter().chain(&none).cloned().collect())
    }

    /// Whether a value is one of them: numbers are the same by their size, `1` and `1.0` as
    /// well. Bytes are named by their text in base64.
    pub(crate) fn has(&self, value: &Value) -> bool {
        match value {
            Value::Text(text) => self.has_text(text.as_str()),
            Value::Bytes(bytes) => self
                .iter()
                .filter_map(text_of)
                .any(|text| read_base64(text, false).is_ok_and(|one| one == *bytes.reading())),
            _ => {
                let mut free = Work::new(None, Limits::default());
                self.others()
                    .any(|json| Value::of_json(json, &mut free).is_ok_and(|one| one.equals(value)))
            }
        }
    }

    pub(crate) fn has_text(&self, text: &str) -> bool {
        if self.sorted.is_empty() {
            return self.iter().any(|json| text_of(json) == Some(text));
        }
        let found = |at: &u32| text_of(&self[*at as usize]).cmp(&Some(text));
        self.sorted.binary_search_by(found).is_ok()
    }

    /// Those that are texts, in their order.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        self.iter().filter_map(text_of)
    }

    /// Those that are no texts. A type of a file names `none` alone beside its texts, so they
    /// are found without going through the texts.
    fn others(&self) -> impl Iterator<Item = &Json> {
        let is_other = |at: &u32| text_of(&self[*at as usize]).is_none();
        let first = self.sorted.partition_point(is_other);
        let few = if self.sorted.is_empty() { &**self } else { &[] };
        let few = few.iter().filter(|json| text_of(json).is_none());
        few.chain(self.sorted[..first].iter().map(|at| &self[*at as usize]))
    }

    /// All of them, for one who asks what a value was to be.
    pub(crate) fn all(&self) -> Arc<[Json]> {
        self.values.clone()
    }

    /// The values as a message lists them: `"file", "dir" or "link"`, or the first of them
    /// and how many more there are.
    pub(crate) fn shown(&self) -> String {
        let mut free = Work::new(None, Limits::default());
        let few = self.iter().take(SHOWN);
        listed(
            self.len(),
            few.filter_map(|json| Value::of_json(json, &mut free).ok()),
        )
    }
}

/// So many values as a message lists them, as [`OneOf::shown`] does.
pub(crate) fn listed(count: usize, values: impl Iterator<Item = Value>) -> String {
    let mut shown = String::new();
    for (at, value) in values.take(SHOWN).enumerate() {
        if at > 0 {
            let last = at + 1 == count;
            shown.push_str(if last { " or " } else { ", " });
        }
        ops::write_most(&value, &mut shown, LONGEST);
    }
    if count > SHOWN {
        shown.push_str(&format!(" or one of {} more", count - SHOWN));
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytes::Bytes;

    fn texts(count: usize) -> OneOf {
        // Not in the order of the texts, and one of them twice.
        let all = (0..count).map(|at| format!("t{}", at * 11 % count));
        OneOf::new(all.chain(["t0".to_owned()]).map(Json::Text).collect())
    }

    #[test]
    fn a_text_is_found_however_many_there_are() {
        for count in [1, 2, FEW - 2, FEW - 1, FEW, FEW + 1, 100, 1_000] {
            let of = texts(count);
            assert_eq!(of.sorted.is_empty(), count < FEW, "{count}");
            for at in 0..count {
                assert!(of.has(&Value::text(format!("t{at}"))), "{at} of {count}");
            }
            for other in ["", "t", "s", "t00", "u", &format!("t{count}")] {
                assert!(!of.has(&Value::text(other)), "{other} of {count}");
            }
            assert!(!of.has(&Value::Int(0)) && !of.has(&Value::None));
        }
    }

    #[test]
    fn values_of_other_kinds_stand_among_them() {
        for more in [0, 40] {
            let mut all = vec![Json::Int(1), Json::Num(2.5), Json::Null, Json::Bool(true)];
            all.extend((0..more).map(|at| Json::Text(format!("t{at}"))));
            all.push(Json::Text("AAE=".to_owned()));
            all.push(Json::Int(7));
            let of = OneOf::new(all);
            for value in [
                Value::Int(1),
                Value::num(1.0).unwrap(),
                Value::num(2.5).unwrap(),
                Value::None,
                Value::bool(true),
                Value::text("AAE="),
                Value::Bytes(Bytes::new(vec![0, 1])),
                Value::Int(7),
            ] {
                assert!(of.has(&value), "{value:?} beside {more}");
            }
            for value in [
                Value::Int(2),
                Value::bool(false),
                Value::text("1"),
                Value::Bytes(Bytes::new(vec![0])),
            ] {
                assert!(!of.has(&value), "{value:?} beside {more}");
            }
        }
        assert!(!texts(3).has(&Value::None) && texts(3).with_none().has(&Value::None));
        assert!(texts(99).with_none().has(&Value::None));
    }

    /// No unit is counted for them, so they are not gone through.
    #[test]
    fn of_very_many_one_is_found_soon() {
        let of = texts(50_000).with_none();
        let (last, other) = (Value::text("t49999"), Value::text("x"));
        let began = std::time::Instant::now();
        for _ in 0..20_000 {
            assert!(of.has(&last) && !of.has(&other));
            assert!(of.has(&Value::None) && !of.has(&Value::Int(3)));
            assert!(of.shown().len() < 300 && of.all().len() == 50_002);
        }
        let took = began.elapsed();
        assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    }

    #[test]
    fn a_message_names_the_first_of_many() {
        let shown = |count: usize| {
            let all = (0..count).map(|at| Json::Text(format!("t{at}")));
            OneOf::new(all.collect()).shown()
        };
        assert_eq!(shown(1), r#""t0""#);
        assert_eq!(shown(3), r#""t0", "t1" or "t2""#);
        let eleven = r#""t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "t10""#;
        assert_eq!(shown(12), format!(r#"{eleven} or "t11""#));
        assert_eq!(shown(13), format!(r#"{eleven}, "t11" or one of 1 more"#));
        assert_eq!(shown(400), format!(r#"{eleven}, "t11" or one of 388 more"#));
        let long = OneOf::new(vec![Json::Text("x".repeat(1_000))]).shown();
        assert!(long.len() < 120, "{long}");
    }
}

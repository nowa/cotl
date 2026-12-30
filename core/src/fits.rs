//! Whether a value fits what takes it, at use (RFC 0017, "The language: steps").
//!
//! The arguments of an action are checked when the file is read where they are
//! written, and here where they are computed. What does not fit is `bad_arguments`.

use crate::about::{About, Spot, Why};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::functions::KindSet;
use crate::json::Json;
use crate::names::{kinds_taken, taken};
use crate::ops;
use crate::pack::{Kinds, Limits, Schema};
use crate::time;
use crate::value::{Duration, Record, Value};

/// What takes a value, as the sentence of a [`Misfit`] names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Taker<'a> {
    /// Something with this name alone: `` `size` ``.
    Named(&'a str),
    /// A parameter of an action, or a field of an event: `` `to` of `log.add` ``.
    Parameter {
        /// Its own name.
        name: &'a str,
        /// The name of the action or of the event.
        of: &'a str,
    },
    /// A fact: `` the fact `os` ``.
    Fact(&'a str),
}

/// Why a value does not fit what takes it, as [`Schema::refuses`] gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Misfit {
    /// The sentence, as the checker and a run say it.
    pub message: String,
    /// What the sentence is made of, for a host that has a sentence of its own.
    pub about: About,
}

impl Misfit {
    /// The failure of arguments that do not fit.
    #[cold]
    pub(crate) fn failure(self) -> Box<Failure> {
        bad_arguments(self.message).about(self.about)
    }
}

/// Why a value does not fit a schema, as far as the checker reads schemas, or nothing
/// where it fits. `at` names what takes the value.
pub(crate) fn refuses(schema: &Schema, value: &Value, at: &Spot<'_>) -> Option<Misfit> {
    let kind = match value {
        Value::None => Kinds::NULL,
        Value::Bool(_) => Kinds::BOOLEAN,
        Value::Int(_) => Kinds::INTEGER,
        Value::Num(_) => Kinds::FRACTION,
        Value::Duration(_) => Kinds::DURATION,
        Value::Text(_) => Kinds::TEXT,
        Value::Time(_) => Kinds::TIME,
        Value::Bytes(_) => Kinds::BYTES,
        Value::List(_) => Kinds::ARRAY,
        Value::Record(_) => Kinds::OBJECT,
    };
    if !schema.kinds.meets(kind) {
        return Some(Misfit {
            about: at.takes(kinds_taken(schema.kinds), KindSet::one(value.kind())),
            message: format!(
                "{at} takes {}, and this is {}",
                taken(schema.kinds),
                value.kind().with_article()
            ),
        });
    }
    if let Some(values) = &schema.one_of
        && !is_one_of(values, value)
    {
        return Some(Misfit {
            about: at.one_of(values),
            message: format!(
                "{at} is one of the values that its schema names, and this is none of them"
            ),
        });
    }
    // The message says the value, and no part of the error has it: that is of the data.
    if let Some(range) = &schema.numbers
        && range.leaves_out(value)
    {
        let mut shown = String::new();
        ops::write(value, &mut shown);
        return Some(Misfit {
            about: at.range(range, value.kind()),
            message: format!("{at} {}", range.said_of(value, &shown)),
        });
    }
    match value {
        Value::List(elements) => {
            if let Some(range) = &schema.elements
                && range.leaves_out_count(elements.len())
            {
                return Some(Misfit {
                    about: at.count(range),
                    message: format!("{at} {}", range.said_of_count(elements.len())),
                });
            }
            let items = schema.items.as_ref()?;
            let at = Spot::Element(at);
            elements
                .iter()
                .find_map(|element| refuses(items, element, &at))
        }
        Value::Record(fields) => refuses_fields(schema, fields, at),
        _ => None,
    }
}

/// Whether a value is one of those that a schema names: numbers are the same by their
/// size, `1` and `1.0` as well.
pub(crate) fn is_one_of(values: &[Json], value: &Value) -> bool {
    let mut free = Work::new(None, Limits::default());
    values
        .iter()
        .any(|json| Value::of_json(json, &mut free).is_ok_and(|one| one.equals(value)))
}

/// Holds a value to the type that a head writes for its parameter. A list whose
/// elements are looked at counts a unit for each: such a check is done at every use,
/// and a file may use an action or a function in a loop. They are counted before the
/// first is looked at, so the count does not say which of them did not fit.
pub(crate) fn held(schema: &Schema, value: &Value, at: &Spot<'_>, work: &mut Work) -> Fallible<()> {
    if let (Value::List(elements), Some(_)) = (value, &schema.items) {
        work.count(elements.len() as u64)?;
    }
    refuses(schema, value, at).map_or(Ok(()), |misfit| Err(misfit.failure()))
}

/// What a host gives for a parameter of an action of a file, as the parameter takes it.
/// A host has its arguments from JSON as a rule, which has no durations and no times:
/// for a parameter of the one type a number is its seconds, and for one of the other a
/// text is a time of RFC 3339. Anything else stays what it is, and is held to the type.
pub(crate) fn from_host(schema: Option<&Schema>, value: &Value) -> Value {
    let takes = |kind, not| schema.is_some_and(|of| of.kinds.has(kind) && !of.kinds.meets(not));
    let made = match value {
        Value::Int(seconds) if takes(Kinds::DURATION, Kinds::NUM) => {
            seconds.checked_mul(1_000_000).map(Duration)
        }
        Value::Num(seconds) if takes(Kinds::DURATION, Kinds::NUM) => {
            let micros = (seconds.get() * 1e6).round();
            // The bounds are powers of two, so each is exact as a `f64`.
            let is_in = (-(2f64.powi(63))..2f64.powi(63)).contains(&micros);
            is_in.then_some(Duration(micros as i64))
        }
        Value::Text(text) if takes(Kinds::TIME, Kinds::TEXT) => {
            return time::read(text.as_str().trim()).map_or_else(|| value.clone(), Value::Time);
        }
        _ => None,
    };
    made.map_or_else(|| value.clone(), Value::Duration)
}

/// Why the fields of a record do not fit the schema of an object: the arguments of an
/// action are such fields.
pub(crate) fn refuses_fields(schema: &Schema, fields: &Record, at: &Spot<'_>) -> Option<Misfit> {
    for (name, value) in fields.iter() {
        let name = name.as_str();
        match schema.property(name) {
            Some(property) => {
                if let Some(misfit) = refuses(property, value, &Spot::Of(name, at)) {
                    return Some(misfit);
                }
            }
            None if schema.closed => {
                return Some(Misfit {
                    about: at.lacks_what_is_given(),
                    message: format!("{at} has no field `{}`", in_short(name)),
                });
            }
            None => {}
        }
    }
    let missing = schema
        .required
        .iter()
        .find(|name| fields.get_str(name).is_none());
    missing.map(|name| Misfit {
        about: Spot::Of(name, at).is(Why::Missing),
        message: format!("{at} needs the field `{name}`"),
    })
}

/// The failure of a use that leaves out a parameter that is needed.
#[cold]
pub(crate) fn needs(name: &str, param: &str) -> Box<Failure> {
    let at = Spot::Named(name);
    bad_arguments(format!("{at} needs `{param}`")).about(Spot::Of(param, &at).is(Why::Missing))
}

/// The failure of arguments that do not fit.
pub(crate) fn bad_arguments(why: String) -> Box<Failure> {
    Failure::by_language(FailureCode::BadArguments, why)
}

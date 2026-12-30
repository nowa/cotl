//! Whether a value fits what takes it, at use (RFC 0017, "The language: steps").
//!
//! The arguments of an action are checked when the file is read where they are
//! written, and here where they are computed. What does not fit is `bad_arguments`.

use crate::about::{About, Spot, Why};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::form::Param;
use crate::functions::{KindSet, read_base64};
use crate::json::Json;
use crate::names::{kinds_taken, taken};
use crate::ops;
use crate::pack::{Kinds, Limits, Schema};
use crate::reads::plain_from_host;
use crate::value::{Record, Value};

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
    if !schema.kinds.meets(Kinds::of_value(value)) {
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
/// size, `1` and `1.0` as well. Bytes are named by their text in base64.
pub(crate) fn is_one_of(values: &[Json], value: &Value) -> bool {
    if let Value::Bytes(bytes) = value {
        return values.iter().any(|json| match json {
            Json::Text(text) => read_base64(text, false).is_ok_and(|one| one == *bytes.reading()),
            _ => false,
        });
    }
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

/// Holds a value to the head of what is used by `name`, whose parameter is given it, and
/// gives what the parameter is where its type makes the value anew.
pub(crate) fn taken_by(
    param: &Param,
    name: &str,
    value: &Value,
    work: &mut Work,
) -> Fallible<Option<Value>> {
    let Some(schema) = &param.schema else {
        return Ok(None);
    };
    let of = Spot::Named(name);
    let at = Spot::Of(param.name.as_str(), &of);
    match &param.reads {
        // A parameter whose head has `none` after `=` takes that beside its type.
        Some(reads) if !(matches!(value, Value::None) && schema.kinds.has(Kinds::NULL)) => {
            reads.given(value, &at, work)
        }
        _ => held(schema, value, &at, work).map(|()| None),
    }
}

/// What a host gives for a parameter of an action of a file, as the parameter takes it:
/// see [`Reads::given_by_host`].
pub(crate) fn from_host(param: &Param, value: &Value) -> Value {
    let made = match (&param.reads, &param.schema) {
        (Some(reads), _) => reads.given_by_host(value),
        (None, Some(schema)) => plain_from_host(schema.kinds, value),
        (None, None) => None,
    };
    made.unwrap_or_else(|| value.clone())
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

//! Whether a value fits what takes it, at use (RFC 0017, "The language: steps").
//!
//! The arguments of an action are checked when the file is read where they are
//! written, and here where they are computed. What does not fit is `bad_arguments`.

use std::rc::Rc;

use crate::about::{About, Spot, Why};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::form::Param;
use crate::functions::KindSet;
use crate::hosts::{self, Address, Hosts, Known};
use crate::names::{kinds_taken, taken};
use crate::ops;
use crate::pack::{Kinds, Schema};
use crate::reads::plain_from_host;
use crate::value::{Names, Record, Value};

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
    /// Whether the value is one that the parameter takes, and that the place does not.
    pub(crate) by_place: bool,
}

impl Misfit {
    /// The failure of arguments that do not fit.
    #[cold]
    pub(crate) fn failure(self) -> Box<Failure> {
        let code = match self.by_place {
            true => FailureCode::Refused,
            false => FailureCode::BadArguments,
        };
        Failure::by_language(code, self.message).about(self.about)
    }
}

/// A text as an address that a place takes, or why it is none: it is no address at all, or the
/// place names `hosts` and the host of this one is not among them.
pub(crate) fn as_address<'a>(
    text: &'a str,
    hosts: Option<&Hosts>,
    at: &Spot<'_>,
) -> Result<Address<'a>, Box<Misfit>> {
    let (message, by_place) = match hosts::read(text, true) {
        Known::Address(address) => match hosts {
            Some(hosts) if !hosts.takes(&address) => (hosts.refusal(&address), true),
            _ => return Ok(address),
        },
        Known::Wrong(wrong) => (no_address_said(at, wrong.said()), false),
        Known::Open => unreachable!("the text is whole"),
    };
    Err(Box::new(Misfit {
        message,
        about: at.about(),
        by_place,
    }))
}

/// The sentence about a text that is no address.
pub(crate) fn no_address_said(at: &Spot<'_>, why: &str) -> String {
    format!("{at} is an address, and this one {why}")
}

/// The facts that take an address, each by its number with the schema of its arguments. A place
/// that names no hosts has none, so what holds them has a pointer for them and no list.
#[derive(Debug, Default)]
pub(crate) struct Reaching(pub(crate) Vec<(u32, Rc<Schema>)>);

/// Holds the addresses among the arguments of a fact to the hosts of the place, before the host
/// of the file is asked. What else the fact takes is for that host to say, as at any place.
pub(crate) fn reach(
    reaching: Option<&Reaching>,
    (fact, name): (u32, &str),
    args: &[Value],
    work: &mut Work,
) -> Fallible<()> {
    let mut reaching = reaching.iter().flat_map(|reaching| &reaching.0);
    let Some((_, params)) = reaching.find(|(of, _)| *of == fact) else {
        return Ok(());
    };
    let of = Spot::Named(name);
    for ((param, schema), value) in params.properties.iter().zip(args) {
        if schema.names_hosts() && !matches!(value, Value::None) {
            held(schema, value, &Spot::Of(param, &of), work)?;
        }
    }
    Ok(())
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
            by_place: false,
        });
    }
    if let Some(values) = &schema.one_of
        && !values.has(value)
    {
        return Some(Misfit {
            about: at.one_of(values),
            message: format!(
                "{at} is one of the values that its schema names, and this is none of them"
            ),
            by_place: false,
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
            by_place: false,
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
                    by_place: false,
                });
            }
            let items = schema.items.as_ref()?;
            let at = Spot::Element(at);
            elements
                .iter()
                .find_map(|element| refuses(items, element, &at))
        }
        Value::Record(fields) => refuses_fields(schema, fields, at),
        Value::Text(text) => {
            let hosts = schema.hosts()?;
            as_address(text.as_str(), Some(hosts), at)
                .err()
                .map(|misfit| *misfit)
        }
        _ => None,
    }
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
    refuses_named(schema, (fields.names_held(), fields.values_held()), at)
}

/// The same of values that stand in no record, each at the place of its name.
pub(crate) fn refuses_named(
    schema: &Schema,
    (names, values): (&Names, &[Value]),
    at: &Spot<'_>,
) -> Option<Misfit> {
    for (name, value) in names.iter().zip(values) {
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
                    by_place: false,
                });
            }
            None => {}
        }
    }
    let missing = schema
        .required
        .iter()
        .find(|name| names.place_of(name).is_none());
    missing.map(|name| Misfit {
        about: Spot::Of(name, at).is(Why::Missing),
        message: format!("{at} needs the field `{name}`"),
        by_place: false,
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

//! Whether a value fits what takes it, at use (RFC 0017, "The language: steps").
//!
//! The arguments of an action are checked when the file is read where they are
//! written, and here where they are computed. What does not fit is `bad_arguments`.

use crate::failure::{Failure, FailureCode, Work};
use crate::names::taken;
use crate::pack::{Kinds, Limits, Schema};
use crate::value::{Record, Value};

/// Why a value does not fit a schema, as far as the checker reads schemas, or nothing
/// where it fits. `what` names what takes the value. Between a value and JSON a
/// duration is a number and a time is a text.
pub(crate) fn refuses(schema: &Schema, value: &Value, what: &str) -> Option<String> {
    let kind = match value {
        Value::None => Kinds::NULL,
        Value::Bool(_) => Kinds::BOOLEAN,
        Value::Int(_) => Kinds::INTEGER,
        Value::Num(_) | Value::Duration(_) => Kinds::FRACTION,
        Value::Text(_) | Value::Time(_) => Kinds::STRING,
        Value::List(_) => Kinds::ARRAY,
        Value::Record(_) => Kinds::OBJECT,
    };
    if !schema.kinds.meets(kind) {
        return Some(format!(
            "{what} takes {}, and this is {}",
            taken(schema.kinds),
            value.kind().with_article()
        ));
    }
    if let Some(values) = &schema.one_of {
        let mut free = Work::new(None, Limits::default());
        let is_one = values
            .iter()
            .any(|json| Value::from_json(json, &mut free).is_ok_and(|one| one.equals(value)));
        if !is_one {
            return Some(format!(
                "{what} is one of the values that its schema names, and this is none of them"
            ));
        }
    }
    match value {
        Value::List(elements) => {
            let items = schema.items.as_ref()?;
            let what = format!("an element of {what}");
            elements
                .iter()
                .find_map(|element| refuses(items, element, &what))
        }
        Value::Record(fields) => refuses_fields(schema, fields, what),
        _ => None,
    }
}

/// Why the fields of a record do not fit the schema of an object: the arguments of an
/// action are such fields.
pub(crate) fn refuses_fields(schema: &Schema, fields: &Record, what: &str) -> Option<String> {
    for (name, value) in fields.iter() {
        let name = name.as_str();
        match schema.property(name) {
            Some(property) => {
                let what = format!("`{name}` of {what}");
                if let Some(why) = refuses(property, value, &what) {
                    return Some(why);
                }
            }
            None if schema.closed => return Some(format!("{what} has no field `{name}`")),
            None => {}
        }
    }
    let missing = schema
        .required
        .iter()
        .find(|name| fields.get_str(name).is_none());
    missing.map(|name| format!("{what} needs the field `{name}`"))
}

/// The failure of arguments that do not fit.
pub(crate) fn bad_arguments(why: String) -> Box<Failure> {
    Failure::new(FailureCode::BadArguments, why)
}

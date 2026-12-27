//! The JSON of the messages, read and written as the language reads and writes it:
//! as its functions `json.parse` and `json.text` do.

use cotl_core::{Ahead, Limits, Record, Text, Truth, Value};

/// What a message may hold: more than a body that is read can hold, and more than the
/// tokens of the largest document are.
fn limits() -> Limits {
    let mut limits = Limits::default();
    (limits.text, limits.list) = (256 << 20, 16 << 20);
    limits
}

/// The value of a text of JSON, or nothing where the text is none.
pub(crate) fn read(body: &str) -> Option<Value> {
    Value::from_json(body, limits()).ok()
}

/// A value as a text of JSON, or nothing where it is more than a message may hold.
pub(crate) fn written(value: Value) -> Option<String> {
    value.to_json(&Ahead(0), limits()).ok()
}

/// An object with these fields, in their order.
pub(crate) fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set(Text::new(name), value);
    }
    Value::Record(record)
}

/// An object with as many fields as there are, in their order.
pub(crate) fn object_of(fields: impl Iterator<Item = (String, Value)>) -> Value {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set(Text::new(&name), value);
    }
    Value::Record(record)
}

/// Whether a value is there and is `false`.
pub(crate) fn is_no(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(Truth::No)))
}

pub(crate) fn text(text: impl Into<String>) -> Value {
    Value::text(text)
}

pub(crate) const fn int(number: u32) -> Value {
    Value::Int(number as i64)
}

pub(crate) const fn bool(holds: bool) -> Value {
    Value::Bool(if holds { Truth::Yes } else { Truth::No })
}

pub(crate) fn texts(texts: &[&str]) -> Value {
    Value::list(texts.iter().map(|text| Value::text(*text)).collect())
}

/// The field of an object, where the value is an object and has it.
pub(crate) fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    match value {
        Value::Record(record) => record.get_str(name),
        _ => None,
    }
}

/// The field at the end of a row of names, each in the object of the one before.
pub(crate) fn at<'a>(value: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names
        .iter()
        .try_fold(value, |value, name| field(value, name))
}

/// The characters of a value that is a text.
pub(crate) fn text_of(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) => Some(text.as_str()),
        _ => None,
    }
}

/// The number of a value that is a whole number of zero or more.
pub(crate) fn count_of(value: &Value) -> Option<u64> {
    match value {
        Value::Int(number) => u64::try_from(*number).ok(),
        Value::Num(number) => {
            let number = number.get();
            (number >= 0.0 && number.fract() == 0.0 && number < 1e15).then_some(number as u64)
        }
        _ => None,
    }
}

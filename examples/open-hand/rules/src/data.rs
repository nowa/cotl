//! Levels and saved games are JSON, read and written by cotl's own functions.

use crate::table::Name;
use cotl_core::{Ahead, Limits, List, Record, Value};

/// The limits of a saved game. The default of cotl, 1 MiB for a text, is also held against the whole
/// of what is written, and a long game with changed cards is longer.
fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.text = 256 << 20;
    limits.list = 1 << 24;
    limits
}

pub fn read(text: &str) -> Result<Record, String> {
    Record::from_json(text, limits()).map_err(|failure| failure.to_string())
}

pub fn write(record: &Record) -> Vec<u8> {
    record
        .to_json(&Ahead(0), limits())
        .expect("a saved game holds no bytes, and is within the limits")
        .into_bytes()
}

pub fn record<const N: usize>(fields: [(&str, Value); N]) -> Record {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set(name.into(), value);
    }
    record
}

pub fn field<'a>(of: &'a Record, name: &str) -> Result<&'a Value, String> {
    of.get_str(name)
        .ok_or_else(|| format!("`{name}` is missing"))
}

pub fn text<'a>(of: &'a Record, name: &str) -> Result<&'a str, String> {
    as_text(field(of, name)?).ok_or_else(|| format!("`{name}` is not a text"))
}

pub fn as_text(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) => Some(text.as_str()),
        _ => None,
    }
}

pub fn whole(of: &Record, name: &str, most: u32) -> Result<u32, String> {
    match field(of, name)? {
        Value::Int(number) if (0..=i64::from(most)).contains(number) => Ok(*number as u32),
        _ => Err(format!("`{name}` is not a whole number from 0 to {most}")),
    }
}

pub fn list<'a>(of: &'a Record, name: &str) -> Result<&'a List, String> {
    match field(of, name)? {
        Value::List(list) => Ok(list),
        _ => Err(format!("`{name}` is not a list")),
    }
}

pub fn records<'a>(of: &'a Record, name: &str) -> Result<Vec<&'a Record>, String> {
    let all = list(of, name)?.iter().map(|one| match one {
        Value::Record(record) => Ok(record),
        _ => Err(format!("an element of `{name}` is not an object")),
    });
    all.collect()
}

pub fn names(of: &Record, name: &str) -> Result<Vec<Name>, String> {
    let all = list(of, name)?.iter().map(|one| {
        as_text(one)
            .map(Name::from)
            .ok_or_else(|| format!("an element of `{name}` is not a text"))
    });
    all.collect()
}

/// A number of 64 bits. As a text, since a JSON number of another program may have only 53.
pub fn bits(of: &Record, name: &str) -> Result<u64, String> {
    u64::from_str_radix(text(of, name)?, 16)
        .map_err(|_| format!("`{name}` is not a number of 16 digits"))
}

pub fn of_bits(number: u64) -> Value {
    Value::text(format!("{number:016x}"))
}

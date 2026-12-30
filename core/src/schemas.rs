//! What a type takes, as a JSON Schema of draft 2020-12 (RFC 0017, "The language: steps"):
//! for a host that offers an action to somebody who knows JSON, and nothing of cotl.
//!
//! What a declaration names is written out in its place, so a schema stands alone. A
//! declaration has a bound on its fields, counted so, and no schema has more.

use crate::functions::write_base64;
use crate::pack::{Kinds, Limits};
use crate::reads::{Declaration, Reads};
use crate::time::Ahead;
use crate::value::{List, Record, Text, Value};

fn text(text: &str) -> Value {
    Value::text(text)
}

fn put(schema: &mut Record, name: &str, value: Value) {
    schema.set(Text::new(name), value);
}

/// What a description says in one text, or nothing where there is none.
fn describes(schema: &mut Record, lines: &[String]) {
    if !lines.is_empty() {
        put(schema, "description", Value::text(lines.join("\n")));
    }
}

/// The word of JSON Schema for a kind, with the word that says which of its values.
fn alone(kinds: Kinds, schema: &mut Record) -> Option<&'static str> {
    Some(match kinds {
        Kinds::TEXT => "string",
        Kinds::INTEGER => "integer",
        Kinds::NUM => "number",
        Kinds::BOOLEAN => "boolean",
        Kinds::ARRAY => "array",
        Kinds::OBJECT => "object",
        Kinds::DURATION => {
            put(schema, "format", text("duration"));
            "number"
        }
        Kinds::TIME => {
            put(schema, "format", text("date-time"));
            "string"
        }
        Kinds::BYTES => {
            put(schema, "contentEncoding", text("base64"));
            "string"
        }
        // `any` takes every value, and says nothing.
        _ => return None,
    })
}

/// What a value is in JSON for one who knows nothing of cotl: bytes are their text in
/// base64. A time and a duration become a text and a number where the JSON is written.
fn plain(value: &Value) -> Value {
    match value {
        Value::Bytes(bytes) => {
            let mut out = String::new();
            write_base64(&bytes.reading(), false, &mut out);
            Value::text(out)
        }
        Value::List(elements) => Value::List(List::new(elements.iter().map(plain).collect())),
        Value::Record(fields) => {
            let mut record = Record::default();
            for (name, value) in fields.iter() {
                record.set(name.clone(), plain(value));
            }
            Value::Record(record)
        }
        value => value.clone(),
    }
}

/// The schema of a type. `default` is the value of what may be left out: where that is
/// `none`, it takes `null` beside its type.
fn of_type(reads: &Reads, default: Option<&Value>, description: &[String]) -> Record {
    let or_none = matches!(default, Some(Value::None));
    let mut more = Record::default();
    let kind = match reads {
        Reads::Of(kinds) => alone(*kinds, &mut more),
        Reads::OneOf(texts) => {
            let texts = texts.iter().map(|text| Value::Text(text.clone()));
            let none = or_none.then_some(Value::None);
            put(&mut more, "enum", Value::list(texts.chain(none).collect()));
            Some("string")
        }
        Reads::List(of) => {
            put(&mut more, "items", Value::Record(of_type(of, None, &[])));
            Some("array")
        }
        Reads::Record(of) => {
            fields_of(of, &mut more);
            Some("object")
        }
    };
    let mut schema = Record::default();
    if let Some(kind) = kind {
        let kind = text(kind);
        let kinds = match or_none {
            true => Value::list(vec![kind, text("null")]),
            false => kind,
        };
        put(&mut schema, "type", kinds);
    }
    // What a field says of itself says more there than what its type says.
    let description = match reads {
        Reads::Record(of) if description.is_empty() => &of.description,
        _ => description,
    };
    describes(&mut schema, description);
    for (name, value) in more.iter() {
        schema.set(name.clone(), value.clone());
    }
    if let Some(default) = default {
        put(&mut schema, "default", plain(default));
    }
    schema
}

/// The words of an object that say its fields.
fn fields_of(of: &Declaration, schema: &mut Record) {
    let fields = of.fields.iter().map(|field| Property {
        name: field.name.as_str(),
        reads: &field.reads,
        default: field.default.as_ref(),
        is_needed: field.default.is_none(),
        description: &field.description,
    });
    object(fields, schema);
}

/// What may stand in an object: a field of a declared record, or a parameter of an action.
pub(crate) struct Property<'a> {
    pub(crate) name: &'a str,
    pub(crate) reads: &'a Reads,
    /// The value that it has where it is left out, as far as the text says it.
    pub(crate) default: Option<&'a Value>,
    pub(crate) is_needed: bool,
    pub(crate) description: &'a [String],
}

fn object<'a>(properties: impl Iterator<Item = Property<'a>>, schema: &mut Record) {
    let (mut all, mut needed) = (Record::default(), Vec::new());
    for of in properties {
        let property = of_type(of.reads, of.default, of.description);
        put(&mut all, of.name, Value::Record(property));
        if of.is_needed {
            needed.push(text(of.name));
        }
    }
    put(schema, "properties", Value::Record(all));
    if !needed.is_empty() {
        put(schema, "required", Value::list(needed));
    }
}

fn written(schema: Record) -> String {
    let limits = Limits {
        text: u64::MAX,
        list: u64::MAX,
        ..Limits::default()
    };
    let written = Value::Record(schema).to_json(&Ahead(0), limits);
    written.expect("a schema holds no bytes, and its text has no limit")
}

/// The JSON Schema of a declared record, on one line.
pub(crate) fn of_record(of: &Declaration) -> String {
    let mut schema = Record::default();
    put(&mut schema, "type", text("object"));
    describes(&mut schema, &of.description);
    fields_of(of, &mut schema);
    written(schema)
}

/// The JSON Schema of the arguments of an action, on one line: an object, which has no
/// member but those of the head.
pub(crate) fn of_action<'a>(params: impl Iterator<Item = Property<'a>>) -> String {
    let mut schema = Record::default();
    put(&mut schema, "type", text("object"));
    object(params, &mut schema);
    put(&mut schema, "additionalProperties", Value::bool(false));
    written(schema)
}

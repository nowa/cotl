//! What a type takes, as a JSON Schema of draft 2020-12 (RFC 0017, "The language: steps"):
//! for a host that offers an action to somebody who knows JSON, and nothing of cotl.
//!
//! What a declaration names is written out in its place, so a schema stands alone. The value
//! behind a `=` is written out too, at each place: so a few lines of a file may say a schema
//! of any size, and what makes one is given a [`Room`].

use crate::functions::write_base64;
use crate::json::Json;
use crate::pack::{Kinds, Limits};
use crate::reads::{Declaration, Reads};
use crate::time::Ahead;
use crate::value::{List, Record, Text, Value};

/// How deep a schema may stand, so that a line which has it as a member is read as JSON.
const DEEPEST: u32 = 63;

/// What is left for a schema that is being made. A function that has none left gives nothing,
/// and then there is no schema.
struct Room {
    /// The bytes that it may still have. What is made counts no more than it is written with,
    /// so a schema that passes the bound as it is made passes it as it is written.
    bytes: u64,
    /// How much deeper values may stand inside one another.
    levels: u32,
}

impl Room {
    fn take(&mut self, bytes: usize) -> Option<()> {
        let left = self.bytes.checked_sub(bytes as u64);
        self.bytes = left.unwrap_or(0);
        left.map(|_| ())
    }

    /// What is made so many levels further in.
    fn inside<T>(&mut self, levels: u32, made: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.levels = self.levels.checked_sub(levels)?;
        let made = made(self)?;
        self.levels += levels;
        Some(made)
    }

    /// A list of texts, which stand one level further in.
    fn a_list(&self) -> Option<()> {
        self.levels.checked_sub(1).map(|_| ())
    }

    /// A text, with its quotes.
    fn text(&mut self, text: &str) -> Option<Value> {
        self.take(text.len() + 2)?;
        Some(Value::text(text))
    }
}

fn text(text: &str) -> Value {
    Value::text(text)
}

fn put(schema: &mut Record, name: &str, value: Value) {
    schema.set(Text::new(name), value);
}

/// What a description says in one text, or nothing where there is none.
fn describes(schema: &mut Record, lines: &[String], room: &mut Room) -> Option<()> {
    if !lines.is_empty() {
        room.take(lines.iter().map(String::len).sum())?;
        put(schema, "description", Value::text(lines.join("\n")));
    }
    Some(())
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
fn plain(value: &Value, room: &mut Room) -> Option<Value> {
    room.take(1)?;
    Some(match value {
        Value::Text(text) => room.text(text.as_str())?,
        Value::Bytes(bytes) => {
            room.take(bytes.len())?;
            let mut out = String::new();
            write_base64(&bytes.reading(), false, &mut out);
            Value::text(out)
        }
        Value::List(elements) => room.inside(1, |room| {
            let elements = elements.iter().map(|element| plain(element, room));
            Some(Value::List(List::new(elements.collect::<Option<_>>()?)))
        })?,
        Value::Record(fields) => room.inside(1, |room| {
            let mut record = Record::default();
            for (name, value) in fields.iter() {
                room.take(name.len())?;
                record.set(name.clone(), plain(value, room)?);
            }
            Some(Value::Record(record))
        })?,
        value => value.clone(),
    })
}

/// The schema of a type. `default` is the value of what may be left out: where that is
/// `none`, it takes `null` beside its type.
fn of_type(
    reads: &Reads,
    default: Option<&Value>,
    description: &[String],
    room: &mut Room,
) -> Option<Record> {
    // The brackets.
    room.take(2)?;
    let or_none = matches!(default, Some(Value::None));
    let mut more = Record::default();
    let kind = match reads {
        Reads::Of(kinds) => alone(*kinds, &mut more),
        Reads::OneOf(texts) => {
            room.a_list()?;
            let texts = texts.iter().filter_map(|text| match text {
                Json::Text(text) => Some(text.as_str()),
                _ => None,
            });
            room.take(texts.clone().map(|text| text.len() + 2).sum())?;
            let texts = texts.map(Value::text);
            let none = or_none.then_some(Value::None);
            put(&mut more, "enum", Value::list(texts.chain(none).collect()));
            Some("string")
        }
        Reads::List(of) => {
            let items = room.inside(1, |room| of_type(of, None, &[], room))?;
            put(&mut more, "items", Value::Record(items));
            Some("array")
        }
        Reads::Record(of) => {
            fields_of(of, &mut more, room)?;
            Some("object")
        }
    };
    let mut schema = Record::default();
    if let Some(kind) = kind {
        // `"type": "KIND"`.
        room.take(kind.len() + 10)?;
        let kind = text(kind);
        let kinds = if or_none {
            room.a_list()?;
            Value::list(vec![kind, text("null")])
        } else {
            kind
        };
        put(&mut schema, "type", kinds);
    }
    // What a field says of itself says more there than what its type says.
    let description = match reads {
        Reads::Record(of) if description.is_empty() => &of.description,
        _ => description,
    };
    describes(&mut schema, description, room)?;
    for (name, value) in more.iter() {
        schema.set(name.clone(), value.clone());
    }
    if let Some(default) = default {
        put(&mut schema, "default", plain(default, room)?);
    }
    Some(schema)
}

/// The words of an object that say its fields.
fn fields_of(of: &Declaration, schema: &mut Record, room: &mut Room) -> Option<()> {
    let fields = of.fields.iter().map(|field| Property {
        name: field.name.as_str(),
        reads: &field.reads,
        default: field.default.as_ref(),
        is_needed: field.default.is_none(),
        description: &field.description,
    });
    object(fields, schema, room)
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

fn object<'a>(
    properties: impl Iterator<Item = Property<'a>>,
    schema: &mut Record,
    room: &mut Room,
) -> Option<()> {
    let (mut all, mut needed) = (Record::default(), Vec::new());
    for of in properties {
        // It stands in the object that has all of them.
        let property = room.inside(2, |room| {
            of_type(of.reads, of.default, of.description, room)
        })?;
        // `"NAME": `.
        room.take(of.name.len() + 4)?;
        put(&mut all, of.name, Value::Record(property));
        if of.is_needed {
            needed.push(room.text(of.name)?);
        }
    }
    put(schema, "properties", Value::Record(all));
    if !needed.is_empty() {
        put(schema, "required", Value::list(needed));
    }
    Some(())
}

/// A schema as it is written, where it has room in the bytes that are left, which are
/// lessened by it. One that has more leaves none for those that come behind it, so what is
/// done for all of them has a bound as well.
fn within(left: &mut u64, made: impl FnOnce(&mut Room) -> Option<Record>) -> Option<String> {
    let mut room = Room {
        bytes: *left,
        levels: DEEPEST - 1,
    };
    let made = made(&mut room);
    let written = made.map(written);
    let (written, now) = match written {
        None => (None, room.bytes),
        Some(written) => match left.checked_sub(written.len() as u64) {
            Some(now) => (Some(written), now),
            None => (None, 0),
        },
    };
    *left = now;
    written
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

/// The JSON Schema of a declared record, on one line. Nothing where it has no room in the
/// bytes that are left, or stands deeper than JSON is read.
pub(crate) fn of_record(of: &Declaration, left: &mut u64) -> Option<String> {
    within(left, |room| {
        let mut schema = Record::default();
        put(&mut schema, "type", text("object"));
        describes(&mut schema, &of.description, room)?;
        fields_of(of, &mut schema, room)?;
        Some(schema)
    })
}

/// The JSON Schema of the arguments of an action, on one line: an object, which has no
/// member but those of the head. Nothing as for a record.
pub(crate) fn of_action<'a>(
    params: impl Iterator<Item = Property<'a>>,
    left: &mut u64,
) -> Option<String> {
    within(left, |room| {
        let mut schema = Record::default();
        put(&mut schema, "type", text("object"));
        object(params, &mut schema, room)?;
        put(&mut schema, "additionalProperties", Value::bool(false));
        Some(schema)
    })
}

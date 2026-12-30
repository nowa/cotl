//! The functions of JSON and of times: `json.parse`, `json.text`, `time.parse` and
//! `time.text`.

use crate::tables::HashMap;

use super::bytes::{base64_length, write_base64};
use super::given::Given;
use crate::CHECKS;
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::json::{Json, JsonError, read_value, write_text};
use crate::ops;
use crate::pack::Limits;
use crate::time::{self, Ahead, Zone};
use crate::value::{Duration, Record, RecordIter, Value};

pub(super) fn parse(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    read_json(given.text(0)?.as_str(), "`json.parse`: ", work)
}

/// Reads a text as JSON. `of` stands before the message where it is none.
pub(crate) fn read_json(text: &str, of: &str, work: &mut Work) -> Fallible<Value> {
    work.through_text(text.len())?;
    let no_json = |error: JsonError| {
        Failure::by_language(
            FailureCode::BadInput,
            format!("{of}the text is no JSON: {error}"),
        )
    };
    if let Some((value, units)) = read_value(text, work.limits()).map_err(no_json)?
        && work.has_room(units)
    {
        if CHECKS {
            same_by_tree(text, &value, units);
        }
        return work.count(units).map(|()| value);
    }
    // Something is past a limit: which of all that is comes first is told in the order in
    // which the values are made from a tree.
    Value::of_json(&Json::read(text).map_err(no_json)?, work)
}

/// Holds a value that was read straight from a text, and what it counts, against the one
/// that is made from a tree.
fn same_by_tree(text: &str, value: &Value, units: u64) {
    let mut work = Work::new(None, Limits::default());
    let tree = Json::read(text).expect("it was read as JSON");
    // The limits of the place may be wider than the ones that a place has without its word.
    if let Ok(by_tree) = Value::of_json(&tree, &mut work) {
        assert!(
            crate::check::same(value, &by_tree) && units == work.units(),
            "a value and its tree differ on {text:?}: {units} units and {}",
            work.units()
        );
    }
}

/// Writes as JSON a value that holds no other and is no bytes: a text, `none`, a `bool`, a
/// number, a duration or a time.
pub(super) fn write_plain(value: &Value, zone: &dyn Zone, out: &mut String) {
    match value {
        Value::Bool(_) => out.push_str(if value.holds() { "true" } else { "false" }),
        Value::Int(int) => out.push_str(&int.to_string()),
        Value::Num(num) => ops::write_num(num.get(), out),
        Value::Duration(duration) if duration.0 % Duration::SECOND == 0 => {
            out.push_str(&(duration.0 / Duration::SECOND).to_string())
        }
        Value::Duration(duration) => {
            ops::write_num(duration.0 as f64 / Duration::SECOND as f64, out)
        }
        Value::Time(moment) => {
            out.push('"');
            time::write(*moment, zone, out);
            out.push('"');
        }
        Value::None => out.push_str("null"),
        Value::Text(text) => write_text(out, text.as_str()),
        Value::Bytes(_) | Value::List(_) | Value::Record(_) => {
            unreachable!("bytes are no JSON, and a list and a record are written by what they hold")
        }
    }
}

/// How many bytes [`write_json`] writes for a value on one line, with a time in UTC:
/// what the value counts as where a place keeps it. `None` where that is more than
/// `most`, and `u64::MAX` for what is more than a number says.
///
/// A list, a record or a long text that has more holders than one is counted once,
/// and what it counted as is used again where the value holds it again. So the count
/// takes the time of what the value holds, each thing once, and not of what it would
/// be written out as: a value that holds one list many times over is made in a few
/// units, and is counted in no more work than that.
pub(crate) fn json_bytes(value: &Value, most: u64) -> Option<u64> {
    let mut bytes = 0u64;
    let mut plain = String::new();
    // What each thing with more holders than one counted as, by where it lies.
    let mut counted: HashMap<usize, u64> = HashMap::default();
    let mut open: Vec<Counted<'_>> = Vec::new();
    let mut next = Some(value);
    loop {
        if let Some(value) = next.take() {
            let place = value.shared_place();
            let known = place.and_then(|place| counted.get(&place).copied());
            let more = match (known, value) {
                (Some(known), _) => known,
                (None, Value::Text(text)) => {
                    let size = crate::json::text_bytes(text.as_str());
                    // A short text is counted sooner than it is looked up.
                    if let Some(place) = place.filter(|_| text.as_str().len() >= LONG) {
                        counted.insert(place, size);
                    }
                    size
                }
                // As they stand in JSON: the text of base64 in its quotes.
                (None, Value::Bytes(bytes)) => base64_length(bytes.len()) as u64 + 2,
                (None, Value::List(list)) if !list.is_empty() => {
                    open.push(Counted {
                        inside: Open::List(list.iter()),
                        first: true,
                        shared: place.map(|place| (place, bytes)),
                    });
                    1
                }
                (None, Value::Record(record)) if !record.is_empty() => {
                    open.push(Counted {
                        inside: Open::Record(record.iter()),
                        first: true,
                        shared: place.map(|place| (place, bytes)),
                    });
                    1
                }
                (None, Value::List(_) | Value::Record(_)) => 2,
                (None, value) => {
                    plain.clear();
                    write_plain(value, &crate::time::Ahead(0), &mut plain);
                    plain.len() as u64
                }
            };
            bytes = bytes.saturating_add(more);
        }
        if bytes > most {
            return None;
        }
        let Some(last) = open.last_mut() else {
            return Some(bytes);
        };
        let found = match &mut last.inside {
            Open::List(elements) => elements.next().map(|element| (None, element)),
            Open::Record(fields) => fields.next().map(|(name, field)| (Some(name), field)),
        };
        match found {
            Some((name, value)) => {
                // What stands between two, and a name with what stands after it.
                let first = std::mem::take(&mut last.first);
                bytes = bytes.saturating_add(if first { 0 } else { 2 });
                if let Some(name) = name {
                    bytes = bytes.saturating_add(crate::json::text_bytes(name.as_str()) + 2);
                }
                next = Some(value);
            }
            None => {
                let shared = open.pop().and_then(|closed| closed.shared);
                bytes = bytes.saturating_add(1);
                if let Some((place, before)) = shared {
                    counted.insert(place, bytes - before);
                }
            }
        }
    }
}

/// From how many bytes on a text with more holders than one is counted once, and
/// what it counted as kept for the next time that the value holds it.
const LONG: usize = 64;

/// A list or a record that is being counted: its elements, whether none of them was
/// counted yet, and, where it has more holders than one, its place and the count
/// before it.
struct Counted<'a> {
    inside: Open<'a>,
    first: bool,
    shared: Option<(usize, u64)>,
}

/// A list or a record that is being written.
enum Open<'a> {
    List(std::slice::Iter<'a, Value>),
    Record(RecordIter<'a>),
}

/// Writes a value as JSON: a record is an object, a list an array, `none` is `null`, a
/// duration is its seconds as a number, and a time is its text of RFC 3339. On one
/// line, with a space after each comma and colon, or with `indent`, each element and
/// each field on a line of its own, so many spaces further in for each level.
///
/// JSON has no bytes, and the same bytes have several writings as a text. So they fail
/// here, unless `marks` says to write them as `{"$bytes": "…"}`, in base64: what a tool of
/// cotl writes for one that reads it. A record with a name that begins with `$` is then a
/// list of pairs in `$record`, as in a recording, so that none is taken for bytes.
///
/// What is open is kept in a list, and not in calls inside one another, so a value may
/// be as deep as a file can make it.
pub(crate) fn write_json(
    value: &Value,
    indent: Option<usize>,
    marks: bool,
    zone: &dyn Zone,
    out: &mut String,
    work: &mut Work,
) -> Fallible<()> {
    // Each way is made on its own: what a file writes as JSON does not pay for the marks.
    if marks {
        write_json_as::<true>(value, indent, zone, out, work)
    } else {
        write_json_as::<false>(value, indent, zone, out, work)
    }
}

fn write_json_as<const MARKS: bool>(
    value: &Value,
    indent: Option<usize>,
    zone: &dyn Zone,
    out: &mut String,
    work: &mut Work,
) -> Fallible<()> {
    let line = |out: &mut String, depth: usize| {
        if let Some(indent) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', indent * depth));
        }
    };
    // Of each, whether nothing of it is written yet, and whether it is a record whose fields
    // are written as pairs.
    let mut open: Vec<(Open<'_>, bool, bool)> = Vec::new();
    let mut next = Some(value);
    loop {
        if let Some(value) = next.take() {
            match value {
                Value::Text(text) => write_text(out, text.as_str()),
                Value::Bytes(bytes) if MARKS => {
                    out.push_str("{\"$bytes\": \"");
                    write_base64(&bytes.reading(), false, out);
                    out.push_str("\"}");
                }
                Value::Bytes(_) => return Err(no_bytes(value)),
                Value::List(list) if list.is_empty() => out.push_str("[]"),
                Value::Record(record) if record.is_empty() => out.push_str("{}"),
                Value::List(list) => {
                    out.push('[');
                    open.push((Open::List(list.iter()), true, false));
                }
                Value::Record(record) if MARKS && has_marked_name(record) => {
                    out.push_str("{\"$record\": [");
                    open.push((Open::Record(record.iter()), true, true));
                }
                Value::Record(record) => {
                    out.push('{');
                    open.push((Open::Record(record.iter()), true, false));
                }
                plain => write_plain(plain, zone, out),
            }
            work.text_fits(out.len())?;
        }
        let depth = open.len();
        let Some((inside, first, pairs)) = open.last_mut() else {
            break;
        };
        let (found, close) = match inside {
            Open::List(elements) => (elements.next().map(|element| (None, element)), ']'),
            Open::Record(fields) if MARKS && *pairs => {
                // The pair before is written to its end by now.
                if !std::mem::take(first) {
                    out.push(']');
                }
                match fields.next() {
                    Some((name, value)) => {
                        work.count(1)?;
                        out.push_str(if out.ends_with(']') { ", [" } else { "[" });
                        write_text(out, name.as_str());
                        out.push_str(", ");
                        next = Some(value);
                    }
                    None => {
                        open.pop();
                        out.push_str("]}");
                    }
                }
                continue;
            }
            Open::Record(fields) => (fields.next().map(|(name, field)| (Some(name), field)), '}'),
        };
        match found {
            Some((name, value)) => {
                work.count(1)?;
                if !std::mem::take(first) {
                    out.push_str(if indent.is_some() { "," } else { ", " });
                }
                line(out, depth);
                if let Some(name) = name {
                    write_text(out, name.as_str());
                    out.push_str(": ");
                }
                next = Some(value);
            }
            None => {
                open.pop();
                line(out, depth - 1);
                out.push(close);
            }
        }
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn no_bytes(value: &Value) -> Box<Failure> {
    let message = "JSON has no bytes: `base64.encode` or `hex.encode` gives a text of them, which `base64.decode` or `hex.decode` reads";
    crate::failure::wrong_kind(&[value], message.to_owned())
}

/// Whether a record has a name that begins as the mark of a value does.
fn has_marked_name(record: &Record) -> bool {
    let mut names = record.iter().map(|(name, _)| name.as_str());
    names.any(|name| name.starts_with('$'))
}

/// The same on one line, of a value that a file writes, whose length the file bounds. Bytes
/// are marked as such.
pub(crate) fn json_line(value: &Value) -> String {
    let limits = Limits {
        text: u64::MAX,
        ..Limits::default()
    };
    let mut out = String::new();
    let written = write_json(
        value,
        None,
        true,
        &Ahead(0),
        &mut out,
        &mut Work::new(None, limits),
    );
    debug_assert!(written.is_ok(), "nothing bounds the writing");
    out
}

pub(super) fn text(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let indent = match given.may_int(1)? {
        None => None,
        Some(indent @ 0..=16) => Some(indent as usize),
        Some(_) => {
            return Err(given.fail(FailureCode::OutOfRange, "`indent` is from 0 to 16 spaces"));
        }
    };
    let mut written = String::new();
    write_json(given.value(0), indent, false, zone, &mut written, work)?;
    work.make_text(written.len())?;
    Ok(Value::text(written))
}

pub(super) fn time_parse(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    match time::read(text.as_str().trim()) {
        Some(moment) => Ok(Value::Time(moment)),
        None => Err(given.fail(FailureCode::BadInput, time::NO_TIME)),
    }
}

pub(super) fn time_text(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let Value::Time(moment) = given.value(0) else {
        return Err(given.wrong(0, "a time"));
    };
    let mut written = String::new();
    time::write(*moment, zone, &mut written);
    work.make_text(written.len())?;
    Ok(Value::text(written))
}

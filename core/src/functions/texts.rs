//! The functions of texts: `len`, `kind`, `lower`, `upper`, `trim`, `strip_prefix`,
//! `strip_suffix`, `split`, `join`, `lines`, `replace`, `find`, `slice`, `pad` and `text`.

use super::given::Given;
use super::{PARTS, bytes};
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::ops;
use crate::time::Zone;
use crate::value::{List, Part, Text, Value};

pub(super) fn len(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let count = match given.value(0) {
        Value::Text(text) => {
            work.through_text(text.len())?;
            text.as_str().chars().count()
        }
        Value::Bytes(bytes) => bytes.len(),
        Value::List(list) => list.len(),
        Value::Record(record) => record.len(),
        _ => return Err(given.wrong(0, "a text, bytes, a list or a record")),
    };
    Ok(Value::Int(count as i64))
}

pub(super) fn kind(given: &Given<'_>, _: &dyn Zone, _: &mut Work) -> Fallible<Value> {
    Ok(Value::text(given.value(0).kind().as_str()))
}

pub(super) fn lower(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.make_text(text.len())?;
    let lower = text.as_str().to_lowercase();
    // A few letters are longer in lower case, as `İ` is.
    work.text_fits(lower.len())?;
    Ok(Value::text(lower))
}

pub(super) fn upper(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.make_text(text.len())?;
    let upper = text.as_str().to_uppercase();
    // A few letters are more than one in upper case, as `ß` is.
    work.text_fits(upper.len())?;
    Ok(Value::text(upper))
}

pub(super) fn trim(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    let trimmed = text.as_str().trim();
    Ok(if trimmed.len() == text.len() {
        Value::Text(text.clone())
    } else {
        Value::text(trimmed)
    })
}

pub(super) fn strip_prefix(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (text, prefix) = (given.text(0)?, given.text(1)?);
    work.through_text(text.len())?;
    let rest = text.as_str().strip_prefix(prefix.as_str());
    Ok(without(text, prefix, rest))
}

pub(super) fn strip_suffix(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (text, suffix) = (given.text(0)?, given.text(1)?);
    work.through_text(text.len())?;
    let rest = text.as_str().strip_suffix(suffix.as_str());
    Ok(without(text, suffix, rest))
}

/// What is left of a text without a part of it, or the text where it has not got it.
fn without(text: &Text, part: &Text, rest: Option<&str>) -> Value {
    match rest {
        Some(rest) if !part.is_empty() => Value::text(rest),
        _ => Value::Text(text.clone()),
    }
}

/// The parts of a text as a list, with room for so many of them. Where the parts are
/// counted by one look at the bytes, the list is made at its size and is not moved as
/// it grows; where they are not, the room is none.
///
/// The list holds the text and where each part lies, and no text for a part: a part
/// becomes one when it is read. Each part counts as an element that is made does, so a
/// file counts the same as with a text for each.
fn parts(
    whole: &Text,
    parts: impl Iterator<Item = Part>,
    room: usize,
    work: &mut Work,
) -> Fallible<Value> {
    let most = usize::try_from(work.limits().list).unwrap_or(usize::MAX);
    let mut made = Vec::with_capacity(room.min(most));
    for part in parts {
        work.list_fits(made.len() + 1)?;
        work.count(1)?;
        made.push(part);
    }
    Ok(Value::List(List::of_parts(whole.clone(), made)))
}

/// How often a byte stands in a text.
fn count_of(byte: u8, text: &str) -> usize {
    text.bytes().filter(|own| *own == byte).count()
}

/// The parts of a text between `sep`, or between runs of white space. With an empty
/// `sep`, its characters. With `max`, the last of so many parts is the rest of the text.
pub(super) fn split(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = match given.value(0) {
        Value::Text(text) => text,
        Value::Bytes(whole) => return bytes::split(given, whole, work),
        _ => return Err(given.wrong(0, "a text or bytes")),
    };
    work.through_text(text.len())?;
    let whole = text.as_str();
    let piece = |piece: &str| Part::of(piece, whole);
    let sep = given.may_text(1)?;
    if let Some(most) = given.may_int(2)? {
        if most < PARTS.number {
            return Err(given.fail(FailureCode::OutOfRange, PARTS.why));
        }
        let most = usize::try_from(most).unwrap_or(usize::MAX);
        let sep = sep.map(Text::as_str);
        return parts(text, first_parts(whole, sep, most).map(piece), 0, work);
    }
    let Some(sep) = sep else {
        return parts(text, whole.split_whitespace().map(piece), 0, work);
    };
    match sep.as_str().as_bytes() {
        [] => {
            let characters = whole.char_indices();
            parts(
                text,
                characters.map(|(at, character)| Part::at(at, at + character.len_utf8(), whole)),
                whole.chars().count(),
                work,
            )
        }
        // What stands between is most often one byte. The parts are then counted by one
        // look at the bytes, and found by going through the bytes: a line of a log split
        // so, with one field read, took a fifth to a quarter less time than with a
        // search for a text (experiment "The values of cotl on their own"). A text of
        // one byte is one of ASCII, so each part ends where a character does, and each
        // begins one byte after the part before it ends.
        [byte] => {
            let mut from = 0;
            let pieces = whole.as_bytes().split(|own| own == byte);
            parts(
                text,
                pieces.map(|piece| {
                    let part = Part::at(from, from + piece.len(), whole);
                    from += piece.len() + 1;
                    part
                }),
                count_of(*byte, whole) + 1,
                work,
            )
        }
        _ => parts(text, whole.split(sep.as_str()).map(piece), 0, work),
    }
}

/// The parts of a text as [`split`] has them, no more than `most`: the last one is what
/// is left of the text then, between white space without what stands at its ends.
fn first_parts<'t>(
    text: &'t str,
    sep: Option<&'t str>,
    most: usize,
) -> impl Iterator<Item = &'t str> {
    let mut left = match sep {
        None => Some(text.trim()).filter(|text| !text.is_empty()),
        Some("") => Some(text).filter(|text| !text.is_empty()),
        Some(_) => Some(text),
    };
    let mut given = 1;
    std::iter::from_fn(move || {
        let rest = left.take()?;
        if given == most {
            return Some(rest);
        }
        given += 1;
        let (part, after) = match sep {
            None => match rest.split_once(char::is_whitespace) {
                Some((part, after)) => (part, Some(after.trim_start())),
                None => (rest, None),
            },
            Some("") => {
                let first = rest.chars().next().map_or(0, char::len_utf8);
                let (part, after) = rest.split_at(first);
                (part, Some(after).filter(|after| !after.is_empty()))
            }
            Some(sep) => match rest.split_once(sep) {
                Some((part, after)) => (part, Some(after)),
                None => (rest, None),
            },
        };
        left = after;
        Some(part)
    })
}

/// The elements of a list joined, each written as `text` writes it.
pub(super) fn join(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    if let Value::Bytes(sep) = given.value(1) {
        return bytes::join(given, list, sep, work);
    }
    let sep = given.may_text(1)?.map_or("", |sep| sep.as_str());
    // The room for the elements that are texts, no more than a text may hold here.
    let texts = list.iter().map(|element| match element {
        Value::Text(text) => text.len(),
        _ => 0,
    });
    let room = texts.sum::<usize>() + sep.len() * list.len().saturating_sub(1);
    let mut joined = String::with_capacity(room.min(work.most_text()));
    for (at, element) in list.iter().enumerate() {
        work.count(1)?;
        if at > 0 {
            joined.push_str(sep);
        }
        if matches!(element, Value::Bytes(_)) {
            let message = "bytes are joined with bytes between them: `join(parts, x\"\")` puts them one after another";
            return Err(given.fail(FailureCode::WrongKind, message));
        }
        ops::show(element, zone, &mut joined)?;
        work.text_fits(joined.len())?;
    }
    work.through_text(joined.len())?;
    Ok(Value::text(joined))
}

pub(super) fn lines(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.len())?;
    // A line more than the text has, where it ends with the end of a line.
    let room = count_of(b'\n', text.as_str()) + 1;
    let whole = text.as_str();
    parts(
        text,
        whole.lines().map(|line| Part::of(line, whole)),
        room,
        work,
    )
}

pub(super) fn replace(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (text, old, new) = (given.text(0)?, given.text(1)?, given.text(2)?);
    let exactly = places(given.may_int(3)?, "`replace`")?;
    if old.is_empty() {
        return Err(given.fail(
            FailureCode::BadInput,
            "`old` is empty, so there is nothing to look for",
        ));
    }
    work.through_text(text.len())?;
    // How long the text gets is known before it is made.
    let found = text.as_str().matches(old.as_str()).count();
    just_so_many(found, exactly, "`replace`: `old`")?;
    if found == 0 {
        return Ok(Value::Text(text.clone()));
    }
    let made = (text.len() - found * old.len()).saturating_add(found.saturating_mul(new.len()));
    work.make_text(made)?;
    Ok(Value::text(
        text.as_str().replace(old.as_str(), new.as_str()),
    ))
}

/// The `exactly` of `replace` and `re.replace`, as a count.
pub(super) fn places(exactly: Option<i64>, of: &str) -> Fallible<Option<u64>> {
    match exactly.map(u64::try_from) {
        None => Ok(None),
        Some(Ok(count)) if count > 0 => Ok(Some(count)),
        Some(_) => Err(Failure::by_language(
            FailureCode::OutOfRange,
            format!("{of}: `exactly` is 1 or more"),
        )),
    }
}

/// Fails where a text has not as many places as `exactly` says. `what` is looked for.
pub(super) fn just_so_many(found: usize, exactly: Option<u64>, what: &str) -> Fallible<()> {
    match exactly {
        Some(exactly) if found as u64 != exactly => {
            let places = match found {
                0 => "nowhere in".to_owned(),
                1 => "in 1 place of".to_owned(),
                more => format!("in {more} places of"),
            };
            Err(Failure::by_language(
                FailureCode::BadInput,
                format!("{what} is {places} the text, and `exactly` is {exactly}"),
            ))
        }
        _ => Ok(()),
    }
}

/// The first place of a part or of an element, from the start of the whole. It counts what it
/// goes through: from `from` up to the end of what it finds, or up to the end.
pub(super) fn find(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (x, what) = (given.value(0), given.value(1));
    match (x, what) {
        (Value::Text(_), Value::Text(_)) | (Value::Bytes(_), Value::Bytes(_)) => {}
        (Value::List(_), _) => {}
        (Value::Text(_), _) => return Err(given.wrong(1, "a text")),
        (Value::Bytes(_), _) => return Err(given.wrong(1, "bytes")),
        _ => {
            let mut failure = given.wrong(0, "a text, bytes or a list");
            if matches!(x, Value::Record(_)) {
                failure.message.push_str(": ");
                failure.message.push_str(super::FIELDS_HAVE_NO_PLACE);
            }
            return Err(failure);
        }
    }
    let from = given.may_int(2)?.unwrap_or(0);
    let nothing = |of: &str| given.fail(FailureCode::BadInput, of);
    let found = match (x, what) {
        (Value::Text(text), Value::Text(part)) => {
            if part.is_empty() {
                return Err(nothing(
                    "`what` is empty, and an empty text stands everywhere",
                ));
            }
            // The place in bytes: the characters before it are counted only from the end.
            let from = match usize::try_from(from) {
                Ok(from) => text.byte_of(from),
                Err(_) => text.byte_of(clamped(from, text.characters())),
            };
            let all = text.as_str().as_bytes();
            // A character begins where the first byte of one stands, so that a text is found
            // among the bytes of another only where its characters are.
            place_from(part.as_str().as_bytes(), all, from, work)?.map(|byte| text.number_of(byte))
        }
        (Value::Bytes(bytes), Value::Bytes(part)) => {
            if part.is_empty() {
                return Err(nothing("`what` is empty, and no bytes stand everywhere"));
            }
            let from = clamped(from, bytes.len());
            place_from(&part.reading(), &bytes.reading(), from, work)?
        }
        (Value::List(list), _) => {
            let from = clamped(from, list.len());
            ops::first_of(what, &list.as_slice()[from..], work)?.map(|at| from + at)
        }
        _ => None,
    };
    match found {
        Some(at) => Ok(Value::Int(at as i64)),
        None => Err(given.fail(
            FailureCode::NotThere,
            match x {
                Value::List(_) => "no element from there on is equal to `what`",
                _ => "`what` does not stand there",
            },
        )),
    }
}

/// The first place from `from` on at which a part stands among bytes, which counts the bytes
/// from `from` up to the end of the part, or up to the end of all without one.
fn place_from(part: &[u8], among: &[u8], from: usize, work: &mut Work) -> Fallible<Option<usize>> {
    let rest = &among[from..];
    let found = ops::place_of_part(part, rest);
    work.through_text(found.map_or(rest.len(), |at| at + part.len()))?;
    Ok(found.map(|at| from + at))
}

/// A place of `slice` or of `find`: from the end when negative, and an end where it is past
/// one.
fn clamped(at: i64, length: usize) -> usize {
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    let from_start = if at < 0 {
        at.saturating_add(length)
    } else {
        at
    };
    from_start.clamp(0, length) as usize
}

pub(super) fn slice(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (from, to) = (given.int(1)?, given.may_int(2)?);
    match given.value(0) {
        Value::List(list) => {
            let from = clamped(from, list.len());
            let to = to
                .map_or(list.len(), |to| clamped(to, list.len()))
                .max(from);
            work.make_list(to - from)?;
            Ok(Value::list(list.as_slice()[from..to].to_vec()))
        }
        Value::Text(text) => {
            work.through_text(text.len())?;
            let characters = text.as_str();
            let length = if characters.is_ascii() {
                characters.len()
            } else {
                characters.chars().count()
            };
            let from = clamped(from, length);
            let to = to.map_or(length, |to| clamped(to, length)).max(from);
            if from == 0 && to == length {
                return Ok(Value::Text(text.clone()));
            }
            // Where a character begins, in bytes.
            let byte = |at: usize| {
                if characters.is_ascii() {
                    at
                } else {
                    characters
                        .char_indices()
                        .nth(at)
                        .map_or(characters.len(), |(byte, _)| byte)
                }
            };
            Ok(Value::text(&characters[byte(from)..byte(to)]))
        }
        Value::Bytes(whole) => {
            let from = clamped(from, whole.len());
            let to = to
                .map_or(whole.len(), |to| clamped(to, whole.len()))
                .max(from);
            bytes::slice(whole, from, to, work)
        }
        _ => Err(given.wrong(0, "a text, bytes or a list")),
    }
}

/// A text with spaces behind it, or before it, until it has so many characters.
pub(super) fn pad(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (text, width, left) = (given.text(0)?, given.int(1)?, given.may_bool(2)?);
    work.through_text(text.len())?;
    let characters = text.as_str().chars().count();
    let width = usize::try_from(width).unwrap_or(0);
    let Some(spaces) = width.checked_sub(characters).filter(|spaces| *spaces > 0) else {
        return Ok(Value::Text(text.clone()));
    };
    let length = text.len().saturating_add(spaces);
    work.make_text(length)?;
    let mut padded = String::with_capacity(length);
    if !left {
        padded.push_str(text.as_str());
    }
    padded.extend(std::iter::repeat_n(' ', spaces));
    if left {
        padded.push_str(text.as_str());
    }
    Ok(Value::text(padded))
}

pub(super) fn text(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    if let Some(written) = super::numbers::written(given, work)? {
        return Ok(Value::text(written));
    }
    if let Value::Text(text) = given.value(0) {
        return Ok(Value::Text(text.clone()));
    }
    let mut written = String::new();
    ops::show(given.value(0), zone, &mut written)?;
    work.make_text(written.len())?;
    Ok(Value::text(written))
}

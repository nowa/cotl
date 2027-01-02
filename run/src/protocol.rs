//! What a host of rules and a source that gives a pack say to one another (RFC 0019,
//! "The protocol"): lines of JSON, each one object with a field `kind`. The host of a
//! script speaks so with the program of a pack as well (RFC 0018, "Packs from a
//! program").
//!
//! The source says `hello`, each event that came, and what became of each call. The
//! host says the watches, what the rules answered to an event, and each call of an
//! action of the pack. A line is read as `json.parse` reads a text, within the
//! limits of the place, and written as `json.text` writes a value: `none` as `null`,
//! a duration as its seconds, and a time as its text, in UTC, so that a line is the
//! same on every machine. A text that the pack calls a time or bytes is that again where
//! the host takes the fields of an event and what a call gave (`Schema::read_wire`), and
//! bytes that go are such a text by what the pack says of them (`Schema::to_wire`).
//!
//! Where both sides say `bytes`, bytes go behind the line as they are: the line says how long
//! each piece is, and `{"$at": N}` stands for the piece N (see [`crate::messages`]).
//!
//! What the host says is written without a wait. A source that does not read leaves
//! it in the pipe, and past that here, up to what a text of the place may be.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::Duration;

use cotl_core::{
    Ahead, By, Failure, FailureCode, Fallible, Limits, Pack, Record, Schema, Value, tools,
};
use cotl_rules::Missed;

use crate::messages::{Message, Pieces};
use crate::sys;

/// The number of the protocol that this host speaks.
pub(crate) const PROTOCOL: i64 = 0;

/// How long a host waits for the `hello` of a program that speaks the protocol.
pub(crate) const HELLO: Duration = Duration::from_secs(5);

/// What is said where a program that may write bytes behind a line wrote one of which nobody
/// knows how much follows it.
pub(crate) const ASTRAY: &str =
    "a line of it does not say how many bytes follow, so nobody knows where its next line begins";

/// A line that a source wrote, as the host takes it.
#[derive(Debug)]
pub(crate) enum Said {
    /// The first line: the number of the protocol, and the name and the version of
    /// the pack, each as it was written.
    Hello {
        protocol: Value,
        pack: Value,
        version: Value,
        /// Whether it can write bytes behind a line and read them there.
        bytes: bool,
    },
    Event(Event),
    /// The answer to the event that the source calls this is not needed any more.
    Cancel {
        event: Value,
    },
    /// A call was done, and gives this.
    Done {
        call: i64,
        gives: Value,
        /// The bytes behind the line, where there may be some.
        pieces: Option<Vec<Value>>,
    },
    /// A call failed.
    Failed {
        call: i64,
        failure: Box<Failure>,
    },
    /// The next element of a stream.
    Element {
        stream: i64,
        gives: Value,
        /// As those of [`Said::Done`].
        pieces: Option<Vec<Value>>,
    },
    /// A stream has no more elements: it has ended, or it ends with this failure.
    NoMore {
        stream: i64,
        failure: Option<Box<Failure>>,
    },
}

/// What the host waits for, by the number that it gave it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Number {
    /// The end of a call.
    Call(i64),
    /// The next element of a stream.
    Stream(i64),
}

/// An event that came at the source.
#[derive(Debug)]
pub(crate) struct Event {
    /// What the source calls it, a text or a whole number: the answer carries it.
    pub(crate) id: Option<Value>,
    pub(crate) name: String,
    /// The watches that it is for, by their numbers. Without them it is for every
    /// watch of its name.
    pub(crate) watches: Option<Vec<i64>>,
    pub(crate) fields: Record,
    /// As those of [`Said::Done`].
    pub(crate) pieces: Option<Vec<Value>>,
}

/// A line that the host passes over, and why.
#[derive(Debug)]
pub(crate) struct Passed {
    /// What kind of thing was wrong, for what is said once in a while.
    pub(crate) of: &'static str,
    pub(crate) why: String,
    /// Of a line that says `event` and could be read so far: what the source calls
    /// the event, which an answer carries, and its name where it has one.
    pub(crate) event: Option<(Value, Option<String>)>,
    /// Of a line that says what became of a call, or what the next element of a stream is,
    /// and passes a limit: the number of that, where it could be read.
    pub(crate) of_number: Option<Number>,
}

fn passed(of: &'static str, why: impl Into<String>) -> Passed {
    Passed {
        of,
        why: why.into(),
        event: None,
        of_number: None,
    }
}

/// Reads the object that a line of a source is.
pub(crate) fn object_of(line: &str, limits: Limits) -> Result<Record, Passed> {
    match Value::from_json(line, limits) {
        Ok(Value::Record(object)) => Ok(object),
        Ok(_) => Err(passed("line", "the line is no object of JSON")),
        // Something in the line is more than a value of the place may be. Where
        // the line is an event, it is refused with what the source calls it.
        Err(failure) if failure.code == FailureCode::Limit => {
            let glimpse = glimpse(line, limits);
            let (event, of_number) = match glimpse {
                Some(Glimpse::Event(id, name)) => (Some((id, name)), None),
                Some(Glimpse::Number(number)) => (None, Some(number)),
                None => (None, None),
            };
            Err(Passed {
                of: "limit",
                why: format!("the line passes a limit of the place: {}", failure.message),
                event,
                of_number,
            })
        }
        Err(failure) => Err(passed(
            "line",
            format!("the line is no object of JSON: {}", failure.message),
        )),
    }
}

/// How long each of the pieces is that follow a line, by what its object says in `bytes`. A
/// line that passes a limit of the place may say it as well. Where nobody can tell, this is
/// why.
pub(crate) fn follows(
    line: &str,
    object: &Result<Record, Passed>,
    limits: Limits,
) -> Result<Vec<u64>, String> {
    let walked;
    let bytes = match object {
        Ok(object) => object.get_str("bytes"),
        Err(passed) if passed.of == "limit" => {
            walked = walk(line, limits).filter(|fields| fields.whole);
            let Some(fields) = &walked else {
                return Err(passed.why.clone());
            };
            fields.bytes.as_ref()
        }
        Err(passed) => return Err(passed.why.clone()),
    };
    let length = |length: &Value| match length {
        Value::Int(length) => u64::try_from(*length).ok(),
        _ => None,
    };
    let lengths = match bytes {
        None | Some(Value::None) => Some(Vec::new()),
        Some(Value::List(lengths)) => lengths.iter().map(length).collect(),
        Some(_) => None,
    };
    lengths.ok_or_else(|| "its `bytes` are no list of lengths".to_owned())
}

/// Reads a line of a source behind which no bytes can stand.
#[cfg(test)]
pub(crate) fn read(line: &str, limits: Limits) -> Result<Said, Passed> {
    said(Message::of(line, limits), limits)
}

/// What a message of a source says.
pub(crate) fn said(message: Message, limits: Limits) -> Result<Said, Passed> {
    let Message { object, pieces } = message;
    let said = said_in(object?)?;
    let pieces = match pieces {
        Pieces::Never => return Ok(said),
        Pieces::Here(pieces) => pieces,
        Pieces::Over(all) => {
            let over = |event, of_number| Passed {
                of: "limit",
                why: format!(
                    "the bytes behind the line are {all}, and a text of the place has at most {}",
                    limits.text
                ),
                event,
                of_number,
            };
            return match said {
                Said::Event(event) => Err(over(event.id.map(|id| (id, Some(event.name))), None)),
                Said::Done { call, .. } => Err(over(None, Some(Number::Call(call)))),
                Said::Element { stream, .. } => Err(over(None, Some(Number::Stream(stream)))),
                // The others have no place for bytes, and say what they say.
                said => Ok(said),
            };
        }
    };
    Ok(match said {
        Said::Event(event) => Said::Event(Event {
            pieces: Some(pieces),
            ..event
        }),
        Said::Done { call, gives, .. } => Said::Done {
            call,
            gives,
            pieces: Some(pieces),
        },
        Said::Element { stream, gives, .. } => Said::Element {
            stream,
            gives,
            pieces: Some(pieces),
        },
        said => said,
    })
}

/// What an object says, without what follows its line.
fn said_in(object: Record) -> Result<Said, Passed> {
    let kind = match object.get_str("kind") {
        Some(Value::Text(kind)) => kind.as_str().to_owned(),
        _ => return Err(passed("line", "the object has no `kind` that is a text")),
    };
    let field = |name: &str| object.get_str(name).cloned().unwrap_or(Value::None);
    let number = |of: &'static str, name: &str| match object.get_str(name) {
        Some(Value::Int(number)) => Ok(*number),
        _ => Err(passed(
            of,
            format!("`{of}` has no `{name}` that is a whole number"),
        )),
    };
    match kind.as_str() {
        "hello" => Ok(Said::Hello {
            protocol: field("protocol"),
            pack: field("pack"),
            version: field("version"),
            bytes: matches!(object.get_str("bytes"), Some(says) if says.equals(&Value::bool(true))),
        }),
        "event" => {
            // The event is refused with what it is called, where that could be read:
            // a source that waits for an answer is then answered.
            let id = match object.get_str("event") {
                None | Some(Value::None) => None,
                Some(id @ (Value::Text(_) | Value::Int(_))) => Some(id.clone()),
                Some(_) => {
                    return Err(passed(
                        "event",
                        "the `event` of an event is a text or a whole number",
                    ));
                }
            };
            let refused = |why: String, name: Option<String>| Passed {
                of: "event",
                why,
                event: id.clone().map(|id| (id, name)),
                of_number: None,
            };
            let name = match object.get_str("name") {
                Some(Value::Text(name)) => name.as_str().to_owned(),
                _ => {
                    return Err(refused(
                        "the event has no `name` that is a text".into(),
                        None,
                    ));
                }
            };
            let watches = match object.get_str("watches") {
                None | Some(Value::None) => None,
                Some(Value::List(list)) => {
                    let mut numbers = Vec::with_capacity(list.len());
                    for watch in list.iter() {
                        match watch {
                            Value::Int(number) => numbers.push(*number),
                            _ => {
                                return Err(refused(
                                    format!(
                                        "the `watches` of the event `{name}` are no whole numbers"
                                    ),
                                    Some(name),
                                ));
                            }
                        }
                    }
                    Some(numbers)
                }
                Some(_) => {
                    return Err(refused(
                        format!("the `watches` of the event `{name}` are no list"),
                        Some(name),
                    ));
                }
            };
            let fields = match object.get_str("fields") {
                None | Some(Value::None) => Record::default(),
                Some(Value::Record(fields)) => fields.clone(),
                Some(_) => {
                    return Err(refused(
                        format!("the `fields` of the event `{name}` are no object"),
                        Some(name),
                    ));
                }
            };
            Ok(Said::Event(Event {
                id,
                name,
                watches,
                fields,
                pieces: None,
            }))
        }
        "cancel" => match object.get_str("event") {
            Some(event @ (Value::Text(_) | Value::Int(_))) => Ok(Said::Cancel {
                event: event.clone(),
            }),
            _ => Err(passed(
                "cancel",
                "the `event` of a `cancel` is a text or a whole number",
            )),
        },
        "done" => Ok(Said::Done {
            call: number("done", "call")?,
            gives: field("gives"),
            pieces: None,
        }),
        "failed" => Ok(Said::Failed {
            call: number("failed", "call")?,
            failure: failure_in(&object, object.get_str("final")),
        }),
        "element" => Ok(Said::Element {
            stream: number("element", "stream")?,
            gives: field("gives"),
            pieces: None,
        }),
        "no_more" => Ok(Said::NoMore {
            stream: number("no_more", "stream")?,
            failure: match object.get_str("code") {
                None | Some(Value::None) => None,
                Some(_) => Some(failure_in(&object, None)),
            },
        }),
        other => Err(passed(
            "kind",
            format!(
                "a line of the kind `{}` is none that the host takes",
                one_word(other)
            ),
        )),
    }
}

/// The failure that an object says, with its `code` and its `message`. It is one that a `fail`
/// with a record makes: a code that is a word, a message, and whether the same call would fail
/// again.
fn failure_in(object: &Record, is_final: Option<&Value>) -> Box<Failure> {
    let mut failed = Record::default();
    let code = match object.get_str("code") {
        None | Some(Value::None) => Value::text("failed"),
        Some(code) => code.clone(),
    };
    failed.set("code".into(), code);
    let message = match object.get_str("message") {
        None | Some(Value::None) => Value::text(""),
        Some(message) => message.clone(),
    };
    failed.set("message".into(), message);
    if let Some(last) = is_final {
        failed.set("final".into(), last.clone());
    }
    // It is what the host answers, whoever wrote it.
    let mut failure = tools::failure_of(&Value::Record(failed));
    failure.by = By::Host;
    failure
}

/// What a line that could not be read as a whole says of itself.
#[derive(Debug)]
enum Glimpse {
    /// It is an event: what the source calls it, and its name where it has one.
    Event(Value, Option<String>),
    /// It says what became of something that the host waits for.
    Number(Number),
}

/// What a line that could not be read as a whole says of itself, where it is an
/// object of the kind `event`, `done`, `failed`, `element` or `no_more` and names its event,
/// its call or its stream. The
/// line is gone through at its first level alone. A
/// list or an object in it is passed over by its brackets, and nothing of it is
/// made, so no limit of the place stands in the way. What the fields `kind`,
/// `event`, `name`, `call` and `stream` hold is read as a line is, where it is a text or a
/// number.
fn glimpse(line: &str, limits: Limits) -> Option<Glimpse> {
    let fields = walk(line, limits)?;
    let Some(Value::Text(kind)) = &fields.kind else {
        return None;
    };
    if kind.as_str() != "event" {
        return fields.number().flatten().map(Glimpse::Number);
    }
    let Fields { id, name, .. } = fields;
    let id = id.filter(|id| matches!(id, Value::Text(_) | Value::Int(_)))?;
    let name = match name {
        Some(Value::Text(name)) => Some(name.as_str().to_owned()),
        _ => None,
    };
    Some(Glimpse::Event(id, name))
}

/// The fields of a line that say what it is about, as far as they were found.
struct Fields {
    kind: Option<Value>,
    id: Option<Value>,
    name: Option<Value>,
    call: Option<Value>,
    stream: Option<Value>,
    bytes: Option<Value>,
    /// Whether the walk came to the end of the object, and nothing stood behind it.
    whole: bool,
}

impl Fields {
    /// Of a line that says what became of something that the host waits for, which that is,
    /// where it was found. `None` for a line that says no such thing.
    fn number(&self) -> Option<Option<Number>> {
        let Some(Value::Text(kind)) = &self.kind else {
            return None;
        };
        let (number, of): (_, fn(i64) -> Number) = match kind.as_str() {
            "done" | "failed" => (&self.call, Number::Call),
            "element" | "no_more" => (&self.stream, Number::Stream),
            _ => return None,
        };
        Some(match number {
            Some(Value::Int(number)) => Some(of(*number)),
            _ => None,
        })
    }
}

/// Goes through a line at its first level. Nothing is given for a line that is no
/// object, or that has a field of these twice.
fn walk(line: &str, limits: Limits) -> Option<Fields> {
    let bytes = line.as_bytes();
    let read = |written: &str| Value::from_json(written, limits).ok();
    let (mut kind, mut id, mut name, mut call) = (None, None, None, None);
    let (mut stream, mut lengths) = (None, None);
    let mut whole = false;
    // A name that is written with a backslash may be one of these, and is not read here.
    let mut plain = true;
    let mut at = spaces(bytes, 0);
    if bytes.get(at) != Some(&b'{') {
        return None;
    }
    at += 1;
    // What cannot be followed ends the walk, with what was found until there.
    loop {
        at = spaces(bytes, at);
        if bytes.get(at) != Some(&b'"') {
            break;
        }
        let Some(after) = text_end(bytes, at) else {
            break;
        };
        // The ends that the walk finds stand after bytes of ASCII, so a text is cut
        // at a character.
        let field = &line[at..after];
        plain &= !field.contains('\\');
        at = spaces(bytes, after);
        if bytes.get(at) != Some(&b':') {
            break;
        }
        at = spaces(bytes, at + 1);
        let Some(after) = value_end(bytes, at) else {
            break;
        };
        let nested = matches!(bytes[at], b'{' | b'[');
        let slot = match field {
            "\"kind\"" => Some(&mut kind),
            "\"event\"" => Some(&mut id),
            "\"name\"" => Some(&mut name),
            "\"call\"" => Some(&mut call),
            "\"stream\"" => Some(&mut stream),
            "\"bytes\"" => Some(&mut lengths),
            _ => None,
        };
        if let Some(slot) = slot {
            // A name that stands twice in one object makes the line no JSON, as the
            // reader of a whole line has it: nothing is found in such a line.
            if slot.is_some() {
                return None;
            }
            // A list of lengths is read. One that cannot be is no list, and not none at all.
            *slot = Some(if field == "\"bytes\"" {
                read(&line[at..after]).unwrap_or(Value::bool(false))
            } else if nested {
                Value::None
            } else {
                read(&line[at..after]).unwrap_or(Value::None)
            });
        }
        at = spaces(bytes, after);
        if bytes.get(at) != Some(&b',') {
            whole = plain && bytes.get(at) == Some(&b'}') && spaces(bytes, at + 1) == bytes.len();
            break;
        }
        at += 1;
    }
    Some(Fields {
        kind,
        id,
        name,
        call,
        stream,
        bytes: lengths,
        whole,
    })
}

/// What the beginning of a line that is longer than a text may be, or that is no text,
/// says of what the host waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum About {
    /// It says what became of this.
    Number(Number),
    /// It is about nothing of it.
    Nothing,
    /// It does not say, so it may be about any.
    Any,
}

/// The failure of a call, or of a stream, whose answer stood in a line that was longer than a
/// text may be, or no text.
pub(crate) fn lost(of: &str, failure: &Failure) -> Box<Failure> {
    let why = format!("{of}: {}, and what it says is lost", failure.message);
    let mut told = Failure::new(failure.code.clone(), why);
    // As for what `proc.read` takes: another try would do the action again, and what the
    // program wrote is no text then either.
    if failure.code == FailureCode::BadInput {
        told.code = FailureCode::Other("not_text".into());
        told.is_final = true;
    }
    told
}

/// Reads from the beginning of a line what the line is about of all that the host waits for.
pub(crate) fn about(head: &str, limits: Limits) -> About {
    let fields = walk(head, limits);
    let Some(fields) = fields.filter(|fields| matches!(fields.kind, Some(Value::Text(_)))) else {
        return About::Any;
    };
    match fields.number() {
        Some(Some(number)) => About::Number(number),
        Some(None) => About::Any,
        None => About::Nothing,
    }
}

/// The place after the white space of JSON that begins at a place.
fn spaces(bytes: &[u8], mut at: usize) -> usize {
    while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        at += 1;
    }
    at
}

/// The place after a text of JSON that begins at a place, with its quotes.
fn text_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut at = at + 1;
    loop {
        match bytes.get(at)? {
            b'"' => return Some(at + 1),
            // What follows a backslash is of the text, a quote too.
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

/// The place after a value of JSON that begins at a place: a text by its quotes, a
/// list or an object by its brackets, and anything else up to what ends it.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at)? {
        b'"' => text_end(bytes, at),
        b'{' | b'[' => {
            let mut open = 0usize;
            let mut at = at;
            loop {
                match bytes.get(at)? {
                    b'"' => {
                        at = text_end(bytes, at)?;
                        continue;
                    }
                    b'{' | b'[' => open += 1,
                    b'}' | b']' => {
                        open -= 1;
                        if open == 0 {
                            return Some(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
        }
        _ => {
            // One that nothing ends may go on, where the line was cut.
            let ends =
                |byte: &u8| matches!(byte, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r');
            let length = bytes[at..].iter().position(ends)?;
            (length > 0).then_some(at + length)
        }
    }
}

/// Whether the first line of a program is its `hello`, with the number of the protocol
/// and the name and the version of the pack that the host was given: then whether it says
/// `bytes`, and else why it is not.
pub(crate) fn greeting(message: Message, pack: &Pack, limits: Limits) -> Result<bool, String> {
    let shown = |value: &Value| {
        let mut written = String::new();
        if !tools::ops::write_most(value, &mut written, 80) {
            written.push('…');
        }
        written
    };
    let (protocol, named, version, bytes) = match said(message, limits) {
        Ok(Said::Hello {
            protocol,
            pack,
            version,
            bytes,
        }) => (protocol, pack, version, bytes),
        Ok(_) => return Err("its first line is no `hello`".to_owned()),
        Err(passed) => return Err(format!("its first line is no `hello`: {}", passed.why)),
    };
    if !protocol.equals(&Value::Int(PROTOCOL)) {
        return Err(format!(
            "it speaks the protocol {}, and this host speaks {PROTOCOL}",
            shown(&protocol)
        ));
    }
    if !named.equals(&Value::text(pack.name())) {
        return Err(format!(
            "it gives the pack {}, and the file of the pack is of `{}`",
            shown(&named),
            pack.name()
        ));
    }
    if !version.equals(&Value::Int(pack.version())) {
        return Err(format!(
            "it gives version {} of the pack `{}`, and the file of the pack is of version {}",
            shown(&version),
            pack.name(),
            pack.version()
        ));
    }
    Ok(bytes)
}

/// A word of a line as it is said of: its first 40 bytes, at a character.
fn one_word(word: &str) -> &str {
    let mut end = word.len().min(40);
    while !word.is_char_boundary(end) {
        end -= 1;
    }
    &word[..end]
}

/// Writes an object as a line, with its line feed.
fn line(object: Record, limits: Limits) -> Fallible<Vec<u8>> {
    let mut line = object.to_json(&Ahead(0), limits)?.into_bytes();
    line.push(b'\n');
    Ok(line)
}

/// The same with pieces of bytes behind it, of which the object says how long they are.
fn line_with(mut object: Record, pieces: &[Value], limits: Limits) -> Fallible<Vec<u8>> {
    if pieces.is_empty() {
        return line(object, limits);
    }
    let slices = pieces.iter().filter_map(|piece| match piece {
        Value::Bytes(piece) => Some(piece.as_slice()),
        _ => None,
    });
    let all: usize = slices.clone().map(<[u8]>::len).sum();
    if all as u64 > limits.text {
        return Err(Failure::new(
            FailureCode::Limit,
            format!(
                "the bytes are {all}, and a text of the place has at most {}",
                limits.text
            ),
        ));
    }
    let lengths = slices.clone().map(|piece| Value::Int(piece.len() as i64));
    object.set("bytes".into(), Value::list(lengths.collect()));
    let mut line = line(object, limits)?;
    line.reserve_exact(all);
    for piece in slices {
        line.extend_from_slice(piece);
    }
    Ok(line)
}

fn object(kind: &str) -> Record {
    let mut object = Record::default();
    object.set("kind".into(), Value::text(kind));
    object
}

/// The line that says the watches: each with its number from 1, the name of its
/// event, and what the rules ask the event for, where they ask. With `bytes` it says that
/// bytes may stand behind each line from the next one on, on either side, and how long a
/// line and what stands behind it may be.
pub(crate) fn watches<'a>(
    watches: impl Iterator<Item = (&'a str, Option<&'a Value>)>,
    bytes: bool,
    limits: Limits,
) -> Fallible<Vec<u8>> {
    let watches = watches.enumerate().map(|(at, (name, asked))| {
        let mut watch = Record::default();
        watch.set("watch".into(), Value::Int(at as i64 + 1));
        watch.set("name".into(), Value::text(name));
        if let Some(asked) = asked {
            watch.set("asked".into(), asked.clone());
        }
        Value::Record(watch)
    });
    let mut said = object("watches");
    said.set("watches".into(), Value::list(watches.collect()));
    if bytes {
        said.set("bytes".into(), Value::bool(true));
        // A longer line would end the source, since nobody knows what follows it.
        let mut most = Record::default();
        most.set("text".into(), Value::Int(limits.text.cast_signed()));
        said.set("limits".into(), Value::Record(most));
    }
    line(said, limits)
}

/// What the line of an answer says beside it, by which whoever asked tells no answer from
/// no judgement.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Judged {
    /// The rules had the event, and so many of them gave no judgement.
    ByRules(Missed),
    /// No rule had it.
    Refused,
}

/// The line that says what the rules answered to an event: the name of the answer
/// and its arguments, or neither where nothing was answered. The `pieces` are those that the
/// arguments stand for.
pub(crate) fn answer(
    event: &Value,
    answer: Option<&Record>,
    judged: Judged,
    pieces: &[Value],
    limits: Limits,
) -> Fallible<Vec<u8>> {
    let mut said = object("answer");
    said.set("event".into(), event.clone());
    if let Some(answer) = answer {
        let mut with = Record::default();
        for (name, value) in answer.iter() {
            match name.as_str() {
                "answer" => said.set("answer".into(), value.clone()),
                _ => with.set(name.clone(), value.clone()),
            }
        }
        said.set("with".into(), Value::Record(with));
    }
    match judged {
        Judged::ByRules(missed) => {
            for (name, count) in [
                ("busy", missed.busy),
                ("failed", missed.failed),
                ("late", missed.late),
            ] {
                if count > 0 {
                    said.set(name.into(), Value::Int(i64::from(count)));
                }
            }
        }
        Judged::Refused => said.set("refused".into(), Value::bool(true)),
    }
    line_with(said, pieces, limits)
}

/// The line that asks the source for a use of an action of its pack, which says what its
/// arguments are. With `bytes` the bytes among them go behind the line.
pub(crate) fn call(
    call: i64,
    (action, params): (&str, Option<&Schema>),
    with: &Record,
    event: Option<&Value>,
    bytes: bool,
    limits: Limits,
) -> Fallible<Vec<u8>> {
    let mut said = object("call");
    said.set("call".into(), Value::Int(call));
    said.set("do".into(), Value::text(action));
    let with = Value::Record(with.clone());
    let mut pieces = Vec::new();
    let with = match params {
        Some(params) if bytes => tools::to_wire_with(params, &with, &mut pieces),
        Some(params) => params.to_wire(&with),
        None => with,
    };
    said.set("with".into(), with);
    if let Some(event) = event {
        said.set("event".into(), event.clone());
    }
    line_with(said, &pieces, limits)
}

/// The line that asks for a stream of the pack, which says what its arguments are: each that
/// was given, by its name. With `bytes` the bytes among them go behind the line.
pub(crate) fn open(
    stream: i64,
    (fact, params): (&str, Option<&Schema>),
    args: &[Value],
    event: Option<&Value>,
    bytes: bool,
    limits: Limits,
) -> Fallible<Vec<u8>> {
    let mut said = object("open");
    said.set("stream".into(), Value::Int(stream));
    said.set("fact".into(), Value::text(fact));
    let mut pieces = Vec::new();
    let with = match params {
        Some(params) => {
            let with = Value::Record(tools::by_name(params, args));
            match bytes {
                true => tools::to_wire_with(params, &with, &mut pieces),
                false => params.to_wire(&with),
            }
        }
        None => Value::Record(Record::default()),
    };
    said.set("with".into(), with);
    if let Some(event) = event {
        said.set("event".into(), event.clone());
    }
    line_with(said, &pieces, limits)
}

/// The line that asks for the next element of a stream.
pub(crate) fn next(stream: i64, limits: Limits) -> Fallible<Vec<u8>> {
    of_stream("next", stream, limits)
}

/// The line that says that a stream is not needed any more.
pub(crate) fn close(stream: i64, limits: Limits) -> Fallible<Vec<u8>> {
    of_stream("close", stream, limits)
}

fn of_stream(kind: &str, stream: i64, limits: Limits) -> Fallible<Vec<u8>> {
    let mut said = object(kind);
    said.set("stream".into(), Value::Int(stream));
    line(said, limits)
}

/// An element of a stream that came in a line as JSON, by what the pack says of it, with the
/// bytes that stood behind the line. One that is not of that type is no element.
pub(crate) fn element(
    fact: &str,
    schema: Option<&Schema>,
    value: Value,
    pieces: Option<&[Value]>,
) -> Fallible<Value> {
    let element = came(schema, value, pieces)?;
    match schema {
        Some(schema) => {
            tools::held_to(schema, &element, &format!("what `{fact}` gives")).map(|()| element)
        }
        None => Ok(element),
    }
}

/// A value that came in a line as JSON, by what the pack says of it, with the bytes that
/// stood behind the line.
pub(crate) fn came(
    schema: Option<&Schema>,
    value: Value,
    pieces: Option<&[Value]>,
) -> Fallible<Value> {
    match (schema, pieces) {
        (Some(schema), Some(pieces)) => tools::read_wire_with(schema, value, pieces),
        (Some(schema), None) => schema.read_wire(value),
        (None, _) => Ok(value),
    }
}

/// What the host says to the source: the pipe into the source's standard input, and
/// what could not be written into it yet.
#[derive(Debug)]
pub(crate) struct Says {
    pipe: Option<io::PipeWriter>,
    waits: VecDeque<u8>,
    /// The most bytes that wait.
    most: usize,
    /// How many bytes were said so far, and how many of them the pipe took.
    said: u64,
    taken: u64,
}

impl Says {
    /// The host's end of the pipe, written without a wait from here on.
    pub(crate) fn new(pipe: io::PipeWriter, most: u64) -> io::Result<Self> {
        sys::no_wait(pipe.as_fd())?;
        Ok(Self {
            pipe: Some(pipe),
            waits: VecDeque::new(),
            most: usize::try_from(most).unwrap_or(usize::MAX),
            said: 0,
            taken: 0,
        })
    }

    /// Whether the source can still be told something.
    pub(crate) fn is_open(&self) -> bool {
        self.pipe.is_some()
    }

    /// Says a line, with its line feed and the bytes behind it. Whether it was taken: not
    /// where the source has gone, and not where it reads so little that more waits than may.
    /// Where nothing waits, a line is taken whatever its length: what it has may be as long
    /// as a text, and so may the bytes behind it.
    pub(crate) fn say(&mut self, line: &[u8]) -> bool {
        let waits = self.waits.len();
        if self.pipe.is_none() || (waits > 0 && waits + line.len() > self.most) {
            return false;
        }
        self.waits.extend(line);
        self.said += line.len() as u64;
        self.write();
        self.pipe.is_some()
    }

    /// How many bytes were said so far: where the line that was said last ends.
    pub(crate) fn said(&self) -> u64 {
        self.said
    }

    /// How many of the bytes that were said the pipe took. A line that ends past
    /// them when the pipe is let go never came to the source as a whole.
    pub(crate) fn taken(&self) -> u64 {
        self.taken
    }

    /// Writes what waits, as far as the pipe takes it now. A source that reads no
    /// more is one that has gone: the pipe is let go, with what waited.
    pub(crate) fn write(&mut self) {
        while let Some(pipe) = &self.pipe {
            let (first, _) = self.waits.as_slices();
            if first.is_empty() {
                return;
            }
            let mut pipe: &io::PipeWriter = pipe;
            match pipe.write(first) {
                Ok(0) => return self.close(),
                Ok(written) => {
                    self.waits.drain(..written);
                    self.taken += written as u64;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return self.close(),
            }
        }
    }

    /// How many bytes wait for the pipe to take them.
    pub(crate) fn waits(&self) -> usize {
        self.waits.len()
    }

    /// The pipe, where something waits for it to take more.
    pub(crate) fn waiting(&self) -> Option<BorrowedFd<'_>> {
        let pipe = self.pipe.as_ref()?;
        (!self.waits.is_empty()).then(|| pipe.as_fd())
    }

    /// Lets the pipe go: the source reads the end of its input.
    pub(crate) fn close(&mut self) {
        self.pipe = None;
        self.waits.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Limits {
        Limits::default()
    }

    fn said(line: &str) -> String {
        match read(line, limits()) {
            Ok(said) => format!("{said:?}"),
            Err(passed) => format!("passed {}: {}", passed.of, passed.why),
        }
    }

    #[test]
    fn the_lines_of_a_source_are_read() {
        let hello = read(
            r#"{"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1, "more": true}"#,
            limits(),
        );
        let Ok(Said::Hello {
            protocol,
            pack,
            version,
            bytes,
        }) = hello
        else {
            panic!("a hello")
        };
        assert!(protocol.equals(&Value::Int(0)) && version.equals(&Value::Int(1)));
        assert!(pack.equals(&Value::text("hooks")) && !bytes);

        let event = read(
            r#"{"kind": "event", "event": "r-7", "name": "http.get", "watches": [1, 3], "fields": {"path": "/health"}}"#,
            limits(),
        );
        let Ok(Said::Event(event)) = event else {
            panic!("an event")
        };
        assert!(event.id.is_some_and(|id| id.equals(&Value::text("r-7"))));
        assert_eq!(event.name, "http.get");
        assert_eq!(event.watches, Some(vec![1, 3]));
        assert!(
            event
                .fields
                .get_str("path")
                .is_some_and(|path| path.equals(&Value::text("/health")))
        );
        // Without its watches it is for each of its name, and without fields it
        // has none.
        let Ok(Said::Event(bare)) = read(r#"{"kind": "event", "name": "tick"}"#, limits()) else {
            panic!("an event")
        };
        assert!(bare.id.is_none() && bare.watches.is_none() && bare.fields.is_empty());

        let Ok(Said::Done { call, gives, .. }) = read(r#"{"kind": "done", "call": 4}"#, limits())
        else {
            panic!("a call that is done")
        };
        assert!(call == 4 && gives.equals(&Value::None));
        let failed = read(
            r#"{"kind": "failed", "call": 5, "code": "busy", "message": "try later", "final": true}"#,
            limits(),
        );
        let Ok(Said::Failed { call, failure }) = failed else {
            panic!("a call that failed")
        };
        assert_eq!(call, 5);
        assert_eq!(
            (
                failure.code.as_str(),
                failure.message.as_str(),
                failure.is_final
            ),
            ("busy", "try later", true)
        );
        // It is what the source answers, though a `fail` with a record is read the same.
        assert_eq!(failure.by, By::Host);
        // A failure without a code is `failed`.
        let Ok(Said::Failed { failure, .. }) = read(r#"{"kind": "failed", "call": 5}"#, limits())
        else {
            panic!("a call that failed")
        };
        assert_eq!(failure.code.as_str(), "failed");
        // Without `final`, the failure is final where its code says so; and what
        // `fail` makes no failure of fails the call as `fail` would fail.
        let said = |line: &str| match read(line, limits()) {
            Ok(Said::Failed { failure, .. }) => {
                (failure.code.as_str().to_owned(), failure.is_final)
            }
            other => panic!("{line}: {other:?}"),
        };
        assert_eq!(
            said(r#"{"kind": "failed", "call": 5, "code": "refused"}"#),
            ("refused".to_owned(), true)
        );
        assert_eq!(
            said(r#"{"kind": "failed", "call": 5, "code": "busy", "final": false}"#),
            ("busy".to_owned(), false)
        );
        for none in [
            r#"{"kind": "failed", "call": 5, "code": "limit"}"#,
            r#"{"kind": "failed", "call": 5, "code": "No Word"}"#,
            r#"{"kind": "failed", "call": 5, "code": 7}"#,
            r#"{"kind": "failed", "call": 5, "message": 7}"#,
            r#"{"kind": "failed", "call": 5, "final": "yes"}"#,
        ] {
            assert_eq!(said(none).0, "wrong_kind", "{none}");
        }
    }

    #[test]
    fn a_source_says_what_the_next_element_of_a_stream_is_and_how_the_stream_ends() {
        let Ok(Said::Element { stream, gives, .. }) = read(
            r#"{"kind": "element", "stream": 2, "gives": {"id": 7}}"#,
            limits(),
        ) else {
            panic!("an element")
        };
        assert_eq!((stream, gives.written().as_str()), (2, "{id: 7}"));
        // What gives nothing gives `none`.
        let none = read(r#"{"kind": "element", "stream": 2}"#, limits());
        assert!(matches!(
            none,
            Ok(Said::Element {
                gives: Value::None,
                ..
            })
        ));
        let ends = |line: &str| match read(line, limits()) {
            Ok(Said::NoMore { stream: 2, failure }) => {
                failure.map(|of| (of.code.as_str().to_owned(), of.message, of.by, of.is_final))
            }
            other => panic!("{line}: {other:?}"),
        };
        for end in [
            r#"{"kind": "no_more", "stream": 2}"#,
            r#"{"kind": "no_more", "stream": 2, "code": null}"#,
            // A message alone is no failure.
            r#"{"kind": "no_more", "stream": 2, "message": "all there was"}"#,
        ] {
            assert_eq!(ends(end), None, "{end}");
        }
        let failed =
            ends(r#"{"kind": "no_more", "stream": 2, "code": "busy", "message": "later"}"#);
        let (code, message, by, is_final) = failed.expect("a failure");
        assert_eq!((code.as_str(), message.as_str()), ("busy", "later"));
        assert!(by == By::Host && !is_final);
        // What `fail` makes no failure of ends the stream as `fail` would fail.
        let no_word = ends(r#"{"kind": "no_more", "stream": 2, "code": "limit"}"#);
        assert_eq!(no_word.expect("a failure").0, "wrong_kind");
    }

    #[test]
    fn a_line_that_is_none_of_them_is_passed_over() {
        for (line, why) in [
            ("hello", "passed line: the line is no object of JSON"),
            ("[1]", "passed line: the line is no object of JSON"),
            (
                r#"{"event": 1}"#,
                "passed line: the object has no `kind` that is a text",
            ),
            (
                r#"{"kind": "ping"}"#,
                "passed kind: a line of the kind `ping` is none that the host takes",
            ),
            (
                r#"{"kind": "done"}"#,
                "passed done: `done` has no `call` that is a whole number",
            ),
            (
                r#"{"kind": "element", "call": 1}"#,
                "passed element: `element` has no `stream` that is a whole number",
            ),
            (
                r#"{"kind": "no_more", "stream": "1"}"#,
                "passed no_more: `no_more` has no `stream` that is a whole number",
            ),
            (
                r#"{"kind": "event", "event": 1.5, "name": "x"}"#,
                "passed event: the `event` of an event is a text or a whole number",
            ),
        ] {
            assert!(said(line).starts_with(why), "{line}: {}", said(line));
        }
        // An event that is refused carries what the source calls it, where that
        // could be read, and its name where it has one.
        let refused = read(
            r#"{"kind": "event", "event": 9, "name": "x", "fields": 3}"#,
            limits(),
        );
        let Err(Passed {
            event: Some((id, name)),
            ..
        }) = refused
        else {
            panic!("an event that is refused")
        };
        assert!(id.equals(&Value::Int(9)) && name.as_deref() == Some("x"));
        let Err(Passed { event, .. }) = read(r#"{"kind": "event", "name": 3}"#, limits()) else {
            panic!("an event that is refused")
        };
        assert!(event.is_none());
    }

    #[test]
    fn an_event_that_passes_a_limit_is_refused_with_what_the_source_calls_it() {
        // A place whose lists and records hold four elements.
        let mut short = Limits::default();
        short.list = 4;
        let refused = |line: &str| match read(line, short) {
            Err(Passed {
                of: "limit",
                of_number: Some(number),
                ..
            }) => Some(match number {
                Number::Call(call) => format!("call {call}"),
                Number::Stream(stream) => format!("stream {stream}"),
            }),
            Err(Passed {
                of: "limit", event, ..
            }) => event.map(|(id, name)| {
                let id = match id {
                    Value::Int(id) => id.to_string(),
                    Value::Text(id) => format!("{:?}", id.as_str()),
                    _ => unreachable!("an event is called by a text or a whole number"),
                };
                format!("{id} {}", name.unwrap_or_else(|| "-".to_owned()))
            }),
            other => panic!("{line}: {other:?}"),
        };
        for (line, found) in [
            // The fields that say what the line is stand before what is too much,
            (
                r#"{"kind": "event", "event": 7, "name": "tool.use", "fields": {"l": [1, 2, 3, 4, 5]}}"#,
                Some("7 tool.use"),
            ),
            // after it, and around it.
            (
                r#"{"fields": {"l": [1, 2, 3, 4, 5]}, "name": "tool.use", "event": "r-7", "kind": "event"}"#,
                Some("\"r-7\" tool.use"),
            ),
            (
                r#" { "event" : "a\"b\\" , "fields" : [ "]", "\\\"}", {"x": [1]}, 4, 5 ] , "kind" : "event" } "#,
                Some("\"a\\\"b\\\\\" -"),
            ),
            // What became of a call is told of that call.
            (
                r#"{"kind": "done", "call": 1, "gives": [1, 2, 3, 4, 5]}"#,
                Some("call 1"),
            ),
            (
                r#"{"code": "x", "more": [1, 2, 3, 4, 5], "call": 12, "kind": "failed"}"#,
                Some("call 12"),
            ),
            // And what the next element of a stream is, of that stream.
            (
                r#"{"kind": "element", "stream": 3, "gives": [1, 2, 3, 4, 5]}"#,
                Some("stream 3"),
            ),
            (
                r#"{"more": [1, 2, 3, 4, 5], "call": 4, "stream": 12, "kind": "no_more"}"#,
                Some("stream 12"),
            ),
            (
                r#"{"kind": "element", "call": 3, "gives": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            // A line of another kind, a call that is no number, and an event that is
            // called by nothing that an answer could carry, are refused without it.
            (
                r#"{"kind": "done", "call": "1", "gives": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            (
                r#"{"kind": "hello", "call": 1, "gives": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            (
                r#"{"kind": "event", "name": "x", "l": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            (
                r#"{"kind": "event", "event": [7], "l": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            (
                r#"{"kind": "event", "event": 1.5, "l": [1, 2, 3, 4, 5]}"#,
                None,
            ),
            // What the walk cannot follow ends it, with what was found until there.
            (r#"[1, 2, 3, 4, 5]"#, None),
        ] {
            assert_eq!(refused(line).as_deref(), found, "{line}");
        }
        // A name that stands twice makes a line no JSON, and the reader of a whole
        // line says so before it says of a limit. The walk finds nothing in such a
        // line either.
        let twice = r#"{"kind": "event", "event": 1, "l": [1, 2, 3, 4, 5], "event": 2}"#;
        assert!(matches!(read(twice, short), Err(Passed { of: "line", .. })));
        assert!(glimpse(twice, short).is_none());
        // A line within the limits is read as a whole, and nothing is walked.
        assert!(matches!(
            read(
                r#"{"kind": "event", "event": 7, "name": "x", "fields": {"l": [1, 2, 3]}}"#,
                short
            ),
            Ok(Said::Event(_))
        ));
    }

    #[test]
    fn the_walk_of_a_line_ends_where_the_line_does() {
        // No line makes the walk read past its end, whatever it is cut at.
        let line = r#"{"kind": "event", "event": "a\"b", "name": "x", "f": [{"t": "]\\"}, [1, 2, 3, 4, 5]], "g": 1.5e3}"#;
        let mut short = Limits::default();
        short.list = 4;
        for end in 0..=line.len() {
            let _ = glimpse(&line[..end], short);
        }
        assert_eq!(text_end(b"\"a\\", 0), None);
        assert_eq!(value_end(b"[\"]\"", 0), None);
        assert_eq!(value_end(b"", 0), None);
        assert_eq!(value_end(b",", 0), None);
        assert_eq!(value_end(b"12 ", 0), Some(2));
    }

    #[test]
    fn the_beginning_of_a_line_says_what_it_is_about() {
        let limits = Limits::default();
        for (head, says) in [
            (
                r#"{"kind": "done", "call": 7, "gives": "aaaa"#,
                About::Number(Number::Call(7)),
            ),
            (
                r#"{"call": 8, "kind": "failed", "code": "a"#,
                About::Number(Number::Call(8)),
            ),
            (
                r#"{"kind": "element", "stream": 7, "gives": "aaaa"#,
                About::Number(Number::Stream(7)),
            ),
            (
                r#"{"kind": "no_more", "call": 1, "stream": 8, "message": "a"#,
                About::Number(Number::Stream(8)),
            ),
            (r#"{"kind": "element", "gives": "aaaa"#, About::Any),
            (
                r#"{"kind": "event", "name": "tick", "fields": {"a"#,
                About::Nothing,
            ),
            (r#"{"kind": "hello", "protocol": 0"#, About::Nothing),
            // The call stands past what is kept, or is no number, or stands twice.
            (r#"{"kind": "done", "gives": "aaaa"#, About::Any),
            (r#"{"kind": "done", "call": "7", "gives": "a"#, About::Any),
            (
                r#"{"kind": "done", "call": 7, "call": 8, "gives": "a"#,
                About::Any,
            ),
            // A number that is cut may go on.
            (r#"{"kind": "done", "call": 7"#, About::Any),
            (r#"{"gives": [1, 2, 3"#, About::Any),
            ("no object", About::Any),
            ("", About::Any),
        ] {
            assert_eq!(about(head, limits), says, "{head}");
        }
    }

    #[test]
    fn a_cancel_says_what_the_source_calls_the_event() {
        for (line, event) in [
            (r#"{"kind": "cancel", "event": 7}"#, Value::Int(7)),
            (
                r#"{"kind": "cancel", "event": "7", "why": "gone"}"#,
                Value::text("7"),
            ),
        ] {
            let Ok(Said::Cancel { event: of }) = read(line, limits()) else {
                panic!("{line}")
            };
            assert!(of.equals(&event), "{line}");
        }
        for line in [
            r#"{"kind": "cancel"}"#,
            r#"{"kind": "cancel", "event": null}"#,
            r#"{"kind": "cancel", "event": 1.5}"#,
            r#"{"kind": "cancel", "event": [7]}"#,
        ] {
            let Err(passed) = read(line, limits()) else {
                panic!("{line}")
            };
            assert_eq!(passed.of, "cancel", "{line}");
            assert!(passed.event.is_none(), "{line}");
        }
    }

    #[test]
    fn the_lines_of_the_host_are_written_as_the_rfc_has_them() {
        // Each line with its line feed, which is the end of it.
        let of = |line: Fallible<Vec<u8>>| {
            let line = String::from_utf8(line.expect("within the limits")).expect("a text");
            line.strip_suffix('\n').expect("a line").to_owned()
        };
        let asked = Value::text("/health");
        let both = [("http.get", Some(&asked)), ("job", None)];
        assert_eq!(
            of(watches(both.into_iter(), false, limits())),
            r#"{"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}, {"watch": 2, "name": "job"}]}"#
        );
        let mut respond = Record::default();
        respond.set("answer".into(), Value::text("respond"));
        respond.set("status".into(), Value::Int(200));
        respond.set("text".into(), Value::text("ok"));
        let all = Judged::ByRules(Missed::default());
        assert_eq!(
            of(answer(&Value::Int(7), Some(&respond), all, &[], limits())),
            r#"{"kind": "answer", "event": 7, "answer": "respond", "with": {"status": 200, "text": "ok"}}"#
        );
        assert_eq!(
            of(answer(&Value::text("r-8"), None, all, &[], limits())),
            r#"{"kind": "answer", "event": "r-8"}"#
        );
        // Beside it stands how many rules gave no judgement, without those that are 0.
        let mut missed = Missed::default();
        missed.busy = 2;
        missed.late = 1;
        assert_eq!(
            of(answer(
                &Value::Int(9),
                None,
                Judged::ByRules(missed),
                &[],
                limits()
            )),
            r#"{"kind": "answer", "event": 9, "busy": 2, "late": 1}"#
        );
        missed = Missed::default();
        missed.failed = 1;
        let some = Record::default();
        assert_eq!(
            of(answer(
                &Value::Int(9),
                Some(&some),
                Judged::ByRules(missed),
                &[],
                limits()
            )),
            r#"{"kind": "answer", "event": 9, "with": {}, "failed": 1}"#
        );
        assert_eq!(
            of(answer(&Value::Int(9), None, Judged::Refused, &[], limits())),
            r#"{"kind": "answer", "event": 9, "refused": true}"#
        );
        let mut with = Record::default();
        with.set("text".into(), Value::text("a\nb"));
        assert_eq!(
            of(call(
                3,
                ("hooks.log", None),
                &with,
                Some(&Value::Int(7)),
                false,
                limits()
            )),
            r#"{"kind": "call", "call": 3, "do": "hooks.log", "with": {"text": "a\nb"}, "event": 7}"#
        );
        assert_eq!(
            of(call(
                4,
                ("hooks.log", None),
                &Record::default(),
                None,
                false,
                limits()
            )),
            r#"{"kind": "call", "call": 4, "do": "hooks.log", "with": {}}"#
        );
    }

    #[test]
    fn bytes_go_behind_the_line_where_both_sides_said_so() {
        assert_eq!(
            watches(std::iter::empty(), true, limits()).unwrap(),
            b"{\"kind\": \"watches\", \"watches\": [], \"bytes\": true, \"limits\": {\"text\": 1048576}}\n"
        );
        let pack = Pack::from_json(
            r#"{"pack": "cam", "version": 1, "actions": [{"name": "cam.show", "params": {"type": "object", "properties": {"image": {"type": "string", "contentEncoding": "base64"}}}}]}"#,
        );
        let pack = pack.expect("a pack");
        let params = pack.params("cam.show");
        let mut with = Record::default();
        with.set("image".into(), Value::bytes(*b"\x89P\nG"));
        let of = |bytes: bool, limits: Limits| {
            let action = ("cam.show", params);
            call(1, action, &with, Some(&Value::Int(1)), bytes, limits)
        };
        assert_eq!(
            of(true, limits()).unwrap(),
            b"{\"kind\": \"call\", \"call\": 1, \"do\": \"cam.show\", \"with\": {\"image\": {\"$at\": 0}}, \"event\": 1, \"bytes\": [4]}\n\x89P\nG"
        );
        assert_eq!(
            of(false, limits()).unwrap(),
            b"{\"kind\": \"call\", \"call\": 1, \"do\": \"cam.show\", \"with\": {\"image\": \"iVAKRw==\"}, \"event\": 1}\n"
        );
        // A line without bytes does not say that it has none.
        let nothing = Record::default();
        let line = call(2, ("cam.show", params), &nothing, None, true, limits()).unwrap();
        assert!(line.ends_with(b"\"with\": {}}\n"), "{line:?}");
        // All the bytes of a line are together no longer than a text may be.
        let pieces = [Value::bytes(vec![0; 70]), Value::bytes(vec![0; 51])];
        let mut few = limits();
        few.text = 120;
        let answer = |pieces: &[Value]| answer(&Value::Int(1), None, Judged::Refused, pieces, few);
        let failure = answer(&pieces).expect_err("121 bytes");
        assert_eq!(
            (failure.code, &*failure.message),
            (
                FailureCode::Limit,
                "the bytes are 121, and a text of the place has at most 120"
            )
        );
        assert!(answer(&pieces[..1]).is_ok());
    }

    #[test]
    fn what_the_host_says_waits_where_the_source_does_not_read() {
        use std::io::Read;
        // A reader that has gone must be gone at once: no program is started beside.
        let _alone = crate::sys::alone();
        let (mut reader, writer) = io::pipe().unwrap();
        let mut says = Says::new(writer, 300_000).unwrap();
        // More than a pipe holds: the rest waits, and nothing waits for the reader.
        let long = format!("{}\n", "x".repeat(99_999)).into_bytes();
        assert!(says.say(&long) && says.say(&long));
        assert!(says.waiting().is_some());
        // Past what may wait, a line is not taken.
        assert!(says.say(&long));
        assert!(!says.say(&long));
        // Three lines were said, and the pipe took a part of them: a line that
        // ends past that part has not come to the reader as a whole.
        assert_eq!(says.said(), 300_000);
        assert!(says.taken() > 0 && says.taken() < 200_000);
        // The reader reads, and what waited is written.
        let mut read = vec![0u8; 300_000];
        let mut have = 0;
        while have < 300_000 {
            have += reader.read(&mut read[have..]).unwrap();
            says.write();
        }
        assert!(says.waiting().is_none());
        assert_eq!(says.taken(), 300_000);
        assert!(
            read.split(|byte| *byte == b'\n')
                .take(3)
                .all(|line| line.len() == 99_999)
        );
        // A reader that has gone: the next line is not taken, and the pipe is let go.
        drop(reader);
        assert!(!says.say(b"more\n"));
        assert!(!says.is_open());
    }

    #[test]
    fn a_line_goes_whatever_its_length_where_nothing_waits() {
        // A reader that has gone must be gone at once: no program is started beside.
        let _alone = crate::sys::alone();
        let (_reader, writer) = io::pipe().unwrap();
        let mut says = Says::new(writer, 100_000).unwrap();
        // Its text and the bytes behind it may each be as long as a text.
        let long = vec![b'x'; 200_000];
        assert!(says.say(&long));
        assert!(says.waits() > 0);
        assert!(!says.say(b"more\n") && says.is_open());
    }
}

//! What a host and another program hand to one another as JSON, with the types that JSON
//! has not (RFC 0017, "Packs"; RFC 0019, "The protocol").
//!
//! A time is a text there, and so are bytes, in base64. The schema of a pack says where a
//! text is one of the two: with the `format` `date-time`, and with the `contentEncoding`
//! `base64`. What comes is read by it, and what goes is written by it.
//!
//! A text that says no moment stays a text: what asks a moment of it fails when it is
//! reached. A text that is no base64 does not. Nearly all that takes bytes takes a text as
//! well, so a program would go on with the wrong thing: its length would be another, and a
//! file would get the base64 itself.
//!
//! Where both sides agreed on it, bytes do not go as a text: they follow the line of JSON as
//! they are, piece behind piece, and `{"$at": N}` stands for the piece N in their place.

use std::fmt;

use crate::failure::{Failure, FailureCode, Fallible};
use crate::functions::{read_base64, write_base64};
use crate::pack::{DataError, Event, Kinds, Pack, Schema};
use crate::time;
use crate::value::{Record, Value};

/// Where in a value something stands, as `files[2].data`.
enum At<'a> {
    Whole,
    Field(&'a At<'a>, &'a str),
    Element(&'a At<'a>, usize),
}

impl fmt::Display for At<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole => Ok(()),
            Self::Field(Self::Whole, name) => out.write_str(name),
            Self::Field(above, name) => write!(out, "{above}.{name}"),
            Self::Element(above, at) => write!(out, "{above}[{at}]"),
        }
    }
}

/// The name of the one field of a record that stands for a piece of bytes.
const PIECE: &str = "$at";

/// The number of the piece that a record stands for, where it has that one field alone.
fn piece_of(value: &Value) -> Option<i64> {
    match value {
        Value::Record(record) if record.len() == 1 => match record.get_str(PIECE) {
            Some(Value::Int(number)) => Some(*number),
            _ => None,
        },
        _ => None,
    }
}

/// What came where the pack says that there are bytes. Where pieces may follow the line, it
/// is how many did.
#[cold]
fn no_bytes(value: &Value, at: &At<'_>, pieces: Option<&[Value]>) -> Box<Failure> {
    let place = match at {
        At::Whole => "what came".to_owned(),
        at => format!("`{at}`"),
    };
    if let (Some(pieces), Some(number)) = (pieces, piece_of(value)) {
        let of = match pieces.len() {
            1 => "1 piece".to_owned(),
            many => format!("{many} pieces"),
        };
        return Failure::by_language(
            FailureCode::BadInput,
            format!("{place} is the piece {number} of the bytes, counted from 0, and {of} came"),
        );
    }
    let is = match value {
        Value::Text(_) => "a text that is no base64".to_owned(),
        value => value.kind().with_article().to_string(),
    };
    Failure::by_language(
        FailureCode::BadInput,
        format!("{place} is {is}, and the pack says that it is bytes, a text in base64"),
    )
}

impl Schema {
    /// Whether a value of this type is bytes and no text: a `string` with the
    /// `contentEncoding` `base64`, which JSON has as that text.
    #[must_use]
    pub fn is_bytes(&self) -> bool {
        self.kinds.has(Kinds::BYTES) && !self.kinds.meets(Kinds::STRING)
    }

    /// A value that came as JSON from outside, with the times and the bytes that this
    /// schema says are in it: a moment in the place of each
    /// text with the `format` `date-time`, and bytes in that of each text in base64 with the
    /// `contentEncoding` `base64`, in the members that it names and in the elements of a list
    /// too. A text that says no moment stays as it is. A place that takes both a text and bytes keeps
    /// its text: see [`Pack::for_wire`].
    ///
    /// # Errors
    ///
    /// `bad_input` where something is said to be bytes and is no text in base64, nor
    /// anything else that the schema takes there. The message says where it stands.
    pub fn read_wire(&self, mut value: Value) -> Fallible<Value> {
        if self.has_more_than_json() {
            self.comes(&mut value, &At::Whole, None)?;
        }
        Ok(value)
    }

    /// The same for a value whose line had pieces of bytes behind it: `{"$at": N}` is the
    /// piece N, in a place that the schema says to be bytes.
    pub(crate) fn read_wire_with(&self, mut value: Value, pieces: &[Value]) -> Fallible<Value> {
        if self.has_more_than_json() {
            self.comes(&mut value, &At::Whole, Some(pieces))?;
        }
        Ok(value)
    }

    /// The value as it goes to another program as JSON: bytes that the schema says to be
    /// some are their text in base64. A time and a duration stay what they are, for the
    /// writing of JSON has a text of the one and a number of the other. Bytes where the
    /// schema says nothing of them stay too, and [`Value::to_json`] fails on them.
    #[must_use]
    pub fn to_wire(&self, value: &Value) -> Value {
        let mut value = value.clone();
        if self.has_bytes() {
            self.goes(&mut value, &mut None);
        }
        value
    }

    /// The same with the bytes as pieces that follow the line: `{"$at": N}` stands for each,
    /// and the bytes come behind the other `pieces`.
    pub(crate) fn to_wire_with(&self, value: &Value, pieces: &mut Vec<Value>) -> Value {
        let mut value = value.clone();
        if self.has_bytes() {
            self.goes(&mut value, &mut Some(pieces));
        }
        value
    }

    /// Whether something that it speaks of is a time or bytes.
    fn has_more_than_json(&self) -> bool {
        self.has(&|schema| schema.is_time() || schema.is_bytes())
    }

    /// Whether something that it speaks of is bytes.
    fn has_bytes(&self) -> bool {
        self.has(&Self::is_bytes)
    }

    fn has(&self, is: &impl Fn(&Self) -> bool) -> bool {
        is(self)
            || self.properties.iter().any(|(_, of)| of.has(is))
            || self.items.as_ref().is_some_and(|of| of.has(is))
    }

    /// Whether it says anything of a value by which that, or something in it, may be other
    /// than it is in JSON.
    fn speaks(&self) -> bool {
        self.is_time() || self.is_bytes() || !self.properties.is_empty() || self.items.is_some()
    }

    /// Goes through the value and asks the schema for what stands in it: so the work is that
    /// of the value, however much more the schema names.
    fn comes(&self, value: &mut Value, at: &At<'_>, pieces: Option<&[Value]>) -> Fallible<()> {
        if let Some(pieces) = pieces
            && self.is_bytes()
            && let Some(number) = piece_of(value)
        {
            let piece = usize::try_from(number).ok().and_then(|at| pieces.get(at));
            let Some(piece) = piece else {
                return Err(no_bytes(value, at, Some(pieces)));
            };
            *value = piece.clone();
            return Ok(());
        }
        if self.is_bytes() && !self.kinds.meets(Kinds::of_value(value)) {
            let read = match &*value {
                Value::Text(text) => read_base64(text.as_str(), false).ok(),
                _ => None,
            };
            let Some(read) = read else {
                return Err(no_bytes(value, at, pieces));
            };
            *value = Value::bytes(read);
            return Ok(());
        }
        match value {
            // A text is read as `time.parse` reads it, with the space round it.
            Value::Text(text) if self.is_time() => {
                if let Some(moment) = time::read(text.as_str().trim()) {
                    *value = Value::Time(moment);
                }
            }
            Value::List(list) => {
                if let Some(items) = self.items.as_ref().filter(|items| items.speaks()) {
                    for (number, element) in list.change().iter_mut().enumerate() {
                        items.comes(element, &At::Element(at, number), pieces)?;
                    }
                }
            }
            Value::Record(record) => {
                for number in 0..record.len() {
                    let of = self.of_field(record, number);
                    if let Some((name, member)) = of.filter(|(_, member)| member.speaks()) {
                        member.comes(record.value_mut(number), &At::Field(at, name), pieces)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn goes(&self, value: &mut Value, pieces: &mut Option<&mut Vec<Value>>) {
        match value {
            Value::Bytes(_) if self.is_bytes() && pieces.is_some() => {
                let Some(pieces) = pieces else { return };
                let mut stands = Record::default();
                stands.set(PIECE.into(), Value::Int(pieces.len() as i64));
                pieces.push(std::mem::replace(value, Value::Record(stands)));
            }
            Value::Bytes(bytes) if self.is_bytes() => {
                let mut text = String::new();
                write_base64(&bytes.reading(), false, &mut text);
                *value = Value::text(text);
            }
            Value::List(list) => {
                if let Some(items) = self.items.as_ref().filter(|items| items.has_bytes()) {
                    for element in list.change() {
                        items.goes(element, pieces);
                    }
                }
            }
            Value::Record(record) => {
                for number in 0..record.len() {
                    let of = self.of_field(record, number);
                    if let Some((_, member)) = of.filter(|(_, member)| member.has_bytes()) {
                        member.goes(record.value_mut(number), pieces);
                    }
                }
            }
            _ => {}
        }
    }

    /// What it says of the field at this place of a record, and the name of that.
    fn of_field(&self, record: &Record, number: usize) -> Option<(&str, &Self)> {
        let (name, _) = record.field(number)?;
        self.member(name.as_str()).map(|(name, of)| (&**name, of))
    }
}

impl Event {
    /// The fields of an event that came as JSON from outside: [`Schema::read_wire`] by what
    /// its pack says of them.
    ///
    /// # Errors
    ///
    /// Those of [`Schema::read_wire`]: a host refuses such an event.
    pub fn read_wire(&self, fields: Record) -> Fallible<Record> {
        match self.fields.read_wire(Value::Record(fields))? {
            Value::Record(fields) => Ok(fields),
            _ => unreachable!("a record stays one"),
        }
    }

    /// The same for an event whose line had pieces of bytes behind it: see
    /// [`Schema::read_wire_with`].
    pub(crate) fn read_wire_with(&self, fields: Record, pieces: &[Value]) -> Fallible<Record> {
        match self.fields.read_wire_with(Value::Record(fields), pieces)? {
            Value::Record(fields) => Ok(fields),
            _ => unreachable!("a record stays one"),
        }
    }

    /// What the rules answered to the event, a record with the name of the answer in its
    /// field `answer`, as it goes to another program: [`Schema::to_wire`] by what the pack
    /// says of that answer.
    #[must_use]
    pub fn answer_to_wire(&self, answer: &Record) -> Record {
        self.answer_by(answer, |params, answer| params.to_wire(answer))
    }

    /// The same with the bytes as pieces that follow the line: see [`Schema::to_wire_with`].
    pub(crate) fn answer_to_wire_with(&self, answer: &Record, pieces: &mut Vec<Value>) -> Record {
        self.answer_by(answer, |params, answer| params.to_wire_with(answer, pieces))
    }

    fn answer_by(&self, answer: &Record, to: impl FnOnce(&Schema, &Value) -> Value) -> Record {
        let name = match answer.get_str("answer") {
            Some(Value::Text(name)) => name.as_str(),
            _ => "",
        };
        let of = self.answers.iter().find(|of| of.name == name);
        match of.map(|of| to(&of.params, &Value::Record(answer.clone()))) {
            Some(Value::Record(answer)) => answer,
            _ => answer.clone(),
        }
    }
}

impl Pack {
    /// Whether it may be the pack of another program, with which a host speaks in JSON. A
    /// text and bytes are both a text there, so that a program could not tell which of them
    /// it was given: no place of such a pack takes both.
    ///
    /// # Errors
    ///
    /// The first place that says that it takes both.
    pub fn for_wire(&self) -> Result<(), DataError> {
        let judged = |schema: &Schema, mut at: String| {
            if !schema.takes_text_and_bytes(&mut at) {
                return Ok(());
            }
            let message = "it takes both a text and bytes, and in the JSON that the program reads and writes both are a text: name one for each";
            Err(DataError::new(at, message))
        };
        for (at, fact) in self.facts.iter().enumerate() {
            judged(&fact.kind, format!("facts[{at}].type"))?;
            if let Some(params) = &fact.params {
                judged(params, format!("facts[{at}].params"))?;
            }
        }
        for (at, action) in self.actions.iter().enumerate() {
            judged(&action.params, format!("actions[{at}].params"))?;
            judged(&action.gives, format!("actions[{at}].gives"))?;
        }
        for (at, event) in self.events.iter().enumerate() {
            judged(&event.fields, format!("events[{at}].fields"))?;
            if let Some(asked_for) = &event.asked_for {
                judged(asked_for, format!("events[{at}].asked_for"))?;
            }
            for (number, answer) in event.answers.iter().enumerate() {
                let of = format!("events[{at}].answers[{number}].params");
                judged(&answer.params, of)?;
            }
        }
        Ok(())
    }
}

impl Schema {
    /// Whether something in it says that it takes a text and says that it takes bytes: `at`
    /// is then the path of that. A schema that every kind of value fits says neither.
    fn takes_text_and_bytes(&self, at: &mut String) -> bool {
        let says = self.kinds != Kinds::ANY;
        if says && self.kinds.meets(Kinds::STRING) && self.kinds.has(Kinds::BYTES) {
            return true;
        }
        let length = at.len();
        for (name, member) in &self.properties {
            at.push_str(".properties.");
            at.push_str(name);
            if member.takes_text_and_bytes(at) {
                return true;
            }
            at.truncate(length);
        }
        if let Some(items) = &self.items {
            at.push_str(".items");
            if items.takes_text_and_bytes(at) {
                return true;
            }
            at.truncate(length);
        }
        false
    }
}

#[cfg(test)]
mod tests;

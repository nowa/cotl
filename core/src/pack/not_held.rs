//! What the author of a pack is told of it (RFC 0017, "Packs"): the words of its schemas
//! that forbid a value and are not held, which its author may take for held, and the
//! actions of which it does not say what they do.

use super::{Node, Pack};
use crate::json::Json;

/// A word of a schema of a pack that the language passes over, though it may forbid a
/// value: a value that it forbids reaches the host.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NotHeld {
    /// The place of the schema in the pack, as `actions[0].params.properties.width`.
    pub at: String,
    /// The word, as `exclusiveMinimum`.
    pub word: String,
}

impl Pack {
    /// The names of its actions for which it has no `effect`, in the order in which they
    /// are written: for the author of the pack. What a use of one does is not known, and a
    /// list of what a file may do says so. An action that does nothing outside the file has
    /// `"effect": []`. Where the host starts the [`Pack::program`], the list has `starts` for
    /// each of its actions, with or without an `effect`.
    #[must_use]
    pub fn without_effect(&self) -> Vec<&str> {
        let unsaid = self.actions.iter().filter(|of| !of.effect.is_said);
        unsaid.map(|of| of.name.as_str()).collect()
    }

    /// The words of its schemas that are not held, in the order in which they are
    /// written: for the author of the pack, whose host has to hold its arguments to
    /// them itself. A word that forbids nothing, as `title`, is none of them.
    #[must_use]
    pub fn not_held(&self) -> Vec<NotHeld> {
        let json = self.source.json();
        let pack = Node {
            value: &json,
            from: None,
        };
        let mut all = Vec::new();
        for (list, entries) in pack.members() {
            // The words that hold a schema in an entry of the list.
            let schemas: &[&str] = match list {
                "facts" => &["type", "params"],
                "actions" => &["params", "gives"],
                "events" => &["fields", "asked_for"],
                _ => continue,
            };
            for entry in entries.list().unwrap_or_default() {
                for (word, inside) in entry.members() {
                    if schemas.contains(&word) {
                        // The reader takes the word `effect` of a parameter of a fact
                        // or of an action, and of no other.
                        of_schema(&inside, false, word == "params", &mut all);
                    } else if (list, word) == ("events", "answers") {
                        for answer in inside.list().unwrap_or_default() {
                            if let Some(params) = answer.get("params") {
                                of_schema(&params, false, false, &mut all);
                            }
                        }
                    }
                }
            }
        }
        all
    }
}

/// The words of one schema and of those inside it. `with_effect` says that it is that
/// of a parameter, whose `effect` is read, and `of_params` that its members are such.
fn of_schema(schema: &Node<'_, '_>, with_effect: bool, of_params: bool, all: &mut Vec<NotHeld>) {
    let read = alternatives_read(schema);
    for (word, inside) in schema.members() {
        match word {
            "type" | "required" | "enum" | "minimum" | "maximum" | "minItems" | "maxItems" => {}
            "properties" => {
                for (_, member) in inside.members() {
                    of_schema(&member, of_params, false, all);
                }
            }
            "items" => of_schema(&inside, false, false, all),
            // Of alternatives only the types are read, with those that are bytes, and only
            // those of one word.
            "anyOf" | "oneOf" if read == Some(word) => of_alternatives(&inside, all),
            "const" if schema.get("enum").is_none() => {}
            "additionalProperties" if takes_all_or_nothing(inside.value) => {}
            "format" if matches!(inside.value, Json::Text(of) if of == "date-time" || of == "uri") =>
                {}
            "contentEncoding" if is_base64(inside.value) => {}
            "effect" if with_effect => {}
            _ if forbids_nothing(word) => {}
            _ => all.push(NotHeld {
                at: schema.path(),
                word: word.to_owned(),
            }),
        }
    }
}

/// The words of the alternatives of a schema: beside its type, each forbids something
/// that is not held.
fn of_alternatives(alternatives: &Node<'_, '_>, all: &mut Vec<NotHeld>) {
    for alternative in alternatives.list().unwrap_or_default() {
        let read = alternatives_read(&alternative);
        for (word, inside) in alternative.members() {
            match word {
                "type" => {}
                "contentEncoding" if is_base64(inside.value) => {}
                "anyOf" | "oneOf" if read == Some(word) => of_alternatives(&inside, all),
                _ if forbids_nothing(word) => {}
                _ => all.push(NotHeld {
                    at: alternative.path(),
                    word: word.to_owned(),
                }),
            }
        }
    }
}

/// Which word of a schema its alternatives are read from. Beside a `type` neither is.
fn alternatives_read(schema: &Node<'_, '_>) -> Option<&'static str> {
    let mut words = ["type", "anyOf", "oneOf"].into_iter();
    let first = words.find(|word| schema.get(word).is_some())?;
    (first != "type").then_some(first)
}

/// Whether a schema of the members that an object has beside those it names takes every
/// value or none: such a one is held.
fn takes_all_or_nothing(schema: &Json) -> bool {
    match schema {
        Json::Bool(_) => true,
        Json::Object(words) => words.is_empty(),
        _ => false,
    }
}

/// Whether a `contentEncoding` is the one by which a text stands for bytes.
pub(super) fn is_base64(encoding: &Json) -> bool {
    matches!(encoding, Json::Text(encoding) if &**encoding == "base64")
}

/// Whether a word of JSON Schema only tells of a value.
fn forbids_nothing(word: &str) -> bool {
    matches!(
        word,
        "title"
            | "description"
            | "default"
            | "examples"
            | "deprecated"
            | "readOnly"
            | "writeOnly"
            | "$comment"
            | "$schema"
            | "$id"
    ) || word.starts_with("x-")
}

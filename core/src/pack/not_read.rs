//! What the author of a pack is told of it (RFC 0017, "Packs"): the fields that the
//! reader passes over. A pack may say what only its host reads, so no such field is a
//! mistake for the reader; for its author, a name that was written wrongly is one.

use super::{Node, Pack};
use crate::near::Nearest;

/// A field of a pack that the language does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnreadField {
    /// The place of the field in the pack, as `facts[0].gives`.
    pub at: String,
    /// Its name, as `gives`.
    pub field: String,
    /// The field that was probably meant, where there is one.
    pub near: Option<&'static str>,
    /// What has the field: `pack`, `fact`, `action`, `event` or `answer`.
    pub of: &'static str,
}

/// What the reader takes of a pack and of each of its entries.
struct Reads {
    of: &'static str,
    fields: &'static [&'static str],
    /// Names that are written for another one of the fields.
    taken_for: &'static [(&'static str, &'static str)],
}

const PACK: Reads = Reads {
    of: "pack",
    fields: &["pack", "version", "program", "facts", "actions", "events"],
    taken_for: &[("name", "pack")],
};
const FACT: Reads = Reads {
    of: "fact",
    fields: &[
        "name",
        "description",
        "type",
        "params",
        "effect",
        "stream",
        "of_run",
        "of_file",
    ],
    taken_for: &[
        ("gives", "type"),
        ("about", "description"),
        ("doc", "description"),
    ],
};
const ACTION: Reads = Reads {
    of: "action",
    fields: &[
        "name",
        "description",
        "params",
        "main",
        "gives",
        "effect",
        "of_run",
        "waits",
    ],
    taken_for: &[
        ("type", "gives"),
        ("about", "description"),
        ("doc", "description"),
    ],
};
const EVENT: Reads = Reads {
    of: "event",
    fields: &[
        "name",
        "description",
        "fields",
        "asked_for",
        "answers",
        "combine",
        "within",
        "gathers",
    ],
    taken_for: &[
        ("about", "description"),
        ("doc", "description"),
        ("params", "fields"),
    ],
};
const ANSWER: Reads = Reads {
    of: "answer",
    fields: &["name", "params", "main"],
    taken_for: &[],
};

impl Pack {
    /// The fields of the pack, of its facts, actions and events and of their answers that
    /// are not read, in the order in which they are written: for the author of the pack.
    /// A name that begins with `x-`, `$schema` and `$comment` are not among them. The
    /// words of its schemas are those of [`Pack::not_held`].
    #[must_use]
    pub fn not_read(&self) -> Vec<UnreadField> {
        let json = self.source.json();
        let pack = Node {
            value: &json,
            from: None,
        };
        let mut found = Found {
            all: Vec::new(),
            nearest: Nearest::new(),
        };
        for (name, inside) in pack.members() {
            let reads = match name {
                "facts" => &FACT,
                "actions" => &ACTION,
                "events" => &EVENT,
                _ => {
                    found.hold(&PACK, name, &inside);
                    continue;
                }
            };
            for entry in inside.list().unwrap_or_default() {
                for (name, inside) in entry.members() {
                    found.hold(reads, name, &inside);
                    if (reads.of, name) == ("event", "answers") {
                        for answer in inside.list().unwrap_or_default() {
                            for (name, inside) in answer.members() {
                                found.hold(&ANSWER, name, &inside);
                            }
                        }
                    }
                }
            }
        }
        found.all
    }
}

struct Found {
    all: Vec<UnreadField>,
    nearest: Nearest,
}

impl Found {
    /// Holds the name of a field against those that are read.
    fn hold(&mut self, reads: &Reads, name: &str, field: &Node<'_, '_>) {
        let of_others = name.starts_with("x-") || matches!(name, "$schema" | "$comment");
        if of_others || reads.fields.contains(&name) {
            return;
        }
        let mut taken_for = reads.taken_for.iter();
        let near = match taken_for.find(|(written, _)| *written == name) {
            Some((_, meant)) => Some(*meant),
            None => {
                let nearest = self.nearest.to(name, reads.fields.iter().copied());
                let mut fields = reads.fields.iter().copied();
                nearest
                    .first()
                    .and_then(|near| fields.find(|field| field == near))
            }
        };
        self.all.push(UnreadField {
            at: field.path(),
            field: name.to_owned(),
            near,
            of: reads.of,
        });
    }
}

//! The parameters of actions that name no type, and what a file gives for them.
//!
//! Such a parameter is a text. An action that takes a list is easily written without
//! saying so, and each use of it is wrong then, though one word is missing, in the head.
//! So the findings of a file are put together by the parameter: where all that it is
//! given is of one other kind, one finding stands at its name and carries the type.

use crate::finding::Found;
use crate::span::{Lines, Span};
use crate::tables::HashMap;
use crate::value::Kind;

/// What is given for each parameter without a type, by the place of its name.
#[derive(Debug, Default)]
pub(crate) struct Untyped {
    of: HashMap<Span, Given>,
}

#[derive(Debug)]
struct Given {
    /// The kind of all that is given, as far as it is known, or `None` for several.
    kind: Option<Kind>,
    /// What is told of each value that is no text, with where it stands.
    refused: Vec<Found>,
}

impl Untyped {
    /// A value of a known kind is given for the parameter whose name stands at `name`.
    pub(crate) fn given(&mut self, name: Span, kind: Option<Kind>) {
        self.of_kind(name, kind);
    }

    /// The same of one that is refused, with what is told of it.
    pub(crate) fn refused(&mut self, name: Span, kind: Option<Kind>, found: Found) {
        self.of_kind(name, kind).refused.push(found);
    }

    fn of_kind(&mut self, name: Span, kind: Option<Kind>) -> &mut Given {
        let given = self.of.entry(name).or_insert(Given {
            kind,
            refused: Vec::new(),
        });
        if given.kind != kind {
            given.kind = None;
        }
        given
    }

    /// What is told of a file, in the order of its text.
    pub(crate) fn told(self, source: &str) -> Vec<Found> {
        let mut told = Vec::new();
        let mut lines = None;
        for (name, Given { kind, mut refused }) in self.of {
            let (Some(kind), Some(first)) = (kind, refused.iter().map(|one| one.span.start).min())
            else {
                told.append(&mut refused);
                continue;
            };
            let lines = lines.get_or_insert_with(|| Lines::new(source));
            let line = lines.position(first).line;
            let times = match refused.len() {
                1 => format!("on line {line}"),
                more => format!("{more} times, first on line {line}"),
            };
            let param = name.of(source);
            let message = format!(
                "`{param}` is a text, since the head names no type for it, and is given {} {times}",
                kind.with_article()
            );
            // What the first of them is about is what this one is about.
            let mut found = refused.swap_remove(0);
            found.span = name;
            found.message = message;
            found.hint = None;
            told.push(found.fix(format!("{param}: {}", kind.as_str())));
        }
        // A file keeps a hundred errors: the first of them.
        told.sort_by_key(|found| found.span.start);
        told
    }
}

//! The public names of a file, as a tool prints them: what another file may write behind
//! the name that its `use` gives (RFC 0017, "The language: a file that uses another").
//!
//! They are the actions, the functions, the declared records and the `let`s whose names do
//! not begin with `_`.
//! A rule has no name, a kept value stays the file's own, and what a file takes from
//! another it does not hand on, so none of these is here.

use std::borrow::Cow;

use crate::ahead;
use crate::examples::on_one_line;
use crate::failure::Work;
use crate::form::{self, Form};
use crate::functions::KindSet;
use crate::head::ParamType;
use crate::host::Host;
use crate::names::{lower, records};
use crate::pack::Limits;
use crate::parse;
use crate::reads::Reads;
use crate::schemas::{self, Property};
use crate::span::Lines;
use crate::tables::HashMap;
use crate::tree::{ItemKind, Member, Param, Type, ValueKind};
use crate::value::{Kind, Value};

/// What a public name of a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PublicKind {
    /// An action, which stands in a step.
    Action,
    /// A function, which stands in a value.
    Function,
    /// A record that the file declares, which stands in a value as a function does, and in a
    /// head as a type.
    Record,
    /// A named value, which stands in a value without brackets.
    Let,
    /// A pattern that a `let` names, which stands where a pattern does. It is no value.
    Pattern,
}

impl PublicKind {
    /// The word of the kind, as `--json` prints it: a pattern is named by a `let` as well.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Function => "function",
            Self::Record => "record",
            Self::Let | Self::Pattern => "let",
        }
    }
}

/// A parameter of a public action or function, or a field of a declared record.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicParam {
    /// Its name.
    pub name: String,
    /// The type that it takes: `text` for one of an action that is written without a
    /// type. Nothing for one of a function without a type, which takes any value.
    pub kind: Option<ParamType>,
    /// The value after its `=` on one line, as the file writes it. A parameter that has
    /// one may be left out.
    pub default: Option<String>,
    /// The comment lines directly above a field, each without its `#` and the space after
    /// that. A parameter has none.
    pub description: Vec<String>,
}

/// A public name of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PublicName {
    /// What it is.
    pub kind: PublicKind,
    /// The name.
    pub name: String,
    /// The line of the name, counted from 1.
    pub line: u32,
    /// The comment lines directly above it, each without its `#` and the space after
    /// that.
    pub description: Vec<String>,
    /// Its parameters, in their order. The first of an action is its main one. The fields of
    /// a declared record.
    pub params: Vec<PublicParam>,
    /// The kinds of value that it may give, as far as the text says them, in the order
    /// of [`Kind::ALL`]: every kind where nothing is known, and none where it fails
    /// each time. An action that returns nothing gives `none`, and a pattern has no kind.
    pub gives: Vec<Kind>,
    /// The JSON Schema, draft 2020-12, of the arguments of an action, or of a declared
    /// record: an object, as JSON on one line. A function and a `let` have none.
    pub schema: Option<String>,
}

impl PublicParam {
    /// The parameter as a head writes it: `fast: bool = false`.
    pub fn head(&self) -> String {
        let mut written = self.name.clone();
        if let Some(kind) = &self.kind {
            written.push_str(": ");
            written.push_str(&kind.written());
        }
        if let Some(default) = &self.default {
            written.push_str(" = ");
            written.push_str(default);
        }
        written
    }
}

impl PublicName {
    /// The head as a file writes it: `action build(target: text, fast: bool = false)`,
    /// `fn width(t)`, `let limit`. Of a declared record it is `record release`, without the
    /// fields, of which each has a line of its own.
    pub fn head(&self) -> String {
        let word = match self.kind {
            PublicKind::Action => "action",
            PublicKind::Function => "fn",
            PublicKind::Record => "record",
            PublicKind::Let | PublicKind::Pattern => "let",
        };
        let params: Vec<String> = self.params.iter().map(PublicParam::head).collect();
        match self.kind {
            PublicKind::Let | PublicKind::Pattern | PublicKind::Record => {
                format!("{word} {}", self.name)
            }
            _ => format!("{word} {}({})", self.name, params.join(", ")),
        }
    }

    /// The kinds that it may give, as a function of the language says what it gives:
    /// `int or num`, `any`. Nothing where it fails each time, and `pattern` for the name
    /// of a pattern.
    pub fn gives(&self) -> Option<String> {
        if self.kind == PublicKind::Pattern {
            return Some("pattern".to_owned());
        }
        if self.gives.len() == Kind::ALL.len() {
            return Some("any".to_owned());
        }
        let kinds: Vec<&str> = self.gives.iter().map(|kind| kind.as_str()).collect();
        (!kinds.is_empty()).then(|| kinds.join(" or "))
    }
}

/// The parameters of a head. One without a type is of the type `untyped`.
fn params_of(source: &str, params: &[Param], untyped: Option<&ParamType>) -> Vec<PublicParam> {
    params
        .iter()
        .map(|param| PublicParam {
            name: param.name.text.to_string(),
            kind: match &param.kind {
                Some((kind, _)) => Some(lower::type_of(kind)),
                None => untyped.cloned(),
            },
            default: param
                .default
                .as_ref()
                .map(|value| on_one_line(value.span.of(source))),
            description: Vec::new(),
        })
        .collect()
}

/// The fields of a declared record.
fn fields_of(source: &str, fields: &[Member]) -> Vec<PublicParam> {
    let fields = fields.iter().map(|field| {
        let default = field.default.as_ref();
        PublicParam {
            // A name that is no word stands in quotes.
            name: field.name.text.to_string(),
            kind: Some(lower::type_of(&field.kind.0)),
            default: default.map(|value| on_one_line(value.span.of(source))),
            description: lower::description_of(source, &field.comment),
        }
    });
    fields.collect()
}

/// The JSON Schema of the arguments of an action. The value after a `=` is in it where the
/// file writes it out: one that is computed is another each time.
fn schema_of(params: &[Param], made: &form::Action) -> String {
    let reads: Vec<Cow<'_, Reads>> = params
        .iter()
        .zip(&made.params)
        .map(|(param, made)| match (&made.reads, &param.kind) {
            (Some(reads), _) => Cow::Borrowed(&**reads),
            (None, Some((kind, _))) => Cow::Owned(records::reads_alone(kind)),
            (None, None) => Cow::Owned(records::reads_alone(&Type::Text)),
        })
        .collect();
    let defaults: Vec<Option<Value>> = params
        .iter()
        .zip(&reads)
        .map(|(param, reads)| {
            let written = records::written(param.default.as_ref()?)?;
            // It is what the action has where nothing is given.
            let read = reads.read(&written, &mut Work::new(None, Limits::default()));
            Some(read.ok().flatten().unwrap_or(written))
        })
        .collect();
    let properties = params.iter().zip(&reads).zip(&defaults);
    schemas::of_action(properties.map(|((param, reads), default)| Property {
        name: &param.name.text,
        reads,
        default: default.as_ref(),
        is_needed: param.default.is_none(),
        description: &[],
    }))
}

/// The kinds that the names of a form may give, by the names, which stand in the order of
/// their numbers.
fn by_name<'a>(
    names: impl Iterator<Item = &'a str>,
    given: &[KindSet],
) -> HashMap<&'a str, KindSet> {
    names.zip(given.iter().copied()).collect()
}

/// The public names of the last of the files, in the order of its text. The text is read
/// by the grammar once more for the heads, and the kinds of the files are worked out once
/// more, since a host that runs a file keeps neither. Nothing is computed.
pub(crate) fn of(forms: &[Form], source: &str, host: &Host) -> Vec<PublicName> {
    let Some(form) = forms.last() else {
        return Vec::new();
    };
    let gives = ahead::given(forms, host);
    let actions = by_name(form.actions.iter().map(|of| &*of.name), &gives.actions);
    let functions = by_name(form.functions.iter().map(|of| &*of.name), &gives.functions);
    let lets = by_name(form.lets.iter().map(|(name, _)| &**name), &gives.lets);
    let kinds = |of: &HashMap<&str, KindSet>, name: &str| {
        let found = of.get(name).copied().unwrap_or(KindSet::ANY);
        found.kinds().collect()
    };
    let lines = Lines::new(source);
    // The text was loaded, so it is no longer than its place takes.
    let parsed = parse::parse(source, usize::MAX);
    let mut names = Vec::new();
    for item in &parsed.file.items {
        let mut schema = None;
        let (kind, name, params, gives) = match &item.kind {
            ItemKind::Action(action) => {
                let made = form.actions.iter().find(|of| of.name == action.name.text);
                schema = made.map(|made| schema_of(&action.params, made));
                (
                    PublicKind::Action,
                    &action.name,
                    params_of(source, &action.params, Some(&ParamType::Text)),
                    kinds(&actions, &action.name.text),
                )
            }
            ItemKind::Function(function) => (
                PublicKind::Function,
                &function.name,
                params_of(source, &function.params, None),
                kinds(&functions, &function.name.text),
            ),
            ItemKind::Record(declared) => {
                // Those of the file stand before what it reads of others.
                let mut all = form.records.iter();
                let made = all.find(|of| of.name.as_str() == &*declared.name.text);
                schema = made.map(|made| schemas::of_record(made));
                (
                    PublicKind::Record,
                    &declared.name,
                    fields_of(source, &declared.fields),
                    vec![Kind::Record],
                )
            }
            ItemKind::Let { name, value } => match value.kind {
                ValueKind::Pattern(_) => (PublicKind::Pattern, name, Vec::new(), Vec::new()),
                _ => (PublicKind::Let, name, Vec::new(), kinds(&lets, &name.text)),
            },
            _ => continue,
        };
        if name.text.starts_with('_') {
            continue;
        }
        names.push(PublicName {
            kind,
            name: name.text.to_string(),
            line: lines.position(name.span.start).line,
            description: lower::description_of(source, &item.comment),
            params,
            gives,
            schema,
        });
    }
    names
}

//! The public names of a file, as a tool prints them: what another file may write behind
//! the name that its `use` gives (RFC 0017, "The language: a file that uses another").
//!
//! They are the actions, the functions and the `let`s whose names do not begin with `_`.
//! A rule has no name, a kept value stays the file's own, and what a file takes from
//! another it does not hand on, so none of these is here.

use crate::ahead;
use crate::examples::on_one_line;
use crate::form::Form;
use crate::functions::KindSet;
use crate::head::ParamType;
use crate::host::Host;
use crate::names::lower;
use crate::parse;
use crate::span::Lines;
use crate::tables::HashMap;
use crate::tree::{ItemKind, Param, ValueKind};
use crate::value::Kind;

/// What a public name of a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PublicKind {
    /// An action, which stands in a step.
    Action,
    /// A function, which stands in a value.
    Function,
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
            Self::Let | Self::Pattern => "let",
        }
    }
}

/// A parameter of a public action or function.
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
    /// Its parameters, in their order. The first of an action is its main one.
    pub params: Vec<PublicParam>,
    /// The kinds of value that it may give, as far as the text says them, in the order
    /// of [`Kind::ALL`]: every kind where nothing is known, and none where it fails
    /// each time. An action that returns nothing gives `none`, and a pattern has no kind.
    pub gives: Vec<Kind>,
}

impl PublicName {
    /// The head as a file writes it: `action build(target: text, fast: bool = false)`,
    /// `fn width(t)`, `let limit`.
    pub fn head(&self) -> String {
        let word = match self.kind {
            PublicKind::Action => "action",
            PublicKind::Function => "fn",
            PublicKind::Let | PublicKind::Pattern => "let",
        };
        let params: Vec<String> = self
            .params
            .iter()
            .map(|param| {
                let mut written = param.name.clone();
                if let Some(kind) = &param.kind {
                    written.push_str(": ");
                    written.push_str(&kind.written());
                }
                if let Some(default) = &param.default {
                    written.push_str(" = ");
                    written.push_str(default);
                }
                written
            })
            .collect();
        match self.kind {
            PublicKind::Let | PublicKind::Pattern => format!("{word} {}", self.name),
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
        })
        .collect()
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
        let (kind, name, params, gives) = match &item.kind {
            ItemKind::Action(action) => (
                PublicKind::Action,
                &action.name,
                params_of(source, &action.params, Some(&ParamType::Text)),
                kinds(&actions, &action.name.text),
            ),
            ItemKind::Function(function) => (
                PublicKind::Function,
                &function.name,
                params_of(source, &function.params, None),
                kinds(&functions, &function.name.text),
            ),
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
        });
    }
    names
}

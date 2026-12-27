//! The names that other languages have for functions, and what is written here (RFC 0017,
//! "The language: its text"). A name of the file or of the place is that one: this is
//! asked where nothing has the name.

use crate::functions::{Function, function_named};
use crate::tree::{Argument, Given, Value, ValueKind};

/// The most characters of what is given that a hint writes as it stands.
const SHOWN: usize = 40;

/// What is written here for a function of another language.
#[derive(Clone, Copy)]
pub(crate) enum Here {
    /// A function that takes the same, and what else there is where more is given to it
    /// than it takes.
    Function(&'static str, &'static str),
    /// A comparison: the word, and whether what is first there stands second here.
    Compared(&'static str, bool),
    /// A list that is made from another: of what a function gives, or of the elements for
    /// which it holds.
    Made { of_values: bool },
    /// A list with one element more.
    More,
}

/// What `name` is here, with its dots.
pub(crate) fn here(name: &str) -> Option<Here> {
    Some(match name {
        "starts_with" | "startswith" | "startsWith" | "has_prefix" | "hasPrefix" => {
            Here::Compared("starts", false)
        }
        "ends_with" | "endswith" | "endsWith" | "has_suffix" | "hasSuffix" => {
            Here::Compared("ends", false)
        }
        "contains" | "includes" | "has" => Here::Compared("in", true),
        "map" => Here::Made { of_values: true },
        "filter" => Here::Made { of_values: false },
        "push" | "append" => Here::More,
        "length" | "size" => Here::Function("len", ""),
        "strip" => Here::Function(
            "trim",
            " takes away the space at both ends, and `strip_prefix(t, prefix)` and `strip_suffix(t, suffix)` a text there",
        ),
        "str" | "string" | "String" | "to_string" | "toString" => Here::Function("text", ""),
        "parse_int" | "parseInt" => Here::Function("int", ""),
        "float" | "parse_float" | "parseFloat" => Here::Function("num", ""),
        "to_lower" | "to_lowercase" | "toLowerCase" => Here::Function("lower", ""),
        "to_upper" | "to_uppercase" | "toUpperCase" => Here::Function("upper", ""),
        "json.dumps" | "json.stringify" | "JSON.stringify" => {
            Here::Function("json.text", ", with `indent=2` for one that a person reads")
        }
        "json.loads" | "JSON.parse" => Here::Function("json.parse", ""),
        _ => return None,
    })
}

/// What a step `xs.push x` of another language is here: it changes the name before the
/// dot, and a step of this language uses an action.
pub(crate) fn step_that_adds(name: &str) -> Option<String> {
    let (list, word) = name.rsplit_once('.')?;
    matches!(here(word), Some(Here::More))
        .then(|| format!("`set {list} += [VALUE]` puts one more element into the list of a name"))
}

impl Here {
    /// Whether it takes a function that is written where it is given.
    pub(crate) const fn takes_function(self) -> bool {
        matches!(self, Self::Made { .. })
    }

    /// The function that may stand in the place of the name, with all that is given.
    pub(crate) fn renamed(self, given: &[Argument]) -> Option<&'static str> {
        match self {
            Self::Function(name, _) if fits(function_named(name)?, 0, given) => Some(name),
            _ => None,
        }
    }

    /// How it is written, as a hint: with the value that stood before the dot, and with
    /// what is given, where that is as many as the form takes.
    pub(crate) fn hint(self, source: &str, before: Option<&str>, given: &[Argument]) -> String {
        let count = usize::from(before.is_some()) + given.len();
        let mut values =
            before
                .map(str::to_owned)
                .into_iter()
                .chain(given.iter().filter_map(value_of).map(|value| {
                    let text = shown(value, source);
                    if is_apart(value, source) && text != "…" {
                        format!("({text})")
                    } else {
                        text.to_owned()
                    }
                }));
        match self {
            Self::Function(name, more) => {
                let Some(function) = function_named(name) else {
                    return String::new();
                };
                if fits(function, count - given.len(), given) {
                    let given = given.iter().map(|given| {
                        let value = value_of(given).map_or("…", |value| shown(value, source));
                        match &given.name {
                            Some(name) => format!("{}={value}", name.text),
                            None => value.to_owned(),
                        }
                    });
                    let all: Vec<String> =
                        before.map(str::to_owned).into_iter().chain(given).collect();
                    return format!("`{name}({})`", all.join(", "));
                }
                let params = function.params.iter().map(|param| {
                    let mark = if param.optional { "?" } else { "" };
                    format!("{}{mark}", param.name)
                });
                let params: Vec<String> = params.collect();
                format!("`{name}({})`{more}", params.join(", "))
            }
            Self::Compared(word, turned) => {
                let (one, other) = match (values.next(), values.next()) {
                    (Some(one), Some(other)) if count == 2 => (one, other),
                    (Some(one), _) if before.is_some() => (one, "…".to_owned()),
                    _ if turned => ("LIST".to_owned(), "VALUE".to_owned()),
                    _ => ("TEXT".to_owned(), "PART".to_owned()),
                };
                if turned {
                    format!("`{other} {word} {one}`")
                } else {
                    format!("`{one} {word} {other}`")
                }
            }
            Self::Made { of_values } => {
                let function = given.iter().find_map(|given| match &given.value {
                    Given::Function { name, value } if count == 2 => {
                        Some((&*name.text, shown(value, source)))
                    }
                    _ => None,
                });
                // Other languages part on which of the two is first. A function that is
                // written there says so, and a dot does.
                let is_known = function.is_some() || before.is_some();
                let list = values.next().filter(|_| is_known);
                let list = list.unwrap_or_else(|| "LIST".to_owned());
                match (of_values, function) {
                    (true, Some((name, value))) => format!("`[{value} for {name} in {list}]`"),
                    (true, None) => format!("`[VALUE for x in {list}]`"),
                    (false, Some((name, holds))) => {
                        format!("`[{name} for {name} in {list} where {holds}]`")
                    }
                    (false, None) => format!("`[x for x in {list} where CONDITION]`"),
                }
            }
            Self::More => {
                let (list, value) = match (values.next(), values.next()) {
                    (Some(list), Some(value)) if count == 2 => (list, value),
                    (Some(list), _) if before.is_some() => (list, "…".to_owned()),
                    _ => ("LIST".to_owned(), "VALUE".to_owned()),
                };
                format!(
                    "`{list} + [{value}]` is the list with one more; among the steps, `set {list} += [{value}]` puts it into a name"
                )
            }
        }
    }
}

impl Here {
    /// The hint after a value that is no name, where what is given is not read yet.
    pub(crate) fn hint_after(self, value: &str, is_empty: bool) -> String {
        match self {
            Self::Function(name, _) if is_empty => format!("`{name}({value})`"),
            Self::Function(name, _) => format!("`{name}({value}, …)`"),
            _ => self.hint("", Some(value), &[]),
        }
    }
}

/// Whether a function takes what is given, after so many values that stand before.
fn fits(function: &Function, before: usize, given: &[Argument]) -> bool {
    let by_place = before + given.iter().filter(|given| given.name.is_none()).count();
    let needed = function.params.iter().filter(|param| !param.optional);
    let Some(rest) = function.params.get(by_place..) else {
        return false;
    };
    let takes = |given: &Argument| match (&given.name, &given.value) {
        (_, Given::Function { .. }) => false,
        (None, _) => true,
        (Some(name), _) => rest.iter().any(|param| *param.name == *name.text),
    };
    needed.count() <= by_place && given.iter().all(takes)
}

fn value_of(given: &Argument) -> Option<&Value> {
    match &given.value {
        Given::Value(value) => Some(value),
        Given::Function { .. } => None,
    }
}

/// A value as it stands in the text, or `…` where it is long.
fn shown<'s>(value: &Value, source: &'s str) -> &'s str {
    let text = value.span.of(source).trim();
    if text.chars().nth(SHOWN).is_some() || text.contains('\n') {
        return "…";
    }
    text
}

/// Whether a value is to stand in brackets beside a word: it is more than one piece, and
/// has none of its own, which its span would hold.
fn is_apart(value: &Value, source: &str) -> bool {
    let begins_with =
        |first: Option<&Value>| first.is_some_and(|first| first.span.start == value.span.start);
    match &value.kind {
        ValueKind::Negative(_)
        | ValueKind::Not { .. }
        | ValueKind::If { .. }
        | ValueKind::Search(_) => !value.span.of(source).starts_with('('),
        ValueKind::Chain { first, .. } => begins_with(Some(first)),
        ValueKind::Test { left, .. } => begins_with(Some(left)),
        ValueKind::Default(values) | ValueKind::And(values) | ValueKind::Or(values) => {
            begins_with(values.first())
        }
        _ => false,
    }
}

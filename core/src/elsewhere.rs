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
    /// A function that takes the same.
    Function {
        name: &'static str,
        /// How many of what is given mean the same by their places. What is behind them
        /// there is something else here, and is given by its name.
        by_place: usize,
        /// What else there is, for a hint, where something is given that it does not take.
        more: &'static str,
    },
    /// A comparison: the word, and whether what is first there stands second here.
    Compared(&'static str, bool),
    /// A list that is made from another: of what a function gives, or of the elements for
    /// which it holds.
    Made { of_values: bool },
    /// A list with one element more.
    More,
    /// A record without a field, or a list without an element.
    Less,
    /// A few signs of its own, with what is given in the place of each `{}`.
    Written {
        form: &'static str,
        /// What stands there where nothing is known of what is given.
        shown: &'static str,
        /// The most values that may be given.
        most: usize,
        /// Whether it is the same as there, so that it may be put in its place unseen. What
        /// is given stands in it once then, and in brackets or before a comma.
        same: bool,
    },
}

/// What a function of one number is here, which has none for it.
const fn of_one(form: &'static str, same: bool) -> Here {
    Here::Written {
        form,
        shown: "x",
        most: 1,
        same,
    }
}

/// The greatest or the least of the values that are given one after the other.
const fn of_all(form: &'static str) -> Here {
    Here::Written {
        form,
        shown: "a, b",
        most: usize::MAX,
        same: true,
    }
}

const fn function(name: &'static str) -> Here {
    Here::Function {
        name,
        by_place: usize::MAX,
        more: "",
    }
}

/// The names, and what each of them is here.
const NAMES: [(&[&str], Here); 36] = [
    (
        &[
            "starts_with",
            "startswith",
            "startsWith",
            "has_prefix",
            "hasPrefix",
        ],
        Here::Compared("starts", false),
    ),
    (
        &[
            "ends_with",
            "endswith",
            "endsWith",
            "has_suffix",
            "hasSuffix",
        ],
        Here::Compared("ends", false),
    ),
    (&["contains", "includes", "has"], Here::Compared("in", true)),
    (
        // There a -1 says that nothing is found, or an error. So what is written there does
        // not mean the same here, and is never put in its place unseen.
        &["index", "index_of", "indexOf"],
        Here::Function {
            name: "find",
            by_place: 1,
            more: " gives the first place, and fails where there is none: `find(x, what) ?? none` is `none` there",
        },
    ),
    (&["map"], Here::Made { of_values: true }),
    (&["filter"], Here::Made { of_values: false }),
    (&["push", "append"], Here::More),
    (&["delete", "remove", "omit", "pop"], Here::Less),
    (&["length", "size"], function("len")),
    (
        &["strip"],
        Here::Function {
            name: "trim",
            by_place: usize::MAX,
            more: " takes away the space at both ends, and `strip_prefix(t, prefix)` and `strip_suffix(t, suffix)` a text there",
        },
    ),
    (
        &["str", "string", "String", "to_string", "toString"],
        function("text"),
    ),
    (&["parse_int", "parseInt"], function("int")),
    (&["float", "parse_float", "parseFloat"], function("num")),
    (
        &["to_lower", "to_lowercase", "toLowerCase"],
        function("lower"),
    ),
    (
        &["to_upper", "to_uppercase", "toUpperCase"],
        function("upper"),
    ),
    (
        // The second is what to leave out or to replace there, and the `indent` here.
        &["json.dumps", "json.stringify", "JSON.stringify"],
        Here::Function {
            name: "json.text",
            by_place: 1,
            more: ", with `indent=2` for one that a person reads",
        },
    ),
    (&["json.loads", "JSON.parse"], function("json.parse")),
    (&["math.floor", "Math.floor"], function("floor")),
    (&["math.ceil", "Math.ceil"], function("ceil")),
    (&["math.fabs", "math.abs", "Math.abs"], function("abs")),
    (&["math.pow", "Math.pow"], function("pow")),
    (&["Math.sqrt"], function("math.sqrt")),
    (&["Math.exp"], function("math.exp")),
    (&["Math.log"], function("math.log")),
    (&["Math.sin"], function("math.sin")),
    (&["Math.cos"], function("math.cos")),
    (&["Math.atan2"], function("math.atan2")),
    (&["Math.max", "math.max"], of_all("max([{}])")),
    (&["Math.min", "math.min"], of_all("min([{}])")),
    (
        // A half goes up there, and away from 0 here.
        &["Math.round", "math.round"],
        Here::Function {
            name: "round",
            by_place: 0,
            more: " takes a half away from 0: -2.5 is -3, where another language may have it -2",
        },
    ),
    (
        &["math.atan", "Math.atan"],
        of_one("math.atan2({}, 1)", true),
    ),
    (
        &["math.tan", "Math.tan"],
        of_one("math.sin({}) / math.cos({})", false),
    ),
    (
        &["math.asin", "Math.asin"],
        of_one("math.atan2({}, math.sqrt((1 - {}) * (1 + {})))", false),
    ),
    (
        &["math.acos", "Math.acos"],
        of_one("math.atan2(math.sqrt((1 - {}) * (1 + {})), {})", false),
    ),
    (&["math.radians"], of_one("{} * math.pi / 180", false)),
    (&["math.degrees"], of_one("{} * 180 / math.pi", false)),
];

/// What `name` is here, with its dots.
pub(crate) fn here(name: &str) -> Option<Here> {
    let mut all = NAMES.iter();
    all.find(|(names, _)| names.contains(&name))
        .map(|(_, here)| *here)
}

/// What a step `xs.push x` or `r.delete k` of another language is here: it changes the
/// name before the dot, and a step of this language uses an action.
pub(crate) fn step_that_changes(name: &str) -> Option<String> {
    let (of, word) = name.rsplit_once('.')?;
    match here(word)? {
        Here::More => Some(format!(
            "`set {of} += [VALUE]` puts one more element into the list of a name"
        )),
        Here::Less => Some(format!(
            "`set {of} = without({of}, NAME)` takes a field out of the record of a name, and `set {of} = [x for x in {of} where x != VALUE]` an element out of a list"
        )),
        _ => None,
    }
}

impl Here {
    /// Whether it takes a function that is written where it is given.
    pub(crate) const fn takes_function(self) -> bool {
        matches!(self, Self::Made { .. })
    }

    /// The function that may stand in the place of the name, with all that is given.
    pub(crate) fn renamed(self, given: &[Argument]) -> Option<&'static str> {
        match self {
            Self::Function { name, by_place, .. }
                if fits(function_named(name)?, 0, by_place, given) =>
            {
                Some(name)
            }
            _ => None,
        }
    }

    /// The hint after a value that is no name, where what is given is not read yet.
    pub(crate) fn hint_after(self, value: &str, is_empty: bool) -> String {
        match self {
            Self::Function { name, .. } if is_empty => format!("`{name}({value})`"),
            Self::Function { name, .. } => format!("`{name}({value}, …)`"),
            _ => self.hint("", Some(value), &[]),
        }
    }

    /// The few signs that it is here, with what is given, where that is no more than it takes
    /// and stands by its place. A value that would not hold together beside a sign stands in
    /// brackets.
    pub(crate) fn written(self, source: &str, given: &[Argument]) -> Option<String> {
        let Self::Written { form, most, .. } = self else {
            return None;
        };
        let values = given.iter().map(|given| match given.name {
            Some(_) => None,
            None => value_of(given),
        });
        let values: Vec<&Value> = values.collect::<Option<_>>()?;
        if !(1..=most).contains(&values.len()) {
            return None;
        }
        let all: Vec<&str> = values.iter().map(|value| value.span.of(source)).collect();
        let (all, apart) = (all.join(", "), values.iter().any(|it| is_apart(it, source)));
        let mut pieces = form.split("{}");
        let mut written = pieces.next()?.to_owned();
        for piece in pieces {
            let alone = written.ends_with(['(', '[']) || written.ends_with(", ");
            if apart && !(alone && piece.starts_with([')', ']', ','])) {
                written.extend(["(", &all, ")"]);
            } else {
                written.push_str(&all);
            }
            written.push_str(piece);
        }
        Some(written)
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
            Self::Function {
                name,
                by_place,
                more,
            } => {
                let Some(function) = function_named(name) else {
                    return String::new();
                };
                if fits(function, count - given.len(), by_place, given) {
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
            Self::Written { form, shown, .. } => {
                let written = self.written(source, given).filter(|_| before.is_none());
                let short = written.filter(|written| {
                    written.chars().nth(3 * SHOWN).is_none() && !written.contains('\n')
                });
                format!("`{}`", short.unwrap_or_else(|| form.replace("{}", shown)))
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
            Self::Less => {
                let (of, value) = match (values.next(), values.next()) {
                    (Some(of), Some(value)) if count == 2 => (Some(of), value),
                    (Some(of), _) if before.is_some() => (Some(of), "…".to_owned()),
                    _ => (None, "VALUE".to_owned()),
                };
                let name = if of.is_some() { &*value } else { "NAME" };
                let record = of.as_deref().unwrap_or("RECORD");
                let list = of.as_deref().unwrap_or("LIST");
                format!(
                    "`without({record}, {name})` is a record without a field, and `[x for x in {list} where x != {value}]` a list without an element"
                )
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

/// Whether a function takes what is given, after so many values that stand before, and no
/// more than `most` of it by its place.
fn fits(function: &Function, before: usize, most: usize, given: &[Argument]) -> bool {
    let by_place = before + given.iter().filter(|given| given.name.is_none()).count();
    if by_place > most {
        return false;
    }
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
        | ValueKind::Match(_)
        | ValueKind::Search(_) => !value.span.of(source).starts_with('('),
        ValueKind::Chain { first, .. } => begins_with(Some(first)),
        ValueKind::Test { left, .. } => begins_with(Some(left)),
        ValueKind::Default(values) | ValueKind::And(values) | ValueKind::Or(values) => {
            begins_with(values.first())
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_name_is_written_as_is_there() {
        let mut met = Vec::new();
        for (names, here) in NAMES {
            for &name in names {
                assert!(!met.contains(&name), "`{name}` stands twice");
                assert!(
                    function_named(name).is_none(),
                    "`{name}` is a function here"
                );
                met.push(name);
            }
            if let Here::Function { name, .. } = here {
                let function = function_named(name).expect(name);
                assert!(!function.params.is_empty(), "{name}");
            }
        }
    }
}

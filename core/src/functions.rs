//! The functions that are always there (RFC 0017, "The language: functions"), as data:
//! what each is called, what it takes and what it gives. The part that finds names reads
//! this table, and so does `cotl describe function`.
//!
//! What each function does is in the files beside this one, by what it works on. A
//! function reaches nothing: it is given its arguments, the time zone of the host for a
//! time that it writes, and the work that it counts.

mod data;
mod given;
mod lists;
mod numbers;
mod paths;
pub mod patterns;
mod shell;
#[cfg(test)]
mod tests;
mod texts;

use crate::failure::{Fallible, Work};
use crate::time::Zone;
use crate::value::{Kind, List, Value};
pub(crate) use data::json_bytes;
use given::Given;

/// How a function of the language is run.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Run {
    /// With its arguments.
    Plain(fn(&Given<'_>, &dyn Zone, &mut Work) -> Fallible<Value>),
    /// With its arguments, and with a key for each element of its list where a
    /// function was written for `by`: what that function gave for each element.
    Keyed(fn(&Given<'_>, Option<&List>, &dyn Zone, &mut Work) -> Fallible<Value>),
    /// With a pattern, which is no value: what runs a file hands it to the matcher.
    Pattern,
}

fn min(
    given: &Given<'_>,
    keys: Option<&List>,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    lists::least(given, keys, false, zone, work)
}

fn max(
    given: &Given<'_>,
    keys: Option<&List>,
    zone: &dyn Zone,
    work: &mut Work,
) -> Fallible<Value> {
    lists::least(given, keys, true, zone, work)
}

/// How the function of a name is run.
fn run_of(name: &str) -> Option<Run> {
    use Run::{Keyed, Plain};
    Some(match name {
        "len" => Plain(texts::len),
        "kind" => Plain(texts::kind),
        "lower" => Plain(texts::lower),
        "upper" => Plain(texts::upper),
        "trim" => Plain(texts::trim),
        "split" => Plain(texts::split),
        "join" => Plain(texts::join),
        "lines" => Plain(texts::lines),
        "replace" => Plain(texts::replace),
        "slice" => Plain(texts::slice),
        "text" => Plain(texts::text),
        "int" => Plain(numbers::int),
        "num" => Plain(numbers::num),
        "bool" => Plain(numbers::bool),
        "round" => Plain(numbers::round),
        "abs" => Plain(numbers::abs),
        "min" => Keyed(min),
        "max" => Keyed(max),
        "sum" => Plain(lists::sum),
        "sort" => Keyed(lists::sort),
        "reverse" => Plain(lists::reverse),
        "unique" => Keyed(lists::unique),
        "flat" => Plain(lists::flat),
        "range" => Plain(lists::range),
        "keys" => Plain(lists::keys),
        "values" => Plain(lists::values),
        "entries" => Plain(lists::entries),
        "merge" => Plain(lists::merge),
        "group" => Keyed(lists::group),
        "path.name" => Plain(paths::name),
        "path.stem" => Plain(paths::stem),
        "path.ext" => Plain(paths::ext),
        "path.parent" => Plain(paths::parent),
        "path.join" => Plain(paths::join),
        "path.normal" => Plain(paths::normal),
        "path.ancestors" => Plain(paths::ancestors),
        "path.within" => Plain(paths::within),
        "path.relative" => Plain(paths::relative),
        "shell.words" => Plain(shell::words),
        "shell.calls" => Plain(shell::calls),
        "shell.seen" => Plain(shell::seen),
        "shell.flag" => Plain(shell::flag),
        "shell.option" => Plain(shell::option),
        "shell.options" => Plain(shell::options),
        "json.parse" => Plain(data::parse),
        "json.text" => Plain(data::text),
        "time.parse" => Plain(data::time_parse),
        "time.text" => Plain(data::time_text),
        "re.find" | "re.all" | "re.replace" => Run::Pattern,
        _ => return None,
    })
}

/// What an argument of a function may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// A value.
    Value,
    /// A pattern, written where it is given: `re"…"`.
    Pattern,
    /// A value, or a function written where it is given: `x => VALUE`.
    ValueOrFunction,
}

/// Kinds of value, as a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindSet(u16);

impl KindSet {
    /// Every kind.
    pub const ANY: Self = Self((1 << Kind::ALL.len()) - 1);

    const fn of(kinds: &[Kind]) -> Self {
        let (mut set, mut at) = (0, 0);
        while at < kinds.len() {
            set |= 1 << kinds[at] as u16;
            at += 1;
        }
        Self(set)
    }

    /// Whether the set holds a kind.
    pub const fn has(self, kind: Kind) -> bool {
        self.0 & (1 << kind as u16) != 0
    }

    /// The kinds of the set, in the order of [`Kind::ALL`].
    pub fn kinds(self) -> impl Iterator<Item = Kind> {
        Kind::ALL.into_iter().filter(move |kind| self.has(*kind))
    }

    /// The set as a message says it: `a text or a list`, `a number`, `any value`.
    pub fn described(self) -> String {
        if self == Self::ANY {
            return "any value".to_owned();
        }
        let number = self.has(Kind::Int) && self.has(Kind::Num);
        let mut named: Vec<&str> = Vec::new();
        for kind in self.kinds() {
            match kind {
                Kind::Int if number => named.push("a number"),
                Kind::Num if number => {}
                kind => named.push(kind.with_article()),
            }
        }
        match named.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => named.concat(),
        }
    }
}

const TEXT: KindSet = KindSet::of(&[Kind::Text]);
const INT: KindSet = KindSet::of(&[Kind::Int]);
const NUMBER: KindSet = KindSet::of(&[Kind::Int, Kind::Num]);
const LIST: KindSet = KindSet::of(&[Kind::List]);
const RECORD: KindSet = KindSet::of(&[Kind::Record]);
const TIME: KindSet = KindSet::of(&[Kind::Time]);
const ANY: KindSet = KindSet::ANY;
/// What has a number of characters, of elements or of fields.
const SIZED: KindSet = KindSet::of(&[Kind::Text, Kind::List, Kind::Record]);
const TEXT_OR_LIST: KindSet = KindSet::of(&[Kind::Text, Kind::List]);
const NUMBER_OR_TEXT: KindSet = KindSet::of(&[Kind::Int, Kind::Num, Kind::Text]);
const NUMBER_OR_DURATION: KindSet = KindSet::of(&[Kind::Int, Kind::Num, Kind::Duration]);
/// What is written as text: every kind but `none`, a list and a record.
const SHOWN: KindSet = KindSet::of(&[
    Kind::Bool,
    Kind::Int,
    Kind::Num,
    Kind::Duration,
    Kind::Time,
    Kind::Text,
]);
/// A call, as `shell.calls` gives it, or its words.
const CALL: KindSet = KindSet::of(&[Kind::List, Kind::Record]);

/// A parameter of a function of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Param {
    /// Its name. One that may be left out may also be given by this name.
    pub name: &'static str,
    /// Whether it may be left out.
    pub optional: bool,
    /// What may be given for it.
    pub takes: Takes,
    /// The kinds of value that it takes. One that may be left out takes `none` beside
    /// them, which is the same as leaving it out.
    pub kinds: KindSet,
}

/// A function of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name, with its dots.
    pub name: &'static str,
    /// Its parameters, in their order.
    pub params: &'static [Param],
    /// What it gives, in a few words.
    pub gives: &'static str,
    /// What it does, in a line.
    pub description: &'static str,
}

const fn needs(name: &'static str, kinds: KindSet) -> Param {
    Param {
        name,
        optional: false,
        takes: Takes::Value,
        kinds,
    }
}

const fn may(name: &'static str, kinds: KindSet) -> Param {
    Param {
        name,
        optional: true,
        takes: Takes::Value,
        kinds,
    }
}

const fn pattern(name: &'static str) -> Param {
    Param {
        name,
        optional: false,
        takes: Takes::Pattern,
        kinds: KindSet::of(&[]),
    }
}

/// A parameter that takes a value or a function: the name of a field as a text, as in
/// `by="size"`, or `by=x => len(x)`. The `new` of `re.replace` takes a text as it is.
const fn by(name: &'static str, optional: bool) -> Param {
    Param {
        name,
        optional,
        takes: Takes::ValueOrFunction,
        kinds: TEXT,
    }
}

const fn function(
    name: &'static str,
    params: &'static [Param],
    gives: &'static str,
    description: &'static str,
) -> Function {
    Function {
        name,
        params,
        gives,
        description,
    }
}

/// Every function of the language, in the order of the specification.
pub static FUNCTIONS: &[Function] = &[
    function(
        "len",
        &[needs("x", SIZED)],
        "int",
        "The number of characters of a text, of elements of a list, or of fields of a record.",
    ),
    function(
        "kind",
        &[needs("x", ANY)],
        "text",
        "The kind of a value, as a text: \"text\", \"list\" and so on.",
    ),
    function(
        "lower",
        &[needs("t", TEXT)],
        "text",
        "A text in lower case.",
    ),
    function(
        "upper",
        &[needs("t", TEXT)],
        "text",
        "A text in upper case.",
    ),
    function(
        "trim",
        &[needs("t", TEXT)],
        "text",
        "A text without the white space at its ends.",
    ),
    function(
        "split",
        &[needs("t", TEXT), may("sep", TEXT)],
        "list",
        "The parts of a text between `sep`, or between runs of white space. With an empty `sep`, its characters.",
    ),
    function(
        "join",
        &[needs("list", LIST), may("sep", TEXT)],
        "text",
        "The elements of a list joined, each written as `text` writes it, with `sep` between them.",
    ),
    function(
        "lines",
        &[needs("t", TEXT)],
        "list",
        "The lines of a text. An empty text has none.",
    ),
    function(
        "replace",
        &[needs("t", TEXT), needs("old", TEXT), needs("new", TEXT)],
        "text",
        "A text with every `old` replaced by `new`.",
    ),
    function(
        "slice",
        &[needs("x", TEXT_OR_LIST), needs("from", INT), may("to", INT)],
        "text or list",
        "The part of a text or of a list from the place `from` up to the place `to`, or to the end. A place past either end is that end.",
    ),
    function(
        "text",
        &[needs("x", SHOWN)],
        "text",
        "A value as a text: a number in decimal, `true` or `false`, a duration as the language writes it, and a time as RFC 3339 does. `none`, a list and a record fail: `json.text` writes them.",
    ),
    function(
        "int",
        &[needs("x", NUMBER_OR_TEXT)],
        "int",
        "A value as an int. A num is cut at its point; a text is read as a number, and one that is no number fails.",
    ),
    function(
        "num",
        &[needs("x", NUMBER_OR_TEXT)],
        "num",
        "A value as a num. A text is read as a number, and one that is no number fails.",
    ),
    function("bool", &[needs("x", ANY)], "bool", "Whether a value holds."),
    function(
        "round",
        &[needs("x", NUMBER), may("digits", INT)],
        "int or num",
        "A number rounded to the nearest whole number, as an int; with `digits`, to so many digits after its point, as what it was. A half goes away from 0.",
    ),
    function(
        "abs",
        &[needs("x", NUMBER_OR_DURATION)],
        "int, num or duration",
        "A number or a duration without its sign.",
    ),
    function(
        "min",
        &[needs("list", LIST), by("by", true)],
        "any",
        "The least element; with `by`, the element for which the field that it names, or the value that `by=x => VALUE` gives, is the least. Of several, the first. It fails on an empty list.",
    ),
    function(
        "max",
        &[needs("list", LIST), by("by", true)],
        "any",
        "The greatest element; with `by`, the element for which the field that it names, or the value that `by=x => VALUE` gives, is the greatest. Of several, the first. It fails on an empty list.",
    ),
    function(
        "sum",
        &[needs("list", LIST)],
        "int or num",
        "The sum of the numbers of a list, 0 for an empty one.",
    ),
    function(
        "sort",
        &[needs("list", LIST), by("by", true), may("down", ANY)],
        "list",
        "A list in order: by a field named in `by`, as \"user.id\", or by the value that `by=x => VALUE` gives; with `down`, the greatest first. Elements that are equal there keep their order.",
    ),
    function(
        "reverse",
        &[needs("list", LIST)],
        "list",
        "A list turned round.",
    ),
    function(
        "unique",
        &[needs("list", LIST), by("by", true)],
        "list",
        "A list without repeats; with `by`, without the elements whose field of that name, or whose value of `by=x => VALUE`, an earlier one had.",
    ),
    function(
        "flat",
        &[needs("list", LIST)],
        "list",
        "A list with the lists inside it opened by one level.",
    ),
    function(
        "range",
        &[needs("from", INT), may("to", INT), may("step", INT)],
        "list",
        "The whole numbers from one up to another, the last left out. With one argument, from 0 up to it; with a `step` below 0, down.",
    ),
    function(
        "keys",
        &[needs("r", RECORD)],
        "list",
        "The names of the fields of a record.",
    ),
    function(
        "values",
        &[needs("r", RECORD)],
        "list",
        "The values of the fields of a record.",
    ),
    function(
        "entries",
        &[needs("r", RECORD)],
        "list",
        "The fields of a record, each as `{key, value}`, in their order.",
    ),
    function(
        "merge",
        &[needs("r1", RECORD), needs("r2", RECORD)],
        "record",
        "A record with the fields of both, the second winning.",
    ),
    function(
        "group",
        &[needs("list", LIST), by("by", false)],
        "list",
        "A list of `{key, items}`, in the order in which each key first came. `by` is the name of a field, or `x => VALUE`.",
    ),
    function(
        "path.name",
        &[needs("p", TEXT)],
        "text",
        "The last part of a path.",
    ),
    function(
        "path.stem",
        &[needs("p", TEXT)],
        "text",
        "The last part of a path, without its ending.",
    ),
    function(
        "path.ext",
        &[needs("p", TEXT)],
        "text",
        "The ending of a path, without its dot.",
    ),
    function(
        "path.parent",
        &[needs("p", TEXT)],
        "text",
        "A path without its last part: `.` for a path of one part, and `/` for `/`.",
    ),
    function(
        "path.join",
        &[needs("p", TEXT_OR_LIST), may("q", TEXT)],
        "text",
        "Paths as one, with `/` between them: `p` and `q`, or the paths of a list `p`, and `q` after them where it is given. A path that begins at `/` stands in place of those before it.",
    ),
    function(
        "path.normal",
        &[needs("p", TEXT)],
        "text",
        "A path without `.` and `..`, by its text alone.",
    ),
    function(
        "path.ancestors",
        &[needs("p", TEXT)],
        "list",
        "The folders above a path, the nearest first, up to `/` or to `.`.",
    ),
    function(
        "path.within",
        &[needs("p", TEXT), needs("root", TEXT)],
        "bool",
        "Whether a path lies under another, by their texts made normal.",
    ),
    function(
        "path.relative",
        &[needs("p", TEXT), needs("root", TEXT)],
        "text",
        "The path from `root` to a path, by their texts made normal, with `..` for each part of `root` that the path does not lie under.",
    ),
    function(
        "shell.words",
        &[needs("t", TEXT)],
        "list",
        "One call of a command line as its words, with the quotes read. It fails on an open quote.",
    ),
    function(
        "shell.calls",
        &[needs("t", TEXT)],
        "list",
        "A command line as a list of `{program, words, text}`. It fails unless the text is plain calls joined by `&&`, `||`, `;` and `|`.",
    ),
    function(
        "shell.seen",
        &[needs("t", TEXT)],
        "list",
        "Every call whose words are written in a text, however the text is built. It never fails, and it can miss a call that the text computes.",
    ),
    function(
        "shell.flag",
        &[needs("call", CALL), needs("long", TEXT), may("short", TEXT)],
        "bool",
        "Whether an option of a call is given, with a value or without one: as `--force`, `--force=now` or `-f`, and where its letter stands among others, as `f` in `-rf`. The words after `--` are no options. A long name counts only whole: a shortened one that a program takes, as `--forc`, is not seen. The short name is one letter.",
    ),
    function(
        "shell.option",
        &[needs("call", CALL), needs("long", TEXT), may("short", TEXT)],
        "text or none",
        "The value of an option of a call, or `none`: the text after `--base=`, the word after `--base` or `-b`, whatever it begins with, or what stands behind the letter in its word, as `main` in `-bmain`. Of an option that is given several times, the last value, as most programs read it.",
    ),
    function(
        "shell.options",
        &[needs("call", CALL), needs("long", TEXT), may("short", TEXT)],
        "list",
        "Every value of an option of a call, in their order: for an option that is given several times.",
    ),
    function(
        "json.parse",
        &[needs("t", TEXT)],
        "any",
        "A value from JSON: an object is a record, an array a list, and `null` is `none`.",
    ),
    function(
        "json.text",
        &[needs("x", ANY), may("indent", INT)],
        "text",
        "JSON from a value, on one line; with `indent`, on lines, so many spaces further in for each level.",
    ),
    function(
        "re.find",
        &[needs("t", TEXT), pattern("re")],
        "record",
        "`{text, groups}` of the first match of a pattern, with `none` for a group that took no part. It fails without one.",
    ),
    function(
        "re.all",
        &[needs("t", TEXT), pattern("re")],
        "list",
        "`{text, groups}` of every match of a pattern.",
    ),
    function(
        "re.replace",
        &[needs("t", TEXT), pattern("re"), by("new", false)],
        "text",
        "A text with every match replaced by `new`: a text, which is put in as it is, or `m => VALUE`, which is given each match as `{text, groups}`.",
    ),
    function(
        "time.parse",
        &[needs("t", TEXT)],
        "time",
        "A time from a text of RFC 3339.",
    ),
    function(
        "time.text",
        &[needs("time", TIME)],
        "text",
        "A time as a text of RFC 3339.",
    ),
];

/// The most words that the name of a function has: `path.name` has two.
pub(crate) const LONGEST_NAME: usize = 2;

/// The function of that name, if the language has it.
pub fn function_named(name: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|function| function.name == name)
}

/// The functions whose names are nearest to one that the language does not have, the
/// nearest first.
pub fn functions_near(name: &str) -> Vec<String> {
    crate::host::nearest(name, FUNCTIONS.iter().map(|function| function.name))
}

impl Takes {
    /// The word for it in what `describe` prints.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Pattern => "pattern",
            Self::ValueOrFunction => "value_or_function",
        }
    }
}

impl Function {
    /// How the function is run. What runs a file asks once, when it reads the file.
    pub(crate) fn run(&self) -> Run {
        run_of(self.name).expect("every function of the table is run")
    }

    /// Uses the function: with its arguments in the order of its parameters, `none`
    /// for one that is left out, and with the keys that a function written for `by`
    /// gave, where one was. A function that takes a pattern is not used so.
    pub fn call(
        &'static self,
        args: &[Value],
        keys: Option<&List>,
        zone: &dyn Zone,
        work: &mut Work,
    ) -> Fallible<Value> {
        self.call_as(self.run(), args, keys, zone, work)
    }

    /// Uses the function as [`Function::call`] does, where how it is run was asked
    /// before: what runs a file asks once, and not at each use.
    pub(crate) fn call_as(
        &'static self,
        run: Run,
        args: &[Value],
        keys: Option<&List>,
        zone: &dyn Zone,
        work: &mut Work,
    ) -> Fallible<Value> {
        let given = Given {
            function: self,
            args,
        };
        match (run, keys) {
            (Run::Plain(run), None) => run(&given, zone, work),
            (Run::Keyed(run), keys) => run(&given, keys, zone, work),
            (Run::Plain(_), Some(_)) => Err(lists::no_keys(&given)),
            (Run::Pattern, _) => Err(given.fail(
                crate::failure::FailureCode::WrongKind,
                "it is used with a pattern, by what runs a file",
            )),
        }
    }

    /// How it is used, with `?` after what may be left out: `split(t, sep?)`.
    pub fn signature(&self) -> String {
        let params: Vec<String> = self
            .params
            .iter()
            .map(|param| {
                if param.optional {
                    format!("{}?", param.name)
                } else {
                    param.name.to_owned()
                }
            })
            .collect();
        format!("{}({})", self.name, params.join(", "))
    }

    /// The function as lines for a person: how it is used and what it gives, what it
    /// does, and what a parameter takes where that is more than a value.
    pub fn described(&self) -> String {
        let mut text = format!(
            "{} gives {}\n    {}",
            self.signature(),
            self.gives,
            self.description
        );
        for param in self.params {
            let takes = match param.takes {
                Takes::Value => continue,
                Takes::Pattern => "a pattern, written where it is given: re\"…\"",
                Takes::ValueOrFunction => {
                    "a value, or a function written where it is given: x => VALUE"
                }
            };
            text.push_str(&format!("\n    {}: {takes}", param.name));
        }
        text
    }

    /// The function as one line of JSON, an object with `kind` as `function`. Its
    /// `params` are in their order, each with `name`, `optional` and `takes`, and with
    /// `kinds`, the kinds of value that it takes, where it does not take every kind.
    pub fn to_json(&self) -> String {
        let text = |text: &str| {
            let mut out = String::new();
            crate::json::write_text(&mut out, text);
            out
        };
        let params: Vec<String> = self
            .params
            .iter()
            .map(|param| {
                let kinds: Vec<String> = param
                    .kinds
                    .kinds()
                    .map(|kind| text(kind.as_str()))
                    .collect();
                let kinds = match param.takes {
                    Takes::Pattern => String::new(),
                    _ if param.kinds == KindSet::ANY => String::new(),
                    _ => format!(", \"kinds\": [{}]", kinds.join(", ")),
                };
                format!(
                    "{{\"name\": {}, \"optional\": {}, \"takes\": {}{kinds}}}",
                    text(param.name),
                    param.optional,
                    text(param.takes.as_str())
                )
            })
            .collect();
        format!(
            "{{\"kind\": \"function\", \"name\": {}, \"params\": [{}], \"gives\": {}, \"description\": {}}}",
            text(self.name),
            params.join(", "),
            text(self.gives),
            text(self.description)
        )
    }
}

/// The first words of the functions that have a dot in their name: `path`, `shell`, `json`,
/// `re` and `time`. No file's name for another file may be one of them.
pub(crate) fn is_function_head(word: &str) -> bool {
    FUNCTIONS.iter().any(|function| {
        function
            .name
            .split_once('.')
            .is_some_and(|(head, _)| head == word)
    })
}

#[cfg(test)]
mod table {
    use super::*;

    #[test]
    fn the_table_is_whole_and_no_name_stands_twice() {
        assert_eq!(FUNCTIONS.len(), 51);
        for (at, function) in FUNCTIONS.iter().enumerate() {
            assert!(
                FUNCTIONS[..at]
                    .iter()
                    .all(|earlier| earlier.name != function.name),
                "{}",
                function.name
            );
            // What may be left out stands after what may not.
            let first_optional = function.params.iter().position(|param| param.optional);
            if let Some(first) = first_optional {
                assert!(
                    function.params[first..].iter().all(|param| param.optional),
                    "{}: a parameter that is needed stands after one that is not",
                    function.name
                );
            }
            assert!(!function.description.is_empty() && function.description.ends_with('.'));
            assert!(
                function.name.split('.').count() <= LONGEST_NAME,
                "{}",
                function.name
            );
            assert!(
                run_of(function.name).is_some(),
                "{} is not run",
                function.name
            );
        }
        assert!(function_named("path.name").is_some() && function_named("name").is_none());
        assert!(is_function_head("shell") && !is_function_head("len"));
    }

    #[test]
    fn a_function_is_a_line_of_json() {
        let sort = function_named("sort").unwrap();
        assert_eq!(sort.signature(), "sort(list, by?, down?)");
        assert_eq!(
            sort.to_json(),
            "{\"kind\": \"function\", \"name\": \"sort\", \"params\": [\
             {\"name\": \"list\", \"optional\": false, \"takes\": \"value\", \"kinds\": [\"list\"]}, \
             {\"name\": \"by\", \"optional\": true, \"takes\": \"value_or_function\", \"kinds\": [\"text\"]}, \
             {\"name\": \"down\", \"optional\": true, \"takes\": \"value\"}], \
             \"gives\": \"list\", \"description\": \"A list in order: by a field named in `by`, as \\\"user.id\\\", \
             or by the value that `by=x => VALUE` gives; with `down`, the greatest first. \
             Elements that are equal there keep their order.\"}"
        );
        let find = function_named("re.find").unwrap().to_json();
        assert!(
            find.contains("{\"name\": \"re\", \"optional\": false, \"takes\": \"pattern\"}"),
            "{find}"
        );
        assert_eq!(NUMBER_OR_TEXT.described(), "a number or a text");
        assert_eq!(
            SHOWN.described(),
            "a bool, a number, a duration, a time or a text"
        );
        assert_eq!(
            (TEXT.described(), ANY.described()),
            ("a text".to_owned(), "any value".to_owned())
        );
        assert_eq!(functions_near("pathname"), ["path.name"]);
        assert_eq!(functions_near("name"), ["path.name"]);
    }

    #[test]
    fn every_function_of_the_specification_is_in_the_table() {
        let rfc = include_str!("../../docs/en/rfcs/0017-a-language-for-rules-and-steps.md");
        let start = rfc
            .find("#### The language: functions")
            .expect("the section of the functions");
        let table = rfc[start..]
            .lines()
            .skip_while(|line| !line.starts_with("| Function |"))
            .skip(2);
        let mut named = Vec::new();
        for row in table.take_while(|line| line.starts_with('|')) {
            let cell = row
                .trim_start_matches("| ")
                .split(" | ")
                .next()
                .unwrap_or("");
            // A cell holds calls in code ticks, as `split(t, sep?)`.
            for call in cell.split('`').skip(1).step_by(2) {
                if let Some((name, _)) = call.split_once('(') {
                    named.push(name.to_owned());
                }
            }
        }
        named.sort();
        named.dedup();
        let mut table: Vec<String> = FUNCTIONS
            .iter()
            .map(|function| function.name.to_owned())
            .collect();
        table.sort();
        assert_eq!(named, table);
    }
}

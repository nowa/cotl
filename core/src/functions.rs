//! The functions that are always there (RFC 0017, "The language: functions"), as data:
//! what each is called, what it takes and what it gives. The part that finds names reads
//! this table, and so does `cotl describe function`.
//!
//! What each function does is in the files beside this one, by what it works on. A
//! function reaches nothing: it is given its arguments, the time zone of the host for a
//! time that it writes, and the work that it counts.

mod csv;
mod data;
mod given;
mod lists;
mod numbers;
mod paths;
pub mod patterns;
mod random;
mod roots;
mod shell;
#[cfg(test)]
mod tests;
mod texts;
mod toml;
mod urls;

use crate::failure::{Fallible, Work};
use crate::finding::{Code, Found};
use crate::span::Span;
use crate::time::Zone;
use crate::value::{Kind, List, Value};
pub(crate) use data::{json_bytes, json_line, read_json, write_json};
use given::Given;
pub(crate) use numbers::BASE_AND_DIGITS;
use std::fmt::{self, Write as _};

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
        "strip_prefix" => Plain(texts::strip_prefix),
        "strip_suffix" => Plain(texts::strip_suffix),
        "split" => Plain(texts::split),
        "join" => Plain(texts::join),
        "lines" => Plain(texts::lines),
        "replace" => Plain(texts::replace),
        "slice" => Plain(texts::slice),
        "pad" => Plain(texts::pad),
        "text" => Plain(texts::text),
        "int" => Plain(numbers::int),
        "num" => Plain(numbers::num),
        "bool" => Plain(numbers::bool),
        "round" => Plain(numbers::round),
        "floor" => Plain(numbers::floor),
        "ceil" => Plain(numbers::ceil),
        "abs" => Plain(numbers::abs),
        "pow" => Plain(numbers::pow),
        "math.sqrt" => Plain(roots::sqrt),
        "math.log" => Plain(roots::log),
        "bit.and" => Plain(numbers::bit_and),
        "bit.or" => Plain(numbers::bit_or),
        "bit.xor" => Plain(numbers::bit_xor),
        "bit.not" => Plain(numbers::bit_not),
        "bit.left" => Plain(numbers::bit_left),
        "bit.right" => Plain(numbers::bit_right),
        "min" => Keyed(min),
        "max" => Keyed(max),
        "sum" => Plain(lists::sum),
        "sort" => Keyed(lists::sort),
        "reverse" => Plain(lists::reverse),
        "unique" => Keyed(lists::unique),
        "flat" => Plain(lists::flat),
        "range" => Plain(lists::range),
        "random.numbers" => Plain(random::numbers),
        "random.order" => Plain(random::order),
        "keys" => Plain(lists::keys),
        "values" => Plain(lists::values),
        "entries" => Plain(lists::entries),
        "merge" => Plain(lists::merge),
        "without" => Plain(lists::without),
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
        "shell.quote" => Plain(shell::quote),
        "url.encode" => Plain(urls::encode),
        "url.decode" => Plain(urls::decode),
        "json.parse" => Plain(data::parse),
        "json.text" => Plain(data::text),
        "csv.parse" => Plain(csv::parse),
        "csv.rows" => Plain(csv::rows),
        "csv.text" => Plain(csv::text),
        "toml.parse" => Plain(toml::parse),
        "toml.text" => Plain(toml::text),
        "time.parse" => Plain(data::time_parse),
        "time.text" => Plain(data::time_text),
        "re.find" | "re.all" | "re.replace" => Run::Pattern,
        _ => return None,
    })
}

/// What an argument of a function may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Takes {
    /// A value.
    Value,
    /// A pattern, written where it is given: `re"…"`.
    Pattern,
    /// A value, or a function written where it is given: `x => VALUE`.
    ValueOrFunction,
}

/// Kinds of value, as a set. It is written as a message says it: `a text or a list`,
/// `a number`, `any value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    /// No kind.
    pub(crate) const EMPTY: Self = Self(0);

    /// An int and a num.
    pub(crate) const NUMBER: Self = Self::of(&[Kind::Int, Kind::Num]);

    /// What is written as text in the braces of a text.
    pub(crate) const SHOWN: Self =
        Self::ANY.without(Self::of(&[Kind::None, Kind::List, Kind::Record]));

    pub(crate) const fn one(kind: Kind) -> Self {
        Self(1 << kind as u16)
    }

    /// The one kind that a message names so, `a text`, or the two that are `a number`.
    pub(crate) fn named(words: &str) -> Option<Self> {
        let mut every = Kind::ALL.into_iter().map(Self::one).chain([Self::NUMBER]);
        every.find(|kinds| kinds.to_string() == words)
    }

    /// The kinds of the two sets.
    pub(crate) const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The kinds that both sets have.
    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether the two sets share a kind.
    pub(crate) const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Whether the set holds a kind.
    pub const fn has(self, kind: Kind) -> bool {
        self.0 & (1 << kind as u16) != 0
    }

    /// The kinds of the set, in the order of [`Kind::ALL`].
    pub fn kinds(self) -> impl Iterator<Item = Kind> {
        Kind::ALL.into_iter().filter(move |kind| self.has(*kind))
    }
}

impl fmt::Display for KindSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::ANY {
            return f.write_str("any value");
        }
        // An `int` and a `num` together are said as one: a number.
        let number = self.has(Kind::Int) && self.has(Kind::Num);
        let mut named = self
            .kinds()
            .filter_map(|kind| match kind {
                Kind::Int if number => Some("a number"),
                Kind::Num if number => None,
                kind => Some(kind.with_article()),
            })
            .peekable();
        let mut first = true;
        while let Some(name) = named.next() {
            if !first {
                // A comma between the names, and `or` before the last.
                f.write_str(if named.peek().is_some() { ", " } else { " or " })?;
            }
            f.write_str(name)?;
            first = false;
        }
        Ok(())
    }
}

const TEXT: KindSet = KindSet::of(&[Kind::Text]);
const INT: KindSet = KindSet::of(&[Kind::Int]);
const BOOL: KindSet = KindSet::of(&[Kind::Bool]);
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
    /// Its name, by which it may be given: but for a first one that must be given,
    /// which is what the function works on, and is given by its place alone.
    pub name: &'static str,
    /// Whether it may be left out.
    pub optional: bool,
    /// What may be given for it.
    pub takes: Takes,
    /// The kinds of value that it takes. One that may be left out takes `none` beside
    /// them, which is the same as leaving it out.
    pub kinds: KindSet,
    /// The least whole number that it takes, where there is one.
    pub(crate) least: Option<Least>,
}

/// The least whole number that a parameter takes, with what is said of one below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Least {
    pub(crate) number: i64,
    /// Why it is the least.
    pub(crate) why: &'static str,
    /// What is likely meant by one below it.
    pub(crate) hint: &'static str,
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
    /// What it gives of the values of the one list that it takes, in a word, where other
    /// languages write those values one after the other: the second argument here is
    /// another thing.
    pub(crate) of_one_list: Option<&'static str>,
}

const fn needs(name: &'static str, kinds: KindSet) -> Param {
    Param {
        name,
        optional: false,
        takes: Takes::Value,
        kinds,
        least: None,
    }
}

const fn may(name: &'static str, kinds: KindSet) -> Param {
    Param {
        name,
        optional: true,
        takes: Takes::Value,
        kinds,
        least: None,
    }
}

const fn pattern(name: &'static str) -> Param {
    Param {
        name,
        optional: false,
        takes: Takes::Pattern,
        kinds: KindSet::of(&[]),
        least: None,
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
        least: None,
    }
}

/// A parameter that takes no whole number below one.
const fn from(least: Least, param: Param) -> Param {
    Param {
        least: Some(least),
        ..param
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
        of_one_list: None,
    }
}

/// `min` and `max`: a function of one list, which gives the `which` of its values.
const fn of_one_list(which: &'static str, function: Function) -> Function {
    Function {
        of_one_list: Some(which),
        ..function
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
        "strip_prefix",
        &[needs("t", TEXT), needs("prefix", TEXT)],
        "text",
        "A text without `prefix` at its start, once. A text that does not start with it is given as it is.",
    ),
    function(
        "strip_suffix",
        &[needs("t", TEXT), needs("suffix", TEXT)],
        "text",
        "A text without `suffix` at its end, once. A text that does not end with it is given as it is.",
    ),
    function(
        "split",
        &[
            needs("t", TEXT),
            may("sep", TEXT),
            from(PARTS, may("max", INT)),
        ],
        "list",
        "The parts of a text between `sep`, or between runs of white space. With an empty `sep`, its characters. With `max`, from 2, no more than so many parts: the last one is the rest of the text.",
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
        "pad",
        &[needs("t", TEXT), needs("width", INT), may("left", BOOL)],
        "text",
        "A text with spaces behind it until it has `width` characters, or before it where `left` is true. A text of so many characters or more is given as it is.",
    ),
    function(
        "text",
        &[
            needs("x", SHOWN),
            may("base", INT),
            may("digits", INT),
            may("whole", INT),
        ],
        "text",
        "A value as a text: a number in decimal, `true` or `false`, a duration as the language writes it, and a time as RFC 3339 does. `none`, a list and a record fail: `json.text` writes them. With `base`, from 2 to 36, an int in the digits of that base, with `a` to `z` for 10 to 35. With `digits`, a number with exactly so many digits after its point, rounded as `round` does it; with `whole`, a number with zeros before it until so many digits stand before its point.",
    ),
    function(
        "int",
        &[needs("x", NUMBER_OR_TEXT), may("base", INT)],
        "int",
        "A value as an int. A num is cut at its point; a text is read as a number, and one that is no number fails. With `base`, from 2 to 36, a text is read as the digits of that base, the letters in either case, with a sign before them or not.",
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
        "floor",
        &[needs("x", NUMBER)],
        "int",
        "The greatest whole number that is not above a number, as an int.",
    ),
    function(
        "ceil",
        &[needs("x", NUMBER)],
        "int",
        "The least whole number that is not below a number, as an int.",
    ),
    function(
        "abs",
        &[needs("x", NUMBER_OR_DURATION)],
        "int, num or duration",
        "A number or a duration without its sign.",
    ),
    function(
        "pow",
        &[needs("x", NUMBER), needs("power", INT)],
        "int or num",
        "A number at a whole power. An int at a power that is not below 0 gives an int. A num gives a num, multiplied out by squares, and at a power below 0 a number gives 1 divided by its power without the sign, as a num.",
    ),
    function(
        "math.sqrt",
        &[needs("x", NUMBER)],
        "num",
        "The square root of a number that is not below 0: the num that is nearest to it.",
    ),
    function(
        "math.log",
        &[needs("x", NUMBER), may("base", NUMBER)],
        "num",
        "The logarithm of a number above 0 to a base, or the natural one without a base: the num that is nearest to it. math.log(1000, 10) is 3.0.",
    ),
    function(
        "bit.and",
        &[needs("x", INT), needs("with", INT)],
        "int",
        "The bits that both numbers have. An int is its 64 bits, the highest of which is set where it is below 0.",
    ),
    function(
        "bit.or",
        &[needs("x", INT), needs("with", INT)],
        "int",
        "The bits that one of the two numbers has, or both.",
    ),
    function(
        "bit.xor",
        &[needs("x", INT), needs("with", INT)],
        "int",
        "The bits that one of the two numbers has and the other has not.",
    ),
    function(
        "bit.not",
        &[needs("x", INT)],
        "int",
        "The bits that a number has not: `bit.not(0)` has all 64 of them, and is -1.",
    ),
    function(
        "bit.left",
        &[needs("x", INT), needs("places", INT)],
        "int",
        "A number with its bits so many places higher, from 0 to 63, and zeros behind them: `bit.left(1, 4)` is 16. The 64 bits are moved as they are, and those that go past the highest are gone: `bit.left(1, 63)` is the highest bit alone, which is the least int.",
    ),
    function(
        "bit.right",
        &[needs("x", INT), needs("places", INT)],
        "int",
        "A number with its bits so many places lower, from 0 to 63. Those that fall off are gone, and the sign stays: `bit.right(-8, 1)` is -4, and `bit.and(bit.right(x, 56), 0xff)` has the highest 8 bits as a number of 0 or more.",
    ),
    of_one_list(
        "least",
        function(
            "min",
            &[needs("list", LIST), by("by", true)],
            "any",
            "The least element; with `by`, the element for which the field that it names, or the value that `by=x => VALUE` gives, is the least. Of several, the first. It fails on an empty list.",
        ),
    ),
    of_one_list(
        "greatest",
        function(
            "max",
            &[needs("list", LIST), by("by", true)],
            "any",
            "The greatest element; with `by`, the element for which the field that it names, or the value that `by=x => VALUE` gives, is the greatest. Of several, the first. It fails on an empty list.",
        ),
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
        "random.numbers",
        &[needs("count", INT), needs("bound", INT), needs("seed", INT)],
        "list",
        "So many ints that a seed draws, each from 0 up to `bound`, which is left out. The same seed draws the same everywhere. Not for a password or a key.",
    ),
    function(
        "random.order",
        &[needs("list", LIST), needs("seed", INT)],
        "list",
        "The elements of a list in an order that a seed draws. The same seed draws the same everywhere. slice(random.order(xs, seed), 0, 3) picks three.",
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
        &[needs("r", RECORD), needs("with", RECORD)],
        "record",
        "A record with the fields of both, where a field of `with` wins over the one of the same name.",
    ),
    function(
        "without",
        &[needs("r", RECORD), needs("names", TEXT_OR_LIST)],
        "record",
        "A record without the fields of these names: one name, or a list of names. A name that the record does not have is no error.",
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
        &[needs("p", TEXT_OR_LIST), may("after", TEXT)],
        "text",
        "Paths as one, with `/` between them: `p` and `after`, or the paths of a list `p`, and `after` behind them where it is given. A path that begins at `/` stands in place of those before it.",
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
        "Every call whose words are written in a text, however the text is built. The lines of a here-document, and what `echo` and `printf` write, are no calls, unless a shell may run them. It fails with `limit` alone, and it can miss a call that the text computes.",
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
        "shell.quote",
        &[needs("t", TEXT)],
        "text",
        "A text as one word of a command line, in single quotes, so that a shell of POSIX reads exactly that text and computes nothing in it. It fails on U+0000.",
    ),
    function(
        "url.encode",
        &[needs("t", TEXT)],
        "text",
        "A text as one part of an address: each byte of its UTF-8 as `%XX`, but for letters, digits, `-`, `.`, `_` and `~`.",
    ),
    function(
        "url.decode",
        &[needs("t", TEXT)],
        "text",
        "The text that a part of an address stands for. A `+` stays as it is.",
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
        "csv.parse",
        &[needs("t", TEXT), may("sep", TEXT)],
        "list",
        "The rows of a text of CSV as records, with the names that its first line has. Every field is a text. A row with more fields or fewer than the first line fails, and so does a name that stands there twice. `sep` is the character between two fields, a comma where it is left out.",
    ),
    function(
        "csv.rows",
        &[needs("t", TEXT), may("sep", TEXT)],
        "list",
        "The rows of a text of CSV as lists of texts, the first line as every other: for a text without a line of names. Empty lines are passed over.",
    ),
    function(
        "csv.text",
        &[needs("list", LIST), may("columns", LIST), may("sep", TEXT)],
        "text",
        "CSV from a list of records or a list of lists. `columns` says which fields of the records are written, in what order, and is the first line; without it, records are written with the fields of the first. A value is written as `text(x)` writes it, and `none` as an empty field.",
    ),
    function(
        "toml.parse",
        &[needs("t", TEXT)],
        "record",
        "A record from a text of TOML 1.1.0. A date and time with its distance from UTC is a time; a date or a time without one is a text, as `2026-12-25T07:32:00`.",
    ),
    function(
        "toml.text",
        &[needs("record", RECORD)],
        "text",
        "TOML from a record: the plain fields of each table first, and the tables that it holds below them. A duration is its seconds as a number. `none` has no form in TOML, and fails.",
    ),
    function(
        "re.find",
        &[needs("t", TEXT), pattern("pattern")],
        "record",
        "`{text, groups}` of the first match of a pattern, with `none` for a group that took no part. It fails without one.",
    ),
    function(
        "re.all",
        &[needs("t", TEXT), pattern("pattern")],
        "list",
        "`{text, groups}` of every match of a pattern.",
    ),
    function(
        "re.replace",
        &[needs("t", TEXT), pattern("pattern"), by("new", false)],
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

/// What a finding says beside the kinds that an argument takes, where another function
/// is most likely meant.
pub(crate) fn hint_of(function: &str, param: &str) -> Option<&'static str> {
    match (function, param) {
        ("pad", "left") => Some(
            "`pad(t, width, left=true)` puts spaces before the text, and spaces alone. Zeros before a number are `text(n, whole=3)`",
        ),
        _ => None,
    }
}

/// The least `max` of `split`. Python counts the cuts where this counts the parts, so its
/// 1 is a 2 here, and would give the whole text.
pub(crate) const PARTS: Least = Least {
    number: 2,
    why: "`max` counts the parts and not the cuts, so it is from 2",
    hint: "`split(t, \"=\", max=2)` cuts a text once, at the first `=`",
};

/// The finding on the values that a function of one list is given without the brackets of
/// the list. `values` goes from the first of them to the last, and `which` is what the
/// function gives of them. The brackets are a fix where the first is `no_list`: beside
/// a list the second value is no value of the same kind.
pub(crate) fn brackets_missing(
    (function, which): (&Function, &str),
    values: Span,
    source: &str,
    no_list: bool,
) -> Found {
    let name = function.name;
    let message =
        format!("`{name}` takes a list, and its values are written without square brackets");
    let hint = format!("`{name}([a, b])` gives the {which} of the values");
    let found = Found::error(Code::BadArguments, values, message).hint(hint);
    if no_list {
        found.fix(format!("[{}]", values.of(source)))
    } else {
        found
    }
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
            let _ = write!(text, "\n    {}: {takes}", param.name);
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

#[cfg(test)]
mod table {
    use super::*;

    #[test]
    fn the_table_is_whole_and_no_name_stands_twice() {
        assert_eq!(FUNCTIONS.len(), 76);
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
            find.contains("{\"name\": \"pattern\", \"optional\": false, \"takes\": \"pattern\"}"),
            "{find}"
        );
        assert_eq!(NUMBER_OR_TEXT.to_string(), "a number or a text");
        assert_eq!(
            SHOWN.to_string(),
            "a bool, a number, a duration, a time or a text"
        );
        assert_eq!(
            (TEXT.to_string(), ANY.to_string()),
            ("a text".to_owned(), "any value".to_owned())
        );
        // A set of no kind is written as nothing, and a kind as its name.
        assert_eq!(KindSet::of(&[]).to_string(), "");
        assert_eq!(Kind::Duration.to_string(), "duration");
        assert_eq!(functions_near("pathname"), ["path.name"]);
        assert_eq!(functions_near("name"), ["path.name"]);
    }
}

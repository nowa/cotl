//! JSON: what a pack and a place are written in, and what the tool prints.
//!
//! The reader takes RFC 8259 and nothing beside it, 64 deep at most, and says where a
//! text stops being JSON. The writer puts one value on one line, with a space after each
//! colon and comma.

use crate::pack::Limits;
use crate::tables::HashSet;
use crate::value::{Names, Record, Text, Value};
use std::borrow::Cow;
use std::fmt;
use std::fmt::Write as _;
use std::rc::Rc;

/// How many members an object has before their names are also kept in a table: fewer
/// are found sooner by going through them.
const FEW: usize = 16;

/// A value of JSON. An object keeps its names in the order in which they were written.
///
/// Its name is public for the code that [`crate::ready`] writes, and for nothing else.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// A number without a fraction or an exponent that an int holds.
    Int(i64),
    /// Any other number.
    Num(f64),
    /// A string.
    Text(String),
    /// An array.
    List(Vec<Json>),
    /// An object: its members, each with its name.
    Object(Vec<(String, Json)>),
}

/// Where a text stops being JSON, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JsonError {
    /// The offset in bytes.
    pub(crate) at: usize,
    pub(crate) message: String,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.message, self.at)
    }
}

/// How deep lists and objects may stand inside one another.
const DEPTH: u32 = 64;

impl Json {
    /// Reads a text that is one value of JSON.
    pub(crate) fn read(text: &str) -> Result<Self, JsonError> {
        Reader::new(text, Tree).whole().map(|(value, _)| value)
    }

    /// The value of a name of an object.
    pub(crate) fn get(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(fields) => fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// What the value is, in a word, for a message.
    // One table of the names for all who call it: see `Kind::with_article`.
    #[inline(never)]
    pub(crate) const fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "a boolean",
            Self::Int(_) | Self::Num(_) => "a number",
            Self::Text(_) => "a string",
            Self::List(_) => "an array",
            Self::Object(_) => "an object",
        }
    }

    /// Writes the value on one line.
    pub(crate) fn write(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Int(value) => out.push_str(&value.to_string()),
            Self::Num(value) => write_num(out, *value),
            Self::Text(value) => write_text(out, value),
            Self::List(values) => {
                out.push('[');
                for (at, value) in values.iter().enumerate() {
                    if at > 0 {
                        out.push_str(", ");
                    }
                    value.write(out);
                }
                out.push(']');
            }
            Self::Object(fields) => {
                out.push('{');
                for (at, (name, value)) in fields.iter().enumerate() {
                    if at > 0 {
                        out.push_str(", ");
                    }
                    write_text(out, name);
                    out.push_str(": ");
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// Writes a number that is no int. JSON has no number that is not finite: such a one is
/// written as `null`.
fn write_num(out: &mut String, value: f64) {
    if !value.is_finite() {
        out.push_str("null");
    } else if value == value.trunc() && value.abs() < 1e15 {
        // A whole number keeps its point, so that it is read back as what it was.
        let _ = write!(out, "{value:.1}");
    } else {
        out.push_str(&value.to_string());
    }
}

/// Writes a text as a JSON string. Every control character is written as an escape,
/// those above `del` as well as those below a space: a line of output stays one line,
/// and a terminal that is shown the line acts on nothing in it.
pub(crate) fn write_text(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // A reader of JavaScript takes the last two for ends of lines.
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// How many bytes [`write_text`] writes for a text.
pub(crate) fn text_bytes(text: &str) -> u64 {
    let inside: u64 = text
        .chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' => 2,
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => 6,
            c => c.len_utf8() as u64,
        })
        .sum();
    inside + 2
}

/// What a reader makes of a text. The reader alone says what JSON is, so that whatever is
/// made of one text is made of every other that is JSON, and of no more.
trait Make {
    type Made;
    /// An object that is being read, with its members so far.
    type Members: Default;

    /// Of what holds nothing else and is no string.
    fn plain(&mut self, plain: Plain) -> Self::Made;
    fn text(&mut self, text: Cow<'_, str>) -> Self::Made;
    fn list(&mut self, values: Vec<Self::Made>) -> Self::Made;
    /// The name of the next member, of an object that stands so deep. It is given back
    /// where the object has it already.
    fn name<'n>(
        &mut self,
        members: &mut Self::Members,
        name: Cow<'n, str>,
        depth: u32,
    ) -> Result<(), Cow<'n, str>>;
    /// The value of the name that was given last.
    fn member(&mut self, members: &mut Self::Members, value: Self::Made);
    /// An object that stands so deep.
    fn object(&mut self, members: Self::Members, depth: u32) -> Self::Made;
}

/// What holds nothing else and is no string.
enum Plain {
    Null,
    Bool(bool),
    Int(i64),
    /// It is finite.
    Num(f64),
}

/// Makes [`Json`].
struct Tree;

/// The members of an object, and their names once more in a table where there are more than
/// a few: a text may give an object of a hundred thousand members, and each name is held
/// against those before it.
#[derive(Default)]
struct Branches {
    fields: Vec<(String, Json)>,
    seen: HashSet<String>,
}

impl Make for Tree {
    type Made = Json;
    type Members = Branches;

    fn plain(&mut self, plain: Plain) -> Json {
        match plain {
            Plain::Null => Json::Null,
            Plain::Bool(truth) => Json::Bool(truth),
            Plain::Int(int) => Json::Int(int),
            Plain::Num(num) => Json::Num(num),
        }
    }

    fn text(&mut self, text: Cow<'_, str>) -> Json {
        Json::Text(text.into_owned())
    }

    fn list(&mut self, values: Vec<Json>) -> Json {
        Json::List(values)
    }

    fn name<'n>(
        &mut self,
        members: &mut Branches,
        name: Cow<'n, str>,
        _: u32,
    ) -> Result<(), Cow<'n, str>> {
        let Branches { fields, seen } = members;
        let twice = if fields.len() > FEW {
            seen.contains(&*name)
        } else {
            fields.iter().any(|(field, _)| *field == *name)
        };
        if twice {
            return Err(name);
        }
        if fields.len() == FEW {
            seen.extend(fields.iter().map(|(field, _)| field.clone()));
        }
        let name = name.into_owned();
        if fields.len() >= FEW {
            seen.insert(name.clone());
        }
        fields.push((name, Json::Null));
        Ok(())
    }

    fn member(&mut self, members: &mut Branches, value: Json) {
        if let Some((_, last)) = members.fields.last_mut() {
            *last = value;
        }
    }

    fn object(&mut self, members: Branches, _: u32) -> Json {
        Json::Object(members.fields)
    }
}

/// Makes a [`Value`] at once, and sums up what [`Value::of_json`] counts for it.
struct Straight {
    limits: Limits,
    /// What is counted for the values so far.
    units: u64,
    /// Whether every text, list and record so far is within the limits.
    fits: bool,
    /// The names of the last object, for each depth. The objects of a list have the same
    /// names in the same order as a rule, and hold them together then.
    names: Vec<Rc<Names>>,
}

/// The members of an object, whose names are those of the object before at first.
#[derive(Default)]
struct Members {
    /// The names of the object before, and how many of them this one has so far.
    last: Rc<Names>,
    same: usize,
    /// The names of this object, once one of them is another.
    own: Option<Names>,
    values: Vec<Value>,
}

impl Straight {
    fn count_text(&mut self, bytes: usize) {
        self.units += (bytes as u64).div_ceil(64);
        self.fits &= bytes as u64 <= self.limits.text;
    }

    fn count_list(&mut self, elements: usize) {
        self.units += elements as u64;
        self.fits &= elements as u64 <= self.limits.list;
    }

    /// The names of the last object that stood so deep.
    fn last(&mut self, depth: u32) -> &mut Rc<Names> {
        let depth = depth as usize;
        if self.names.len() <= depth {
            self.names.resize_with(depth + 1, Rc::default);
        }
        &mut self.names[depth]
    }
}

impl Make for Straight {
    type Made = Value;
    type Members = Members;

    fn plain(&mut self, plain: Plain) -> Value {
        match plain {
            Plain::Null => Value::None,
            Plain::Bool(truth) => Value::bool(truth),
            Plain::Int(int) => Value::Int(int),
            Plain::Num(num) => Value::num(num).unwrap_or_else(|| {
                // The language has every number that is finite.
                self.fits = false;
                Value::None
            }),
        }
    }

    fn text(&mut self, text: Cow<'_, str>) -> Value {
        self.count_text(text.len());
        Value::text(text)
    }

    fn list(&mut self, values: Vec<Value>) -> Value {
        self.count_list(values.len());
        Value::list(values)
    }

    fn name<'n>(
        &mut self,
        members: &mut Members,
        name: Cow<'n, str>,
        depth: u32,
    ) -> Result<(), Cow<'n, str>> {
        if members.values.is_empty() {
            members.last = self.last(depth).clone();
            members.values.reserve(members.last.as_slice().len());
        }
        if members.own.is_none() {
            let last = members.last.as_slice().get(members.same);
            if last.is_some_and(|last| last.as_str() == name) {
                self.count_text(name.len());
                members.same += 1;
                return Ok(());
            }
        }
        let own = members
            .own
            .get_or_insert_with(|| members.last.first(members.same));
        if own.place_of(&name).is_some() {
            return Err(name);
        }
        self.count_text(name.len());
        own.add(Text::new(name));
        Ok(())
    }

    fn member(&mut self, members: &mut Members, value: Value) {
        members.values.push(value);
    }

    fn object(&mut self, members: Members, depth: u32) -> Value {
        self.count_list(members.values.len());
        let names = match members.own {
            _ if members.values.is_empty() => return Value::Record(Record::default()),
            None if members.same == members.last.as_slice().len() => members.last,
            own => {
                let own = own.unwrap_or_else(|| members.last.first(members.same));
                let own = Rc::new(own);
                *self.last(depth) = own.clone();
                own
            }
        };
        Value::Record(Record::of_names(names, members.values))
    }
}

/// Reads a text into a value, with the units that [`Value::of_json`] counts for it. `None`
/// where something in it is larger than the limits let it be: which of them is told of,
/// [`Value::of_json`] says.
pub(crate) fn read_value(text: &str, limits: Limits) -> Result<Option<(Value, u64)>, JsonError> {
    let straight = Straight {
        limits,
        units: 0,
        fits: true,
        names: Vec::new(),
    };
    let (value, straight) = Reader::new(text, straight).whole()?;
    Ok(straight.fits.then_some((value, straight.units)))
}

struct Reader<'a, M> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    depth: u32,
    make: M,
}

impl<'a, M: Make> Reader<'a, M> {
    fn new(text: &'a str, make: M) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
            depth: 0,
            make,
        }
    }

    /// What the whole text is, and what made it.
    fn whole(mut self) -> Result<(M::Made, M), JsonError> {
        self.space();
        let value = self.value()?;
        self.space();
        if self.at < self.bytes.len() {
            return self.fail("something stands after the value");
        }
        Ok((value, self.make))
    }

    fn fail<T>(&self, message: &str) -> Result<T, JsonError> {
        Err(JsonError {
            at: self.at,
            message: message.to_owned(),
        })
    }

    fn peek(&self) -> u8 {
        self.bytes.get(self.at).copied().unwrap_or(0)
    }

    fn space(&mut self) {
        while matches!(self.peek(), b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Result<M::Made, JsonError> {
        match self.peek() {
            b'{' => self.inside(Self::object),
            b'[' => self.inside(Self::list),
            b'"' => {
                let text = self.string()?;
                Ok(self.make.text(text))
            }
            b'-' | b'0'..=b'9' => {
                let number = self.number()?;
                Ok(self.make.plain(number))
            }
            b't' => self.word("true", Plain::Bool(true)),
            b'f' => self.word("false", Plain::Bool(false)),
            b'n' => self.word("null", Plain::Null),
            _ if self.at >= self.bytes.len() => {
                self.fail("the text ends where a value was expected")
            }
            _ => self.fail("this begins no value of JSON"),
        }
    }

    fn inside(
        &mut self,
        read: fn(&mut Self) -> Result<M::Made, JsonError>,
    ) -> Result<M::Made, JsonError> {
        if self.depth >= DEPTH {
            return self.fail("arrays and objects stand more than 64 deep inside one another");
        }
        self.depth += 1;
        self.at += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    fn word(&mut self, word: &str, plain: Plain) -> Result<M::Made, JsonError> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(self.make.plain(plain))
        } else {
            self.fail("this begins no value of JSON")
        }
    }

    fn list(&mut self) -> Result<M::Made, JsonError> {
        let mut values = Vec::new();
        self.space();
        if self.peek() == b']' {
            self.at += 1;
            return Ok(self.make.list(values));
        }
        loop {
            self.space();
            values.push(self.value()?);
            self.space();
            match self.peek() {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Ok(self.make.list(values));
                }
                _ => return self.fail("`,` or `]` was expected"),
            }
        }
    }

    fn object(&mut self) -> Result<M::Made, JsonError> {
        let mut members = M::Members::default();
        self.space();
        if self.peek() == b'}' {
            self.at += 1;
            return Ok(self.make.object(members, self.depth));
        }
        loop {
            self.space();
            if self.peek() != b'"' {
                return self.fail("the name of a member, in double quotes, was expected");
            }
            let start = self.at;
            let name = self.string()?;
            if let Err(name) = self.make.name(&mut members, name, self.depth) {
                self.at = start;
                return self.fail(&format!("the name \"{name}\" stands twice in one object"));
            }
            self.space();
            if self.peek() != b':' {
                return self.fail("`:` was expected after the name");
            }
            self.at += 1;
            self.space();
            let value = self.value()?;
            self.make.member(&mut members, value);
            self.space();
            match self.peek() {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Ok(self.make.object(members, self.depth));
                }
                _ => return self.fail("`,` or `}` was expected"),
            }
        }
    }

    /// A string: a part of the text itself, where it has no escape.
    fn string(&mut self) -> Result<Cow<'a, str>, JsonError> {
        self.at += 1;
        let mut text = Cow::Borrowed("");
        loop {
            let from = self.at;
            let rest = &self.bytes[from..];
            let ends = |byte: &u8| matches!(byte, b'"' | b'\\' | 0..=0x1f);
            self.at += rest.iter().position(ends).unwrap_or(rest.len());
            let part = &self.text[from..self.at];
            if text.is_empty() {
                text = Cow::Borrowed(part);
            } else {
                text.to_mut().push_str(part);
            }
            match self.peek() {
                b'"' => {
                    self.at += 1;
                    return Ok(text);
                }
                b'\\' => self.escape(text.to_mut())?,
                _ if self.at >= self.bytes.len() => return self.fail("a string is not closed"),
                _ => return self.fail("a character below a space stands in a string as an escape"),
            }
        }
    }

    fn escape(&mut self, text: &mut String) -> Result<(), JsonError> {
        self.at += 1;
        let escaped = match self.peek() {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                self.at += 1;
                let first = self.hex()?;
                let character = if (0xD800..0xDC00).contains(&first) {
                    // The first half of a pair: the second follows as an escape of its own.
                    if !self.text[self.at..].starts_with("\\u") {
                        return self.fail("half of a pair of escapes stands alone");
                    }
                    self.at += 2;
                    let second = self.hex()?;
                    if !(0xDC00..0xE000).contains(&second) {
                        return self.fail("half of a pair of escapes stands alone");
                    }
                    char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
                } else {
                    char::from_u32(first)
                };
                match character {
                    Some(character) => text.push(character),
                    None => return self.fail("half of a pair of escapes stands alone"),
                }
                return Ok(());
            }
            _ => return self.fail("this is no escape of JSON"),
        };
        self.at += 1;
        text.push(escaped);
        Ok(())
    }

    /// Four digits of base 16.
    fn hex(&mut self) -> Result<u32, JsonError> {
        let digits = self
            .text
            .get(self.at..self.at + 4)
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()));
        match digits.and_then(|digits| u32::from_str_radix(digits, 16).ok()) {
            Some(value) => {
                self.at += 4;
                Ok(value)
            }
            None => self.fail("`\\u` takes four digits of base 16"),
        }
    }

    fn number(&mut self) -> Result<Plain, JsonError> {
        let start = self.at;
        if self.peek() == b'-' {
            self.at += 1;
        }
        match self.peek() {
            b'0' => self.at += 1,
            b'1'..=b'9' => self.digits(),
            _ => return self.fail("a digit was expected"),
        }
        if self.peek().is_ascii_digit() {
            return self.fail("a number does not begin with 0");
        }
        let mut whole = true;
        if self.peek() == b'.' {
            self.at += 1;
            if !self.peek().is_ascii_digit() {
                return self.fail("a digit was expected after the point");
            }
            self.digits();
            whole = false;
        }
        if matches!(self.peek(), b'e' | b'E') {
            self.at += 1;
            if matches!(self.peek(), b'+' | b'-') {
                self.at += 1;
            }
            if !self.peek().is_ascii_digit() {
                return self.fail("a digit was expected in the exponent");
            }
            self.digits();
            whole = false;
        }
        let written = &self.text[start..self.at];
        if whole && let Ok(int) = written.parse::<i64>() {
            return Ok(Plain::Int(int));
        }
        match written.parse::<f64>() {
            Ok(num) if num.is_finite() => Ok(Plain::Num(num)),
            _ => {
                self.at = start;
                self.fail("this number is past what a number of 64 bits holds")
            }
        }
    }

    fn digits(&mut self) {
        while self.peek().is_ascii_digit() {
            self.at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(value: &Json) -> String {
        let mut out = String::new();
        value.write(&mut out);
        out
    }

    #[test]
    fn a_text_is_written_with_its_escapes() {
        let mut out = String::new();
        write_text(&mut out, "a \"b\"\\\n\t\u{1}名\u{2028}");
        assert_eq!(out, "\"a \\\"b\\\"\\\\\\n\\t\\u0001名\\u2028\"");
    }

    #[test]
    fn no_control_character_is_written_as_it_is() {
        // Those below a space, `del`, and those above it, among which a terminal may
        // take U+009B for the start of a sequence and U+009D for that of a command.
        let controls: String = ('\0'..='\u{a0}').filter(|c| c.is_control()).collect();
        assert_eq!(controls.chars().count(), 65);
        let text = format!("a{controls}é\u{a0}");
        let mut out = String::new();
        write_text(&mut out, &text);
        assert!(!out.chars().any(char::is_control), "{out:?}");
        assert!(out.contains("\\u001b") && out.contains("\\u007f") && out.contains("\\u009b"));
        assert!(out.ends_with("\\u009fé\u{a0}\""));
        assert_eq!(text_bytes(&text), out.len() as u64);
        assert_eq!(Json::read(&out), Ok(Json::Text(text)));
    }

    #[test]
    fn a_value_is_read_and_written_back() {
        let text = r#"{"pack": "guard", "version": 1, "within": 0.05, "big": 1e3, "facts": [{"name": "branch", "ok": true, "none": null}], "text": "a\n\"b\" \u00e9 \ud83d\ude00"}"#;
        let value = Json::read(text).unwrap();
        assert_eq!(value.get("version"), Some(&Json::Int(1)));
        assert_eq!(value.get("within"), Some(&Json::Num(0.05)));
        assert_eq!(value.get("big"), Some(&Json::Num(1000.0)));
        assert_eq!(
            value.get("text"),
            Some(&Json::Text("a\n\"b\" é 😀".to_owned()))
        );
        assert_eq!(
            written(&value),
            r#"{"pack": "guard", "version": 1, "within": 0.05, "big": 1000.0, "facts": [{"name": "branch", "ok": true, "none": null}], "text": "a\n\"b\" é 😀"}"#
        );
        assert_eq!(Json::read(&written(&value)).unwrap(), value);
        assert_eq!(Json::read(" [ ] ").unwrap(), Json::List(Vec::new()));
        assert_eq!(Json::read("-0").unwrap(), Json::Int(0));
        assert_eq!(
            Json::read("9223372036854775808").unwrap(),
            Json::Num(9_223_372_036_854_775_808.0)
        );
    }

    #[test]
    fn a_name_that_stands_twice_among_many_is_told() {
        // An object of many members keeps its names in a table: a name is told
        // wherever its first one stands, among the few that are gone through and
        // after them, and an object without such a name is read whole.
        let object = |names: &[String]| {
            let members: Vec<String> = names.iter().map(|name| format!("\"{name}\": 0")).collect();
            format!("{{{}}}", members.join(", "))
        };
        let names: Vec<String> = (0..3000).map(|at| format!("n{at}")).collect();
        let Json::Object(fields) = Json::read(&object(&names)).unwrap() else {
            panic!("an object");
        };
        assert_eq!(fields.len(), 3000);
        assert_eq!(fields[2999].0, "n2999");
        for (first, again) in [
            (0, 1),
            (0, 16),
            (0, 17),
            (3, 2999),
            (15, 16),
            (16, 17),
            (17, 18),
            (40, 2000),
            (2998, 2999),
        ] {
            let mut twice = names.clone();
            twice[again] = names[first].clone();
            let error = Json::read(&object(&twice)).unwrap_err();
            assert_eq!(
                error.message,
                format!("the name \"n{first}\" stands twice in one object"),
                "{first} {again}"
            );
            // The place is that of the second.
            let before = object(&twice[..again]);
            assert_eq!(error.at, before.len() + 1, "{first} {again}");
        }
    }

    #[test]
    fn what_is_no_json_is_told_with_its_place() {
        for (text, at, message) in [
            ("", 0, "the text ends where a value was expected"),
            (
                "{\"a\": 1,}",
                8,
                "the name of a member, in double quotes, was expected",
            ),
            ("[1 2]", 3, "`,` or `]` was expected"),
            (
                "{\"a\": 1, \"a\": 2}",
                9,
                "the name \"a\" stands twice in one object",
            ),
            ("01", 1, "a number does not begin with 0"),
            ("1.", 2, "a digit was expected after the point"),
            (
                "\"a\tb\"",
                2,
                "a character below a space stands in a string as an escape",
            ),
            ("\"\\ud83d\"", 7, "half of a pair of escapes stands alone"),
            ("\"\\x\"", 2, "this is no escape of JSON"),
            ("nul", 0, "this begins no value of JSON"),
            ("1 2", 2, "something stands after the value"),
            (
                "1e999",
                0,
                "this number is past what a number of 64 bits holds",
            ),
            ("'a'", 0, "this begins no value of JSON"),
        ] {
            assert_eq!(
                Json::read(text),
                Err(JsonError {
                    at,
                    message: message.to_owned()
                }),
                "{text}"
            );
        }
        let deep = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert!(Json::read(&deep).is_err());
        assert!(Json::read(&deep[1..129]).is_ok());
    }
}

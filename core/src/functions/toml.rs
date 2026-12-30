//! The functions of TOML: `toml.parse` and `toml.text`.
//!
//! The reader takes TOML 1.1.0 and nothing beside it but a byte order mark before the
//! first character, 64 deep at most, and says on which line and in which column a text
//! stops being TOML. The writer keeps to what TOML 1.0.0 has as well, so an older
//! reader takes what it writes.
//!
//! **What may be added to a table** is the part of TOML that is easily read wrong. A
//! table is made by its own header, by a header of a table below it, or by the dots of
//! a key, and [`Made`] keeps which. A header declares a table that no other header and
//! no key has made; the dots of a key add to a table that dots made, and to none that a
//! header declared. A table and an array that are written as values are whole: nothing
//! is added to them.
//!
//! The tables lie in a list while a text is read, and hold one another by number. So a
//! key under a header is put where it belongs without a walk from the top, however deep
//! the table of that header lies.

use super::data::write_plain;
use super::given::{Given, push};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::ops;
use crate::time::{self, Zone};
use crate::value::{List, Record, Text, Value};

/// How deep lists and records may stand inside one another, the record of the whole
/// text counted.
const DEPTH: u32 = 64;

/// What made a table, which says what may still be added to it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Made {
    /// A header of a table below it. A header of its own may still declare it.
    Above,
    /// Its own header.
    Declared,
    /// The dots of a key.
    Dotted,
}

/// A table that is being read. A field whose value is a table that is not whole yet
/// holds `none` in its place, which is no value of TOML.
struct Table {
    fields: Record,
    /// Those fields: the place of each and what it holds, in the order of their places.
    below: Vec<(usize, Below)>,
    made: Made,
    depth: u32,
}

/// An array of tables, by the numbers of its tables: it has one or more, and what stands
/// below a header of it goes into the last.
struct Array {
    before: Vec<usize>,
    last: usize,
}

#[derive(Clone, Copy)]
enum Below {
    /// A table, by its number.
    Table(usize),
    /// An array of tables, by its number.
    Array(usize),
}

/// What a name of a table holds already.
enum Held {
    Nothing,
    Whole,
    Below(Below),
}

/// Why a text was not read.
enum Stop {
    /// The text is no TOML: why, and at which offset in bytes.
    No(usize, String),
    /// What stands there is TOML, and the language has no value for it.
    Past(usize, String),
    /// A limit of the place.
    Limit(Box<Failure>),
}

impl From<Box<Failure>> for Stop {
    fn from(failure: Box<Failure>) -> Self {
        Self::Limit(failure)
    }
}

type Read<T> = Result<T, Stop>;

/// The table of the whole text.
const TOP: usize = 0;

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    tables: Vec<Table>,
    arrays: Vec<Array>,
}

pub(super) fn parse(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?.as_str();
    work.through_text(text.len())?;
    let mut reader = Reader {
        text,
        bytes: text.as_bytes(),
        at: if text.starts_with('\u{feff}') { 3 } else { 0 },
        tables: Vec::new(),
        arrays: Vec::new(),
    };
    reader.new_table(Made::Declared, 1);
    match reader.document(work) {
        Ok(()) => Ok(reader.whole(TOP)),
        Err(stop) => {
            let (at, what, message) = match stop {
                Stop::Limit(failure) => return Err(failure),
                Stop::No(at, message) => (at, "the text is no TOML: ", message),
                Stop::Past(at, message) => (at, "", message),
            };
            let before = &text[..at];
            let line = before.matches('\n').count() + 1;
            let start = before.rfind('\n').map_or(0, |end| end + 1);
            let column = before[start..]
                .trim_start_matches('\u{feff}')
                .chars()
                .count()
                + 1;
            Err(given.fail(
                FailureCode::BadInput,
                &format!("{what}{message} (line {line}, column {column})"),
            ))
        }
    }
}

impl Reader<'_> {
    #[cold]
    fn fail<T>(&self, at: usize, message: impl Into<String>) -> Read<T> {
        Err(Stop::No(at, message.into()))
    }

    /// The byte that stands here, and 0 at the end of the text. A text may hold U+0000,
    /// which nothing here takes either.
    fn peek(&self) -> u8 {
        self.bytes.get(self.at).copied().unwrap_or(0)
    }

    fn at_end(&self) -> bool {
        self.at == self.bytes.len()
    }

    fn space(&mut self) {
        while matches!(self.peek(), b' ' | b'\t') {
            self.at += 1;
        }
    }

    /// Goes past the end of a line, where one stands here.
    fn line_ends(&mut self) -> bool {
        let bytes = match self.peek() {
            b'\n' => 1,
            b'\r' if self.bytes.get(self.at + 1) == Some(&b'\n') => 2,
            _ => return false,
        };
        self.at += bytes;
        true
    }

    /// Goes past a comment, where one stands here, up to the end of its line.
    fn comment(&mut self) -> Read<()> {
        if self.peek() != b'#' {
            return Ok(());
        }
        while !self.at_end() && !is_control(self.peek()) {
            self.at += 1;
        }
        match self.peek() {
            _ if self.at_end() => Ok(()),
            b'\n' => Ok(()),
            b'\r' if self.bytes.get(self.at + 1) == Some(&b'\n') => Ok(()),
            _ => self.fail(self.at, "a control character stands in a comment"),
        }
    }

    /// Goes past what may stand between the elements of an array and between the pairs
    /// of an inline table: spaces, comments and ends of lines.
    fn gap(&mut self) -> Read<()> {
        loop {
            self.space();
            self.comment()?;
            if !self.line_ends() {
                return Ok(());
            }
        }
    }

    fn document(&mut self, work: &mut Work) -> Read<()> {
        let mut table = TOP;
        loop {
            self.space();
            match self.peek() {
                b'[' => table = self.header(work)?,
                b'#' | b'\n' | b'\r' => {}
                _ if self.at_end() => {}
                _ => self.pair(table, work)?,
            }
            self.space();
            self.comment()?;
            if self.at_end() {
                return Ok(());
            }
            if !self.line_ends() {
                return self.fail(self.at, "the end of the line was expected");
            }
        }
    }

    /// A header, as `[a.b]` and `[[a.b]]`, and the number of the table that the lines
    /// below it fill.
    fn header(&mut self, work: &mut Work) -> Read<usize> {
        let start = self.at;
        let array = self.bytes.get(self.at + 1) == Some(&b'[');
        self.at += if array { 2 } else { 1 };
        let mut table = TOP;
        let (last_at, last) = loop {
            self.space();
            let at = self.at;
            let name = self.name(work)?;
            self.space();
            if self.peek() != b'.' {
                break (at, name);
            }
            self.at += 1;
            table = self.through(table, name, at, Made::Above, work)?;
        };
        let close = if array { "]]" } else { "]" };
        if !self.text[self.at..].starts_with(close) {
            return self.fail(self.at, format!("`.` or `{close}` was expected"));
        }
        self.at += close.len();
        let depth = self.tables[table].depth;
        let held = self.held(table, &last);
        let twice =
            |last: &Text| format!("the table `{}` is declared twice", in_short(last.as_str()));
        if !array {
            return match held {
                Held::Nothing => {
                    self.deeper(depth, 1, last_at)?;
                    let new = self.new_table(Made::Declared, depth + 1);
                    self.put_below(table, last, Below::Table(new), work)?;
                    Ok(new)
                }
                Held::Below(Below::Table(at)) if self.tables[at].made == Made::Above => {
                    self.tables[at].made = Made::Declared;
                    Ok(at)
                }
                Held::Below(Below::Table(_)) => self.fail(start, twice(&last)),
                Held::Below(Below::Array(_)) => self.fail(
                    start,
                    format!(
                        "`{}` is an array of tables: `[[…]]` adds one to it",
                        in_short(last.as_str())
                    ),
                ),
                Held::Whole => self.fail(
                    start,
                    format!("`{}` has a value already", in_short(last.as_str())),
                ),
            };
        }
        let array = match held {
            Held::Nothing => {
                self.deeper(depth, 2, last_at)?;
                let array = self.arrays.len();
                self.put_below(table, last, Below::Array(array), work)?;
                work.count(1)?;
                let last = self.new_table(Made::Declared, depth + 2);
                let before = Vec::new();
                self.arrays.push(Array { before, last });
                return Ok(last);
            }
            Held::Below(Below::Array(array)) => array,
            Held::Below(Below::Table(_)) => {
                return self.fail(
                    start,
                    format!(
                        "`{}` is a table, and no array of them",
                        in_short(last.as_str())
                    ),
                );
            }
            Held::Whole => {
                return self.fail(
                    start,
                    format!("`{}` has a value already", in_short(last.as_str())),
                );
            }
        };
        work.list_fits(self.arrays[array].before.len() + 2)?;
        work.count(1)?;
        let new = self.new_table(Made::Declared, depth + 2);
        let array = &mut self.arrays[array];
        array.before.push(std::mem::replace(&mut array.last, new));
        Ok(new)
    }

    /// A key, `=` and a value, put into a table.
    fn pair(&mut self, mut table: usize, work: &mut Work) -> Read<()> {
        let (at, name) = loop {
            let at = self.at;
            let name = self.name(work)?;
            self.space();
            if self.peek() != b'.' {
                break (at, name);
            }
            self.at += 1;
            self.space();
            table = self.through(table, name, at, Made::Dotted, work)?;
        };
        if self.peek() != b'=' {
            return self.fail(self.at, "`=` was expected behind the name");
        }
        if !matches!(self.held(table, &name), Held::Nothing) {
            return self.fail(
                at,
                format!(
                    "the name `{}` stands twice in one table",
                    in_short(name.as_str())
                ),
            );
        }
        self.at += 1;
        self.space();
        let depth = self.tables[table].depth;
        let value = self.value(depth, work)?;
        self.put(table, name, value, work)?;
        Ok(())
    }

    /// A part of a key: a plain name, or a text in quotes on one line.
    fn name(&mut self, work: &mut Work) -> Read<Text> {
        let name = if matches!(self.peek(), b'"' | b'\'') {
            Text::new(self.string(false)?)
        } else {
            let start = self.at;
            while is_plain(self.peek()) {
                self.at += 1;
            }
            if self.at == start {
                return self.fail(start, "a name was expected");
            }
            Text::new(&self.text[start..self.at])
        };
        work.through_text(name.len())?;
        Ok(name)
    }

    /// The table of a name that a header or the dots of a key go through, made where
    /// it is not there.
    fn through(
        &mut self,
        table: usize,
        name: Text,
        at: usize,
        by: Made,
        work: &mut Work,
    ) -> Read<usize> {
        match self.held(table, &name) {
            Held::Nothing => {
                let depth = self.tables[table].depth;
                self.deeper(depth, 1, at)?;
                let new = self.new_table(by, depth + 1);
                self.put_below(table, name, Below::Table(new), work)?;
                Ok(new)
            }
            Held::Below(Below::Table(below)) => {
                match (self.tables[below].made, by) {
                    (Made::Declared, Made::Dotted) => {
                        return self.fail(
                            at,
                            format!(
                                "`{}` has a header of its own, and dots add nothing to it",
                                in_short(name.as_str())
                            ),
                        );
                    }
                    // Dots have made it theirs: no header declares it from here on.
                    (Made::Above, Made::Dotted) => self.tables[below].made = Made::Dotted,
                    _ => {}
                }
                Ok(below)
            }
            Held::Below(Below::Array(array)) if by == Made::Above => Ok(self.arrays[array].last),
            Held::Below(Below::Array(_)) => self.fail(
                at,
                format!(
                    "`{}` is an array of tables, and dots add nothing to it",
                    in_short(name.as_str())
                ),
            ),
            Held::Whole => self.fail(
                at,
                format!(
                    "`{}` has a value already, and nothing is added to it",
                    in_short(name.as_str())
                ),
            ),
        }
    }

    fn held(&self, table: usize, name: &Text) -> Held {
        let table = &self.tables[table];
        let Some(place) = table.fields.place(name) else {
            return Held::Nothing;
        };
        if !matches!(table.fields.value(place), Value::None) {
            return Held::Whole;
        }
        match table.below.binary_search_by_key(&place, |(at, _)| *at) {
            Ok(at) => Held::Below(table.below[at].1),
            Err(_) => Held::Whole,
        }
    }

    fn new_table(&mut self, made: Made, depth: u32) -> usize {
        self.tables.push(Table {
            fields: Record::default(),
            below: Vec::new(),
            made,
            depth,
        });
        self.tables.len() - 1
    }

    /// Adds a field that a table does not have.
    fn put(&mut self, table: usize, name: Text, value: Value, work: &mut Work) -> Fallible<()> {
        let fields = &mut self.tables[table].fields;
        work.list_fits(fields.len() + 1)?;
        work.count(1)?;
        fields.add(name, value);
        Ok(())
    }

    fn put_below(
        &mut self,
        table: usize,
        name: Text,
        below: Below,
        work: &mut Work,
    ) -> Fallible<()> {
        self.put(table, name, Value::None, work)?;
        let table = &mut self.tables[table];
        table.below.push((table.fields.len() - 1, below));
        Ok(())
    }

    /// Fails where what is so many levels below a depth would stand too deep.
    fn deeper(&self, depth: u32, levels: u32, at: usize) -> Read<()> {
        if depth + levels > DEPTH {
            return self.fail(
                at,
                "tables and arrays stand more than 64 deep inside one another",
            );
        }
        Ok(())
    }

    /// A table as a value, with all that is below it. It is taken out of the list.
    fn whole(&mut self, table: usize) -> Value {
        let table = &mut self.tables[table];
        let mut fields = std::mem::take(&mut table.fields);
        for (place, below) in std::mem::take(&mut table.below) {
            *fields.value_mut(place) = match below {
                Below::Table(table) => self.whole(table),
                Below::Array(array) => {
                    let array = &mut self.arrays[array];
                    let before = std::mem::take(&mut array.before);
                    let tables = before.into_iter().chain([array.last]);
                    Value::list(tables.map(|table| self.whole(table)).collect())
                }
            };
        }
        Value::Record(fields)
    }

    /// A value, inside what stands so deep.
    fn value(&mut self, depth: u32, work: &mut Work) -> Read<Value> {
        match self.peek() {
            quote @ (b'"' | b'\'') => {
                let many = self.bytes[self.at..].starts_with(&[quote; 3]);
                let text = self.string(many)?;
                work.make_text(text.len())?;
                Ok(Value::text(text))
            }
            b'[' => {
                self.deeper(depth, 1, self.at)?;
                self.array(depth + 1, work)
            }
            b'{' => {
                self.deeper(depth, 1, self.at)?;
                self.inline(depth + 1, work)
            }
            _ => self.bare(work),
        }
    }

    fn array(&mut self, depth: u32, work: &mut Work) -> Read<Value> {
        let mut elements = Vec::new();
        self.at += 1;
        self.gap()?;
        while self.peek() != b']' {
            let element = self.value(depth, work)?;
            push(&mut elements, element, work)?;
            self.gap()?;
            match self.peek() {
                b',' => {
                    self.at += 1;
                    self.gap()?;
                }
                b']' => {}
                _ => return self.fail(self.at, "`,` or `]` was expected"),
            }
        }
        self.at += 1;
        Ok(Value::list(elements))
    }

    fn inline(&mut self, depth: u32, work: &mut Work) -> Read<Value> {
        let table = self.new_table(Made::Declared, depth);
        self.at += 1;
        self.gap()?;
        while self.peek() != b'}' {
            self.pair(table, work)?;
            self.gap()?;
            match self.peek() {
                b',' => {
                    self.at += 1;
                    self.gap()?;
                }
                b'}' => {}
                _ => return self.fail(self.at, "`,` or `}` was expected"),
            }
        }
        self.at += 1;
        let value = self.whole(table);
        // What the dots of its keys made lies behind it, and is part of the value now.
        self.tables.truncate(table);
        Ok(value)
    }

    /// A text in quotes, on one line, or on `many` in three quotes at each end.
    fn string(&mut self, many: bool) -> Read<String> {
        let (start, quote) = (self.at, self.peek());
        self.at += if many { 3 } else { 1 };
        if many {
            // The end of a line directly behind the quotes is no part of the text.
            self.line_ends();
        }
        let mut text = String::new();
        loop {
            let from = self.at;
            while !self.at_end() && {
                let byte = self.peek();
                byte != quote && !is_control(byte) && (byte != b'\\' || quote == b'\'')
            } {
                self.at += 1;
            }
            text.push_str(&self.text[from..self.at]);
            if self.at_end() {
                return self.fail(start, "the quote that opens a text here is not closed");
            }
            match self.peek() {
                byte if byte == quote && !many => {
                    self.at += 1;
                    return Ok(text);
                }
                byte if byte == quote => {
                    // Up to two quotes stand in the text, and directly before the three
                    // that close it as well.
                    let rest = &self.bytes[self.at..];
                    let run = rest
                        .iter()
                        .take(5)
                        .take_while(|byte| **byte == quote)
                        .count();
                    self.at += run;
                    let inside = if run < 3 { run } else { run - 3 };
                    text.extend(std::iter::repeat_n(quote as char, inside));
                    if run >= 3 {
                        return Ok(text);
                    }
                }
                b'\\' => self.escape(many, &mut text)?,
                // A file with `\r\n` and one with `\n` give the same text.
                b'\n' | b'\r' if many && self.line_ends() => text.push('\n'),
                b'\n' | b'\r' if !many => {
                    return self.fail(start, "the quote that opens a text here is not closed on its line: three quotes at each end hold a text of more lines");
                }
                _ => {
                    return self.fail(
                        self.at,
                        "a control character stands in a text: `\\u0000` with its number writes one",
                    );
                }
            }
        }
    }

    /// What stands behind a `\` in a text in double quotes.
    fn escape(&mut self, many: bool, text: &mut String) -> Read<()> {
        let start = self.at;
        self.at += 1;
        let escaped = self.peek();
        self.at += 1;
        text.push(match escaped {
            b'"' => '"',
            b'\\' => '\\',
            b'b' => '\u{8}',
            b'e' => '\u{1b}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'x' => self.numbered(start, 2)?,
            b'u' => self.numbered(start, 4)?,
            b'U' => self.numbered(start, 8)?,
            b' ' | b'\t' | b'\n' | b'\r' if many => {
                // At the end of a line it takes away the line's end and the white space
                // up to the next character.
                self.at -= 1;
                self.space();
                if !self.line_ends() {
                    return self.fail(start, "a `\\` before spaces ends its line");
                }
                loop {
                    self.space();
                    if !self.line_ends() {
                        return Ok(());
                    }
                }
            }
            _ => {
                self.at = start;
                return self.fail(
                    start,
                    "no escape of TOML: those are `\\\"`, `\\\\`, `\\b`, `\\e`, `\\f`, `\\n`, `\\r`, `\\t`, `\\x00`, `\\u0000` and `\\U00000000`",
                );
            }
        });
        Ok(())
    }

    /// The character of a number that so many hexadecimal digits write.
    fn numbered(&mut self, start: usize, digits: usize) -> Read<char> {
        let written = self.bytes.get(self.at..self.at + digits);
        let number = written.and_then(|written| {
            written.iter().try_fold(0u32, |number, digit| {
                Some(number << 4 | (*digit as char).to_digit(16)?)
            })
        });
        match number {
            None => self.fail(start, format!("{digits} hexadecimal digits were expected")),
            Some(number) => {
                self.at += digits;
                match char::from_u32(number) {
                    Some(character) => Ok(character),
                    None => self.fail(start, "no character has this number"),
                }
            }
        }
    }

    /// A value that stands in no quotes and no brackets.
    fn bare(&mut self, work: &mut Work) -> Read<Value> {
        let start = self.at;
        self.word();
        // A space may stand between a date and a time.
        if is_date(&self.bytes[start..self.at])
            && self.peek() == b' '
            && self.bytes.get(self.at + 1).is_some_and(u8::is_ascii_digit)
        {
            self.at += 1;
            self.word();
        }
        let word = &self.text[start..self.at];
        let bytes = word.as_bytes();
        let number = match word {
            "" => return self.fail(start, "a value was expected"),
            "true" => return Ok(Value::bool(true)),
            "false" => return Ok(Value::bool(false)),
            _ => word.strip_prefix(['+', '-']).unwrap_or(word),
        };
        let digits = |bytes: &[u8]| bytes.iter().all(u8::is_ascii_digit);
        let read = if matches!(number, "inf" | "nan") {
            Err(Not::Held(format!("`{word}` is no `num` of cotl")))
        } else if (bytes.get(4) == Some(&b'-') && digits(&bytes[..4]))
            || (bytes.get(2) == Some(&b':') && digits(&bytes[..2]))
        {
            moment(word)
        } else {
            read_number(word)
        };
        match read {
            Ok(value) => {
                if let Value::Text(text) = &value {
                    work.make_text(text.len())?;
                }
                Ok(value)
            }
            Err(Not::Held(message)) => Err(Stop::Past(start, message)),
            Err(Not::Toml) => self.fail(
                start,
                format!(
                    "`{}` is no value of TOML: a text stands in quotes",
                    in_short(word)
                ),
            ),
        }
    }

    /// Goes past the characters of which words, numbers, dates and times are made.
    fn word(&mut self) {
        while is_plain(self.peek()) || matches!(self.peek(), b'+' | b'.' | b':') {
            self.at += 1;
        }
    }
}

/// A character of a name without quotes.
const fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
}

/// A character that stands in a text and in a comment only as an escape: every control
/// character but the tab, so the end of a line too.
const fn is_control(byte: u8) -> bool {
    byte.is_ascii_control() && byte != b'\t'
}

/// Whether so much is a date, as `2026-12-25`, whatever its numbers are.
fn is_date(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// Why a word gives no value.
enum Not {
    /// It is no TOML.
    Toml,
    /// It is a value of TOML that the language does not hold, with a message.
    Held(String),
}

/// A date, a time or both. With its distance from UTC it is a moment. Without, it is no
/// moment, since nothing says where in the world it is meant: it is a text, with `T`
/// between the date and the time, and with its seconds.
fn moment(word: &str) -> Result<Value, Not> {
    let is_moment = |text: &str| time::read(text).is_some();
    let (date, rest) = match word.get(..10) {
        Some(date) if is_date(date.as_bytes()) => (Some(date), &word[10..]),
        _ => (None, word),
    };
    let time = match date {
        Some(date) if rest.is_empty() => {
            return if is_moment(&format!("{date}T00:00:00Z")) {
                Ok(Value::text(date))
            } else {
                Err(Not::Toml)
            };
        }
        Some(_) => rest.strip_prefix(['T', 't', ' ']).ok_or(Not::Toml)?,
        None => rest,
    };
    let from = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let (time, zone) = time.split_at(from);
    // The seconds may be left out.
    let seconds = if time.len() == 5 { ":00" } else { "" };
    let time = format!("{time}{seconds}");
    let day = date.unwrap_or("2000-01-01");
    let local = format!("{day}T{time}");
    if !is_moment(&format!("{local}Z")) {
        return Err(Not::Toml);
    }
    match (date, zone) {
        (Some(_), "") => Ok(Value::text(local)),
        (None, "") => Ok(Value::text(time)),
        (None, _) => Err(Not::Toml),
        (Some(_), zone) => match time::read(&format!("{local}{zone}")) {
            Some(moment) => Ok(Value::Time(moment)),
            None if is_moment(&format!("2000-01-01T00:00:00{zone}")) => Err(Not::Held(format!(
                "`{}` is outside the years 0000 to 9999 in UTC",
                in_short(word)
            ))),
            None => Err(Not::Toml),
        },
    }
}

fn read_number(word: &str) -> Result<Value, Not> {
    let past = |kind| Not::Held(format!("`{}` is past the range of {kind}", in_short(word)));
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = word.strip_prefix(prefix) {
            let digits = grouped(digits, radix).ok_or(Not::Toml)?;
            return match i64::from_str_radix(&digits, radix) {
                Ok(int) => Ok(Value::Int(int)),
                Err(_) => Err(past("an int")),
            };
        }
    }
    let sign = if word.starts_with('-') { "-" } else { "" };
    let number = word.strip_prefix(['+', '-']).unwrap_or(word);
    let (number, exponent) = match number.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (number, None),
    };
    let (whole, part) = match number.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (number, None),
    };
    if whole.len() > 1 && whole.starts_with('0') {
        return Err(Not::Toml);
    }
    let mut digits = format!("{sign}{}", grouped(whole, 10).ok_or(Not::Toml)?);
    if part.is_none() && exponent.is_none() {
        return digits.parse().map(Value::Int).map_err(|_| past("an int"));
    }
    if let Some(part) = part {
        digits.push('.');
        digits.push_str(&grouped(part, 10).ok_or(Not::Toml)?);
    }
    if let Some(exponent) = exponent {
        digits.push('e');
        if exponent.starts_with('-') {
            digits.push('-');
        }
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        digits.push_str(&grouped(exponent, 10).ok_or(Not::Toml)?);
    }
    let number = digits.parse().map_err(|_| Not::Toml)?;
    Value::num(number).ok_or_else(|| past("a num"))
}

/// Digits without the `_` between them. One or more digits stand on each side of a `_`.
fn grouped(digits: &str, radix: u32) -> Option<String> {
    let sound = digits
        .split('_')
        .all(|group| !group.is_empty() && group.chars().all(|digit| digit.is_digit(radix)));
    sound.then(|| digits.replace('_', ""))
}

/// From how many characters on a line that holds an array is written with one element
/// to a line.
const WIDTH: usize = 100;

struct Writer<'a> {
    given: &'a Given<'a>,
    zone: &'a dyn Zone,
    out: String,
    /// The names that lead to the table that is being written, as a header has them.
    path: String,
}

pub(super) fn text(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let record = given.record(0)?;
    let mut writer = Writer {
        given,
        zone,
        out: String::new(),
        path: String::new(),
    };
    writer.table(record, None, 1, work)?;
    work.make_text(writer.out.len())?;
    Ok(Value::text(writer.out))
}

impl Writer<'_> {
    /// Writes a table: its header, where it is not that of the whole text, the fields
    /// that stand on a line, and below them the tables that it holds. So a table stands
    /// behind the plain fields that it was written before.
    fn table(
        &mut self,
        record: &Record,
        header: Option<(&str, &str)>,
        depth: u32,
        work: &mut Work,
    ) -> Fallible<()> {
        let mut below = Vec::new();
        for (name, field) in record {
            work.count(1)?;
            if let Some(tables) = tables_of(field, work)? {
                below.push((name, tables));
            }
        }
        // The header of a table that holds nothing but tables says nothing that theirs
        // do not say, but for one of an array, which each of its headers adds.
        let says = match header {
            None => None,
            Some(("[", _)) if !below.is_empty() && below.len() == record.len() => None,
            Some(header) => Some(header),
        };
        if let Some((open, close)) = says {
            if !self.out.is_empty() {
                self.out.push('\n');
            }
            for part in [open, &self.path, close, "\n"] {
                self.out.push_str(part);
            }
            work.text_fits(self.out.len())?;
        }
        let mut next = below.iter().peekable();
        for (name, field) in record {
            if next.next_if(|(first, _)| *first == name).is_some() {
                continue;
            }
            self.line(name, field, depth, work)?;
        }
        for (name, tables) in below {
            let before = self.path.len();
            if before > 0 {
                self.path.push('.');
            }
            write_name(&mut self.path, name.as_str());
            work.text_fits(self.path.len())?;
            match tables {
                Tables::One(record) => {
                    self.deeper(depth + 1)?;
                    self.table(record, Some(("[", "]")), depth + 1, work)?;
                }
                Tables::Array(records) => {
                    self.deeper(depth + 2)?;
                    for record in records {
                        self.table(record, Some(("[[", "]]")), depth + 2, work)?;
                    }
                }
            }
            self.path.truncate(before);
        }
        Ok(())
    }

    /// Writes a field that stands on its line: a name, `=` and a value. A list that
    /// makes the line too long has one element to a line.
    fn line(&mut self, name: &Text, field: &Value, depth: u32, work: &mut Work) -> Fallible<()> {
        let from = self.out.len();
        write_name(&mut self.out, name.as_str());
        self.out.push_str(" = ");
        let value = self.out.len();
        self.value(field, name, depth, work)?;
        if let Value::List(list) = field
            && !list.is_empty()
            && self.out[from..].chars().count() > WIDTH
        {
            self.out.truncate(value);
            self.out.push_str("[\n");
            for element in list {
                self.out.push_str("    ");
                self.value(element, name, depth + 1, work)?;
                self.out.push_str(",\n");
            }
            self.out.push(']');
        }
        self.out.push('\n');
        work.text_fits(self.out.len())
    }

    /// Writes a value on one line. `name` is that of the field that holds it, and
    /// `depth` that of what holds it.
    fn value(&mut self, value: &Value, name: &Text, depth: u32, work: &mut Work) -> Fallible<()> {
        work.count(1)?;
        match value {
            Value::None => return Err(self.holds_none(name)),
            Value::Text(text) => write_text(&mut self.out, text.as_str()),
            Value::Bytes(_) => {
                let message = "TOML has no bytes: `base64.encode` or `hex.encode` gives a text of them, which `base64.decode` or `hex.decode` reads";
                return Err(crate::failure::wrong_kind(&[value], message.to_owned()));
            }
            Value::Num(num) => ops::write_num(num.get(), &mut self.out),
            Value::Time(moment) => time::write(*moment, self.zone, &mut self.out),
            Value::List(list) => {
                self.deeper(depth + 1)?;
                self.list(list, name, depth + 1, work)?;
            }
            Value::Record(record) => {
                self.deeper(depth + 1)?;
                self.out.push('{');
                for (at, (name, field)) in record.iter().enumerate() {
                    self.out.push_str(if at == 0 { " " } else { ", " });
                    write_name(&mut self.out, name.as_str());
                    self.out.push_str(" = ");
                    self.value(field, name, depth + 1, work)?;
                }
                self.out
                    .push_str(if record.is_empty() { "}" } else { " }" });
            }
            // A bool, an int, and a duration, which is its seconds as in JSON.
            plain => write_plain(plain, self.zone, &mut self.out),
        }
        work.text_fits(self.out.len())
    }

    fn list(&mut self, list: &List, name: &Text, depth: u32, work: &mut Work) -> Fallible<()> {
        self.out.push('[');
        for (at, element) in list.iter().enumerate() {
            if at > 0 {
                self.out.push_str(", ");
            }
            self.value(element, name, depth, work)?;
        }
        self.out.push(']');
        Ok(())
    }

    #[cold]
    fn holds_none(&self, name: &Text) -> Box<Failure> {
        self.given.fail(
            FailureCode::NotThere,
            &format!(
                "`{}` holds `none`, for which TOML has no value: a field without a value is left out",
                in_short(name.as_str())
            ),
        )
    }

    /// Fails where something would stand deeper than [`parse`] reads it.
    fn deeper(&self, depth: u32) -> Fallible<()> {
        if depth > DEPTH {
            return Err(self.given.fail(
                FailureCode::Limit,
                "records and lists stand more than 64 deep inside one another",
            ));
        }
        Ok(())
    }
}

/// The tables that are written with headers of their own.
enum Tables<'v> {
    One(&'v Record),
    /// One or more.
    Array(Vec<&'v Record>),
}

/// The tables of a field that is written with headers of its own: a record, and a list
/// of records alone that has one or more. Any other field stands on its line.
fn tables_of<'v>(field: &'v Value, work: &mut Work) -> Fallible<Option<Tables<'v>>> {
    let list = match field {
        Value::Record(record) => return Ok(Some(Tables::One(record))),
        Value::List(list) if !list.is_empty() => list,
        _ => return Ok(None),
    };
    let mut records = Vec::new();
    for element in list {
        // A list may be held many times over, so going through it counts.
        work.count(1)?;
        let Value::Record(record) = element else {
            return Ok(None);
        };
        records.push(record);
    }
    Ok(Some(Tables::Array(records)))
}

/// Writes a name: plain where TOML takes it so, and in quotes otherwise.
fn write_name(out: &mut String, name: &str) {
    if !name.is_empty() && name.bytes().all(is_plain) {
        out.push_str(name);
    } else {
        write_text(out, name);
    }
}

/// Writes a text in double quotes on one line, with the escapes that TOML 1.0.0 has.
fn write_text(out: &mut String, text: &str) {
    use std::fmt::Write as _;
    out.push('"');
    let mut from = 0;
    for (at, byte) in text.bytes().enumerate() {
        let short = match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x08 => "\\b",
            0x0c => "\\f",
            _ if byte.is_ascii_control() => "",
            _ => continue,
        };
        out.push_str(&text[from..at]);
        if short.is_empty() {
            let _ = write!(out, "\\u{byte:04X}");
        } else {
            out.push_str(short);
        }
        from = at + 1;
    }
    out.push_str(&text[from..]);
    out.push('"');
}

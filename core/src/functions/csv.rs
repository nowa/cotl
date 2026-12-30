//! The functions of CSV: `csv.parse`, `csv.rows` and `csv.text`.
//!
//! The reader takes what RFC 4180 writes down, and beside it what files have in
//! practice: `\n` as the end of a line, another character than a comma between the
//! fields, a byte order mark before the first of them, and a quote inside a field that
//! does not begin with one. Every field is a text: no number and no date is guessed.
//! What would lose a field without a word fails: a row of another length than the head,
//! a name that the head gives twice, and a character behind the quote that closes a
//! field.

use super::given::{Given, push};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::ops;
use crate::tables::HashSet;
use crate::time::Zone;
use crate::value::{Kind, List, Names, Record, Text, Value};

/// What some programs write before the first character of a file.
const MARK: char = '\u{feff}';

/// The character between two fields: that of `sep`, or a comma.
fn between(given: &Given<'_>, at: usize) -> Fallible<char> {
    let Some(sep) = given.may_text(at)? else {
        return Ok(',');
    };
    let mut characters = sep.as_str().chars();
    match (characters.next(), characters.next()) {
        (Some(sep), None) if !matches!(sep, '"' | '\n' | '\r') => Ok(sep),
        _ => Err(given.fail(
            FailureCode::BadInput,
            "`sep` is one character, and no quote and no end of a line",
        )),
    }
}

/// A text of CSV that is read row by row.
struct Rows<'a> {
    given: &'a Given<'a>,
    text: &'a str,
    /// The offset in bytes of what is read next.
    at: usize,
    /// The line of what is read next, the first being 1.
    line: usize,
    sep: char,
    /// The field that holds nothing, of which a text may have very many.
    empty: Value,
}

impl<'a> Rows<'a> {
    fn new(given: &'a Given<'a>, work: &mut Work) -> Fallible<Self> {
        let text = given.text(0)?.as_str();
        let sep = between(given, 1)?;
        work.through_text(text.len())?;
        Ok(Self {
            given,
            text,
            at: if text.starts_with(MARK) {
                MARK.len_utf8()
            } else {
                0
            },
            line: 1,
            sep,
            empty: Value::text(""),
        })
    }

    #[cold]
    fn fail(&self, message: &str) -> Box<Failure> {
        self.given.fail(FailureCode::BadInput, message)
    }

    /// Goes past the end of a line, where one stands here.
    fn line_ends(&mut self) -> bool {
        let rest = &self.text[self.at..];
        let bytes = if rest.starts_with('\n') {
            1
        } else if rest.starts_with("\r\n") {
            2
        } else {
            return false;
        };
        self.at += bytes;
        self.line += 1;
        true
    }

    /// The fields of the next row that has any, and the line that it begins on.
    fn next(&mut self, work: &mut Work) -> Fallible<Option<(usize, Vec<Value>)>> {
        while self.line_ends() {}
        if self.at == self.text.len() {
            return Ok(None);
        }
        let (line, mut fields) = (self.line, Vec::new());
        loop {
            let field = self.field(work)?;
            push(&mut fields, field, work)?;
            if self.text[self.at..].starts_with(self.sep) {
                self.at += self.sep.len_utf8();
            } else {
                // Behind a field stands what is between two, or its line ends.
                self.line_ends();
                return Ok(Some((line, fields)));
            }
        }
    }

    fn field(&mut self, work: &mut Work) -> Fallible<Value> {
        let rest = &self.text[self.at..];
        let field = if rest.starts_with('"') {
            self.quoted()?
        } else {
            let end = rest.find([self.sep, '\n']).unwrap_or(rest.len());
            let field = &rest[..end];
            // The `\r` before a `\n` belongs to the end of the line.
            let field = match field.strip_suffix('\r') {
                Some(field) if rest[end..].starts_with('\n') => field,
                _ => field,
            };
            self.at += field.len();
            if field.is_empty() {
                return Ok(self.empty.clone());
            }
            field.to_owned()
        };
        work.make_text(field.len())?;
        Ok(Value::text(field))
    }

    /// A field in quotes, in which two quotes are one.
    fn quoted(&mut self) -> Fallible<String> {
        let opened = self.line;
        let mut field = String::new();
        self.at += 1;
        loop {
            let rest = &self.text[self.at..];
            let Some(end) = rest.find('"') else {
                return Err(self.fail(&format!(
                    "the quote that opens a field on line {opened} is not closed"
                )));
            };
            field.push_str(&rest[..end]);
            self.at += end + 1;
            if !rest[end + 1..].starts_with('"') {
                break;
            }
            field.push('"');
            self.at += 1;
        }
        self.line += field.matches('\n').count();
        let rest = &self.text[self.at..];
        if rest.is_empty() || rest.starts_with([self.sep, '\n']) || rest.starts_with("\r\n") {
            return Ok(field);
        }
        Err(self.fail(&format!(
            "on line {}, something stands behind the quote that closes a field: a quote inside a field in quotes is written twice",
            self.line
        )))
    }
}

pub(super) fn rows(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let mut rows = Rows::new(given, work)?;
    let mut list = Vec::new();
    while let Some((_, fields)) = rows.next(work)? {
        push(&mut list, Value::list(fields), work)?;
    }
    Ok(Value::list(list))
}

pub(super) fn parse(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let mut rows = Rows::new(given, work)?;
    let mut names: Vec<Text> = Vec::new();
    if let Some((_, head)) = rows.next(work)? {
        let mut seen = HashSet::default();
        for name in &head {
            let Value::Text(name) = name else { continue };
            if !seen.insert(name.as_str()) {
                return Err(rows.fail(&format!(
                    "the head has the name `{}` twice: `csv.rows` gives the rows as lists",
                    in_short(name.as_str())
                )));
            }
            names.push(name.clone());
        }
    }
    let mut list = Vec::new();
    let count = names.len();
    let names = Names::of(names);
    while let Some((line, fields)) = rows.next(work)? {
        if fields.len() != count {
            return Err(rows.fail(&format!(
                "the row on line {line} has {}, and the head has {}",
                counted(fields.len()),
                count
            )));
        }
        let record = Record::of_names(names.clone(), fields);
        push(&mut list, Value::Record(record), work)?;
    }
    Ok(Value::list(list))
}

fn counted(fields: usize) -> String {
    match fields {
        1 => "1 field".to_owned(),
        many => format!("{many} fields"),
    }
}

/// A text of CSV that is written row by row.
struct Written<'a> {
    given: &'a Given<'a>,
    zone: &'a dyn Zone,
    out: String,
    sep: char,
}

impl Written<'_> {
    /// Writes one row. `at` is the place of its element in the list, for what a failure
    /// says.
    fn row<'v>(
        &mut self,
        at: usize,
        fields: impl ExactSizeIterator<Item = &'v Value>,
        work: &mut Work,
    ) -> Fallible<()> {
        let alone = fields.len() == 1;
        if fields.len() == 0 {
            return Err(self.given.fail(
                FailureCode::NotThere,
                &format!("the element {at} has no field, and a row has one or more"),
            ));
        }
        for (place, field) in fields.enumerate() {
            work.count(1)?;
            if place > 0 {
                self.out.push(self.sep);
            }
            self.field(field, alone)?;
            work.text_fits(self.out.len())?;
        }
        self.out.push('\n');
        Ok(())
    }

    /// Writes a field, in quotes where it would be read as something else without them.
    /// One that is `alone` in its row and empty would be a line that a reader passes
    /// over.
    fn field(&mut self, field: &Value, alone: bool) -> Fallible<()> {
        let from = self.out.len();
        match field {
            Value::None => {}
            Value::Text(text) => {
                let text = text.as_str();
                if text.contains([self.sep, '"', '\n', '\r']) || text.starts_with(MARK) {
                    self.out.push('"');
                    self.out.push_str(&text.replace('"', "\"\""));
                    self.out.push('"');
                } else {
                    self.out.push_str(text);
                }
            }
            // As many ways to write them as there are functions for it: the author says.
            Value::Bytes(_) => {
                let message = "`csv.text` writes a field as text, and these are bytes: `utf8.decode`, `hex.encode` or `base64.encode` gives a text of them";
                return Err(crate::failure::wrong_kind(&[field], message.to_owned()));
            }
            Value::List(_) | Value::Record(_) => {
                return Err(crate::failure::wrong_kind(
                    &[field],
                    format!(
                        "`csv.text` writes a field as text, and this is {}: `join` or `json.text` makes one of it",
                        field.kind().with_article()
                    ),
                ));
            }
            plain => {
                ops::show(plain, self.zone, &mut self.out)?;
                // What a number or a time is written as may hold the character that
                // stands between two fields: `1.5` does where that is a point.
                if self.out[from..].contains(self.sep) {
                    self.out.insert(from, '"');
                    self.out.push('"');
                }
            }
        }
        if alone && self.out.len() == from {
            self.out.push_str("\"\"");
        }
        Ok(())
    }
}

pub(super) fn text(given: &Given<'_>, zone: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let list = given.list(0)?;
    let columns = match given.value(1) {
        Value::None => None,
        _ => Some(names_of(given, given.list(1)?, work)?),
    };
    let mut written = Written {
        given,
        zone,
        out: String::new(),
        sep: between(given, 2)?,
    };
    // Of records without `columns`, the first says the names.
    let first = match (&columns, list.iter().next()) {
        (None, Some(Value::Record(first))) => {
            Some(first.iter().map(|(name, _)| name.clone()).collect())
        }
        _ => None,
    };
    let names: Option<&Vec<Text>> = columns.as_ref().or(first.as_ref());
    if let Some(names) = names {
        let head: Vec<Value> = names.iter().cloned().map(Value::Text).collect();
        written.row(0, head.iter(), work)?;
    }
    let kind = list.iter().next().map_or(Kind::Record, Value::kind);
    for (at, element) in list.iter().enumerate() {
        match (element, names) {
            (Value::Record(record), Some(names)) if kind == Kind::Record => {
                let fields = fields_of(given, at, record, names, columns.is_some())?;
                written.row(at, fields.into_iter(), work)?;
            }
            (Value::List(fields), _) if kind == Kind::List => {
                if let Some(names) = names
                    && names.len() != fields.len()
                {
                    return Err(given.fail(
                        FailureCode::NotThere,
                        &format!(
                            "the element {at} has {}, and `columns` has {}",
                            counted(fields.len()),
                            names.len()
                        ),
                    ));
                }
                written.row(at, fields.iter(), work)?;
            }
            _ => {
                let what = if matches!(kind, Kind::Record | Kind::List) && at > 0 {
                    format!(
                        "the element {at} is {}, and the first is {}",
                        element.kind().with_article(),
                        kind.with_article()
                    )
                } else {
                    format!("this is {}", element.kind().with_article())
                };
                return Err(crate::failure::wrong_kind(
                    &[element],
                    format!("`csv.text` writes a list of records or a list of lists, and {what}"),
                ));
            }
        }
    }
    work.make_text(written.out.len())?;
    Ok(Value::text(written.out))
}

/// The names that `columns` gives, each once.
fn names_of(given: &Given<'_>, columns: &List, work: &mut Work) -> Fallible<Vec<Text>> {
    if columns.is_empty() {
        return Err(given.fail(
            FailureCode::BadInput,
            "`columns` is empty, and a row has one field or more",
        ));
    }
    let mut names: Vec<Text> = Vec::with_capacity(columns.len());
    let mut seen = HashSet::default();
    for column in columns {
        work.count(1)?;
        let Value::Text(name) = column else {
            return Err(crate::failure::wrong_kind(
                &[column],
                format!(
                    "`columns` of `csv.text` holds names, and this is {}",
                    column.kind().with_article()
                ),
            ));
        };
        if !seen.insert(name.as_str()) {
            return Err(given.fail(
                FailureCode::BadInput,
                &format!("`columns` has the name `{}` twice", in_short(name.as_str())),
            ));
        }
        names.push(name.clone());
    }
    Ok(names)
}

/// The fields of a record that go into the columns, in their order. A record that has
/// not each of them fails, and so does one that has others beside them where no one
/// said which to write.
fn fields_of<'v>(
    given: &Given<'_>,
    at: usize,
    record: &'v Record,
    names: &[Text],
    chosen: bool,
) -> Fallible<Vec<&'v Value>> {
    let mut fields = Vec::with_capacity(names.len());
    for name in names {
        match record.get(name) {
            Some(field) => fields.push(field),
            None => {
                return Err(given.fail(
                    FailureCode::NotThere,
                    &format!(
                        "the element {at} has no field `{}`",
                        in_short(name.as_str())
                    ),
                ));
            }
        }
    }
    if !chosen && record.len() > names.len() {
        let names: HashSet<&str> = names.iter().map(Text::as_str).collect();
        let other = record
            .iter()
            .find(|(name, _)| !names.contains(name.as_str()));
        return Err(given.fail(
            FailureCode::NotThere,
            &format!(
                "the element {at} has the field `{}`, which the first has not: `columns` says which are written",
                other.map_or("", |(name, _)| name.as_str())
            ),
        ));
    }
    Ok(fields)
}

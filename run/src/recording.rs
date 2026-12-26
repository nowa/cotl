//! The file of a recording: what a run asked of its host and what it was answered, in
//! the order in which it was given the answers (RFC 0018, "A recording and its replay").
//!
//! A recording is lines of JSON. The values in them keep their kinds, which JSON alone
//! does not have: a duration, a time, and a number with a point. Neither the writer nor
//! the reader calls itself for what lies inside a value, so a value may be as deep as a
//! script can make it.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, BufRead, BufReader, Write as _};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use cotl_core::{
    Ahead, Failure, FailureCode, Fallible, Limits, Num, Origin, Record, RecordIter, Reply, Value,
    Work, ops,
};

use crate::files;

/// The number of the format.
pub(crate) const FORMAT: i64 = 1;

/// Whether an action uses nothing that a recording holds a changed script to: it
/// prints, or it fails by what it was given.
pub(crate) fn is_free(action: &str) -> bool {
    matches!(action, "out.print" | "out.error" | "script.fail")
}

/// Writes a text as JSON does. Every control character is escaped, so that a line of
/// a recording may be shown at a terminal.
fn put_text(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            // The control characters all lie below U+10000.
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// What is still to be written of a value, the last of it first. `true` says that
/// nothing of the list or the record was written yet.
enum Left<'v> {
    Value(&'v Value),
    Sign(&'static str),
    List(std::slice::Iter<'v, Value>, bool),
    /// A record as an object.
    Fields(RecordIter<'v>, bool),
    /// A record as the pairs of `$record`.
    Pairs(RecordIter<'v>, bool),
}

/// Writes a value, with its kind.
pub(crate) fn put(value: &Value, out: &mut String) {
    let mut left = vec![Left::Value(value)];
    while let Some(next) = left.pop() {
        match next {
            Left::Sign(sign) => out.push_str(sign),
            Left::Value(value) => put_one(value, &mut left, out),
            Left::List(mut list, first) => {
                if let Some(value) = list.next() {
                    out.push_str(if first { "" } else { ", " });
                    left.extend([Left::List(list, false), Left::Value(value)]);
                }
            }
            Left::Fields(mut fields, first) => {
                if let Some((name, value)) = fields.next() {
                    out.push_str(if first { "" } else { ", " });
                    put_text(name.as_str(), out);
                    out.push_str(": ");
                    left.extend([Left::Fields(fields, false), Left::Value(value)]);
                }
            }
            Left::Pairs(mut fields, first) => {
                if let Some((name, value)) = fields.next() {
                    out.push_str(if first { "[" } else { ", [" });
                    put_text(name.as_str(), out);
                    out.push_str(", ");
                    left.extend([
                        Left::Pairs(fields, false),
                        Left::Sign("]"),
                        Left::Value(value),
                    ]);
                }
            }
        }
    }
}

/// Writes a value that holds no others, and the beginning of one that does.
fn put_one<'v>(value: &'v Value, left: &mut Vec<Left<'v>>, out: &mut String) {
    match value {
        Value::None => out.push_str("null"),
        Value::Bool(_) => out.push_str(if value.holds() { "true" } else { "false" }),
        Value::Int(int) => {
            let _ = write!(out, "{int}");
        }
        Value::Text(text) => put_text(text.as_str(), out),
        // A `num` as a text has its point or its exponent, by which it is told from an
        // `int`.
        Value::Num(_) => put_shown(value, out),
        Value::Duration(_) | Value::Time(_) => {
            out.push_str(if matches!(value, Value::Time(_)) {
                "{\"$time\": \""
            } else {
                "{\"$duration\": \""
            });
            put_shown(value, out);
            out.push_str("\"}");
        }
        Value::List(list) => {
            out.push('[');
            left.extend([Left::Sign("]"), Left::List(list.iter(), true)]);
        }
        Value::Record(record) => {
            if record
                .iter()
                .any(|(name, _)| name.as_str().starts_with('$'))
            {
                out.push_str("{\"$record\": [");
                left.extend([Left::Sign("]}"), Left::Pairs(record.iter(), true)]);
            } else {
                out.push('{');
                left.extend([Left::Sign("}"), Left::Fields(record.iter(), true)]);
            }
        }
    }
}

/// Writes a number, a duration or a time as the text that it is, in UTC.
fn put_shown(value: &Value, out: &mut String) {
    // Each of the three has a text.
    let shown = ops::show(value, &Ahead(0), out);
    debug_assert!(shown.is_ok(), "{value:?} has no text");
}

/// The text of a value.
pub(crate) fn written(value: &Value) -> String {
    let mut out = String::new();
    put(value, &mut out);
    out
}

/// What is read of a list or an object that has not ended yet.
enum Open {
    List(Vec<Value>),
    /// With the name whose value comes next.
    Fields(Record, String),
}

/// Reads a text that is one value, as [`put`] writes it. Nothing where it is none.
pub(crate) fn read(text: &str) -> Option<Value> {
    let mut reader = Reader { text, at: 0 };
    let mut open: Vec<Open> = Vec::new();
    loop {
        // A value begins here.
        let mut value = match reader.next()? {
            b'[' => {
                reader.at += 1;
                if reader.next()? != b']' {
                    open.push(Open::List(Vec::new()));
                    continue;
                }
                reader.at += 1;
                Value::list(Vec::new())
            }
            b'{' => {
                reader.at += 1;
                if reader.next()? != b'}' {
                    let name = reader.name()?;
                    open.push(Open::Fields(Record::default(), name));
                    continue;
                }
                reader.at += 1;
                Value::Record(Record::default())
            }
            b'"' => Value::text(reader.string()?),
            _ => reader.plain()?,
        };
        // And ends what it was the last of.
        loop {
            let Some(innermost) = open.pop() else {
                return reader.is_over().then_some(value);
            };
            let sign = reader.next()?;
            reader.at += 1;
            match (innermost, sign) {
                (Open::List(mut list), b',' | b']') => {
                    list.push(value);
                    if sign == b',' {
                        open.push(Open::List(list));
                        break;
                    }
                    value = Value::list(list);
                }
                (Open::Fields(mut fields, name), b',' | b'}') => {
                    fields.set(name.as_str().into(), value);
                    if sign == b',' {
                        let name = reader.name()?;
                        open.push(Open::Fields(fields, name));
                        break;
                    }
                    value = kind_of(fields)?;
                }
                _ => return None,
            }
        }
    }
}

/// What an object is: a record, or the value whose kind it says.
fn kind_of(fields: Record) -> Option<Value> {
    if !fields
        .iter()
        .any(|(name, _)| name.as_str().starts_with('$'))
    {
        return Some(Value::Record(fields));
    }
    let mut all = fields.iter();
    let (name, value) = all.next().filter(|_| fields.len() == 1)?;
    match (name.as_str(), value) {
        ("$duration", Value::Text(text)) => {
            let read = cotl_core::written_value(text.as_str())?;
            matches!(read, Value::Duration(_)).then_some(read)
        }
        ("$time", Value::Text(_)) => {
            let parse = cotl_core::function_named("time.parse")?;
            let mut work = Work::new(None, Limits::default());
            let read = parse
                .call(std::slice::from_ref(value), None, &Ahead(0), &mut work)
                .ok()?;
            matches!(read, Value::Time(_)).then_some(read)
        }
        ("$record", Value::List(pairs)) => {
            let mut record = Record::default();
            for pair in pairs.iter() {
                let Value::List(pair) = pair else {
                    return None;
                };
                let (Some(Value::Text(name)), Some(value), 2) =
                    (pair.get(0), pair.get(1), pair.len())
                else {
                    return None;
                };
                record.set(name, value);
            }
            Some(Value::Record(record))
        }
        _ => None,
    }
}

/// The text of a value, read from its front.
struct Reader<'t> {
    text: &'t str,
    at: usize,
}

impl Reader<'_> {
    /// The next byte that is no white space, which stays where it is.
    fn next(&mut self) -> Option<u8> {
        let rest = &self.text.as_bytes()[self.at..];
        let blank = rest
            .iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'));
        self.at += blank.count();
        self.text.as_bytes().get(self.at).copied()
    }

    fn is_over(&mut self) -> bool {
        self.next().is_none()
    }

    /// The name of a field, with the colon behind it.
    fn name(&mut self) -> Option<String> {
        if self.next()? != b'"' {
            return None;
        }
        let name = self.string()?;
        let colon = self.next()? == b':';
        self.at += 1;
        colon.then_some(name)
    }

    /// A text, which begins here with its quote.
    fn string(&mut self) -> Option<String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let rest = &self.text[self.at..];
            let end = rest.find(['"', '\\'])?;
            out.push_str(&rest[..end]);
            self.at += end + 1;
            if rest.as_bytes()[end] == b'"' {
                return Some(out);
            }
            let escaped = *self.text.as_bytes().get(self.at)?;
            self.at += 1;
            out.push(match escaped {
                b'"' => '"',
                b'\\' => '\\',
                b'/' => '/',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => self.escaped()?,
                _ => return None,
            });
        }
    }

    /// The character of an escape with `u`, of which the `u` is behind this.
    fn escaped(&mut self) -> Option<char> {
        let mut unit = || {
            let digits = self.text.get(self.at..self.at + 4)?;
            self.at += 4;
            let plain = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
            plain.then(|| u32::from_str_radix(digits, 16).ok())?
        };
        let first = unit()?;
        if !(0xd800..0xdc00).contains(&first) {
            return char::from_u32(first);
        }
        // Two units that are one character. What stands between them is `\u`.
        if self.text.get(self.at..self.at + 2)? != "\\u" {
            return None;
        }
        self.at += 2;
        let digits = self.text.get(self.at..self.at + 4)?;
        self.at += 4;
        let second = u32::from_str_radix(digits, 16).ok()?;
        let low = second.checked_sub(0xdc00).filter(|low| *low < 0x400)?;
        char::from_u32(0x10000 + ((first - 0xd800) << 10) + low)
    }

    /// `null`, `true`, `false` or a number.
    fn plain(&mut self) -> Option<Value> {
        let rest = &self.text[self.at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')))
            .unwrap_or(rest.len());
        let word = &rest[..end];
        self.at += end;
        match word {
            "null" => Some(Value::None),
            "true" => Some(Value::bool(true)),
            "false" => Some(Value::bool(false)),
            _ if !word.starts_with(|c: char| c == '-' || c.is_ascii_digit()) => None,
            _ if word.contains(['.', 'e', 'E']) => {
                Num::new(word.parse::<f64>().ok()?).map(Value::Num)
            }
            _ => word.parse().ok().map(Value::Int),
        }
    }
}

/// A line of a recording that is being made: the fields in their order.
#[derive(Debug)]
pub(crate) struct Line(String);

impl Line {
    pub(crate) fn new() -> Self {
        Self("{".to_owned())
    }

    pub(crate) fn with(mut self, name: &str, value: &Value) -> Self {
        if self.0.len() > 1 {
            self.0.push_str(", ");
        }
        put_text(name, &mut self.0);
        self.0.push_str(": ");
        put(value, &mut self.0);
        self
    }

    fn number(self, name: &str, number: u32) -> Self {
        self.with(name, &Value::Int(i64::from(number)))
    }

    /// What something gave, or how it failed.
    fn given(self, given: &Fallible<Value>) -> Self {
        match given {
            Ok(value) => self.with("gives", value),
            Err(failure) => {
                let mut fails = Record::default();
                fails.set("code".into(), Value::text(failure.code.as_str()));
                fails.set("message".into(), Value::text(failure.message.as_str()));
                fails.set("result".into(), failure.result.clone());
                fails.set("final".into(), Value::bool(failure.is_final));
                self.with("fails", &Value::Record(fails))
            }
        }
    }
}

/// What a run waits for under a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// An action that a changed script is not held to.
    Free,
    Call,
    Wait,
    /// A `wait until`, with the number under which it first asked.
    Until(u32),
    Next,
}

/// Writes the recording of a run while it is done.
#[derive(Debug)]
pub(crate) struct Recorder {
    path: String,
    file: File,
    /// The lines that the system was not given yet.
    lines: String,
    /// Whether the system refused a line: the recording ends there.
    broken: bool,
    /// The units that the run had counted at the last line of the order that a changed
    /// script is held to.
    base: u64,
    /// How many of the times are written that the run found the word of a signal.
    stops: usize,
    asked: Vec<(u32, Asked)>,
    /// The `wait until` that was just told to look again.
    looked: u32,
}

/// The most bytes that are held back before the system is given them.
const HELD: usize = 1 << 16;

impl Recorder {
    /// Begins a recording: a new file that only the person can read has the first line,
    /// and then takes the name `path`. What stood under that name is not written to.
    pub(crate) fn begin(path: &str, head: Line) -> Result<Self, String> {
        let place = Path::new(path);
        match std::fs::symlink_metadata(place) {
            Ok(about) if !about.is_file() => {
                return Err("a recording takes the place of a file, and this is none".to_owned());
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(error.to_string());
            }
            _ => {}
        }
        let (beside, file) = new_beside(place).map_err(|error| error.to_string())?;
        let mut recorder = Self {
            path: path.to_owned(),
            file,
            lines: String::new(),
            broken: false,
            base: 0,
            stops: 0,
            asked: Vec::new(),
            looked: 0,
        };
        recorder.add(head);
        let given = recorder
            .file
            .write_all(recorder.lines.as_bytes())
            .and_then(|()| std::fs::rename(&beside, place));
        if let Err(error) = given {
            let _ = std::fs::remove_file(&beside);
            return Err(error.to_string());
        }
        recorder.lines.clear();
        Ok(recorder)
    }

    fn add(&mut self, line: Line) {
        if self.broken {
            return;
        }
        self.lines.push_str(&line.0);
        self.lines.push_str("}\n");
        if self.lines.len() > HELD {
            self.flush();
        }
    }

    /// Hands the lines to the system. Where it refuses them, the recording ends, and the
    /// run goes on.
    pub(crate) fn flush(&mut self) {
        if self.broken || self.lines.is_empty() {
            return;
        }
        if let Err(error) = self.file.write_all(self.lines.as_bytes()) {
            self.broken = true;
            crate::script::tell(&format!(
                "{}: io: the recording ends here: {error}",
                self.path
            ));
        }
        self.lines.clear();
    }

    /// A fact that was read.
    pub(crate) fn fact(&mut self, name: &str, args: &[Value], given: &Fallible<Value>) {
        let line = Line::new()
            .with("fact", &Value::text(name))
            .with("arguments", &Value::list(args.to_vec()))
            .given(given);
        self.add(line);
    }

    /// A call that is about to be done: the system has its line before that.
    pub(crate) fn call(&mut self, id: u32, action: &str, args: &Record, at: &str, units: u64) {
        let line = Line::new()
            .number("call", id)
            .with("action", &Value::text(action))
            .with("arguments", &Value::Record(args.clone()))
            .with("at", &Value::text(at));
        self.add(line);
        self.flush();
        if is_free(action) {
            self.asked.push((id, Asked::Free));
        } else {
            self.asked.push((id, Asked::Call));
            self.base = units;
        }
    }

    pub(crate) fn wait(&mut self, id: u32, time: cotl_core::Duration) {
        let time = Value::Duration(time);
        self.add(Line::new().number("wait", id).with("time", &time));
        self.asked.push((id, Asked::Wait));
    }

    /// A `wait until` that begins to wait, or that waits on after a look.
    pub(crate) fn until(&mut self, id: u32, limit: cotl_core::Duration, again: bool) {
        if again {
            self.asked.push((id, Asked::Until(self.looked)));
            return;
        }
        let limit = Value::Duration(limit);
        self.add(Line::new().number("wait_until", id).with("limit", &limit));
        self.asked.push((id, Asked::Until(id)));
    }

    pub(crate) fn opened(&mut self, stream: u32, fact: &str, args: &[Value], units: u64) {
        let line = Line::new()
            .number("stream", stream)
            .with("fact", &Value::text(fact))
            .with("arguments", &Value::list(args.to_vec()));
        self.add(line);
        self.base = units;
    }

    pub(crate) fn next(&mut self, id: u32, stream: u32, units: u64) {
        self.add(Line::new().number("next", id).number("of", stream));
        self.asked.push((id, Asked::Next));
        self.base = units;
    }

    pub(crate) fn closed(&mut self, stream: u32) {
        self.add(Line::new().number("closed", stream));
    }

    /// An answer that the run is about to be given. `waited` says that the run had
    /// nothing left to do but wait for it.
    pub(crate) fn answer(&mut self, id: u32, reply: &Reply, waited: bool, units: u64) {
        let at = self.asked.iter().position(|(asked, _)| *asked == id);
        let asked = at.map_or(Asked::Call, |at| self.asked.swap_remove(at).1);
        let number = match asked {
            Asked::Until(first) => {
                self.looked = first;
                first
            }
            _ => id,
        };
        let mut line = Line::new().number("answer", number);
        if waited {
            line = line.with("waited", &Value::bool(true));
        }
        let holds = Value::bool(true);
        line = match reply {
            Reply::Go if asked == Asked::Wait => line.with("passed", &holds),
            Reply::Go => line.with("look", &holds),
            Reply::AtLimit => line.with("at_limit", &holds),
            Reply::Ended | Reply::Stopped => line.with("ended", &holds),
            Reply::Gave(value) => line.with("gives", value),
            Reply::Failed(failure) => line.given(&Err(failure.clone())),
        };
        self.add(line);
        if !matches!(asked, Asked::Free | Asked::Wait) {
            self.base = units;
        }
    }

    /// A signal that ends the run. `stopped` is where the run found the word of a
    /// signal while it computed, each time in units, and `units` where it is now.
    pub(crate) fn signal(&mut self, name: &str, stopped: &[u64], units: u64) {
        let found = stopped.get(self.stops).copied();
        let at = found.unwrap_or(units);
        let since = i64::try_from(at.saturating_sub(self.base)).unwrap_or(i64::MAX);
        let mut line = Line::new()
            .with("signal", &Value::text(name))
            .with("units", &Value::Int(since));
        if found.is_some() {
            self.stops += 1;
            line = line.with("computing", &Value::bool(true));
        }
        self.add(line);
        self.base = at;
    }

    /// Whether the run found the word of a signal that has no line yet.
    pub(crate) fn owes(&self, stopped: &[u64]) -> bool {
        stopped.len() > self.stops
    }

    /// The run has ended, and what it left is tidied. `let_go` says that the host did
    /// not await its deferred steps to their end.
    pub(crate) fn end(&mut self, how: &str, status: u8, let_go: bool, runs_on: &[String]) {
        let mut line = Line::new()
            .with("end", &Value::text(how))
            .with("status", &Value::Int(i64::from(status)));
        if let_go {
            line = line.with("let_go", &Value::bool(true));
        }
        if !runs_on.is_empty() {
            let runs_on = runs_on.iter().map(Value::text).collect();
            line = line.with("runs_on", &Value::list(runs_on));
        }
        self.add(line);
        self.flush();
    }
}

/// Makes a new file in the folder of a path, which only the person can open, whatever
/// the mask is.
fn new_beside(place: &Path) -> io::Result<(PathBuf, File)> {
    let folder = match place.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let name = place
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "this names no file"))?
        .to_string_lossy();
    let mut tried = 0;
    loop {
        let beside = folder.join(format!(".{name}.{}-{tried}", std::process::id()));
        let made = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&beside);
        match made {
            Ok(file) => {
                file.set_permissions(Permissions::from_mode(0o600))?;
                return Ok((beside, file));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && tried < 100 => {
                tried += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// One of the files that a script is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceFile {
    /// `named`, `used`, `place` or `pack`, as `cotl effects --json` has them.
    pub(crate) role: String,
    /// The way to it from the folder of the script, which itself has none.
    pub(crate) path: Option<String>,
    pub(crate) sha256: String,
}

impl SourceFile {
    pub(crate) fn new(role: &str, path: Option<String>, text: &str) -> Self {
        Self {
            role: role.to_owned(),
            path,
            sha256: files::sha256_of(text.as_bytes()),
        }
    }

    fn to_value(&self) -> Value {
        let mut record = Record::default();
        record.set("role".into(), Value::text(self.role.as_str()));
        if let Some(path) = &self.path {
            record.set("path".into(), Value::text(path.as_str()));
        }
        record.set("sha256".into(), Value::text(self.sha256.as_str()));
        Value::Record(record)
    }

    fn from_value(value: &Value) -> Option<Self> {
        let Value::Record(record) = value else {
            return None;
        };
        Some(Self {
            role: text_of(record, "role")?,
            path: text_of(record, "path"),
            sha256: text_of(record, "sha256")?,
        })
    }

    /// What the file is known by when a script is held to a recording: the script by
    /// what it holds alone, a used file by the way to it, and those of a place and of
    /// packs by what they are, wherever they lie.
    pub(crate) fn known_by(&self) -> (&str, &str, &str) {
        let path = match self.role.as_str() {
            "used" => self.path.as_deref().unwrap_or(""),
            _ => "",
        };
        (&self.role, path, &self.sha256)
    }
}

/// The first line of a recording.
#[derive(Clone, Debug)]
pub(crate) struct Head {
    pub(crate) cotl: String,
    pub(crate) files: Vec<SourceFile>,
    pub(crate) entry: String,
    pub(crate) arguments: Record,
    /// The facts of the machine and of the script that no step can change, each by its
    /// name, but for one that could not be read.
    pub(crate) script: Record,
}

impl Head {
    pub(crate) fn line(&self, began: Value) -> Line {
        let files = self.files.iter().map(SourceFile::to_value).collect();
        Line::new()
            .with("recording", &Value::Int(FORMAT))
            .with("cotl", &Value::text(self.cotl.as_str()))
            .with("began", &began)
            .with("files", &Value::list(files))
            .with("entry", &Value::text(self.entry.as_str()))
            .with("arguments", &Value::Record(self.arguments.clone()))
            .with("script", &Value::Record(self.script.clone()))
    }

    fn from_line(record: &Record) -> Option<Self> {
        let Some(Value::List(files)) = record.get_str("files") else {
            return None;
        };
        Some(Self {
            cotl: text_of(record, "cotl")?,
            files: files
                .iter()
                .map(SourceFile::from_value)
                .collect::<Option<_>>()?,
            entry: text_of(record, "entry")?,
            arguments: record_of(record, "arguments")?,
            script: record_of(record, "script")?,
        })
    }
}

/// What came as an answer.
#[derive(Clone, Debug)]
pub(crate) enum What {
    Gave(Fallible<Value>),
    Passed,
    Look,
    AtLimit,
    Ended,
}

impl What {
    pub(crate) fn reply(self) -> Reply {
        match self {
            Self::Gave(Ok(value)) => Reply::Gave(value),
            Self::Gave(Err(failure)) => Reply::Failed(failure),
            Self::Passed | Self::Look => Reply::Go,
            Self::AtLimit => Reply::AtLimit,
            Self::Ended => Reply::Ended,
        }
    }
}

/// A line of a recording after the first.
#[derive(Clone, Debug)]
pub(crate) enum Row {
    Fact {
        name: String,
        args: Vec<Value>,
        gave: Fallible<Value>,
    },
    Call {
        id: u32,
        action: String,
        args: Record,
        at: String,
    },
    Stream {
        id: u32,
        fact: String,
        args: Vec<Value>,
    },
    Closed(u32),
    Wait {
        id: u32,
        time: Value,
    },
    Until {
        id: u32,
        limit: Value,
    },
    Next {
        id: u32,
        of: u32,
    },
    Answer {
        id: u32,
        waited: bool,
        what: What,
    },
    Signal {
        name: String,
        units: u64,
        computing: bool,
    },
    End {
        how: String,
        status: u8,
        /// The host let the run go where it stood, at a second signal or when the
        /// deferred steps had had their time.
        let_go: bool,
        runs_on: Vec<String>,
    },
    /// The recording ends without its last line: the host that made it was killed, or
    /// the system took no more of it.
    Cut,
    /// A line, by its number, that is none of a recording.
    Bad(usize),
    /// What was here has had its turn.
    Taken,
}

fn text_of(record: &Record, name: &str) -> Option<String> {
    match record.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str().to_owned()),
        _ => None,
    }
}

fn record_of(record: &Record, name: &str) -> Option<Record> {
    match record.get_str(name) {
        Some(Value::Record(record)) => Some(record.clone()),
        _ => None,
    }
}

fn list_of(record: &Record, name: &str) -> Option<Vec<Value>> {
    match record.get_str(name) {
        Some(Value::List(list)) => Some(list.iter().cloned().collect()),
        _ => None,
    }
}

fn number_of<N: TryFrom<i64>>(record: &Record, name: &str) -> Option<N> {
    match record.get_str(name) {
        Some(Value::Int(number)) => N::try_from(*number).ok(),
        _ => None,
    }
}

/// What a line says that something gave, or how it failed.
fn given_of(record: &Record) -> Option<Fallible<Value>> {
    if let Some(value) = record.get_str("gives") {
        return Some(Ok(value.clone()));
    }
    let fails = record_of(record, "fails")?;
    let code = FailureCode::named(&text_of(&fails, "code")?);
    let mut failure = Failure::new(code, text_of(&fails, "message")?);
    failure.result = fails.get_str("result").cloned().unwrap_or(Value::None);
    failure.is_final = fails.get_str("final").is_some_and(Value::holds);
    Some(Err(failure))
}

impl Row {
    fn from_line(line: &Record) -> Option<Self> {
        let holds = |name: &str| line.get_str(name).is_some_and(Value::holds);
        let (first, _) = line.iter().next()?;
        Some(match first.as_str() {
            "fact" => Self::Fact {
                name: text_of(line, "fact")?,
                args: list_of(line, "arguments")?,
                gave: given_of(line)?,
            },
            "call" => Self::Call {
                id: number_of(line, "call")?,
                action: text_of(line, "action")?,
                args: record_of(line, "arguments")?,
                at: text_of(line, "at")?,
            },
            "stream" => Self::Stream {
                id: number_of(line, "stream")?,
                fact: text_of(line, "fact")?,
                args: list_of(line, "arguments")?,
            },
            "closed" => Self::Closed(number_of(line, "closed")?),
            "wait" => Self::Wait {
                id: number_of(line, "wait")?,
                time: line.get_str("time")?.clone(),
            },
            "wait_until" => Self::Until {
                id: number_of(line, "wait_until")?,
                limit: line.get_str("limit")?.clone(),
            },
            "next" => Self::Next {
                id: number_of(line, "next")?,
                of: number_of(line, "of")?,
            },
            "answer" => Self::Answer {
                id: number_of(line, "answer")?,
                waited: holds("waited"),
                what: if holds("passed") {
                    What::Passed
                } else if holds("look") {
                    What::Look
                } else if holds("at_limit") {
                    What::AtLimit
                } else if holds("ended") {
                    What::Ended
                } else {
                    What::Gave(given_of(line)?)
                },
            },
            "signal" => Self::Signal {
                name: text_of(line, "signal")?,
                units: number_of(line, "units")?,
                computing: holds("computing"),
            },
            "end" => Self::End {
                how: text_of(line, "end")?,
                status: number_of(line, "status")?,
                let_go: holds("let_go"),
                runs_on: match line.get_str("runs_on") {
                    None => Vec::new(),
                    Some(_) => list_of(line, "runs_on")?
                        .iter()
                        .map(|what| match what {
                            Value::Text(text) => Some(text.as_str().to_owned()),
                            _ => None,
                        })
                        .collect::<Option<_>>()?,
                },
            },
            _ => return None,
        })
    }
}

/// The lines of a recording after its first, read one after another: a recording may be
/// longer than what fits into memory.
#[derive(Debug)]
pub(crate) struct Rows {
    file: BufReader<File>,
    line: usize,
    /// The last thing that there was: it stays.
    last: Option<Row>,
}

impl Rows {
    /// Opens a recording, and reads its first line. Why it is none is said for a person.
    pub(crate) fn open(path: &str) -> Result<(Head, Self), String> {
        let about = std::fs::metadata(path).map_err(|error| error.to_string())?;
        if !about.is_file() {
            return Err("a recording is a file, and this is none".to_owned());
        }
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut rows = Self {
            file: BufReader::new(file),
            line: 0,
            last: None,
        };
        let none = || "this is no recording of a run".to_owned();
        let first = rows.read().map_err(|_| none())?.ok_or_else(none)?;
        let Some(Value::Int(format)) = first.get_str("recording") else {
            return Err(none());
        };
        if *format != FORMAT {
            return Err(format!(
                "the recording has the format {format}, and this `cotl` reads the format {FORMAT}"
            ));
        }
        let head = Head::from_line(&first).ok_or_else(none)?;
        Ok((head, rows))
    }

    /// The next line, whole. Nothing at the end, and where the last line was cut.
    fn read(&mut self) -> Result<Option<Record>, usize> {
        let mut line = Vec::new();
        self.line += 1;
        let read = self.file.read_until(b'\n', &mut line);
        if read.is_err() || line.last() != Some(&b'\n') {
            return Ok(None);
        }
        let text = std::str::from_utf8(&line).map_err(|_| self.line)?;
        match read_line(text) {
            Some(record) => Ok(Some(record)),
            None => Err(self.line),
        }
    }

    /// The next row. The last stays the last, however often it is asked for.
    pub(crate) fn next(&mut self) -> Row {
        if let Some(last) = &self.last {
            return last.clone();
        }
        let row = match self.read() {
            Ok(Some(line)) => Row::from_line(&line).unwrap_or(Row::Bad(self.line)),
            Ok(None) => Row::Cut,
            Err(line) => Row::Bad(line),
        };
        if matches!(row, Row::End { .. } | Row::Cut | Row::Bad(_)) {
            self.last = Some(row.clone());
        }
        row
    }
}

fn read_line(text: &str) -> Option<Record> {
    match read(text)? {
        Value::Record(record) => Some(record),
        _ => None,
    }
}

/// The place of a step in a line of a recording.
pub(crate) fn at(told: &str, origin: &Origin) -> String {
    format!("{told}:{}", origin.line)
}

#[cfg(test)]
mod tests {
    use super::{Row, put, read, written};
    use cotl_core::{Duration, Record, Value};

    fn same(value: &Value) {
        let text = written(value);
        assert!(!text.contains('\n'), "{text}");
        let again = read(&text).unwrap_or_else(|| panic!("{text}"));
        // The text of a value has its kind in it, so two values of one text are one.
        assert_eq!(written(&again), text);
        assert_eq!(again.kind(), value.kind(), "{text}");
    }

    fn record(fields: &[(&str, Value)]) -> Value {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set((*name).into(), value.clone());
        }
        Value::Record(record)
    }

    #[test]
    fn a_value_is_read_again_with_its_kind() {
        let num = |number: f64| Value::num(number).expect("a number");
        for (value, text) in [
            (Value::None, "null"),
            (Value::bool(true), "true"),
            (Value::Int(3), "3"),
            (Value::Int(i64::MIN), "-9223372036854775808"),
            (num(3.0), "3.0"),
            (num(-0.1), "-0.1"),
            (num(1e300), "1e+300"),
            (num(5e-324), "5e-324"),
            (
                Value::text("a\"\\\n\u{1b}\u{9b}é😀"),
                "\"a\\\"\\\\\\n\\u001b\\u009bé😀\"",
            ),
            (
                Value::Duration(Duration(1_500_000)),
                "{\"$duration\": \"1500ms\"}",
            ),
            (
                Value::Duration(Duration(-1)),
                "{\"$duration\": \"-0.001ms\"}",
            ),
            (Value::list(vec![]), "[]"),
            (record(&[]), "{}"),
            (
                record(&[
                    ("$time", Value::list(vec![Value::Int(1), record(&[])])),
                    ("b", num(1.0)),
                ]),
                "{\"$record\": [[\"$time\", [1, {}]], [\"b\", 1.0]]}",
            ),
            (
                Value::list(vec![
                    record(&[("a", Value::None), ("b", Value::Int(2))]),
                    Value::Int(1),
                ]),
                "[{\"a\": null, \"b\": 2}, 1]",
            ),
        ] {
            assert_eq!(written(&value), text);
            same(&value);
        }
        for micros in [0, 1, -1, 1_500_000, 5_400_000_000, i64::MAX, i64::MIN] {
            same(&Value::Duration(Duration(micros)));
        }
        for time in [
            "1970-01-01T00:00:00Z",
            "2026-12-26T09:00:00.123456Z",
            "0001-01-01T00:00:00Z",
        ] {
            let text = format!("{{\"$time\": \"{time}\"}}");
            assert_eq!(written(&read(&text).expect(time)), text);
        }
    }

    #[test]
    fn a_value_is_as_deep_as_a_script_makes_it() {
        let mut deep = Value::Int(1);
        for level in 0..200_000 {
            deep = if level % 2 == 0 {
                Value::list(vec![deep])
            } else {
                record(&[("$a", deep)])
            };
        }
        same(&deep);
    }

    #[test]
    fn what_is_no_value_is_read_as_nothing() {
        for text in [
            "",
            "[",
            "[1",
            "[1,",
            "[1 2]",
            "{",
            "{\"a\"",
            "{\"a\" 1}",
            "{\"a\": 1,}",
            "nul",
            "01x",
            "1 2",
            "\"a",
            "\"\\x\"",
            "\"\\ud800\"",
            "\"\\ud800\\u0041\"",
            "\"\\u12",
            "1e999",
            "99999999999999999999",
            "{\"$time\": \"now\"}",
            "{\"$time\": 1}",
            "{\"$duration\": \"1\"}",
            "{\"$record\": [[1, 2]]}",
            "{\"$record\": [[\"a\"]]}",
            "{\"$other\": 1}",
            "{\"$time\": \"2026-01-01T00:00:00Z\", \"a\": 1}",
            "]",
            "}",
        ] {
            assert!(read(text).is_none(), "{text}");
        }
        assert_eq!(
            written(&read(" [ 1 , \"\\ud83d\\ude00\\/\" ] ").expect("a list")),
            "[1, \"😀/\"]"
        );
        let mut out = String::new();
        put(&Value::Int(1), &mut out);
        assert_eq!(out, "1");
        let line = read("{\"no\": 1}").expect("a record");
        let Value::Record(line) = line else {
            panic!("a record")
        };
        assert!(Row::from_line(&line).is_none());
    }
}

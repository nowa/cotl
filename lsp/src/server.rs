//! The server: the documents that an editor has open, and what is said for each
//! message.

use crate::tables::{HashMap, HashSet};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cotl_core::tools::{GivenAt, Mark, Marks, missing_parts};
use cotl_core::{Files, Finding, Host, LayoutError, Part, SaidPlace, UseError, Used, Value};

use crate::answers;
use crate::json::{
    self, at, bool, count_of, field, int, is_no, object, object_of, text, text_of, texts,
};
use crate::lines::{self, Position, Positions};
use crate::names::{self, Looked, Moves, Other, Text};
use crate::tokens::{self, MODIFIERS, TYPES};
use std::fmt::Write as _;

/// What the server asks of the tool that it is a part of. The files of the disk are
/// the tool's as well: [`Files::used`] hands over a file that no document is.
pub trait Tool: Files {
    /// The host at whose place a document is read: the place that its first line
    /// says, and the tool's own where it says none. With it comes the finding where
    /// that line cannot be taken, and the document is then read no further.
    ///
    /// `path` is the path of a document that is a file, from whose folder the files
    /// that the line names are found.
    ///
    /// A document is read at each change of it, and its host is mostly the one of the
    /// change before: the host is shared, so that a tool may keep one that it built
    /// and give it again. A file of a folder is read at its host as well, and the
    /// host is that of what the line names: a place by its name, the files that it
    /// names from the folder, and the name of the lines of a source. The server asks
    /// for it once in a request, for all the files whose lines name the same.
    fn host(&mut self, path: Option<&Path>, source: &str) -> (Rc<Host>, Option<Box<Finding>>);

    /// The name under which a file is known, by whatever path it is reached.
    fn known_as(&self, path: &Path) -> String;

    /// What a folder holds, and no more than `most` entries of it: the name of each,
    /// and whether it is a folder. A link to a folder is none, so that no folder is
    /// gone through twice. Nothing where the folder cannot be read.
    fn entries(&mut self, folder: &Path, most: usize) -> Vec<(String, bool)>;

    /// The text of a file of at most `most` bytes. Nothing for one that is longer,
    /// that cannot be read, or that is not UTF-8.
    fn text(&mut self, path: &Path, most: u64) -> Option<String>;
}

/// What a request asks about: nothing where it asks about nothing that is there, and
/// an error where it does not say what it asks about.
type Asked<T> = Result<Option<T>, (i64, String)>;

/// A text, and the places in it that name one thing, in their order.
type Named = (Rc<Text>, Vec<(u32, u32)>);

// The errors of JSON-RPC and of the protocol that the server gives.
const PARSE: i64 = -32700;
const INVALID: i64 = -32600;
const NO_METHOD: i64 = -32601;
const BAD_PARAMS: i64 = -32602;
const INTERNAL: i64 = -32603;
const NOT_INITIALIZED: i64 = -32002;
const REQUEST_FAILED: i64 = -32803;

/// How many entries of the folders that an editor has open are looked at for one
/// request, the nearest to the top first.
const ENTRIES: usize = 100_000;
/// How many bytes of the files of cotl in those folders are read for one request.
const BYTES: u64 = 16 << 20;
/// How many places are built for those files in one request: a file is read at the
/// place that its own line says, and the place of what a line names is built once.
const PLACES: usize = 32;

/// What the line of a file names, by which the host of its place is kept for a
/// request: nothing for a file without the line.
type Line = Vec<String>;
/// What the name of a file of cotl ends with.
const ENDING: &str = ".cotl";
/// The file by which a folder says that it is a cache, and what such a file begins
/// with (the Cache Directory Tagging Specification). cargo writes one into the
/// folder `target`.
const TAG: &str = "CACHEDIR.TAG";
const SIGNATURE: &str = "Signature: 8a477f597d28d172789f06886806bc55";
/// The folder into which npm puts the packages of a project.
const PACKAGES: &str = "node_modules";

/// How far a session has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Before `initialize`.
    Fresh,
    Ready,
    /// After `shutdown`.
    Shut,
}

/// A text that the editor has open.
#[derive(Debug)]
struct Document {
    /// The name under which the reader knows it: its whole path, or its URI where it
    /// is no file.
    name: String,
    /// Its path, where its URI is that of a file.
    path: Option<PathBuf>,
    text: String,
    version: Option<i64>,
    /// What was read of the text, and nothing while it waits to be read.
    read: Option<Read>,
}

/// A document as it was read.
#[derive(Debug)]
struct Read {
    findings: Vec<Finding>,
    host: Rc<Host>,
    /// The names of the files that it uses, read or not.
    uses: Vec<String>,
    /// Its marks, once they were asked for.
    marks: Option<Marks>,
}

/// The server of one session. It holds the documents, and reads each again when its
/// text or the text of a file that it uses changed.
#[derive(Debug)]
pub struct Server<T> {
    tool: T,
    phase: Phase,
    ended: Option<u8>,
    /// The open documents by their URIs.
    documents: BTreeMap<String, Document>,
    /// The folders that the editor has open.
    folders: Vec<PathBuf>,
}

/// The files of a document that is read: an open document is its text, and any other
/// file is the tool's.
struct Open<'a, T> {
    tool: &'a mut T,
    documents: &'a BTreeMap<String, Document>,
    /// The name of the document where it is no file: it has no folder.
    no_folder: Option<&'a str>,
    uses: Vec<String>,
}

impl<T: Tool> Files for Open<'_, T> {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        if self.no_folder == Some(from) {
            return Err("the document is no file, and has no folder to find it from".into());
        }
        let wanted = Path::new(from).parent().unwrap_or(Path::new("")).join(path);
        let name = self.tool.known_as(&wanted);
        if !self.uses.contains(&name) {
            self.uses.push(name.clone());
        }
        match self.documents.values().find(|open| open.name == name) {
            Some(open) => Ok(Used {
                name,
                text: open.text.clone(),
            }),
            None => self.tool.used(from, path),
        }
    }
}

/// The files of a text that is read with other texts for some files: those of a name
/// that is written in another way.
struct With<'a, F> {
    files: F,
    texts: &'a HashMap<String, String>,
}

impl<F: Files> Files for With<'_, F> {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let mut used = self.files.used(from, path)?;
        if let Some(text) = self.texts.get(&used.name) {
            used.text.clone_from(text);
        }
        Ok(used)
    }
}

/// The URI of the scheme `file` for a path, with what a URI cannot hold escaped.
fn uri_of_path(path: &str) -> String {
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(byte as char);
            }
            _ => {
                let _ = write!(uri, "%{byte:02X}");
            }
        }
    }
    uri
}

/// The folders that a message names, each as a path: those of its list, or the one
/// of `rootUri` where it has no list.
fn folders_of(list: Option<&Value>, params: &Value) -> Vec<PathBuf> {
    let path = |uri: Option<&Value>| uri.and_then(text_of).and_then(path_of);
    match list {
        Some(Value::List(folders)) => {
            let mut named = Vec::new();
            for folder in folders
                .iter()
                .filter_map(|folder| path(field(folder, "uri")))
            {
                // A folder that is named twice is one folder.
                if !named.contains(&folder) {
                    named.push(folder);
                }
            }
            named
        }
        _ => path(field(params, "rootUri")).into_iter().collect(),
    }
}

/// The path of a URI of the scheme `file`, with its escapes read: of one that names
/// no machine, or this one.
fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    let path = match rest.strip_prefix("//") {
        Some(rest) => match rest.split_once('/') {
            Some(("" | "localhost", path)) => path,
            _ => return None,
        },
        // Without the two slashes a URI names no machine.
        None => rest.strip_prefix('/')?,
    };
    let mut bytes = vec![b'/'];
    let mut written = path.bytes();
    while let Some(byte) = written.next() {
        let hex = |byte: Option<u8>| (byte? as char).to_digit(16);
        let mut after = written.clone();
        match (byte, hex(after.next()), hex(after.next())) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                written = after;
            }
            _ => bytes.push(byte),
        }
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

fn position(position: Position) -> Value {
    object([("line", int(position.0)), ("character", int(position.1))])
}

fn range(start: Position, end: Position) -> Value {
    object([("start", position(start)), ("end", position(end))])
}

/// A finding as a diagnostic.
fn diagnostic(finding: &Finding, positions: &Positions) -> Value {
    let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
    let mut message = finding.message.clone();
    if let Some(hint) = &finding.hint {
        let _ = write!(message, "\nhint: {hint}");
    }
    if !finding.nearest.is_empty() {
        let _ = write!(message, "\nnearest: {}", finding.nearest.join(", "));
    }
    object([
        ("range", range(positions.at(start), positions.at(end))),
        ("severity", int(if finding.is_error() { 1 } else { 2 })),
        ("code", text(finding.code.as_str())),
        ("source", text("cotl")),
        ("message", text(message)),
    ])
}

/// A part of a text as a location: the URI of the text, and the range of the part.
fn location(file: &Text, positions: &Positions, bytes: (u32, u32)) -> Value {
    let (start, end) = (bytes.0 as usize, bytes.1 as usize);
    object([
        ("uri", text(file.uri.as_str())),
        ("range", range(positions.at(start), positions.at(end))),
    ])
}

/// The positions of the starts and the ends of parts of a text.
fn positions_at(source: &str, parts: &[(u32, u32)]) -> Positions {
    let ends = parts.iter();
    let ends = ends.flat_map(|part| [part.0 as usize, part.1 as usize]);
    Positions::of(source, ends)
}

/// A byte of a text as a person reads it: the last part of the name of the text, the
/// line and the character, each from 1.
fn place(name: &str, source: &str, byte: u32) -> String {
    let (line, character) = Positions::of(source, [byte as usize].into_iter()).at(byte as usize);
    format!("{}:{}:{}", short(name), line + 1, character + 1)
}

/// The last part of the name of a text.
fn short(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// A text of the disk as an editor holds it: without the mark that some editors put
/// at the head of a file of UTF-8, which is no character of a document.
fn as_held(mut text: String) -> String {
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    text
}

/// What is said where the folders that are open hold more than is looked through.
fn not_whole() -> String {
    let said = format!(
        "cotl: the open folders hold more than is looked through for one request ({ENTRIES} entries, {} MiB of files of cotl, {PLACES} places that files of cotl say). A file past them that names it is not seen.",
        BYTES >> 20
    );
    let params = object([("type", int(2)), ("message", text(said))]);
    notification("window/showMessage", params)
}

/// What is said where a name that other files may name is written anew, and the
/// file that gives it lies in no folder that is open: no file was looked through.
fn no_folder(name: &str) -> String {
    let said = format!(
        "cotl: {} lies in no folder that the editor has open: the name is written anew in the documents that are open, and a file that is not open and names it is not seen.",
        short(name)
    );
    let params = object([("type", int(2)), ("message", text(said))]);
    notification("window/showMessage", params)
}

/// What an action writes into a document.
struct Written {
    title: String,
    /// What it stands in the place of.
    bytes: (usize, usize),
    text: String,
    /// Whether it is the fix of the finding, and not something for the person to go on with.
    is_fix: bool,
}

impl Written {
    /// What the action of a finding writes, where it has one.
    fn by(source: &str, finding: &Finding) -> Option<Self> {
        if let Some(fix) = &finding.fix {
            let title = match fix.as_str() {
                "" => "fix: take it out".to_owned(),
                "\n" => "fix: a line feed".to_owned(),
                _ => format!("fix: {fix}"),
            };
            return Some(Self {
                title,
                bytes: (finding.bytes.0 as usize, finding.bytes.1 as usize),
                text: fix.clone(),
                is_fix: true,
            });
        }
        let missing = missing_parts(source, finding)?;
        let title = match finding.about.as_ref()?.lacks() {
            [one] => format!("add the part `{one}`"),
            all => format!("add the {} parts that are missing", all.len()),
        };
        Some(Self {
            title,
            bytes: (missing.at, missing.at),
            text: missing.text,
            is_fix: false,
        })
    }
}

/// The positions of the starts and the ends of findings.
fn positions_of<'a>(source: &str, findings: impl Iterator<Item = &'a Finding>) -> Positions {
    let ends = findings.flat_map(|finding| [finding.bytes.0 as usize, finding.bytes.1 as usize]);
    Positions::of(source, ends)
}

fn message(fields: Value) -> String {
    json::written(fields).unwrap_or_else(|| {
        // What was to be said is more than a message holds.
        format!(
            "{{\"jsonrpc\": \"2.0\", \"id\": null, \"error\": {{\"code\": {INTERNAL}, \"message\": \"the answer is more than a message holds\"}}}}"
        )
    })
}

fn answer(id: Value, result: Value) -> String {
    message(object([
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("result", result),
    ]))
}

fn error(id: Value, code: i64, why: &str) -> String {
    let error = object([("code", Value::Int(code)), ("message", text(why))]);
    message(object([
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("error", error),
    ]))
}

fn notification(method: &str, params: Value) -> String {
    message(object([
        ("jsonrpc", text("2.0")),
        ("method", text(method)),
        ("params", params),
    ]))
}

/// What a request is answered with: a result, or the code of an error and why.
type Answer = Result<Value, (i64, String)>;

fn bad_params(why: &str) -> (i64, String) {
    (BAD_PARAMS, why.to_owned())
}

/// The URI of the document that a request or a notification is about.
fn uri_of(params: &Value) -> Option<&str> {
    at(params, &["textDocument", "uri"]).and_then(text_of)
}

/// A position that a message names, as a line and a count of code units.
fn position_of(value: Option<&Value>) -> Option<(u64, u64)> {
    let value = value?;
    Some((
        count_of(field(value, "line")?)?,
        count_of(field(value, "character")?)?,
    ))
}

impl<T: Tool> Server<T> {
    /// A server before its first message.
    pub fn new(tool: T) -> Self {
        Self {
            tool,
            phase: Phase::Fresh,
            ended: None,
            documents: BTreeMap::new(),
            folders: Vec::new(),
        }
    }

    /// The status with which the server ends, once `exit` was said: 0 after a
    /// `shutdown`, and 1 otherwise.
    pub const fn ended(&self) -> Option<u8> {
        self.ended
    }

    /// Takes the body of one message, and gives the messages that are said in
    /// return, each as a body.
    pub fn take(&mut self, body: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        if self.ended.is_some() {
            return out;
        }
        let read = std::str::from_utf8(body).ok().and_then(json::read);
        let Some(message @ Value::Record(_)) = read else {
            out.push(error(Value::None, PARSE, "the body is no object of JSON"));
            return out;
        };
        let id = match field(&message, "id") {
            None => None,
            Some(id @ (Value::Int(_) | Value::Num(_) | Value::Text(_))) => Some(id.clone()),
            Some(_) => {
                let why = "the `id` of a message is a number or a text";
                out.push(error(Value::None, INVALID, why));
                return out;
            }
        };
        let method = match field(&message, "method") {
            Some(Value::Text(method)) => method.as_str(),
            Some(_) => {
                let why = "the `method` of a message is a text";
                out.push(error(id.unwrap_or_default(), INVALID, why));
                return out;
            }
            // An answer of the editor: the server asks for nothing, and passes it over.
            None if id.is_some()
                && (field(&message, "result").is_some() || field(&message, "error").is_some()) =>
            {
                return out;
            }
            None => {
                let why = "the message is no request, no notification and no response";
                out.push(error(Value::None, INVALID, why));
                return out;
            }
        };
        let nothing = Value::None;
        let params = field(&message, "params").unwrap_or(&nothing);
        match id {
            Some(id) => {
                let answered = self.request(method, params, &mut out);
                out.push(match answered {
                    Ok(result) => answer(id, result),
                    Err((code, why)) => error(id, code, &why),
                });
            }
            None => self.notification(method, params, &mut out),
        }
        out
    }

    /// Reads each document that waits to be read, and gives its diagnostics. The
    /// tool asks for this when no message waits, so that of several changes of one
    /// document the last is read.
    pub fn settle(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        if self.phase != Phase::Ready {
            return out;
        }
        let waiting = self
            .documents
            .iter()
            .filter(|(_, open)| open.read.is_none());
        let waiting: Vec<String> = waiting.map(|(uri, _)| uri.clone()).collect();
        for uri in waiting {
            self.fresh(&uri, &mut out);
        }
        out
    }

    fn request(&mut self, method: &str, params: &Value, out: &mut Vec<String>) -> Answer {
        match (self.phase, method) {
            (Phase::Fresh, "initialize") => {
                self.phase = Phase::Ready;
                self.folders = folders_of(field(params, "workspaceFolders"), params);
                Ok(capabilities())
            }
            (Phase::Fresh, _) => Err((NOT_INITIALIZED, "the server is not initialized".to_owned())),
            (Phase::Shut, _) => Err((INVALID, "the server was shut down".to_owned())),
            (Phase::Ready, "initialize") => {
                Err((INVALID, "the server is initialized already".to_owned()))
            }
            (Phase::Ready, "shutdown") => {
                self.phase = Phase::Shut;
                Ok(Value::None)
            }
            (Phase::Ready, "textDocument/codeAction") => self.fixes(params, out),
            (Phase::Ready, "textDocument/semanticTokens/full") => self.tokens(params, out),
            (Phase::Ready, "textDocument/hover") => self.hover(params, out),
            (Phase::Ready, "textDocument/completion") => self.completion(params, out),
            (Phase::Ready, "textDocument/definition") => self.definition(params, out),
            (Phase::Ready, "textDocument/references") => self.references(params, out),
            (Phase::Ready, "textDocument/prepareRename") => self.prepare(params, out),
            (Phase::Ready, "textDocument/rename") => self.rename(params, out),
            (Phase::Ready, "textDocument/formatting") => self.layout(params),
            (Phase::Ready, _) => {
                let named: String = method.chars().take(80).collect();
                Err((NO_METHOD, format!("the server does not answer `{named}`")))
            }
        }
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Vec<String>) {
        match (self.phase, method) {
            (phase, "exit") => self.ended = Some(u8::from(phase != Phase::Shut)),
            (Phase::Ready, "textDocument/didOpen") => {
                let document = field(params, "textDocument");
                let part = |name: &str| document.and_then(|document| field(document, name));
                let (Some(uri), Some(written)) = (
                    part("uri").and_then(text_of),
                    part("text").and_then(text_of),
                ) else {
                    return;
                };
                let path = path_of(uri);
                let name = match &path {
                    Some(path) => self.tool.known_as(path),
                    None => uri.to_owned(),
                };
                self.changed(&name);
                let version = part("version").and_then(count_of);
                let open = Document {
                    name,
                    path,
                    text: written.to_owned(),
                    version: version.and_then(|version| i64::try_from(version).ok()),
                    read: None,
                };
                self.documents.insert(uri.to_owned(), open);
            }
            (Phase::Ready, "textDocument/didChange") => {
                let Some(uri) = uri_of(params) else {
                    return;
                };
                // The text whole, as the last change that names no range has it.
                let changes = match field(params, "contentChanges") {
                    Some(Value::List(changes)) => changes.as_slice(),
                    _ => &[],
                };
                let whole = changes
                    .iter()
                    .rev()
                    .find_map(|change| match field(change, "range") {
                        None | Some(Value::None) => field(change, "text").and_then(text_of),
                        Some(_) => None,
                    });
                let version = at(params, &["textDocument", "version"]).and_then(count_of);
                let (Some(whole), Some(open)) = (whole, self.documents.get_mut(uri)) else {
                    return;
                };
                open.text = whole.to_owned();
                open.version = version.and_then(|version| i64::try_from(version).ok());
                open.read = None;
                let name = open.name.clone();
                self.changed(&name);
            }
            (Phase::Ready, "textDocument/didClose") => {
                let Some(uri) = uri_of(params) else {
                    return;
                };
                if let Some(closed) = self.documents.remove(uri) {
                    self.changed(&closed.name);
                    let none = Value::list(Vec::new());
                    let params = object([("uri", text(uri)), ("diagnostics", none)]);
                    out.push(notification("textDocument/publishDiagnostics", params));
                }
            }
            (Phase::Ready, "workspace/didChangeWorkspaceFolders") => {
                let of = |name: &str| folders_of(at(params, &["event", name]), &Value::None);
                let removed = of("removed");
                self.folders.retain(|folder| !removed.contains(folder));
                for added in of("added") {
                    if !self.folders.contains(&added) {
                        self.folders.push(added);
                    }
                }
            }
            // What the server does not know, and what comes before `initialize` or
            // after `shutdown`, is passed over.
            _ => {}
        }
    }

    /// The text of a file is another: each document that uses it waits to be read.
    fn changed(&mut self, name: &str) {
        for open in self.documents.values_mut() {
            let uses = |read: &Read| read.uses.iter().any(|used| used == name);
            if open.read.as_ref().is_some_and(uses) {
                open.read = None;
            }
        }
    }

    /// Reads a document that waits to be read, and says its diagnostics.
    fn fresh(&mut self, uri: &str, out: &mut Vec<String>) {
        let Some(open) = self.documents.get(uri) else {
            return;
        };
        if open.read.is_some() {
            return;
        }
        let (host, refused) = self.tool.host(open.path.as_deref(), &open.text);
        let mut files = Open {
            tool: &mut self.tool,
            documents: &self.documents,
            no_folder: open.path.is_none().then_some(open.name.as_str()),
            uses: Vec::new(),
        };
        let findings = match refused {
            Some(finding) => vec![*finding],
            None => cotl_core::check_file(&open.name, &open.text, &host, &mut files),
        };
        let uses = files.uses;
        let positions = positions_of(&open.text, findings.iter());
        let diagnostics = findings
            .iter()
            .map(|finding| diagnostic(finding, &positions));
        let diagnostics = Value::list(diagnostics.collect());
        let params = match open.version {
            Some(version) => object([
                ("uri", text(uri)),
                ("version", Value::Int(version)),
                ("diagnostics", diagnostics),
            ]),
            None => object([("uri", text(uri)), ("diagnostics", diagnostics)]),
        };
        out.push(notification("textDocument/publishDiagnostics", params));
        let read = Read {
            findings,
            host,
            uses,
            marks: None,
        };
        if let Some(open) = self.documents.get_mut(uri) {
            open.read = Some(read);
        }
    }

    /// The document of a request, read, and with its marks where they are asked for.
    /// Nothing where the editor has no such document open.
    fn document(
        &mut self,
        params: &Value,
        marks: bool,
        out: &mut Vec<String>,
    ) -> Result<Option<(&Document, &Read)>, (i64, String)> {
        let uri = uri_of(params).ok_or_else(|| bad_params("the request names no document"))?;
        self.fresh(uri, out);
        let Some(open) = self.documents.get_mut(uri) else {
            return Ok(None);
        };
        if let Some(read) = &mut open.read
            && marks
            && read.marks.is_none()
        {
            read.marks = Some(cotl_core::tools::marks(&open.text, &read.host));
        }
        Ok(open.read.as_ref().map(|read| (&*open, read)))
    }

    /// `textDocument/codeAction`: the fixes of the findings that touch a range.
    fn fixes(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let asked = field(params, "range");
        let start = position_of(asked.and_then(|range| field(range, "start")));
        let end = position_of(asked.and_then(|range| field(range, "end")));
        let (Some(start), Some(end)) = (start, end) else {
            return Err(bad_params("the request names no range"));
        };
        let uri = uri_of(params).map(str::to_owned);
        let Some((open, read)) = self.document(params, false, out)? else {
            return Ok(Value::list(Vec::new()));
        };
        let (start, end) = (
            lines::offset(&open.text, start),
            lines::offset(&open.text, end),
        );
        let touched = |finding: &&Finding| {
            finding.bytes.0 as usize <= end && start <= finding.bytes.1 as usize
        };
        let touched = read.findings.iter().filter(touched);
        let all: Vec<(&Finding, Written)> = touched
            .filter_map(|finding| Some((finding, Written::by(&open.text, finding)?)))
            .collect();
        let ends = all.iter().flat_map(|(finding, written)| {
            let (from, to) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
            [from, to, written.bytes.0, written.bytes.1]
        });
        let positions = Positions::of(&open.text, ends);
        let uri = uri.unwrap_or_default();
        let actions = all.iter().map(|(finding, written)| {
            let (from, to) = written.bytes;
            let edit = object([
                ("range", range(positions.at(from), positions.at(to))),
                ("newText", text(written.text.as_str())),
            ]);
            let changes = object([(uri.as_str(), Value::list(vec![edit]))]);
            object([
                ("title", text(written.title.as_str())),
                ("kind", text("quickfix")),
                (
                    "diagnostics",
                    Value::list(vec![diagnostic(finding, &positions)]),
                ),
                ("isPreferred", bool(written.is_fix && finding.is_error())),
                ("edit", object([("changes", changes)])),
            ])
        });
        Ok(Value::list(actions.collect()))
    }

    /// `textDocument/semanticTokens/full`: the marks of the document.
    fn tokens(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let data = match self.document(params, true, out)? {
            Some((open, read)) => {
                let marks = read.marks.as_ref().map_or(&[][..], |marks| &marks.marks);
                tokens::data(&open.text, marks)
            }
            None => Vec::new(),
        };
        let data = data.into_iter().map(int).collect();
        Ok(object([("data", Value::list(data))]))
    }

    /// `textDocument/hover`: what is told of the name at a position.
    fn hover(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some(asked) = position_of(field(params, "position")) else {
            return Err(bad_params("the request names no position"));
        };
        let Some((open, read)) = self.document(params, true, out)? else {
            return Ok(Value::None);
        };
        let Some(marks) = &read.marks else {
            return Ok(Value::None);
        };
        let offset = lines::offset(&open.text, asked);
        let Some(mark) = answers::mark_at(marks, offset) else {
            return Ok(Value::None);
        };
        let Some(shown) = answers::hover(&open.text, marks, &read.host, mark) else {
            return Ok(Value::None);
        };
        let ends = [mark.bytes.0 as usize, mark.bytes.1 as usize];
        let positions = Positions::of(&open.text, ends.into_iter());
        let contents = object([("kind", text("markdown")), ("value", text(shown))]);
        Ok(object([
            ("contents", contents),
            ("range", range(positions.at(ends[0]), positions.at(ends[1]))),
        ]))
    }

    /// `textDocument/completion`: the names that may be written at a position.
    fn completion(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some(asked) = position_of(field(params, "position")) else {
            return Err(bad_params("the request names no position"));
        };
        let Some((open, read)) = self.document(params, true, out)? else {
            return Ok(Value::list(Vec::new()));
        };
        let Some(marks) = &read.marks else {
            return Ok(Value::list(Vec::new()));
        };
        let offset = lines::offset(&open.text, asked);
        let offers = answers::offers(&open.text, marks, &read.host, offset);
        let items = offers.into_iter().map(|offer| match offer.detail {
            Some(detail) => object([
                ("label", text(offer.label)),
                ("kind", int(offer.kind)),
                ("detail", text(detail)),
            ]),
            None => object([("label", text(offer.label)), ("kind", int(offer.kind))]),
        });
        Ok(Value::list(items.collect()))
    }

    /// The document of a request that names a position, as a text that is looked
    /// through for names, and the byte of the position. Nothing where the editor has
    /// no such document open.
    fn asked(&mut self, params: &Value, out: &mut Vec<String>) -> Asked<(Rc<Looked>, usize)> {
        let Some(asked) = position_of(field(params, "position")) else {
            return Err(bad_params("the request names no position"));
        };
        let uri = uri_of(params).unwrap_or_default().to_owned();
        let Some((open, read)) = self.document(params, true, out)? else {
            return Ok(None);
        };
        let of = Text {
            name: open.name.clone(),
            uri,
            text: open.text.clone(),
            host: Rc::clone(&read.host),
        };
        let marks = read.marks.clone().unwrap_or_default();
        let offset = lines::offset(&of.text, asked);
        Ok(Some((Rc::new(Looked::with(Rc::new(of), marks)), offset)))
    }

    /// The URI of a file that is no document, by the name under which it is known:
    /// under a folder that the editor has open, the path below that folder as the
    /// editor named it, so that a folder that is reached through a link has its
    /// files where the editor has them.
    fn uri_of_file(&self, name: &str) -> String {
        let below = self.folders.iter().find_map(|folder| {
            let known = self.tool.known_as(folder);
            let rest = name.strip_prefix(&known)?;
            let rest = rest.strip_prefix('/')?;
            Some(folder.join(rest))
        });
        match below {
            Some(path) => uri_of_path(&path.to_string_lossy()),
            None => uri_of_path(name),
        }
    }

    /// A text that is no document of the request, with its marks at the place of a
    /// host. Its URI is the one of the document that it is, where one is open.
    fn text_as(&self, name: String, text: String, host: &Rc<Host>) -> Rc<Looked> {
        let open = self.documents.iter().find(|(_, open)| open.name == name);
        let (uri, text) = match open {
            Some((uri, _)) => (uri.clone(), text),
            None => (self.uri_of_file(&name), as_held(text)),
        };
        let host = Rc::clone(host);
        Rc::new(Looked::marked(Text {
            name,
            uri,
            text,
            host,
        }))
    }

    /// The file that a text uses by a path, read at the place of that text.
    fn used_by(&mut self, from: &Looked, path: &str) -> Option<Rc<Looked>> {
        let is_from = |open: &&Document| open.name == from.name && open.path.is_none();
        let no_folder = self.documents.values().find(is_from);
        let mut files = Open {
            tool: &mut self.tool,
            documents: &self.documents,
            no_folder: no_folder.map(|open| open.name.as_str()),
            uses: Vec::new(),
        };
        let used = files.used(&from.name, path).ok()?;
        Some(self.text_as(used.name, used.text, &from.host))
    }

    /// Where the name of a mark of a text is given: the text that gives it, which is
    /// that text or a file that it uses, and the byte at which it does.
    fn given(&mut self, from: &Rc<Looked>, mark: &Mark) -> Option<(Rc<Looked>, u32)> {
        match mark.given_at? {
            GivenAt::Here(byte) => Some((Rc::clone(from), byte)),
            GivenAt::Item { file } | GivenAt::Parameter { file, .. } => {
                let path = from.used_at(file)?.to_owned();
                let used = self.used_by(from, &path)?;
                let byte = names::given_in(&used, from, mark)?;
                Some((used, byte))
            }
        }
    }

    /// The name at the position of a request: its document, its mark, the text that
    /// gives it and the byte at which it does. Nothing where no name that a file
    /// gives stands there.
    fn name_at(
        &mut self,
        params: &Value,
        out: &mut Vec<String>,
    ) -> Asked<(Rc<Looked>, Mark, Rc<Looked>, u32)> {
        let Some((looked, offset)) = self.asked(params, out)? else {
            return Ok(None);
        };
        let Some(mark) = answers::name_at(&looked.marks, offset) else {
            return Ok(None);
        };
        let given = self.given(&looked, &mark);
        Ok(given.map(|(file, byte)| (looked, mark, file, byte)))
    }

    /// Whether the path of a `use` of a text names a file.
    fn names_file(&self, user: &str, path: &str, file: &str) -> bool {
        let folder = Path::new(user).parent().unwrap_or(Path::new(""));
        self.tool.known_as(&folder.join(path)) == file
    }

    /// The texts that use a file, each with its places that name what the file gives
    /// at a byte, in their order, which may be none: of the other documents that are
    /// open, and of the files of cotl in the folders that the editor has open, the
    /// nearest to the top first. With them, whether all of those folders were looked
    /// through.
    ///
    /// A text is marked to find its places, and its marks are let go before the next
    /// is read: the marks of all that one request may read would be some ten times
    /// their texts, held at once.
    ///
    /// A file of a folder is read at the place that its own line says, as it is when
    /// it is open (RFC 0017, "The language: a file that says its place"), and not at
    /// the place of the text that gives the name: a file of more bytes than that
    /// text's place takes may be one of its own place.
    fn others(&mut self, file: &Looked, byte: u32, out: &mut Vec<String>) -> (Vec<Named>, bool) {
        let mut found = Vec::new();
        let mut seen: HashSet<String> = HashSet::from_iter([file.name.clone()]);
        let open: Vec<String> = self.documents.keys().cloned().collect();
        for uri in open {
            self.fresh(&uri, out);
            let Some(open) = self.documents.get_mut(&uri) else {
                continue;
            };
            // A document that is no file has no folder, and uses no file. And a text
            // that uses a file writes `use`.
            let uses = open.path.is_some() && open.text.contains("use");
            let Some(read) = &mut open.read else {
                continue;
            };
            if !seen.insert(open.name.clone()) || !uses {
                continue;
            }
            let marks = read
                .marks
                .get_or_insert_with(|| cotl_core::tools::marks(&open.text, &read.host));
            let of = Text {
                name: open.name.clone(),
                uri,
                text: open.text.clone(),
                host: Rc::clone(&read.host),
            };
            let looked = Looked::with(Rc::new(of), marks.clone());
            self.named_by(looked, file, byte, &mut found);
        }
        let (mut entries, mut bytes) = (ENTRIES, BYTES);
        let mut places: HashMap<Line, Rc<Host>> = HashMap::default();
        let mut folders: VecDeque<PathBuf> = self.folders.iter().cloned().collect();
        while let Some(folder) = folders.pop_front() {
            let mut held = self.tool.entries(&folder, entries);
            held.truncate(entries);
            entries -= held.len();
            held.sort();
            // A folder that says that it is a cache holds nothing that a person
            // wrote. One that the editor has open is looked through all the same.
            let tagged = held.contains(&(TAG.to_owned(), false)) && !self.folders.contains(&folder);
            if tagged && self.is_cache(&folder) {
                held.clear();
            }
            for (name, is_folder) in held {
                // What a name with a dot first holds is not a person's to write.
                if name.starts_with('.') {
                    continue;
                }
                let path = folder.join(&name);
                if is_folder {
                    if name != PACKAGES {
                        folders.push_back(path);
                    }
                    continue;
                }
                if !name.ends_with(ENDING) || !seen.insert(self.tool.known_as(&path)) {
                    continue;
                }
                // What a place takes of a file is known once the file is read: one
                // of more bytes than a request reads in all is none of any document.
                let Some(text) = self.tool.text(&path, BYTES) else {
                    continue;
                };
                if text.len() as u64 > bytes {
                    return (found, false);
                }
                bytes -= text.len() as u64;
                if text.contains("use") {
                    let name = self.tool.known_as(&path);
                    let Some(host) = self.place_of(&folder, &path, &text, &mut places) else {
                        return (found, false);
                    };
                    // The file under the folder as the editor named it, by whatever
                    // links that path goes.
                    let uri = uri_of_path(&path.to_string_lossy());
                    let text = as_held(text);
                    let looked = Looked::marked(Text {
                        name,
                        uri,
                        text,
                        host,
                    });
                    self.named_by(looked, file, byte, &mut found);
                }
            }
            if entries == 0 {
                return (found, false);
            }
        }
        (found, true)
    }

    /// The host at whose place a file of a folder is read: the one of its own line,
    /// as [`Tool::host`] gives it. The host of what a line names is asked for once
    /// in a request and is in `places` after that, so that a folder of files that
    /// name the file of one place has that file read once. Nothing where `places`
    /// holds as many as one request builds.
    fn place_of(
        &mut self,
        folder: &Path,
        path: &Path,
        text: &str,
        places: &mut HashMap<Line, Rc<Host>>,
    ) -> Option<Rc<Host>> {
        let line = cotl_core::said(text).map_or_else(Line::new, |said| {
            let file = |part: &Part| self.tool.known_as(&folder.join(&part.text));
            let place = match &said.place {
                SaidPlace::Name(name) => format!("place {}", name.text),
                SaidPlace::File(path) => format!("place of {}", file(path)),
            };
            let packs = said.packs.iter().map(|pack| format!("pack {}", file(pack)));
            let lines = said.lines.iter().map(|name| format!("lines {}", name.text));
            std::iter::once(place).chain(packs).chain(lines).collect()
        });
        if let Some(host) = places.get(&line) {
            return Some(Rc::clone(host));
        }
        if places.len() == PLACES {
            return None;
        }
        // A line that cannot be taken leaves the file at the tool's own place, as
        // it leaves a document.
        let (host, _) = self.tool.host(Some(path), text);
        places.insert(line, Rc::clone(&host));
        Some(host)
    }

    /// Whether a text is a file under a folder that the editor has open, where the
    /// files that use it are looked for. A document that is no file has no folder,
    /// and no file uses it.
    fn in_open_folder(&self, name: &str) -> bool {
        let no_file = |open: &Document| open.name == name && open.path.is_none();
        let under = |folder: &PathBuf| Path::new(name).starts_with(self.tool.known_as(folder));
        self.documents.values().any(no_file) || self.folders.iter().any(under)
    }

    /// Whether the file of a folder that is named as the tag of a cache begins as
    /// such a tag does.
    fn is_cache(&mut self, folder: &Path) -> bool {
        let tag = self.tool.text(&folder.join(TAG), 4096);
        tag.is_some_and(|tag| tag.starts_with(SIGNATURE))
    }

    /// Adds a text to those that use a file, where it does: the text, without its
    /// marks, and its places that name what the file gives at a byte.
    fn named_by(&self, user: Looked, file: &Looked, byte: u32, found: &mut Vec<Named>) {
        let is_file = |path: &str| self.names_file(&user.name, path, &file.name);
        if let Some(places) = names::uses_from(&user, file, byte, is_file) {
            found.push((user.of, places));
        }
    }

    /// The places that name what a text gives at a byte, each text with its places
    /// in their order, and the text that gives the name first: in that text, and,
    /// where a file that uses it may name it, in the texts that use it, of which
    /// some may have no such place. With them, whether all that is open was looked
    /// through.
    fn uses(&mut self, file: &Looked, byte: u32, out: &mut Vec<String>) -> (Vec<Named>, bool) {
        let mut found = vec![(Rc::clone(&file.of), names::uses_here(file, byte))];
        if !names::taken_by_others(file, byte) {
            return (found, true);
        }
        let (others, whole) = self.others(file, byte, out);
        found.extend(others);
        (found, whole)
    }

    /// `textDocument/definition`: where the name at a position is given.
    fn definition(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some((looked, offset)) = self.asked(params, out)? else {
            return Ok(Value::None);
        };
        // The path of a `use` is the file that it names.
        if let Some(path) = looked.path_at(offset).map(str::to_owned) {
            let Some(file) = self.used_by(&looked, &path) else {
                return Ok(Value::None);
            };
            return Ok(location(&file, &positions_at("", &[]), (0, 0)));
        }
        let Some(mark) = answers::name_at(&looked.marks, offset) else {
            return Ok(Value::None);
        };
        let Some((file, byte)) = self.given(&looked, &mark) else {
            return Ok(Value::None);
        };
        let Some(gives) = file.mark_from(byte).map(|mark| mark.bytes) else {
            return Ok(Value::None);
        };
        Ok(location(&file, &positions_at(&file.text, &[gives]), gives))
    }

    /// `textDocument/references`: the places that name what the name at a position
    /// names.
    fn references(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some((_, _, file, byte)) = self.name_at(params, out)? else {
            return Ok(Value::list(Vec::new()));
        };
        let declared = !is_no(at(params, &["context", "includeDeclaration"]));
        let (found, whole) = self.uses(&file, byte, out);
        if !whole {
            out.push(not_whole());
        }
        let mut locations = Vec::new();
        for (looked, places) in &found {
            let positions = positions_at(&looked.text, places);
            let gives = |place: &&(u32, u32)| Rc::ptr_eq(looked, &file.of) && place.0 == byte;
            let places = places.iter().filter(|place| declared || !gives(place));
            locations.extend(places.map(|place| location(looked, &positions, *place)));
        }
        Ok(Value::list(locations))
    }

    /// `textDocument/formatting`: the document in the one layout of the language
    /// (RFC 0021), as one edit of the lines that the layout writes in another way.
    ///
    /// No edit where the document is in the layout, where the grammar refuses it, and
    /// where the editor has no such document open. What the request says of tabs and
    /// of spaces is not read: the layout is one. The document is not read for it, and
    /// no file that it uses.
    fn layout(&self, params: &Value) -> Answer {
        let uri = uri_of(params).ok_or_else(|| bad_params("the request names no document"))?;
        let Some(open) = self.documents.get(uri) else {
            return Ok(Value::list(Vec::new()));
        };
        let anew = match cotl_core::laid_out(&open.text) {
            Ok(anew) => anew,
            Err(LayoutError::Refused(_)) => return Ok(Value::list(Vec::new())),
            Err(LayoutError::TooLong) => {
                let why = "the layout of the document is over the limit of a file: its lines stand many levels in";
                return Err((REQUEST_FAILED, why.to_owned()));
            }
            Err(_) => {
                let why = "what was laid out does not read as the document reads: a fault of cotl, and the document is left as it is";
                return Err((INTERNAL, why.to_owned()));
            }
        };
        let Some((from, to, with)) = lines::apart(&open.text, &anew) else {
            return Ok(Value::list(Vec::new()));
        };
        let positions = Positions::of(&open.text, [from, to].into_iter());
        let edit = object([
            ("range", range(positions.at(from), positions.at(to))),
            ("newText", text(with)),
        ]);
        Ok(Value::list(vec![edit]))
    }

    /// `textDocument/prepareRename`: the name at a position, where a file gives it.
    fn prepare(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some((looked, mark, ..)) = self.name_at(params, out)? else {
            return Ok(Value::None);
        };
        let positions = positions_at(&looked.text, &[mark.bytes]);
        let (start, end) = (mark.bytes.0 as usize, mark.bytes.1 as usize);
        Ok(object([
            ("range", range(positions.at(start), positions.at(end))),
            ("placeholder", text(looked.written(mark.bytes))),
        ]))
    }

    /// `textDocument/rename`: the edits that write the name at a position in another
    /// way, wherever it is named.
    fn rename(&mut self, params: &Value, out: &mut Vec<String>) -> Answer {
        let Some(new) = field(params, "newName").and_then(text_of) else {
            return Err(bad_params("the request names no new name"));
        };
        let Some((_, _, file, byte)) = self.name_at(params, out)? else {
            let why = "no name that a file gives stands there";
            return Err((REQUEST_FAILED, why.to_owned()));
        };
        if !cotl_core::is_word(new) {
            let shown: String = new.chars().take(80).collect();
            let why = format!(
                "`{shown}` is no name: a name is written with the letters a to z, digits and `_`, and no digit first"
            );
            return Err((REQUEST_FAILED, why));
        }
        let gives = file.mark_from(byte).map(|mark| mark.bytes);
        if gives.is_some_and(|gives| file.written(gives) == new) {
            return Ok(object([("changes", object([]))]));
        }
        let (found, whole) = self.uses(&file, byte, out);
        if !whole {
            out.push(not_whole());
        }
        self.reads_as_before(&file, &found, byte, new)
            .map_err(|why| (REQUEST_FAILED, why))?;
        // The edits are those of the open documents where no folder was looked
        // through for the file: a file beside it that names the name keeps the old.
        if names::taken_by_others(&file, byte) && !self.in_open_folder(&file.name) {
            out.push(no_folder(&file.name));
        }
        let changed = found.iter().filter(|(_, places)| !places.is_empty());
        let changes = changed.map(|(looked, places)| {
            let positions = positions_at(&looked.text, places);
            let edits = places.iter().map(|place| {
                let (start, end) = (place.0 as usize, place.1 as usize);
                object([
                    ("range", range(positions.at(start), positions.at(end))),
                    ("newText", text(new)),
                ])
            });
            (looked.uri.clone(), Value::list(edits.collect()))
        });
        Ok(object([("changes", object_of(changes))]))
    }

    /// Whether texts read as before once the places that name one thing are written
    /// as a new name. Of each text that changes: it has the marks that it had, each
    /// given where it was, and the findings that it had. Of the text that gives the
    /// name: the places that name it are those that did. Of each text that uses that
    /// one, changed or not: each place that names something of it names what it
    /// named. Otherwise, why not. The first text is `file`, the one that gives the
    /// name, at `byte`.
    ///
    /// The marks of `file` are held. Those of the texts that use it were let go
    /// when their places were found, and are found again here, a text at a time.
    fn reads_as_before(
        &mut self,
        file: &Looked,
        found: &[Named],
        byte: u32,
        new: &str,
    ) -> Result<(), String> {
        let len = new.len() as u32;
        let shown: String = new.chars().take(80).collect();
        let cannot = |why: String| format!("`{shown}` cannot be the name: {why}");
        // No text is written that is longer than a file may be.
        for (of, places) in found {
            let most = of.host.place().limits().file;
            if names::len_renamed(&of.text, places, new) > most {
                return Err(cannot(format!(
                    "with it, {} is longer than the {most} bytes that are read of a file",
                    short(&of.name)
                )));
            }
        }
        let changed = found.iter().filter(|(_, places)| !places.is_empty());
        let renamed =
            |(of, places): &Named| (of.name.clone(), names::renamed(&of.text, places, new));
        let texts: HashMap<String, String> = changed.map(renamed).collect();
        let none = HashMap::default();
        // The text that gives the name, as it reads with the new name, and how its
        // bytes moved.
        let mut gives: Option<(Looked, Moves<'_>)> = None;
        for (of, places) in found {
            let moves = Moves::new(places, len);
            let again;
            let before = match gives {
                None => file,
                Some(_) => {
                    again = Looked::marked_of(Rc::clone(of));
                    &again
                }
            };
            if !before.marks.whole {
                return Err(format!(
                    "no name is written in another way while {} has an error of the grammar: a name in the part that was given up would not be seen",
                    short(&of.name)
                ));
            }
            let after = texts.get(&of.name).map(|text| {
                Looked::marked(Text {
                    name: of.name.clone(),
                    uri: of.uri.clone(),
                    text: text.clone(),
                    host: Rc::clone(&of.host),
                })
            });
            if let Some(after) = &after {
                if let Err(byte) = names::same_marks(&before.marks, &moves, &after.marks) {
                    let at = place(&after.name, &after.text, byte);
                    return Err(cannot(format!("with it, {at} reads in another way")));
                }
                let was = self.findings(&of.name, &of.text, &none);
                let now = self.findings(&of.name, &after.text, &texts);
                match names::same_findings(&was, &moves, &now) {
                    Ok(()) => {}
                    Err(Other::New(finding)) => {
                        let at = place(&after.name, &after.text, finding.bytes.0);
                        return Err(cannot(format!("{at}: {}", finding.message)));
                    }
                    Err(Other::Gone(finding)) => {
                        let at = place(&of.name, &of.text, finding.bytes.0);
                        let gone = &finding.message;
                        return Err(cannot(format!(
                            "with it, this is found no more at {at}: {gone}"
                        )));
                    }
                }
            }
            let Some((file_after, file_moves)) = &gives else {
                // The text that gives the name: the place that gives it is one of
                // its places, so it is among those that change.
                let Some(after) = after else {
                    return Err("no name that a file gives stands there".to_owned());
                };
                let then: Vec<(u32, u32)> = places.iter().map(|part| moves.part(*part)).collect();
                let now = names::uses_here(&after, moves.to(byte));
                if now != then {
                    let differ = now.iter().zip(&then).find(|(is, was)| is != was);
                    let other = match differ {
                        Some((is, was)) => is.0.min(was.0),
                        None => now
                            .get(then.len())
                            .or(then.get(now.len()))
                            .map_or(0, |at| at.0),
                    };
                    let at = place(&after.name, &after.text, other);
                    return Err(cannot(format!("with it, {at} names something else")));
                }
                gives = Some((after, moves));
                continue;
            };
            let is = after.as_ref().unwrap_or(before);
            let is_file = |path: &str| self.names_file(&of.name, path, &file.name);
            let named =
                names::names_as_before((before, is), (file, file_after), file_moves, is_file);
            if let Err(other) = named {
                let at = place(&is.name, &is.text, other);
                return Err(cannot(format!("with it, {at} names something else")));
            }
        }
        Ok(())
    }

    /// The findings of a text as `cotl check` has them for a file of its name, with
    /// other texts for some of the files that it uses.
    fn findings(
        &mut self,
        name: &str,
        source: &str,
        texts: &HashMap<String, String>,
    ) -> Vec<Finding> {
        let open = self.documents.values().find(|open| open.name == name);
        let path = match open {
            Some(open) => open.path.clone(),
            None => Some(PathBuf::from(name)),
        };
        let (host, refused) = self.tool.host(path.as_deref(), source);
        if let Some(finding) = refused {
            return vec![*finding];
        }
        let files = Open {
            tool: &mut self.tool,
            documents: &self.documents,
            no_folder: path.is_none().then_some(name),
            uses: Vec::new(),
        };
        cotl_core::check_file(name, source, &host, &mut With { files, texts })
    }
}

/// The answer to `initialize`: what the server can do.
fn capabilities() -> Value {
    let legend = object([
        ("tokenTypes", texts(&TYPES)),
        ("tokenModifiers", texts(&MODIFIERS)),
    ]);
    let folders = object([
        ("supported", bool(true)),
        ("changeNotifications", bool(true)),
    ]);
    let capabilities = object([
        ("positionEncoding", text("utf-16")),
        (
            "textDocumentSync",
            object([("openClose", bool(true)), ("change", int(1))]),
        ),
        (
            "codeActionProvider",
            object([("codeActionKinds", texts(&["quickfix"]))]),
        ),
        ("hoverProvider", bool(true)),
        (
            "completionProvider",
            object([("triggerCharacters", texts(&["."]))]),
        ),
        (
            "semanticTokensProvider",
            object([("legend", legend), ("full", bool(true))]),
        ),
        ("definitionProvider", bool(true)),
        ("referencesProvider", bool(true)),
        ("renameProvider", object([("prepareProvider", bool(true))])),
        ("documentFormattingProvider", bool(true)),
        ("workspace", object([("workspaceFolders", folders)])),
    ]);
    let info = object([
        ("name", text("cotl")),
        ("version", text(env!("CARGO_PKG_VERSION"))),
    ]);
    object([("capabilities", capabilities), ("serverInfo", info)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_of_a_uri() {
        let path = |uri: &str| path_of(uri).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(path("file:///w/a.cotl").as_deref(), Some("/w/a.cotl"));
        assert_eq!(
            path("file://localhost/w/a.cotl").as_deref(),
            Some("/w/a.cotl")
        );
        assert_eq!(
            path("file:///w/a%20b/%E4%B8%AD.cotl").as_deref(),
            Some("/w/a b/中.cotl")
        );
        // An escape that is none is as it is written.
        assert_eq!(
            path("file:///w/100%/%zz%4").as_deref(),
            Some("/w/100%/%zz%4")
        );
        assert_eq!(path("file://other/w/a.cotl"), None);
        assert_eq!(path("untitled:Untitled-1"), None);
        assert_eq!(path("file:///w/%FF"), None);
        // And back: what a URI cannot hold is escaped.
        for of in ["/w/a.cotl", "/w/a b/中.cotl", "/w/100%/#?&=+.cotl"] {
            assert_eq!(path(&uri_of_path(of)).as_deref(), Some(of));
        }
        assert_eq!(uri_of_path("/w/a b/é.cotl"), "file:///w/a%20b/%C3%A9.cotl");
    }
}

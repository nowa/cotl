//! Sessions with the server, message by message, with a tool that holds its files in
//! memory (RFC 0020).

#![expect(
    clippy::disallowed_types,
    reason = "the tables of a test's own host: the fuzzer runs none of them"
)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use cotl_core::{Files, Finding, Host, Pack, Place, SaidPlace, UseError, Used};
use cotl_lsp::{Server, Tool};

/// A tool whose disk is a table, and whose place is the desk: the one of the file of
/// the table that the line of a document names, and its own otherwise.
#[derive(Debug)]
struct Held {
    files: HashMap<String, String>,
    asked: Rc<RefCell<Asked>>,
}

/// What a server asked of the folders of its tool: how many folders it had listed,
/// the files that it read for no `use`, and how many hosts it asked for.
#[derive(Debug, Default)]
struct Asked {
    listed: usize,
    read: Vec<String>,
    hosts: usize,
}

/// The place of the tool where a document names no file of one.
const DESK: &str = r#"{"place": "desk", "level": 3, "packs": ["desk"], "keeps": true}"#;

/// A path without its `.` and `..`, as the disk would know the file.
fn known(path: &Path) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.to_str().unwrap_or_default().split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

impl Files for Held {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let wanted = Path::new(from).parent().unwrap_or(Path::new("")).join(path);
        let name = known(&wanted);
        match self.files.get(&name) {
            Some(text) => Ok(Used {
                name,
                text: text.clone(),
            }),
            None => Err("no such file".into()),
        }
    }
}

impl Tool for Held {
    fn host(&mut self, path: Option<&Path>, source: &str) -> (Rc<Host>, Option<Box<Finding>>) {
        self.asked.borrow_mut().hosts += 1;
        let named = cotl_core::said(source).and_then(|said| match (said.place, path) {
            (SaidPlace::File(of), Some(path)) => {
                let folder = path.parent().unwrap_or(Path::new(""));
                self.files.get(&known(&folder.join(&of.text))).cloned()
            }
            _ => None,
        });
        let pack = Pack::from_json(
            r#"{"pack": "desk", "version": 1,
                "facts": [
                  {"name": "desk.now", "description": "The time on the desk.", "type": {"type": "string"}},
                  {"name": "desk.var.*", "description": "A variable of the desk.", "type": {"type": "string"}}
                ],
                "actions": [
                  {"name": "desk.say", "description": "Says a text.", "main": "text",
                   "params": {"type": "object", "properties": {"text": {"type": "string"}, "loud": {"type": "boolean"}},
                              "required": ["text"]}},
                  {"name": "desk.lamp.on", "description": "Turns the lamp on."}
                ],
                "events": [
                  {"name": "knock", "description": "Someone knocks."}
                ]}"#,
        )
        .expect("a pack");
        let place = Place::from_json(named.as_deref().unwrap_or(DESK)).expect("a place");
        (Rc::new(Host::new(place, vec![pack]).expect("a host")), None)
    }

    fn known_as(&self, path: &Path) -> String {
        known(path)
    }

    fn entries(&mut self, folder: &Path, most: usize) -> Vec<(String, bool)> {
        let mut held: HashSet<(String, bool)> = HashSet::new();
        for name in self.files.keys() {
            let Ok(below) = Path::new(name).strip_prefix(folder) else {
                continue;
            };
            let mut parts = below.components();
            let Some(first) = parts.next() else {
                continue;
            };
            let entry = (
                first.as_os_str().to_string_lossy().into_owned(),
                parts.next().is_some(),
            );
            held.insert(entry);
        }
        self.asked.borrow_mut().listed += 1;
        held.into_iter().take(most).collect()
    }

    fn text(&mut self, path: &Path, most: u64) -> Option<String> {
        let name = path.to_string_lossy().into_owned();
        let text = self.files.get(&name)?;
        self.asked.borrow_mut().read.push(name);
        (text.len() as u64 <= most).then(|| text.clone())
    }
}

struct Session(Server<Held>, Rc<RefCell<Asked>>);

impl Session {
    fn new(files: &[(&str, &str)]) -> Self {
        let files = files.iter();
        let files = files.map(|(name, text)| ((*name).to_owned(), (*text).to_owned()));
        let asked = Rc::new(RefCell::new(Asked::default()));
        let held = Held {
            files: files.collect(),
            asked: Rc::clone(&asked),
        };
        Self(Server::new(held), asked)
    }

    /// A session after `initialize`.
    fn ready(files: &[(&str, &str)]) -> Self {
        let mut session = Self::new(files);
        let said =
            session.say(r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}"#);
        assert_eq!(said.len(), 1);
        assert_eq!(
            session.say(r#"{"jsonrpc": "2.0", "method": "initialized", "params": {}}"#),
            [""; 0]
        );
        session
    }

    /// What the server says to one message.
    fn say(&mut self, body: &str) -> Vec<String> {
        self.0.take(body.as_bytes())
    }

    fn open(&mut self, uri: &str, version: u32, text: &str) -> Vec<String> {
        let text = text
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
        self.say(&format!(
            r#"{{"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {{"textDocument": {{"uri": "{uri}", "languageId": "cotl", "version": {version}, "text": "{text}"}}}}}}"#
        ))
    }

    fn change(&mut self, uri: &str, version: u32, text: &str) -> Vec<String> {
        let text = text
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r");
        self.say(&format!(
            r#"{{"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {{"textDocument": {{"uri": "{uri}", "version": {version}}}, "contentChanges": [{{"text": "{text}"}}]}}}}"#
        ))
    }

    /// The answer to a request about a place of a document.
    fn ask(&mut self, method: &str, uri: &str, line: u32, character: u32) -> String {
        let mut said = self.say(&format!(
            r#"{{"jsonrpc": "2.0", "id": 7, "method": "textDocument/{method}", "params": {{"textDocument": {{"uri": "{uri}"}}, "position": {{"line": {line}, "character": {character}}}, "range": {{"start": {{"line": {line}, "character": {character}}}, "end": {{"line": {line}, "character": {character}}}}}, "context": {{"diagnostics": []}}}}}}"#
        ));
        said.pop().expect("an answer")
    }
}

const A: &str = "file:///w/a.cotl";

/// The diagnostics that the server publishes for a document, as the text of their
/// list, and the version beside them.
fn published(said: &str, uri: &str) -> String {
    let head = format!(
        r#"{{"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {{"uri": "{uri}", "#
    );
    let rest = said.strip_prefix(&head).unwrap_or_else(|| panic!("{said}"));
    rest.strip_suffix("}}")
        .expect("the end of a message")
        .to_owned()
}

/// The session of RFC 0020, "Examples and test vectors".
#[test]
fn the_session_of_the_rfc() {
    let mut session = Session::new(&[]);
    let said = session.say(
        r#"{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}"#,
    );
    let capabilities = concat!(
        r#"{"positionEncoding": "utf-16", "textDocumentSync": {"openClose": true, "change": 1}, "#,
        r#""codeActionProvider": {"codeActionKinds": ["quickfix"]}, "hoverProvider": true, "#,
        r#""completionProvider": {"triggerCharacters": ["."]}, "semanticTokensProvider": {"legend": {"#,
        r#""tokenTypes": ["comment", "string", "regexp", "number", "operator", "keyword", "function", "method", "variable", "parameter", "property", "event", "namespace", "type"], "#,
        r#""tokenModifiers": ["declaration", "readonly", "defaultLibrary"]}, "full": true}, "#,
        r#""definitionProvider": true, "referencesProvider": true, "renameProvider": {"prepareProvider": true}, "#,
        r#""documentFormattingProvider": true, "#,
        r#""workspace": {"workspaceFolders": {"supported": true, "changeNotifications": true}}}"#
    );
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        said,
        [format!(
            r#"{{"jsonrpc": "2.0", "id": 1, "result": {{"capabilities": {capabilities}, "serverInfo": {{"name": "cotl", "version": "{version}"}}}}}}"#
        )]
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "method": "initialized", "params": {}}"#),
        [""; 0]
    );
    // A document is read when no message waits.
    let text = "action main(a) {\n  if a && true { desk.say \"x\" }\n}\n";
    assert_eq!(session.open(A, 1, text), [""; 0]);
    let diagnostic = r#"{"range": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 9}}, "severity": 1, "code": "syntax", "source": "cotl", "message": "`&&` is `and`"}"#;
    let said = session.0.settle();
    assert_eq!(said.len(), 1);
    assert_eq!(
        published(&said[0], A),
        format!(r#""version": 1, "diagnostics": [{diagnostic}]"#)
    );
    assert_eq!(session.0.settle(), [""; 0]);
    assert_eq!(
        session.ask("codeAction", A, 1, 7),
        format!(
            r#"{{"jsonrpc": "2.0", "id": 7, "result": [{{"title": "fix: and", "kind": "quickfix", "diagnostics": [{diagnostic}], "isPreferred": true, "edit": {{"changes": {{"{A}": [{{"range": {{"start": {{"line": 1, "character": 7}}, "end": {{"line": 1, "character": 9}}}}, "newText": "and"}}]}}}}}}]}}"#
        )
    );
    // A range that the finding does not touch has no fix.
    assert_eq!(
        session.ask("codeAction", A, 1, 10),
        r#"{"jsonrpc": "2.0", "id": 7, "result": []}"#
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 3, "method": "shutdown"}"#),
        [r#"{"jsonrpc": "2.0", "id": 3, "result": null}"#]
    );
    assert_eq!(session.0.ended(), None);
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "method": "exit"}"#),
        [""; 0]
    );
    assert_eq!(session.0.ended(), Some(0));
    // And nothing is said after it.
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 4, "method": "shutdown"}"#),
        [""; 0]
    );
}

fn failed(id: &str, code: i32, why: &str) -> String {
    format!(r#"{{"jsonrpc": "2.0", "id": {id}, "error": {{"code": {code}, "message": "{why}"}}}}"#)
}

#[test]
fn what_is_no_message_of_the_protocol_is_answered_with_an_error_or_passed_over() {
    let mut session = Session::new(&[]);
    // Before `initialize`: a request is refused, and a notification is passed over.
    assert_eq!(
        session
            .say(r#"{"jsonrpc": "2.0", "id": "a", "method": "textDocument/hover", "params": {}}"#),
        [failed("\"a\"", -32002, "the server is not initialized")]
    );
    assert_eq!(session.open(A, 1, "let a = 1\n"), [""; 0]);
    assert_eq!(session.0.settle(), [""; 0]);
    let no_object = failed("null", -32700, "the body is no object of JSON");
    assert_eq!(session.say("{"), std::slice::from_ref(&no_object));
    assert_eq!(session.say("[1, 2]"), std::slice::from_ref(&no_object));
    assert_eq!(session.0.take(b"\xff\xfe"), [no_object]);
    assert_eq!(
        session.say("{}"),
        [failed(
            "null",
            -32600,
            "the message is no request, no notification and no response"
        )]
    );
    assert_eq!(
        session.say(r#"{"id": null, "method": "x"}"#),
        [failed(
            "null",
            -32600,
            "the `id` of a message is a number or a text"
        )]
    );
    assert_eq!(
        session.say(r#"{"id": 2, "method": 3}"#),
        [failed("2", -32600, "the `method` of a message is a text")]
    );
    // An answer of the editor is passed over.
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 9, "result": null}"#),
        [""; 0]
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 9, "error": {"code": 1, "message": "x"}}"#),
        [""; 0]
    );

    let mut session = Session::ready(&[]);
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}"#),
        [failed("1", -32600, "the server is initialized already")]
    );
    assert_eq!(
        session.say(
            r#"{"jsonrpc": "2.0", "id": 1.5, "method": "textDocument/documentSymbol", "params": {}}"#
        ),
        [failed(
            "1.5",
            -32601,
            "the server does not answer `textDocument/documentSymbol`"
        )]
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "method": "$/setTrace", "params": {"value": "off"}}"#),
        [""; 0]
    );
    // A request without what it needs.
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {"position": {"line": 0, "character": 0}}}"#),
        [failed("2", -32602, "the request names no document")]
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {"textDocument": {"uri": "file:///w/a.cotl"}, "position": {"line": -1, "character": 0}}}"#),
        [failed("2", -32602, "the request names no position")]
    );
    assert_eq!(
        session.say(r#"{"jsonrpc": "2.0", "id": 2, "method": "textDocument/codeAction", "params": {"textDocument": {"uri": "file:///w/a.cotl"}}}"#),
        [failed("2", -32602, "the request names no range")]
    );
    // A document that is not open: nothing is known of it.
    assert_eq!(
        session.ask("hover", A, 0, 0),
        r#"{"jsonrpc": "2.0", "id": 7, "result": null}"#
    );
    assert_eq!(
        session.ask("completion", A, 0, 0),
        r#"{"jsonrpc": "2.0", "id": 7, "result": []}"#
    );
    assert_eq!(
        session.ask("codeAction", A, 0, 0),
        r#"{"jsonrpc": "2.0", "id": 7, "result": []}"#
    );
    assert_eq!(
        session.ask("semanticTokens/full", A, 0, 0),
        r#"{"jsonrpc": "2.0", "id": 7, "result": {"data": []}}"#
    );
    // After `shutdown`, a request is refused; `exit` without it ends with 1.
    session.say(r#"{"jsonrpc": "2.0", "id": 3, "method": "shutdown"}"#);
    assert_eq!(
        session.ask("hover", A, 0, 0),
        failed("7", -32600, "the server was shut down")
    );
    let mut session = Session::ready(&[]);
    session.say(r#"{"jsonrpc": "2.0", "method": "exit"}"#);
    assert_eq!(session.0.ended(), Some(1));
}

#[test]
fn of_several_changes_the_last_is_read_and_a_document_that_uses_another_is_read_with_it() {
    let lib = "file:///w/lib.cotl";
    let mut session = Session::ready(&[("/w/lib.cotl", "let size = 1\n")]);
    session.open(
        A,
        1,
        "use \"lib.cotl\" as lib\nlet a = lib.size + lib.more\n",
    );
    session.change(A, 2, "let a = = 1\n");
    session.change(
        A,
        3,
        "use \"lib.cotl\" as lib\nlet a = lib.size + lib.more\n",
    );
    let said = session.0.settle();
    assert_eq!(said.len(), 1, "{said:?}");
    let no_more = r#""diagnostics": [{"range": {"start": {"line": 1, "character": 19}, "end": {"line": 1, "character": 27}}, "severity": 1, "code": "no_fact", "source": "cotl", "message": "the file that `lib` names gives no `more`"}]"#;
    assert_eq!(
        published(&said[0], A),
        format!(r#""version": 3, {no_more}"#)
    );
    // The file that it uses is opened: its text is the editor's from then on, and
    // both are read.
    session.open(lib, 1, "let size = 1\nlet more = 2\n");
    let said = session.0.settle();
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(published(&said[0], A), r#""version": 3, "diagnostics": []"#);
    assert_eq!(
        published(&said[1], lib),
        r#""version": 1, "diagnostics": []"#
    );
    // A request about a document that waits has it read first.
    session.change(lib, 2, "let size = 1\n");
    let said = session.say(&format!(
        r#"{{"jsonrpc": "2.0", "id": 5, "method": "textDocument/semanticTokens/full", "params": {{"textDocument": {{"uri": "{A}"}}}}}}"#
    ));
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(
        published(&said[0], A),
        format!(r#""version": 3, {no_more}"#)
    );
    assert!(
        said[1].starts_with(r#"{"jsonrpc": "2.0", "id": 5, "result": {"data": [0, 0, 3, 5, 0, "#),
        "{}",
        said[1]
    );
    let said = session.0.settle();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(
        published(&said[0], lib),
        r#""version": 2, "diagnostics": []"#
    );
    // It is closed: its diagnostics are taken back, and the file of the disk is read.
    session.change(lib, 3, "let size = 1\nlet more = 2\n");
    let said = session.say(&format!(
        r#"{{"jsonrpc": "2.0", "method": "textDocument/didClose", "params": {{"textDocument": {{"uri": "{lib}"}}}}}}"#
    ));
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(published(&said[0], lib), r#""diagnostics": []"#);
    let said = session.0.settle();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(
        published(&said[0], A),
        format!(r#""version": 3, {no_more}"#)
    );
    // A change that names a range is not of this server's way, and is passed over.
    session.say(&format!(
        r#"{{"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {{"textDocument": {{"uri": "{A}", "version": 4}}, "contentChanges": [{{"range": {{"start": {{"line": 0, "character": 0}}, "end": {{"line": 0, "character": 1}}}}, "text": "x"}}]}}}}"#
    ));
    assert_eq!(session.0.settle(), [""; 0]);
}

#[test]
fn a_position_counts_code_units_and_a_document_that_is_no_file_has_no_folder() {
    let mut session = Session::ready(&[("lib.cotl", "let size = 1\n")]);
    // `😀` is two code units, `é` one. A carriage return alone ends a line for the
    // protocol, and is an error of the language, whose fix is a line feed.
    session.open(A, 1, "let a = [1,\r2]\r\nlet b = \"😀é\" && a\n");
    let said = session.0.settle();
    assert_eq!(
        published(&said[0], A),
        r#""version": 1, "diagnostics": [{"range": {"start": {"line": 0, "character": 11}, "end": {"line": 1, "character": 0}}, "severity": 1, "code": "syntax", "source": "cotl", "message": "a carriage return without a line feed ends no line\nhint: an editor shows the end of a line here"}, {"range": {"start": {"line": 2, "character": 14}, "end": {"line": 2, "character": 16}}, "severity": 1, "code": "syntax", "source": "cotl", "message": "`&&` is `and`"}]"#
    );
    // The position of the fix is read back to the same bytes.
    let fixes = session.ask("codeAction", A, 2, 15);
    assert!(fixes.contains(r#""newText": "and""#), "{fixes}");
    // The fix of the carriage return is the end of a line, over the line end that the
    // protocol has there.
    let fixes = session.ask("codeAction", A, 0, 11);
    assert!(
        fixes.contains(r#""title": "fix: a line feed""#)
            && fixes.contains(r#""edit": {"changes": {"file:///w/a.cotl": [{"range": {"start": {"line": 0, "character": 11}, "end": {"line": 1, "character": 0}}, "newText": "\n"}]}}"#),
        "{fixes}"
    );
    assert_eq!(
        session.ask("semanticTokens/full", A, 0, 0),
        r#"{"jsonrpc": "2.0", "id": 7, "result": {"data": [0, 0, 3, 5, 0, 0, 4, 1, 8, 3, 0, 5, 1, 3, 0, 1, 0, 1, 3, 0, 1, 0, 3, 5, 0, 0, 4, 1, 8, 3, 0, 4, 5, 1, 0, 0, 6, 2, 4, 0, 0, 3, 1, 8, 2]}}"#
    );
    let untitled = "untitled:Untitled-1";
    session.open(untitled, 1, "use \"lib.cotl\" as lib\n");
    let said = session.0.settle();
    assert_eq!(said.len(), 1, "{said:?}");
    let found = published(&said[0], untitled);
    assert!(
        found.contains("the document is no file, and has no folder to find it from"),
        "{found}"
    );
}

/// A name whose words stand apart has a mark for each part of it: a hover at any of
/// them tells of the name, and one at the comment between them tells nothing.
#[test]
fn a_hover_at_a_part_of_a_name_tells_of_the_name() {
    let mut session = Session::ready(&[]);
    let text = "let a = desk. now\nlet b = (desk. # which\n  now)\nlet c = desk . now\n";
    session.open(A, 1, text);
    let now = r#""value": "```text\nfact desk.now gives a text\n```\nThe time on the desk.""#;
    // The diagnostics of the document come before the first answer.
    let said = session.say(&format!(
        r#"{{"jsonrpc": "2.0", "id": 5, "method": "textDocument/hover", "params": {{"textDocument": {{"uri": "{A}"}}, "position": {{"line": 0, "character": 9}}}}}}"#
    ));
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(!published(&said[0], A).contains(r#""code""#), "{}", said[0]);
    assert!(said[1].contains(now), "{}", said[1]);
    for (line, character) in [(0, 15), (1, 10), (2, 3), (3, 9), (3, 13), (3, 16)] {
        let said = session.ask("hover", A, line, character);
        assert!(said.contains(now), "{line}:{character}: {said}");
    }
    let said = session.ask("hover", A, 1, 18);
    assert!(said.contains(r#""result": null"#), "{said}");
}

/// The one value that the language has a name for is told and offered beside its functions, and
/// a name of the file goes before it.
#[test]
fn the_name_of_pi_is_told_and_offered() {
    let mut session = Session::ready(&[]);
    session.open(A, 1, "let a = math.pi\nlet b = math.sin(1)\n");
    let ask = r#"{"jsonrpc": "2.0", "id": 5, "method": "textDocument/hover", "params": {"textDocument": {"uri": "file:///w/a.cotl"}, "position": {"line": 0, "character": 13}}}"#;
    let said = session.say(ask);
    assert!(!published(&said[0], A).contains(r#""code""#), "{}", said[0]);
    let shown = r#""value": "```text\nmath.pi gives num\n```\nThe num that is nearest to pi: 3.141592653589793. An angle of a whole turn is 2 * math.pi.""#;
    assert!(said[1].contains(shown), "{}", said[1]);
    let said = session.ask("completion", A, 0, 13);
    for offered in [
        r#"{"label": "pi", "kind": 21, "detail": "math.pi gives num"}"#,
        r#"{"label": "sin", "kind": 3, "detail": "math.sin(x) gives num"}"#,
    ] {
        assert_eq!(said.matches(offered).count(), 1, "{said}");
    }
    session.change(A, 2, "let math = {pi: 3}\nlet a = math.pi\n");
    let said = session.ask("hover", A, 1, 13);
    assert!(!said.contains("nearest"), "{said}");
}

#[test]
fn a_hover_tells_of_a_name_and_a_completion_offers_names() {
    let mut session = Session::ready(&[]);
    let text = "# How many times.\n# Kept for the day.\nkeep times = 0\n\n\
                # Greets someone.\naction greet(name, loud: bool = false) {\n  \
                let line = f\"hello {name} at {desk.now}\"\n  desk.say line loud=loud\n  \
                set times += len(line)\n  desk.\n}\n\non knock { greet \"you\" }\n";
    session.open(A, 1, text);
    let hover = |session: &mut Session, line: u32, character: u32| {
        let said = session.ask("hover", A, line, character);
        let value = said
            .split_once(r#""value": ""#)
            .map(|(_, rest)| rest.to_owned());
        value.map(|rest| {
            rest.split_once("\"}")
                .expect("the end of the value")
                .0
                .to_owned()
        })
    };
    // The first request has the document read, and its diagnostics come before the
    // answer: `desk.` is no step yet.
    let said = session.say(&format!(
        r#"{{"jsonrpc": "2.0", "id": 5, "method": "textDocument/hover", "params": {{"textDocument": {{"uri": "{A}"}}, "position": {{"line": 0, "character": 0}}}}}}"#
    ));
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        published(&said[0], A).contains(r#""code": "syntax""#),
        "{}",
        said[0]
    );
    assert_eq!(said[1], r#"{"jsonrpc": "2.0", "id": 5, "result": null}"#);
    // An action of the place, a fact of it, and a function of the language.
    assert_eq!(
        hover(&mut session, 7, 4).as_deref(),
        Some(
            r"```text\naction desk.say text [loud=]\n```\nSays a text.  \ngives: any value  \neffect: unknown, since the pack does not say it  \ntext: a text  \nloud?: a bool"
        )
    );
    assert_eq!(
        hover(&mut session, 6, 36).as_deref(),
        Some(r"```text\nfact desk.now gives a text\n```\nThe time on the desk.")
    );
    assert_eq!(
        hover(&mut session, 8, 15).as_deref(),
        Some(
            r"```text\nlen(x) gives int\n```\nThe number of characters of a text, of bytes, of elements of a list, or of fields of a record."
        )
    );
    // What the file gives: its head and the comment above it, where it is used and
    // where it is given.
    let kept = r"```cotl\nkeep times = 0\n```\nHow many times.\nKept for the day.";
    assert_eq!(hover(&mut session, 8, 8).as_deref(), Some(kept));
    assert_eq!(hover(&mut session, 2, 5).as_deref(), Some(kept));
    assert_eq!(
        hover(&mut session, 12, 13).as_deref(),
        Some(r"```cotl\naction greet(name, loud: bool = false)\n```\nGreets someone.")
    );
    assert_eq!(
        hover(&mut session, 12, 5).as_deref(),
        Some(r"```text\nevent knock\n```\nSomeone knocks.")
    );
    // A name of the steps, a word of the language and an empty line tell nothing.
    assert_eq!(hover(&mut session, 7, 12), None);
    assert_eq!(hover(&mut session, 6, 3), None);
    assert_eq!(hover(&mut session, 3, 0), None);
    assert_eq!(hover(&mut session, 99, 0), None);

    let offered = |session: &mut Session, line: u32, character: u32| -> Vec<String> {
        let said = session.ask("completion", A, line, character);
        let items = said.split(r#"{"label": ""#).skip(1);
        let shown = items.map(|item| {
            let (label, rest) = item.split_once(r#"", "kind": "#).expect("a kind");
            let (kind, rest) = rest.split_at(rest.find([',', '}']).expect("the end of a kind"));
            match rest.strip_prefix(r#", "detail": ""#) {
                Some(detail) => format!(
                    "{label} {kind} {}",
                    detail.split_once("\"}").expect("the end").0
                ),
                None => format!("{label} {kind}"),
            }
        });
        shown.collect()
    };
    // After a name and a dot: the words that go on it, each once.
    assert_eq!(
        offered(&mut session, 9, 7),
        [
            "now 6 fact desk.now gives a text",
            "var 9",
            "say 2 action desk.say text [loud=]",
            "lamp 9"
        ]
    );
    session.change(A, 2, &text.replace("  desk.\n", "  desk.lamp.o\n"));
    assert_eq!(offered(&mut session, 9, 14), ["on 2 action desk.lamp.on"]);
    // A family of facts has any word after its beginning, so none is offered there,
    // and a name of it is told as the family.
    session.change(
        A,
        2,
        &text.replace("  desk.\n", "  desk.say desk.var.side\n"),
    );
    assert_eq!(offered(&mut session, 9, 20), Vec::<String>::new());
    assert_eq!(
        hover(&mut session, 9, 20).as_deref(),
        Some(
            r"```text\nfact desk.var.* gives a text\n```\nA variable of the desk.  \nA family: a fact for each word in place of `*`, as `desk.var.name`."
        )
    );
    assert_eq!(offered(&mut session, 9, 5), offered(&mut session, 9, 2));
    // Otherwise: the first words of the place and of the language, what the
    // document gives, and the names given above in the item.
    let all = offered(&mut session, 9, 2);
    assert_eq!(
        all[..3],
        ["desk 9", "knock 23 event knock", "len 3 len(x) gives int"]
    );
    assert!(all.contains(&"json 9".to_owned()), "{all:?}");
    assert_eq!(
        all[all.len() - 5..],
        [
            "times 6 keep times = 0",
            "greet 2 action greet(name, loud: bool = false)",
            "name 6",
            "loud 6",
            "line 6"
        ]
    );
    // A character of several bytes before the position is no part of a name.
    session.change(A, 3, "let a = \"é\"\nlet b = 😀desk.\n");
    assert_eq!(
        offered(&mut session, 1, 15)[0],
        "now 6 fact desk.now gives a text"
    );
    assert_eq!(offered(&mut session, 1, 10)[0], "desk 9");
    // Behind the document's name for another file stand names of that file alone.
    let uses = "use \"lib.cotl\" as json\nuse \"lib.cotl\" as desk\nlet a = json.\nlet b = desk.\nlet c = re.\n";
    session.change(A, 3, uses);
    assert_eq!(offered(&mut session, 2, 13), Vec::<String>::new());
    assert_eq!(offered(&mut session, 3, 13), Vec::<String>::new());
    assert!(!offered(&mut session, 4, 11).is_empty());
    session.change(A, 4, text);
    // Outside the action, its names are not offered.
    let outside = offered(&mut session, 3, 0);
    assert_eq!(
        outside.last().map(String::as_str),
        Some("greet 2 action greet(name, loud: bool = false)")
    );
}

const LIB: &str = "file:///w/lib.cotl";
const C: &str = "file:///w/sub/c.cotl";

/// A file that gives names, one that uses it and is open, and one that uses it from
/// a folder below and is not.
const OF_LIB: &str = "let size = 2\nlet _own = 3\n# Twice.\nfn double(n, by = 2) = n * by + _own\naction tell(text, loud: bool = false) {\n  desk.say text loud=loud\n}\n";
const OF_A: &str = "use \"lib.cotl\" as lib\nlet a = lib.double(lib.size, by=3)\nfn pick(xs, k = 1) = (let a = k\n  a + len(xs))\naction main() {\n  lib.tell \"x\" loud=true\n  let b = pick([a], k=2)\n  desk.say f\"{b}\"\n}\n";
const OF_C: &str = "use \"../lib.cotl\" as l\nlet c = l.double(1, by=l.size)\n";

impl Session {
    /// A session of an editor that has the folder `/w` open, with the document `a`.
    fn in_folder(files: &[(&str, &str)]) -> Self {
        let mut session = Self::new(files);
        let said = session.say(
            r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"rootUri": "file:///other", "workspaceFolders": [{"uri": "file:///w", "name": "w"}]}}"#,
        );
        assert_eq!(said.len(), 1);
        session.open(A, 1, OF_A);
        assert_eq!(session.0.settle().len(), 1);
        session
    }

    /// The result of a request about a place of a document, with more members of
    /// its parameters; or its error. What else is said stands before it.
    fn about(&mut self, method: &str, uri: &str, at: (u32, u32), more: &str) -> Vec<String> {
        let (line, character) = at;
        let mut said = self.say(&format!(
            r#"{{"jsonrpc": "2.0", "id": 7, "method": "textDocument/{method}", "params": {{"textDocument": {{"uri": "{uri}"}}, "position": {{"line": {line}, "character": {character}}}{more}}}}}"#
        ));
        let answer = said.pop().expect("an answer");
        let rest = answer
            .strip_prefix(r#"{"jsonrpc": "2.0", "id": 7, "#)
            .unwrap_or_else(|| panic!("{answer}"));
        let rest = rest.strip_suffix('}').expect("the end of a message");
        let result = rest.strip_prefix(r#""result": "#);
        said.push(result.unwrap_or(rest).to_owned());
        said
    }

    fn given(&mut self, uri: &str, at: (u32, u32)) -> String {
        let said = self.about("definition", uri, at, "");
        assert_eq!(said.len(), 1, "{said:?}");
        said[0].clone()
    }

    fn uses(&mut self, uri: &str, at: (u32, u32), declared: bool) -> String {
        let more = format!(r#", "context": {{"includeDeclaration": {declared}}}"#);
        let said = self.about("references", uri, at, &more);
        assert_eq!(said.len(), 1, "{said:?}");
        said[0].clone()
    }

    fn renamed(&mut self, uri: &str, at: (u32, u32), name: &str) -> String {
        let more = format!(r#", "newName": "{name}""#);
        let said = self.about("rename", uri, at, &more);
        assert_eq!(said.len(), 1, "{said:?}");
        said[0].clone()
    }
}

/// A part of one line as the protocol writes its range.
fn part(line: u32, from: u32, to: u32) -> String {
    format!(
        r#""range": {{"start": {{"line": {line}, "character": {from}}}, "end": {{"line": {line}, "character": {to}}}}}"#
    )
}

/// A part of one line of a text as a location.
fn location(uri: &str, line: u32, from: u32, to: u32) -> String {
    format!(r#"{{"uri": "{uri}", {}}}"#, part(line, from, to))
}

fn locations(of: &[(&str, u32, u32, u32)]) -> String {
    let of = of.iter();
    let of: Vec<String> = of
        .map(|(uri, line, from, to)| location(uri, *line, *from, *to))
        .collect();
    format!("[{}]", of.join(", "))
}

/// The edits that are wanted of a rename: for each text, the line, the first
/// character and the character after the last of each place.
type Edits<'a> = &'a [(&'a str, &'a [(u32, u32, u32)])];

/// The edits that write parts of the lines of texts as a name, as the protocol
/// writes them.
fn edits(name: &str, of: Edits<'_>) -> String {
    let of = of.iter().map(|(uri, parts)| {
        let parts = parts.iter().map(|(line, from, to)| {
            format!(r#"{{{}, "newText": "{name}"}}"#, part(*line, *from, *to))
        });
        let parts: Vec<String> = parts.collect();
        format!(r#""{uri}": [{}]"#, parts.join(", "))
    });
    let of: Vec<String> = of.collect();
    format!(r#"{{"changes": {{{}}}}}"#, of.join(", "))
}

fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/w/lib.cotl", OF_LIB),
        ("/w/sub/c.cotl", OF_C),
        ("/w/sub/e.cotl", "let e = 1\n"),
        ("/w/sub/notes.txt", OF_C),
        ("/w/.kept/d.cotl", OF_C),
        // A folder that says that it is a cache, one that has such a file without
        // what the file begins with, and the folder of the packages of npm.
        (
            "/w/cache/CACHEDIR.TAG",
            "Signature: 8a477f597d28d172789f06886806bc55\n# of a test\n",
        ),
        ("/w/cache/f.cotl", OF_C),
        ("/w/held/CACHEDIR.TAG", "Signature: none\n"),
        ("/w/held/h.cotl", "let h = 1\n"),
        ("/w/node_modules/p/g.cotl", OF_C),
    ]
}

#[test]
fn a_name_goes_to_where_it_is_given() {
    let mut session = Session::in_folder(&files());
    // The path of a `use` is the file, and the name after `as` is given there.
    assert_eq!(session.given(A, (0, 6)), location(LIB, 0, 0, 0));
    let name_for_file = location(A, 0, 18, 21);
    for at in [(0, 19), (1, 9), (1, 22), (5, 3)] {
        assert_eq!(session.given(A, at), name_for_file, "{at:?}");
    }
    // What stands after it is given in that file: a function, a `let`, an action,
    // and the parameters that the arguments name.
    assert_eq!(session.given(A, (1, 14)), location(LIB, 3, 3, 9));
    assert_eq!(session.given(A, (1, 23)), location(LIB, 0, 4, 8));
    assert_eq!(session.given(A, (1, 29)), location(LIB, 3, 13, 15));
    assert_eq!(session.given(A, (5, 7)), location(LIB, 4, 7, 11));
    assert_eq!(session.given(A, (5, 15)), location(LIB, 4, 18, 22));
    // The names of the document: a function, its parameter where it is used and
    // where an argument names it, a name of a value, which is not the `let` of the
    // file, and that `let`, and a name of the steps inside a text.
    assert_eq!(session.given(A, (6, 11)), location(A, 2, 3, 7));
    assert_eq!(session.given(A, (2, 30)), location(A, 2, 12, 13));
    assert_eq!(session.given(A, (6, 20)), location(A, 2, 12, 13));
    assert_eq!(session.given(A, (3, 3)), location(A, 2, 26, 27));
    assert_eq!(session.given(A, (6, 16)), location(A, 1, 4, 5));
    assert_eq!(session.given(A, (7, 14)), location(A, 6, 6, 7));
    // A name where it is given is there.
    assert_eq!(session.given(A, (1, 4)), location(A, 1, 4, 5));
    // What the host and the language have is given by no file, and a word of the
    // language and a place past the text neither.
    for at in [(3, 8), (7, 3), (4, 2), (99, 0)] {
        assert_eq!(session.given(A, at), "null", "{at:?}");
    }
    // A file that is open is its document: the text of the editor is read.
    session.open(LIB, 1, &format!("\n{OF_LIB}"));
    assert_eq!(session.0.settle().len(), 2);
    assert_eq!(session.given(A, (1, 14)), location(LIB, 4, 3, 9));
    // A file that is not there gives nothing, a document that is not open neither.
    let mut session = Session::in_folder(&[]);
    assert_eq!(session.given(A, (1, 14)), "null");
    assert_eq!(session.given(A, (0, 6)), "null");
    assert_eq!(session.given(C, (0, 0)), "null");
    let said = session.say(
        r#"{"jsonrpc": "2.0", "id": 7, "method": "textDocument/definition", "params": {"textDocument": {"uri": "file:///w/a.cotl"}}}"#,
    );
    assert_eq!(
        said,
        [
            r#"{"jsonrpc": "2.0", "id": 7, "error": {"code": -32602, "message": "the request names no position"}}"#
        ]
    );
}

#[test]
fn the_uses_of_a_name_are_found_where_it_may_be_named() {
    let mut session = Session::in_folder(&files());
    // A function of a file that is used: where it is given, in the document that
    // is open, and in the file of the open folder that uses it.
    let double = [(LIB, 3, 3, 9), (A, 1, 12, 18), (C, 1, 10, 16)];
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
    assert_eq!(session.uses(A, (1, 14), false), locations(&double[1..]));
    // The files of cotl in the folder were read for it, each once for a request.
    // What a name with a dot first holds was not, nor what a folder holds that says
    // that it is a cache, nor the packages of npm; a folder whose tag does not
    // begin as one was.
    let mut read = session.1.borrow().read.clone();
    read.sort();
    read.dedup();
    assert_eq!(
        read,
        [
            "/w/cache/CACHEDIR.TAG",
            "/w/held/CACHEDIR.TAG",
            "/w/held/h.cotl",
            "/w/sub/c.cotl",
            "/w/sub/e.cotl"
        ]
    );
    assert_eq!(session.1.borrow().read.len(), 10);
    // A parameter with its arguments, and a `let`.
    let by = [
        (LIB, 3, 13, 15),
        (LIB, 3, 27, 29),
        (A, 1, 29, 31),
        (C, 1, 20, 22),
    ];
    assert_eq!(session.uses(A, (1, 29), true), locations(&by));
    let size = [(LIB, 0, 4, 8), (A, 1, 23, 27), (C, 1, 25, 29)];
    assert_eq!(session.uses(A, (1, 23), true), locations(&size));
    // Asked in the file that gives the name, the answer is the same.
    session.open(LIB, 1, OF_LIB);
    assert_eq!(session.0.settle().len(), 2);
    assert_eq!(session.uses(LIB, (3, 5), true), locations(&double));
    // A name that no other file can take is looked for in its file alone: a name
    // with `_` first, a name of a value, a parameter of the document's function with
    // its argument, and the name for a file.
    let listed = session.1.borrow().listed;
    let own = [(LIB, 1, 4, 8), (LIB, 3, 32, 36)];
    assert_eq!(session.uses(LIB, (1, 5), true), locations(&own));
    assert_eq!(session.uses(LIB, (3, 33), false), locations(&own[1..]));
    let local = [(A, 2, 26, 27), (A, 3, 2, 3)];
    assert_eq!(session.uses(A, (3, 3), true), locations(&local));
    let name_for_file = [(A, 0, 18, 21), (A, 1, 8, 11), (A, 1, 19, 22), (A, 5, 2, 5)];
    assert_eq!(session.uses(A, (5, 3), true), locations(&name_for_file));
    assert_eq!(session.1.borrow().listed, listed);
    // The parameter of a function of the document may be named by a file that uses
    // the document: the folder is looked through.
    let k = [(A, 2, 12, 13), (A, 2, 30, 31), (A, 6, 20, 21)];
    assert_eq!(session.uses(A, (2, 30), true), locations(&k));
    assert!(session.1.borrow().listed > listed);
    // No name that a file gives: no uses.
    assert_eq!(session.uses(A, (7, 3), true), "[]");
    assert_eq!(session.uses(C, (0, 0), true), "[]");
    // The folders that are open change.
    session.say(
        r#"{"jsonrpc": "2.0", "method": "workspace/didChangeWorkspaceFolders", "params": {"event": {"added": [], "removed": [{"uri": "file:///w", "name": "w"}]}}}"#,
    );
    assert_eq!(session.uses(A, (1, 14), true), locations(&double[..2]));
    session.say(
        r#"{"jsonrpc": "2.0", "method": "workspace/didChangeWorkspaceFolders", "params": {"event": {"added": [{"uri": "file:///w/sub", "name": "sub"}, {"uri": "file:///w/sub", "name": "sub"}], "removed": []}}}"#,
    );
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
    // An editor that names one folder, by `rootUri`.
    let mut session = Session::new(&files());
    session.say(
        r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"rootUri": "file:///w/sub"}}"#,
    );
    session.open(A, 1, OF_A);
    assert_eq!(session.0.settle().len(), 1);
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
    // And one that has no folder open: the documents that are open are all.
    let mut session = Session::ready(&files());
    session.open(A, 1, OF_A);
    assert_eq!(session.0.settle().len(), 1);
    assert_eq!(session.uses(A, (1, 14), true), locations(&double[..2]));
    assert_eq!(session.1.borrow().listed, 0);
}

/// A folder that the editor has open is looked through, though it says that it is
/// a cache: the person works in it.
#[test]
fn an_open_folder_is_looked_through_whatever_it_says() {
    let mut session = Session::new(&files());
    let said = session.say(
        r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"workspaceFolders": [{"uri": "file:///w/cache", "name": "cache"}]}}"#,
    );
    assert_eq!(said.len(), 1);
    session.open(A, 1, OF_A);
    assert_eq!(session.0.settle().len(), 1);
    let double = [
        (LIB, 3, 3, 9),
        (A, 1, 12, 18),
        ("file:///w/cache/f.cotl", 1, 10, 16),
    ];
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
}

#[test]
fn folders_that_hold_too_much_are_said_to() {
    let warned = |said: &[String]| {
        said.len() == 2
            && said[0].starts_with(
                r#"{"jsonrpc": "2.0", "method": "window/showMessage", "params": {"type": 2, "message": "cotl: the open folders hold more than is looked through for one request (100000 entries, 16 MiB of files of cotl, 32 places that files of cotl say)."#,
            )
    };
    let more = r#", "context": {"includeDeclaration": true}"#;
    // More bytes of files of cotl than are read.
    let long = format!("# {}\n", "x".repeat((1 << 20) - 3));
    let names: Vec<String> = (0..17).map(|n| format!("/w/big/{n}.cotl")).collect();
    let mut held = files();
    held.extend(names.iter().map(|name| (name.as_str(), long.as_str())));
    let mut session = Session::in_folder(&held);
    let said = session.about("references", A, (1, 14), more);
    assert!(warned(&said), "{said:?}");
    assert_eq!(session.1.borrow().read.len(), 17);
    let said = session.about("rename", A, (1, 14), r#", "newName": "twice""#);
    assert!(warned(&said), "{said:?}");
    // A name that is the document's own is found without the folders.
    let said = session.about("references", A, (3, 3), more);
    assert_eq!(said.len(), 1, "{said:?}");
    // A file of more bytes than one request reads is not read, and is no reason to
    // say anything.
    let longer = long.repeat(17);
    let mut held = files();
    held.push(("/w/big/0.cotl", longer.as_str()));
    let mut session = Session::in_folder(&held);
    let said = session.about("references", A, (1, 14), more);
    assert_eq!(said.len(), 1, "{said:?}");
    // More entries than are looked at.
    let names: Vec<String> = (0..100_000).map(|n| format!("/w/many/{n}.txt")).collect();
    let mut held = files();
    held.extend(names.iter().map(|name| (name.as_str(), "")));
    let mut session = Session::in_folder(&held);
    let said = session.about("references", A, (1, 14), more);
    assert!(warned(&said), "{said:?}");
}

#[test]
fn a_name_is_written_in_another_way_where_the_texts_read_as_before() {
    let mut session = Session::in_folder(&files());
    // A name of a value.
    let local: &[(u32, u32, u32)] = &[(2, 26, 27), (3, 2, 3)];
    assert_eq!(
        session.renamed(A, (3, 3), "sum"),
        edits("sum", &[(A, local)])
    );
    // A function of a file that is used, in the three files; a parameter of it; and
    // the document's name for the file.
    let double: Edits<'_> = &[
        (LIB, &[(3, 3, 9)]),
        (A, &[(1, 12, 18)]),
        (C, &[(1, 10, 16)]),
    ];
    assert_eq!(session.renamed(A, (1, 14), "twice"), edits("twice", double));
    let by: Edits<'_> = &[
        (LIB, &[(3, 13, 15), (3, 27, 29)]),
        (A, &[(1, 29, 31)]),
        (C, &[(1, 20, 22)]),
    ];
    assert_eq!(session.renamed(A, (1, 29), "times"), edits("times", by));
    let name_for_file: &[(u32, u32, u32)] = &[(0, 18, 21), (1, 8, 11), (1, 19, 22), (5, 2, 5)];
    assert_eq!(
        session.renamed(A, (5, 3), "l2"),
        edits("l2", &[(A, name_for_file)])
    );
    // The name that it has already: nothing to write.
    assert_eq!(session.renamed(A, (3, 3), "a"), r#"{"changes": {}}"#);
    // Before it is asked for, the editor asks what stands there.
    assert_eq!(
        session.about("prepareRename", A, (1, 14), ""),
        [format!(
            r#"{{{}, "placeholder": "double"}}"#,
            part(1, 12, 18)
        )]
    );
    assert_eq!(session.about("prepareRename", A, (7, 3), ""), ["null"]);
    assert_eq!(session.about("prepareRename", C, (0, 0), ""), ["null"]);
    // A name of the steps may be written as a name of the file is, where what was
    // read before it stays what it was: `[a]` is the `let` of the file still.
    let b: &[(u32, u32, u32)] = &[(6, 6, 7), (7, 14, 15)];
    assert_eq!(session.renamed(A, (6, 6), "a"), edits("a", &[(A, b)]));
    // A function and an action are named apart, and a `let` and an action.
    assert_eq!(session.renamed(A, (1, 14), "tell"), edits("tell", double));
    // What is no name of a file, and what is no name.
    assert_eq!(
        refused(&mut session, A, (7, 3), "x"),
        "no name that a file gives stands there"
    );
    assert_eq!(
        refused(&mut session, C, (0, 0), "x"),
        "no name that a file gives stands there"
    );
    for other in ["1x", "a b", "", "é"] {
        assert_eq!(
            refused(&mut session, A, (3, 3), other),
            format!(
                "`{other}` is no name: a name is written with the letters a to z, digits and `_`, and no digit first"
            )
        );
    }
    // A name with which the text reads in another way: a word of the language; the
    // name of a value that stands between a parameter and its use; a function of
    // the language that the function uses; a name that the document has for a file,
    // and one that the host has.
    for (at, name, differs) in [
        ((3, 3), "if", "a.cotl:3:4"),
        ((2, 8), "a", "a.cotl:4:11"),
        ((6, 11), "len", "a.cotl:4:7"),
        ((1, 4), "lib", "a.cotl:2:22"),
        ((5, 3), "desk", "a.cotl:8:3"),
    ] {
        assert_eq!(
            refused(&mut session, A, at, name),
            format!("`{name}` cannot be the name: with it, {differs} reads in another way"),
        );
    }
    // A name with which a text has a finding that it had not: one that the file
    // gives already, and one that a file keeps to itself.
    assert_eq!(
        refused(&mut session, A, (1, 14), "size"),
        "`size` cannot be the name: lib.cotl:4:4: the name `size` is given twice in this file"
    );
    assert_eq!(
        refused(&mut session, A, (1, 4), "pick"),
        "`pick` cannot be the name: a.cotl:3:4: the name `pick` is given twice in this file"
    );
    assert_eq!(
        refused(&mut session, A, (1, 14), "_double"),
        "`_double` cannot be the name: a.cotl:2:9: `_double` is the own function of the file that `lib` names, and is not taken from it"
    );
    let said = session.about("rename", A, (3, 3), "");
    assert_eq!(
        said,
        [r#""error": {"code": -32602, "message": "the request names no new name"}"#]
    );
    // A text of which the reader gave up a part is not written in: a name in that
    // part would stay as it was. This holds for each text that the name is in.
    session.change(A, 2, &format!("{OF_A}let q = = 1\n"));
    assert_eq!(session.0.settle().len(), 1);
    let given_up = "no name is written in another way while a.cotl has an error of the grammar: a name in the part that was given up would not be seen";
    assert_eq!(refused(&mut session, A, (3, 3), "sum"), given_up);
    assert_eq!(refused(&mut session, A, (1, 14), "twice"), given_up);
    // The uses of a name are still found in what was read.
    assert_eq!(
        session.uses(A, (3, 3), true),
        locations(&[(A, 2, 26, 27), (A, 3, 2, 3)])
    );
}

/// Why a rename was refused.
fn refused(session: &mut Session, uri: &str, at: (u32, u32), name: &str) -> String {
    let said = session.renamed(uri, at, name);
    let why = said.strip_prefix(r#""error": {"code": -32803, "message": ""#);
    let why = why.and_then(|why| why.strip_suffix("\"}"));
    why.unwrap_or_else(|| panic!("{said}")).to_owned()
}

/// The record that an example is given names what it gives a value to: a key of it
/// is a use of the parameter or of the kept value, in quotes as well.
#[test]
fn a_key_of_what_an_example_is_given_is_a_use_of_what_it_names() {
    const E: &str = "file:///w/e.cotl";
    let text = "keep seen = 0\naction greet(name = \"nobody\") {\n  desk.say name\n  set seen += 1\n}\nexample {name: \"x\", \"seen\": 5} gives [\"desk.say\"]\nexample {\"name\": \"y\", \"hits\": 1} gives [\"desk.say\"]\nexample seen + 1 given {seen: 2} gives 3\n";
    let mut session = Session::in_w(&[]);
    session.open(E, 1, text);
    assert_eq!(
        published(&session.0.settle()[0], E),
        r#""version": 1, "diagnostics": []"#
    );
    let name = [
        (E, 1, 13, 17),
        (E, 2, 11, 15),
        (E, 5, 9, 13),
        (E, 6, 10, 14),
    ];
    let seen = [
        (E, 0, 5, 9),
        (E, 3, 6, 10),
        (E, 5, 21, 25),
        (E, 7, 8, 12),
        (E, 7, 24, 28),
    ];
    assert_eq!(session.uses(E, (1, 14), true), locations(&name));
    assert_eq!(session.uses(E, (0, 6), true), locations(&seen));
    // Asked at a key, with quotes and without: where the name is given, and what
    // stands there to be written anew.
    for at in [(5, 10), (6, 12), (6, 10), (6, 14)] {
        assert_eq!(session.given(E, at), location(E, 1, 13, 17), "{at:?}");
        assert_eq!(session.uses(E, at, true), locations(&name), "{at:?}");
    }
    assert_eq!(session.given(E, (5, 23)), location(E, 0, 5, 9));
    assert_eq!(
        session.about("prepareRename", E, (6, 12), ""),
        [format!(r#"{{{}, "placeholder": "name"}}"#, part(6, 10, 14))]
    );
    // A key that names nothing of the file is a text, and a quote is no name.
    assert_eq!(session.given(E, (6, 25)), "null");
    assert_eq!(session.given(E, (6, 9)), "null");
    // Written in another way, the keys are written with it.
    let places = |of: &[(&str, u32, u32, u32)]| -> Vec<(u32, u32, u32)> {
        of.iter()
            .map(|(_, line, from, to)| (*line, *from, *to))
            .collect()
    };
    assert_eq!(
        session.renamed(E, (5, 10), "who"),
        edits("who", &[(E, &places(&name))])
    );
    assert_eq!(
        session.renamed(E, (0, 6), "times"),
        edits("times", &[(E, &places(&seen))])
    );
    // A name that a key in quotes has already: the key would name the kept value.
    assert_eq!(
        refused(&mut session, E, (0, 6), "hits"),
        "`hits` cannot be the name: with it, e.cotl:7:24 names something else"
    );
}

/// A text that uses the file and names nothing that changes is held to what it
/// names all the same.
#[test]
fn a_text_that_is_not_changed_names_what_it_named() {
    let double: Edits<'_> = &[
        (LIB, &[(3, 3, 9)]),
        (A, &[(1, 12, 18)]),
        (C, &[(1, 10, 16)]),
    ];
    // A text that asks the file for a name that it does not give: with that name,
    // it would be given the function.
    let mut held = files();
    held.push((
        "/w/v.cotl",
        "use \"lib.cotl\" as lib\nlet v = lib.twice(2)\n",
    ));
    let mut session = Session::in_folder(&held);
    assert_eq!(
        refused(&mut session, A, (1, 14), "twice"),
        "`twice` cannot be the name: with it, v.cotl:2:13 names something else"
    );
    // With another name it is not written in.
    assert_eq!(
        session.renamed(A, (1, 14), "thrice"),
        edits("thrice", double)
    );
    // The same of an argument that names no parameter.
    let mut held = files();
    held.push((
        "/w/p.cotl",
        "use \"lib.cotl\" as lib\nlet p = lib.size + len([1], times=2) + lib.double(1, times=2)\n",
    ));
    let mut session = Session::in_folder(&held);
    assert_eq!(
        refused(&mut session, A, (1, 29), "times"),
        "`times` cannot be the name: with it, p.cotl:2:54 names something else"
    );
    // A text that uses the file, of which the reader gave up a part: a name in that
    // part would stay as it was, whether or not a name was seen in the rest.
    let mut held = files();
    held.push((
        "/w/g.cotl",
        "use \"lib.cotl\" as lib\nlet q = = lib.double(1)\nlet d = 2\n",
    ));
    let mut session = Session::in_folder(&held);
    assert_eq!(
        refused(&mut session, A, (1, 14), "twice"),
        "no name is written in another way while g.cotl has an error of the grammar: a name in the part that was given up would not be seen"
    );
    // Its uses are still found, and a name that no other file can take is written.
    assert_eq!(
        session.uses(A, (1, 14), false),
        locations(&[(A, 1, 12, 18), (C, 1, 10, 16)])
    );
    let local: &[(u32, u32, u32)] = &[(2, 26, 27), (3, 2, 3)];
    assert_eq!(
        session.renamed(A, (3, 3), "sum"),
        edits("sum", &[(A, local)])
    );
}

/// A name is one of the file that a text names it of, and of no other.
#[test]
fn a_name_of_another_file_is_no_use() {
    const TWO: &str = "file:///w/two.cotl";
    let mut held = files();
    held.push(("/w/other.cotl", "fn double(n) = n\nlet _own = 1\n"));
    held.push((
        "/w/one.cotl",
        "use \"other.cotl\" as o\nlet y = o.double(1)\n",
    ));
    held.push((
        "/w/two.cotl",
        "use \"lib.cotl\" as lib\nuse \"other.cotl\" as o\nlet t = lib.double(1) + o.double(2)\n",
    ));
    let mut session = Session::in_folder(&held);
    let double = [
        (LIB, 3, 3, 9),
        (A, 1, 12, 18),
        (TWO, 2, 12, 18),
        (C, 1, 10, 16),
    ];
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
    // A name with `_` first is the file's own: a text that names it of the file is
    // given nothing.
    let own = "use \"lib.cotl\" as lib\nlet o = lib._own + lib.size\n";
    session.open("file:///w/o.cotl", 1, own);
    session.0.settle();
    assert_eq!(session.given("file:///w/o.cotl", (1, 13)), "null");
    assert_eq!(
        session.given("file:///w/o.cotl", (1, 24)),
        location(LIB, 0, 4, 8)
    );
    // An item of a file has no dot in its name: no word of a longer name is one that
    // the file gives, and no argument there names a parameter. With white space at a
    // dot the words are marks of their own, and the last is none either.
    let more = "use \"lib.cotl\" as lib\nlet m = lib.double.of(by=1) + lib.size. double(n=1)\naction n() {\n  lib.tell.at text=1\n  lib.size. tell text=1\n}\n";
    session.open("file:///w/m.cotl", 1, more);
    session.0.settle();
    let in_let = [14, 20, 23, 35, 41, 47].map(|at| (1, at));
    let in_steps = [(3, 7), (3, 12), (3, 15), (4, 7), (4, 13), (4, 18)];
    for at in in_let.into_iter().chain(in_steps) {
        assert_eq!(session.given("file:///w/m.cotl", at), "null", "{at:?}");
    }
    assert_eq!(session.uses(A, (1, 14), true), locations(&double));
}

/// A file of the disk is located as an editor holds it: without the mark at its
/// head.
#[test]
fn the_mark_at_the_head_of_a_file_is_no_character_of_it() {
    const B: &str = "file:///w/b.cotl";
    let lib = format!("\u{feff}{OF_LIB}");
    let mut held = files();
    held[0] = ("/w/lib.cotl", lib.as_str());
    held.push((
        "/w/b.cotl",
        "\u{feff}use \"lib.cotl\" as lib; let b = lib.size\n",
    ));
    let mut session = Session::in_folder(&held);
    assert_eq!(session.given(A, (1, 23)), location(LIB, 0, 4, 8));
    let size = [
        (LIB, 0, 4, 8),
        (A, 1, 23, 27),
        (B, 0, 35, 39),
        (C, 1, 25, 29),
    ];
    assert_eq!(session.uses(A, (1, 23), true), locations(&size));
    let places: Edits<'_> = &[
        (LIB, &[(0, 4, 8)]),
        (A, &[(1, 23, 27)]),
        (B, &[(0, 35, 39)]),
        (C, &[(1, 25, 29)]),
    ];
    assert_eq!(session.renamed(A, (1, 23), "width"), edits("width", places));
}

/// What a rename is refused with says what would be otherwise.
#[test]
fn a_rename_that_is_refused_says_what_would_be_otherwise() {
    const D: &str = "file:///w/d.cotl";
    // A finding that would go: the one that is gone is said, where it stands, and
    // no other that the text has before and after.
    let text = "fn f(n) = n\nfn f(n) = n * 3\nlet t = \"{f}\"\n";
    let mut session = Session::in_w(&[]);
    session.open(D, 1, text);
    session.0.settle();
    assert_eq!(
        refused(&mut session, D, (1, 3), "g"),
        "`g` cannot be the name: with it, this is found no more at d.cotl:2:4: the name `f` is given twice in this file"
    );
    // With the name, a text would be longer than a file may be. Of a long name the
    // head is shown.
    let uses = "a, ".repeat(60_000);
    let text = format!("fn f(a) = [{uses}a]\n");
    let mut session = Session::in_w(&[]);
    session.open(D, 1, &text);
    assert_eq!(
        published(&session.0.settle()[0], D),
        r#""version": 1, "diagnostics": []"#
    );
    let long = "b".repeat(100);
    assert_eq!(
        refused(&mut session, D, (0, 5), &long),
        format!(
            "`{}` cannot be the name: with it, d.cotl is longer than the 1048576 bytes that are read of a file",
            "b".repeat(80)
        )
    );
    // A shorter one is written, sixty thousand times and once.
    let said = session.renamed(D, (0, 5), "b");
    assert_eq!(said.matches(r#""newText": "b""#).count(), 60_002);
}

/// A cursor that stands directly after a name stands at the name.
#[test]
fn a_name_is_asked_for_at_its_end_as_well() {
    const D: &str = "file:///w/d.cotl";
    let mut session = Session::ready(&[]);
    session.open(D, 1, "let n = 1\nlet m = n+n\n");
    assert_eq!(
        published(&session.0.settle()[0], D),
        r#""version": 1, "diagnostics": []"#
    );
    let n = location(D, 0, 4, 5);
    for at in [(1, 8), (1, 9), (1, 10), (1, 11), (0, 5)] {
        assert_eq!(session.given(D, at), n, "{at:?}");
    }
    assert_eq!(
        session.about("prepareRename", D, (1, 9), ""),
        [format!(r#"{{{}, "placeholder": "n"}}"#, part(1, 8, 9))]
    );
    assert_eq!(session.given(D, (1, 7)), "null");
}

/// A folder is named by a URI of the scheme `file` in each of its forms, and a
/// folder that is named twice is looked through once.
#[test]
fn a_folder_is_named_in_each_form_of_its_uri_and_looked_through_once() {
    let double = [(LIB, 3, 3, 9), (A, 1, 12, 18), (C, 1, 10, 16)];
    let listed = |folders: &str| {
        let mut session = Session::new(&files());
        session.say(&format!(
            r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"workspaceFolders": [{folders}]}}}}"#
        ));
        session.open(A, 1, OF_A);
        session.0.settle();
        let uses = session.uses(A, (1, 14), true);
        (uses, session.1.borrow().listed)
    };
    let (uses, once) = listed(r#"{"uri": "file:///w", "name": "w"}"#);
    assert_eq!(uses, locations(&double));
    for other in ["file:/w", "file://localhost/w", "file:///%77"] {
        let folder = format!(r#"{{"uri": "{other}", "name": "w"}}"#);
        assert_eq!(listed(&folder), (locations(&double), once), "{other}");
        let twice = format!("{folder}, {folder}");
        assert_eq!(listed(&twice), (locations(&double), once), "{other}");
    }
    // A folder of another machine, and what is no URI of a file, is passed over.
    for other in ["file://there/w", "file:w", "https://w/w", "/w"] {
        let folder = format!(r#"{{"uri": "{other}", "name": "w"}}"#);
        assert_eq!(listed(&folder), (locations(&double[..2]), 0), "{other}");
    }
}

/// What `textDocument/formatting` is answered with (RFC 0020, "The layout").
#[test]
fn a_document_is_given_its_layout_as_one_edit_of_whole_lines() {
    const D: &str = "file:///w/d.cotl";
    let mut session = Session::ready(&[]);
    let layout = |session: &mut Session, options: &str| {
        let mut said = session.say(&format!(
            r#"{{"jsonrpc": "2.0", "id": 7, "method": "textDocument/formatting", "params": {{"textDocument": {{"uri": "{D}"}}{options}}}}}"#
        ));
        assert_eq!(said.len(), 1, "{said:?}");
        said.pop().expect("an answer")
    };
    let edit = |from: u32, to: (u32, u32), text: &str| {
        format!(
            r#"{{"jsonrpc": "2.0", "id": 7, "result": [{{"range": {{"start": {{"line": {from}, "character": 0}}, "end": {{"line": {}, "character": {}}}}}, "newText": "{text}"}}]}}"#,
            to.0, to.1
        )
    };
    let none = r#"{"jsonrpc": "2.0", "id": 7, "result": []}"#;
    let tabs = r#", "options": {"tabSize": 8, "insertSpaces": false}"#;
    // A document that is not open has no edit.
    assert_eq!(layout(&mut session, tabs), none);
    // The lines from the first that differs to the last that differs, whole, with a
    // line between them that does not differ; the lines around them are not named.
    // The document is not read for it: nothing is published before the answer.
    session.open(
        D,
        1,
        "let a = 1\nlet   b = [\n1,\n  2]\nlet c = 3\nlet  d = 4\nlet e = 5\n",
    );
    let wanted = edit(1, (6, 0), r"let b = [\n  1,\n  2]\nlet c = 3\nlet d = 4\n");
    assert_eq!(layout(&mut session, tabs), wanted);
    // What the request says of tabs and of spaces is not read, and neither is it
    // missed where the request says nothing.
    assert_eq!(layout(&mut session, ""), wanted);
    assert_eq!(
        layout(&mut session, r#", "options": {"tabSize": "x"}"#),
        wanted
    );
    // A document that is in the layout has no edit.
    session.change(D, 2, "let a = 1\nlet b = [\n  1,\n  2]\n");
    assert_eq!(layout(&mut session, tabs), none);
    // A last line without its end: the edit ends at the end of the document.
    session.change(D, 3, "let a = 1\nlet b=2");
    assert_eq!(layout(&mut session, tabs), edit(1, (1, 7), r"let b = 2\n"));
    // Empty lines at the end are taken out, and nothing is put in their place.
    session.change(D, 4, "let a = 1\n\n\n");
    assert_eq!(layout(&mut session, tabs), edit(1, (3, 0), ""));
    // Lines that end with a carriage return and a line feed: the edit puts whole
    // lines in the place of whole lines, and no end of it stands between the two.
    session.change(D, 5, "let a = [\r\n1,\n2]\r\nlet c = 3\r\n");
    assert_eq!(
        layout(&mut session, tabs),
        edit(1, (3, 0), r"  1,\r\n  2]\r\n")
    );
    // A character of two code units before the part does not move it.
    session.change(D, 6, "let a = \"\u{1f600}\"\nlet  b = 1\n");
    assert_eq!(layout(&mut session, tabs), edit(1, (2, 0), r"let b = 1\n"));
    // A document that the grammar refuses has no edit: its diagnostics say why.
    session.change(D, 7, "let   a = [1,\nlet b = 2\n");
    assert_eq!(layout(&mut session, tabs), none);
    let said = session.0.settle();
    assert!(
        published(&said[0], D).contains(r#""code": "syntax""#),
        "{said:?}"
    );
    // A document whose layout is over the limit of a file is left, and the answer says
    // why: its diagnostics have nothing to say of it.
    let deep = format!(
        "let a = {}{}1\n{}",
        "[\n".repeat(60),
        "1,\n".repeat(9_000),
        "]\n".repeat(60)
    );
    session.change(D, 8, &deep);
    assert_eq!(
        layout(&mut session, tabs),
        failed(
            "7",
            -32803,
            "the layout of the document is over the limit of a file: its lines stand many levels in"
        )
    );
    // A request that names no document is answered with an error.
    assert_eq!(
        session.say(
            r#"{"jsonrpc": "2.0", "id": 8, "method": "textDocument/formatting", "params": {}}"#
        ),
        [failed("8", -32602, "the request names no document")]
    );
}

/// A place of the desk whose files have 80 bytes at most.
const NARROW: &str =
    r#"{"place": "desk", "level": 3, "packs": ["desk"], "keeps": true, "limits": {"file": 80}}"#;

impl Session {
    /// A session of an editor that has the folder `/w` open, and no document.
    fn in_w(files: &[(&str, &str)]) -> Self {
        let mut session = Self::new(files);
        let said = session.say(
            r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"workspaceFolders": [{"uri": "file:///w", "name": "w"}]}}"#,
        );
        assert_eq!(said.len(), 1);
        session
    }
}

/// A file that is not open is read at the place that its own line says, as it is
/// when it is open, and not at the place of the file that gives the name
/// (RFC 0017, "The language: a file that says its place").
#[test]
fn a_file_that_is_not_open_is_read_at_its_own_place() {
    // The file that gives the name says a place of short files. A file that uses it
    // says none, and is longer than a file may be at that place.
    let lib = "place \"narrow.json\"\nfn double(n) = n * 2\n";
    let user = "use \"lib.cotl\" as lib\nlet a = lib.double(1)\nlet b = lib.double(2)\nlet c = lib.double(3)\n";
    assert!(lib.len() <= 80 && user.len() > 80);
    // The other way: a file that says the place of short files and is longer uses
    // one that says no place. It has an error where it is read, and no name in it
    // is found, open or not.
    let wide = "fn triple(n) = n * 3\n";
    let over =
        "place \"narrow.json\"\nuse \"wide.cotl\" as w\nlet a = w.triple(1)\nlet b = w.triple(2)\n";
    assert!(over.len() > 80);
    let held = [
        ("/w/narrow.json", NARROW),
        ("/w/lib.cotl", lib),
        ("/w/user.cotl", user),
        ("/w/wide.cotl", wide),
        ("/w/over.cotl", over),
    ];
    let mut session = Session::in_w(&held);
    session.open(LIB, 1, lib);
    assert_eq!(session.0.settle().len(), 1);
    let user_uri = "file:///w/user.cotl";
    let double = [
        (LIB, 1, 3, 9),
        (user_uri, 1, 12, 18),
        (user_uri, 2, 12, 18),
        (user_uri, 3, 12, 18),
    ];
    assert_eq!(session.uses(LIB, (1, 5), true), locations(&double));
    let wide_uri = "file:///w/wide.cotl";
    session.open(wide_uri, 1, wide);
    assert_eq!(session.0.settle().len(), 1);
    let triple = [(wide_uri, 0, 3, 9)];
    assert_eq!(session.uses(wide_uri, (0, 5), true), locations(&triple));
    session.open("file:///w/over.cotl", 1, over);
    assert_eq!(session.0.settle().len(), 1);
    assert_eq!(session.uses(wide_uri, (0, 5), true), locations(&triple));
}

/// The place of what a line names is built once for a request, by whatever path
/// each file names it, and no more than 32 places are built for one.
#[test]
fn the_place_of_a_line_is_built_once_for_a_request_and_few_are() {
    let lib = "fn double(n) = n * 2\n";
    let below = "place \"../narrow.json\"\nuse \"../lib.cotl\" as l\nlet a = l.double(1)\n";
    let beside = "use \"lib.cotl\" as l\nlet a = l.double(1)\n";
    let names: Vec<String> = (10..50).map(|n| format!("/w/d{n}/u.cotl")).collect();
    let mut held = vec![
        ("/w/narrow.json", NARROW),
        ("/w/lib.cotl", lib),
        ("/w/b1.cotl", beside),
        ("/w/b2.cotl", beside),
    ];
    held.extend(names.iter().map(|name| (name.as_str(), below)));
    let mut session = Session::in_w(&held);
    session.open(LIB, 1, lib);
    assert_eq!(session.0.settle().len(), 1);
    let before = session.1.borrow().hosts;
    let more = r#", "context": {"includeDeclaration": false}"#;
    let said = session.about("references", LIB, (0, 5), more);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].matches(r#""uri""#).count(), 42, "{said:?}");
    // Two places for 42 files: the tool's own, and the one of the file.
    assert_eq!(session.1.borrow().hosts - before, 2);

    // Each file names a place of its own: 32 are built, and with one more the
    // server says that the folders hold more than it looks through.
    let places: Vec<String> = (10..43).map(|n| format!("/w/p{n}.json")).collect();
    let users: Vec<(String, String)> = (10..43)
        .map(|n| {
            let text = format!("place \"p{n}.json\"\nuse \"lib.cotl\" as l\nlet a = l.double(1)\n");
            (format!("/w/e{n}.cotl"), text)
        })
        .collect();
    for (count, warned) in [(32, false), (33, true)] {
        let mut held = vec![("/w/lib.cotl", lib)];
        held.extend(places.iter().map(|name| (name.as_str(), NARROW)));
        let users = users.iter().take(count);
        held.extend(users.map(|(name, text)| (name.as_str(), text.as_str())));
        let mut session = Session::in_w(&held);
        session.open(LIB, 1, lib);
        assert_eq!(session.0.settle().len(), 1);
        let said = session.about("references", LIB, (0, 5), more);
        assert_eq!(said.len(), 1 + usize::from(warned), "{said:?}");
        let answer = said.last().expect("an answer");
        assert_eq!(answer.matches(r#""uri""#).count(), 32, "{said:?}");
        if warned {
            assert!(
                said[0].contains(r#""method": "window/showMessage", "params": {"type": 2, "message": "cotl: the open folders hold more than is looked through for one request (100000 entries, 16 MiB of files of cotl, 32 places that files of cotl say)."#),
                "{said:?}"
            );
        }
    }
}

/// A name that other files may name is written anew where the file that gives it
/// lies in no folder that the editor has open: in the open documents, and the server
/// says that no other file was looked at.
#[test]
fn a_rename_outside_the_open_folders_says_that_only_the_documents_are_changed() {
    let said_so = |said: &[String]| {
        said.len() == 2
            && said[0]
                == r#"{"jsonrpc": "2.0", "method": "window/showMessage", "params": {"type": 2, "message": "cotl: lib.cotl lies in no folder that the editor has open: the name is written anew in the documents that are open, and a file that is not open and names it is not seen."}}"#
    };
    let twice = edits("twice", &[(LIB, &[(3, 3, 9)]), (A, &[(1, 12, 18)])]);
    let new = r#", "newName": "twice""#;
    let open = |session: &mut Session| {
        session.open(A, 1, OF_A);
        assert_eq!(session.0.settle().len(), 1);
    };
    // No folder is open.
    let mut session = Session::ready(&files());
    open(&mut session);
    let said = session.about("rename", A, (1, 14), new);
    assert!(said_so(&said), "{said:?}");
    assert_eq!(said[1], twice);
    // The uses of the name are found as before, and nothing is said of them.
    let more = r#", "context": {"includeDeclaration": true}"#;
    assert_eq!(session.about("references", A, (1, 14), more).len(), 1);
    // A name of the document's own, which no other file may name; and a rename
    // that is refused.
    assert_eq!(session.about("rename", A, (3, 3), new).len(), 1);
    let said = session.about("rename", A, (1, 14), r#", "newName": "size""#);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(
        said[0],
        r#""error": {"code": -32803, "message": "`size` cannot be the name: lib.cotl:4:4: the name `size` is given twice in this file"}"#
    );
    // A folder is open, and it is not the one of the file.
    let mut session = Session::new(&files());
    let said = session.say(
        r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"workspaceFolders": [{"uri": "file:///w/sub", "name": "sub"}, {"uri": "file:///w/li", "name": "li"}]}}"#,
    );
    assert_eq!(said.len(), 1);
    open(&mut session);
    let said = session.about("rename", A, (1, 14), new);
    assert!(said_so(&said), "{said:?}");
    // The folder of the file is open: nothing is said.
    let mut session = Session::in_folder(&files());
    let said = session.about("rename", A, (1, 14), new);
    assert_eq!(said.len(), 1, "{said:?}");
}

/// A declared record is shown with its fields, found where it is declared from a type and
/// from a use, and offered as a function is.
#[test]
fn a_declared_record_is_known_to_an_editor() {
    let mut session = Session::ready(&[]);
    let text = "# What a service says.\nrecord release {\n  tag_name: text,\n  size: size = {},\n}\nrecord size { w: int = 80 }\nfn tag(r: release) = release(r).tag_name\nfn all(xs: [size]) = xs\n";
    session.open(A, 1, text);
    session.0.settle();
    let shown = r#""value": "```cotl\nrecord release {\n  tag_name: text,\n  size: size = {},\n}\n```\nWhat a service says.""#;
    for (line, character) in [(1, 9), (6, 12), (6, 23)] {
        let said = session.ask("hover", A, line, character);
        assert!(said.contains(shown), "{line}:{character} {said}");
        let said = session.ask("definition", A, line, character);
        let declared = r#""range": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 14}}"#;
        assert!(said.contains(declared), "{line}:{character} {said}");
    }
    let said = session.ask("hover", A, 7, 13);
    assert!(
        said.contains(r"```cotl\nrecord size { w: int = 80 }\n```"),
        "{said}"
    );
    // Any white space may stand behind the word `record`.
    for (version, between) in [(10, "  "), (11, "\n  ")] {
        let of = format!("record{between}size {{ w: int = 80 }}\nfn all(xs: [size]) = xs\n");
        session.change(A, version, &of);
        session.0.settle();
        let line = of.lines().count() as u32 - 1;
        let said = session.ask("hover", A, line, 13);
        assert!(said.contains("size { w: int = 80 }"), "{between:?} {said}");
    }
    // A type of the language tells nothing, also where a function has its name.
    session.change(A, 12, "fn text(x: text) = x\n");
    session.0.settle();
    let nothing = r#"{"jsonrpc": "2.0", "id": 7, "result": null}"#;
    assert_eq!(session.ask("hover", A, 0, 12), nothing);
    session.change(A, 13, text);
    session.0.settle();
    let said = session.ask("completion", A, 6, 23);
    for name in ["release", "size"] {
        let offered = format!(r#"{{"label": "{name}", "kind": 3, "detail": "record {name}"}}"#);
        assert!(said.contains(&offered), "{said}");
    }
}

/// One of several records is shown with their names, and each leads to its declaration and is
/// written anew with it.
#[test]
fn one_of_several_records_is_known_to_an_editor() {
    let text = "record added { kind: \"added\" }\nrecord removed { kind: \"removed\" }\n# What became of it.\nrecord change = added | removed\nfn f(c: change) = c.kind\n";
    let mut session = Session::in_folder(&[("/w/a.cotl", text)]);
    session.open(A, 1, text);
    session.0.settle();
    let shown = r#""value": "```cotl\nrecord change = added | removed\n```\nWhat became of it.""#;
    for at in [(3, 9), (4, 9)] {
        let said = session.ask("hover", A, at.0, at.1);
        assert!(said.contains(shown), "{at:?} {said}");
        assert_eq!(session.given(A, at), location(A, 3, 7, 13), "{at:?}");
    }
    assert_eq!(session.given(A, (3, 25)), location(A, 1, 7, 14));
    let wanted = edits("gone", &[(A, &[(1, 7, 14), (3, 24, 31)])]);
    assert_eq!(session.renamed(A, (3, 25), "gone"), wanted);
}

/// A list that is read as a whole is shown with the type of its elements, which leads to its
/// declaration and is written anew with it.
#[test]
fn a_list_that_is_read_as_a_whole_is_known_to_an_editor() {
    let text = "record review { user: text }\n# What the service says.\nrecord reviews = [[review]]\nfn f(all: reviews) = reviews(all)[0]\n";
    let mut session = Session::in_folder(&[("/w/a.cotl", text)]);
    session.open(A, 1, text);
    session.0.settle();
    let shown = r#""value": "```cotl\nrecord reviews = [[review]]\n```\nWhat the service says.""#;
    for at in [(2, 9), (3, 12), (3, 23)] {
        let said = session.ask("hover", A, at.0, at.1);
        assert!(said.contains(shown), "{at:?} {said}");
        assert_eq!(session.given(A, at), location(A, 2, 7, 14), "{at:?}");
    }
    assert_eq!(session.given(A, (2, 21)), location(A, 0, 7, 13));
    let wanted = edits("comment", &[(A, &[(0, 7, 13), (2, 19, 25)])]);
    assert_eq!(session.renamed(A, (2, 21), "comment"), wanted);
}

/// The parts that a `match` has not are begun behind those that are there, by an action that
/// is no fix.
#[test]
fn the_parts_that_a_match_lacks_are_begun_for_a_person() {
    let head = "record a { kind: \"a\" }\nrecord b { kind: \"b\" }\nrecord c { kind: \"c\" }\nrecord every = a | b | c\n";
    let rows = [
        (
            "fn f(x: every) = [match x {\n  a => 1\n  b => 2\n}]\n",
            "add the part `c`",
            (7, 0),
            r"  c =>\n",
        ),
        (
            "action f(x: every) {\n  match x {\n    a { stop }\n  }\n}\n",
            "add the 2 parts that are missing",
            (7, 0),
            r"    b { }\n    c { }\n",
        ),
        (
            "fn f(x: every) = match x { a => 1 }\n",
            "add the 2 parts that are missing",
            (4, 33),
            "; b =>; c =>",
        ),
    ];
    let mut session = Session::ready(&[]);
    session.open(A, 1, "");
    for (version, (source, title, (line, character), written)) in (2..).zip(rows) {
        session.change(A, version, &format!("{head}{source}"));
        session.0.settle();
        // Asked for at the word `match`.
        let at = source.lines().position(|line| line.contains("match"));
        let at = at.expect("the line of the `match`");
        let word = source.lines().nth(at).and_then(|line| line.find("match"));
        let word = word.expect("the word") as u32;
        let said = session.ask("codeAction", A, 4 + at as u32, word);
        let place = format!(r#"{{"line": {line}, "character": {character}}}"#);
        let edit = format!(
            r#"[{{"range": {{"start": {place}, "end": {place}}}, "newText": "{written}"}}]"#
        );
        assert_eq!(said.matches(r#""title""#).count(), 1, "{said}");
        for part in [
            format!(r#""title": "{title}", "kind": "quickfix""#),
            r#""code": "missing_case""#.to_owned(),
            r#""isPreferred": false"#.to_owned(),
            edit,
        ] {
            assert!(said.contains(&part), "{part}\n{said}");
        }
    }
    // Where the value may be anything there is nothing to begin.
    session.change(A, 9, "fn f(x: int) = match x { 1 => 1 }\n");
    session.0.settle();
    let nothing = r#"{"jsonrpc": "2.0", "id": 7, "result": []}"#;
    assert_eq!(session.ask("codeAction", A, 0, 15), nothing);
}

/// A type that names a record of another file leads there, and is written anew with it.
#[test]
fn a_record_of_another_file_is_followed_from_a_type() {
    let lib = "record size { w: int = 80 }\nfn wide(s: size) = s.w\n";
    let c = "use \"../lib.cotl\" as l\nrecord box { of: l.size, all: [l.size] = [] }\nfn f(x: l.size) = l.size(x)\n";
    let text = "use \"lib.cotl\" as lib\nfn f(x: [lib.size]) = lib.size(x[0])\n";
    let mut session = Session::in_folder(&[("/w/lib.cotl", lib), ("/w/sub/c.cotl", c)]);
    session.open(A, 1, text);
    session.0.settle();
    for at in [(1, 14), (1, 27)] {
        assert_eq!(session.given(A, at), location(LIB, 0, 7, 11), "{at:?}");
    }
    assert_eq!(session.given(A, (1, 10)), location(A, 0, 18, 21));
    let wanted = edits(
        "extent",
        &[
            (LIB, &[(0, 7, 11), (1, 11, 15)]),
            (A, &[(1, 13, 17), (1, 26, 30)]),
            (C, &[(1, 19, 23), (1, 33, 37), (2, 10, 14), (2, 20, 24)]),
        ],
    );
    assert_eq!(session.renamed(A, (1, 14), "extent"), wanted);
}

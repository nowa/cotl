//! `cotl lsp` (RFC 0020): the tool as a server for an editor, spoken to through its
//! pipes, and held against `cotl check` and `cotl fmt`.

use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use cotl_core::{Limits, Value};
use cotl_lsp::Frame;

mod common;

use common::{Running, Starts};

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-lsp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tool() -> Command {
    let mut tool = Command::new(env!("CARGO_BIN_EXE_cotl"));
    tool.env_clear().env("PATH", "/usr/bin:/bin");
    tool
}

/// The tool with its words, to its end.
fn cotl(words: &[&str]) -> Output {
    tool().args(words).ended()
}

/// A value of JSON, read as the language reads it.
fn json(text: &str) -> Value {
    let read = Value::from_json(text, Limits::default());
    read.unwrap_or_else(|failure| panic!("{}: {text}", failure.message))
}

/// The field of an object at the end of a row of names.
fn at<'a>(value: &'a Value, names: &[&str]) -> &'a Value {
    names.iter().fold(value, |value, name| match value {
        Value::Record(record) => record
            .get_str(name)
            .unwrap_or_else(|| panic!("no `{name}` in {value:?}")),
        _ => panic!("no object for `{name}`: {value:?}"),
    })
}

fn text_at(value: &Value, names: &[&str]) -> String {
    match at(value, names) {
        Value::Text(text) => text.as_str().to_owned(),
        other => panic!("no text: {other:?}"),
    }
}

fn int_at(value: &Value, names: &[&str]) -> i64 {
    match at(value, names) {
        Value::Int(number) => *number,
        other => panic!("no int: {other:?}"),
    }
}

fn list_at(value: &Value, names: &[&str]) -> Vec<Value> {
    match at(value, names) {
        Value::List(list) => list.as_slice().to_vec(),
        other => panic!("no list: {other:?}"),
    }
}

/// A text as it stands in JSON, in its quotes.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The server, started, with its pipes.
struct Client {
    child: Running,
    input: Option<ChildStdin>,
    said: Receiver<String>,
}

impl Client {
    fn start(words: &[&str]) -> Self {
        let mut child = tool()
            .arg("lsp")
            .args(words)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let input = child.stdin.take();
        let mut output = BufReader::new(child.stdout.take().expect("a pipe"));
        let (read, said) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(Frame::Body(body))) = cotl_lsp::framed(&mut output) {
                let body = String::from_utf8(body).expect("a body of UTF-8");
                if read.send(body).is_err() {
                    break;
                }
            }
        });
        Self { child, input, said }
    }

    /// A session after `initialize`.
    fn ready() -> Self {
        let mut client = Self::start(&[]);
        client.send(r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"capabilities": {}}}"#);
        let answer = client.next();
        assert_eq!(text_at(&answer, &["result", "serverInfo", "name"]), "cotl");
        client.send(r#"{"jsonrpc": "2.0", "method": "initialized", "params": {}}"#);
        client
    }

    fn send(&mut self, body: &str) {
        let input = self.input.as_mut().expect("the input is open");
        cotl_lsp::frame(input, body).expect("the server reads");
        input.flush().expect("the server reads");
    }

    /// The next message of the server.
    fn next(&mut self) -> Value {
        let said = self.said.recv_timeout(Duration::from_secs(20));
        json(&said.expect("the server says something within twenty seconds"))
    }

    fn open(&mut self, uri: &str, text: &str) {
        self.send(&format!(
            r#"{{"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {{"textDocument": {{"uri": {}, "languageId": "cotl", "version": 1, "text": {}}}}}}}"#,
            quoted(uri),
            quoted(text)
        ));
    }

    /// The diagnostics of a document that was opened or changed.
    fn diagnostics(&mut self, uri: &str) -> Vec<Value> {
        let said = self.next();
        assert_eq!(
            text_at(&said, &["method"]),
            "textDocument/publishDiagnostics"
        );
        assert_eq!(text_at(&said, &["params", "uri"]), uri);
        list_at(&said, &["params", "diagnostics"])
    }

    /// Closes the input, and gives the status and what stood on the standard error.
    fn end(mut self) -> (Option<i32>, String) {
        drop(self.input.take());
        let output = self.child.ended();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }
}

const DOOR: &str = r#"{"pack": "door", "version": 1, "events": [{"name": "knock"}]}"#;

/// Invariant 1: the diagnostics of a document are the findings that `cotl check`
/// gives for a file with the same text at the same path.
#[test]
fn the_diagnostics_of_a_document_are_the_findings_of_check() {
    let scratch = Scratch::new("check");
    scratch.file("door.json", DOOR);
    scratch.file("lib.cotl", "let size = 1\nfn double(n) = n * 2\n");
    let texts = [
        // A script without an error, one with errors of the reader and of the names,
        // and one with a warning and with an example that does not hold.
        "action main(name) {\n  out.print f\"hello {name}\"\n}\n",
        "action main(a) {\n  if a && !a || a { out.print \"x\" }\n  proc.rum [\"ls\"]\n  out.print missing\n}\n",
        // Files of rules, by their first lines: at `serve` with the lines of a
        // program, and with the pack of a file. Without the line, a rule is no item
        // of a script.
        "place serve lines build\nkeep failures = 0\non build mode restart {\n  proc.run [\"make\"] else {\n    set failures += 1\n  }\n}\n",
        "place serve pack \"door.json\"\non knock {\n  out.print \"who\"\n}\non ring {\n}\n",
        "on build {\n  out.print \"x\"\n}\n",
        // A line that names what is not there, and one that names a place that the
        // tool has not.
        "place serve pack \"none.json\"\non knock {\n}\n",
        "place garden\nlet a = 1\n",
        // A file that uses another, and what the other does not give.
        "use \"lib.cotl\" as lib\nuse \"gone.cotl\" as gone\nlet a = lib.double(lib.size) + lib.more\n",
        "",
        "action main(name) {\n  out.print \"hello {name}\"\n}\nexample 1 + 1 gives 3\n",
    ];
    let mut client = Client::ready();
    for (number, text) in texts.iter().enumerate() {
        let path = scratch.file(&format!("d{number}.cotl"), text);
        let checked = cotl(&["check", "--json", &path]);
        // Every line but the last, which counts them.
        let printed = String::from_utf8_lossy(&checked.stdout).into_owned();
        let mut lines: Vec<&str> = printed.lines().collect();
        let summary = lines.pop().expect("a summary");
        assert!(
            summary.starts_with(r#"{"kind": "summary", "files": 1, "#),
            "{summary}"
        );
        let findings: Vec<Value> = lines.into_iter().map(json).collect();
        let uri = format!("file://{path}");
        client.open(&uri, text);
        let diagnostics = client.diagnostics(&uri);
        assert_eq!(
            diagnostics.len(),
            findings.len(),
            "{text}\n{findings:?}\n{diagnostics:?}"
        );
        for (finding, diagnostic) in findings.iter().zip(&diagnostics) {
            // The texts here are ASCII: a column is a count of code units and one.
            for (of_finding, of_diagnostic) in [
                ("line", ["range", "start", "line"]),
                ("column", ["range", "start", "character"]),
                ("end_line", ["range", "end", "line"]),
                ("end_column", ["range", "end", "character"]),
            ] {
                assert_eq!(
                    int_at(finding, &[of_finding]) - 1,
                    int_at(diagnostic, &of_diagnostic),
                    "{of_finding} of {finding:?}"
                );
            }
            let severity = if text_at(finding, &["level"]) == "error" {
                1
            } else {
                2
            };
            assert_eq!(int_at(diagnostic, &["severity"]), severity);
            assert_eq!(text_at(diagnostic, &["code"]), text_at(finding, &["code"]));
            assert_eq!(text_at(diagnostic, &["source"]), "cotl");
            let message = text_at(diagnostic, &["message"]);
            let first = message.lines().next().unwrap_or_default();
            assert_eq!(first, text_at(finding, &["message"]));
        }
        // What the texts are here for.
        let codes: Vec<String> = diagnostics
            .iter()
            .map(|one| text_at(one, &["code"]))
            .collect();
        let expected: &[&str] = match number {
            0 | 2 | 8 => &[],
            1 => &["syntax", "syntax", "syntax", "no_action", "no_fact"],
            9 => &["plain_braces", "bad_example"],
            3 => &["no_event"],
            4 => &["not_here"],
            5 | 6 => &["not_here"],
            7 => &["syntax", "no_fact"],
            _ => unreachable!(),
        };
        assert_eq!(codes, expected, "{text}");
        // A warning is of severity 2, and its hint and its nearest names stand on
        // lines of their own after the message.
        if number == 9 {
            assert_eq!(int_at(&diagnostics[0], &["severity"]), 2);
        }
        if number == 1 {
            let message = text_at(&diagnostics[3], &["message"]);
            assert_eq!(
                message, "no action is named `proc.rum`\nnearest: proc.run",
                "{text}"
            );
        }
    }
    client.send(r#"{"jsonrpc": "2.0", "id": 1, "method": "shutdown"}"#);
    assert_eq!(*at(&client.next(), &["result"]).kind().as_str(), *"none");
    client.send(r#"{"jsonrpc": "2.0", "method": "exit"}"#);
    assert_eq!(client.end(), (Some(0), String::new()));
}

/// A document is read at the place of its own line, which raises no limit: what may is in the
/// message that an editor shows.
#[test]
fn a_document_raises_no_limit_by_its_line() {
    let scratch = Scratch::new("raised");
    let folder = std::fs::canonicalize(&scratch.0).expect("the folder is there");
    let folder = folder.to_str().expect("a path of UTF-8").to_owned();
    scratch.file(
        "raised.json",
        r#"{"place": "raised", "level": 3, "packs": ["out"], "limits": {"list": 1000001}}"#,
    );
    let text = "place \"raised.json\" lines knock\n";
    scratch.file("rules.cotl", text);
    let mut client = Client::start(&[]);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"capabilities": {{}}, "rootUri": {}}}}}"#,
        quoted(&format!("file://{folder}"))
    ));
    client.next();
    let uri = format!("file://{folder}/rules.cotl");
    client.open(&uri, text);
    let said = client.diagnostics(&uri);
    assert_eq!(said.len(), 1);
    assert_eq!(
        text_at(&said[0], &["message"]),
        "the file `raised.json` cannot be taken as a place: the place has more than the place \
         `serve` may have: `limits.list` 1000001, past 1000000\nhint: `--place FILE` on the \
         command line may raise `limits`, and the line of a file may not"
    );
    client.end();
}

/// Invariant 2: putting in the fix of each error of a document is what `cotl check
/// --fix` does.
#[test]
fn the_fixes_of_a_document_are_those_of_check_fix() {
    let scratch = Scratch::new("fix");
    let text = "action main(a, b) {\n  if a && !b || a != null {\n    out.print \"é😀\" ; out.print a && b\n  }\n}\n";
    let path = scratch.file("a.cotl", text);
    let uri = format!("file://{path}");
    let mut client = Client::ready();
    client.open(&uri, text);
    let errors = client.diagnostics(&uri).len();
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 2, "method": "textDocument/codeAction", "params": {{"textDocument": {{"uri": {}}}, "range": {{"start": {{"line": 0, "character": 0}}, "end": {{"line": 99, "character": 0}}}}, "context": {{"diagnostics": []}}}}}}"#,
        quoted(&uri)
    ));
    let answer = client.next();
    let actions = list_at(&answer, &["result"]);
    assert_eq!(actions.len(), errors, "{answer:?}");
    // Each edit, put into the lines of the text from the last one back.
    let mut lines: Vec<Vec<u16>> = text
        .split('\n')
        .map(|line| line.encode_utf16().collect())
        .collect();
    let mut edits = Vec::new();
    for action in &actions {
        assert_eq!(text_at(action, &["kind"]), "quickfix");
        assert!(text_at(action, &["title"]).starts_with("fix: "));
        let of_uri = list_at(action, &["edit", "changes", &uri]);
        assert_eq!(of_uri.len(), 1);
        let edit = &of_uri[0];
        let line = int_at(edit, &["range", "start", "line"]);
        assert_eq!(line, int_at(edit, &["range", "end", "line"]));
        edits.push((
            line as usize,
            int_at(edit, &["range", "start", "character"]) as usize,
            int_at(edit, &["range", "end", "character"]) as usize,
            text_at(edit, &["newText"]),
        ));
    }
    edits.sort();
    for (line, start, end, new) in edits.into_iter().rev() {
        lines[line].splice(start..end, new.encode_utf16());
    }
    let fixed: Vec<String> = lines
        .iter()
        .map(|line| String::from_utf16(line).expect("a text"))
        .collect();
    let checked = cotl(&["check", "--fix", &path]);
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    assert_eq!(
        fixed.join("\n"),
        std::fs::read_to_string(&path).expect("the file")
    );
    assert_ne!(fixed.join("\n"), text);
    client.end();
}

#[test]
fn the_server_ends_with_exit_and_with_its_input() {
    // The end of the input without `exit`, and `exit` without `shutdown`.
    assert_eq!(Client::ready().end(), (Some(1), String::new()));
    let mut client = Client::start(&["--stdio"]);
    client.send(r#"{"jsonrpc": "2.0", "method": "exit"}"#);
    assert_eq!(client.child.status().code(), Some(1));
    // What is no message is passed over with a line, and the server goes on.
    let mut client = Client::ready();
    let input = client.input.as_mut().expect("the input is open");
    input
        .write_all(b"Content-Type: x\r\n\r\n")
        .expect("the server reads");
    let long = cotl_lsp::MOST + 1;
    input
        .write_all(format!("Content-Length: {long}\r\n\r\n").as_bytes())
        .expect("the server reads");
    input
        .write_all(&vec![b' '; long as usize])
        .expect("the server reads");
    client.send(r#"{"jsonrpc": "2.0", "id": 1, "method": "shutdown"}"#);
    assert_eq!(int_at(&client.next(), &["id"]), 1);
    client.send(r#"{"jsonrpc": "2.0", "method": "exit"}"#);
    let (status, errors) = client.end();
    assert_eq!(status, Some(0));
    assert_eq!(
        errors,
        format!(
            "cotl lsp: a header without `Content-Length` was passed over\n\
             cotl lsp: a message of {long} bytes was dropped: the most that is read is {}\n",
            cotl_lsp::MOST
        )
    );
    // The command takes no word but `--stdio`.
    let refused = cotl(&["lsp", "a.cotl"]);
    assert_eq!(refused.status.code(), Some(2));
    let errors = String::from_utf8_lossy(&refused.stderr);
    assert!(
        errors.starts_with(
            "cotl lsp: takes no word, and `a.cotl` is one\nusage: cotl lsp [--stdio]\n"
        ),
        "{errors}"
    );
    assert!(refused.stdout.is_empty());
}

/// A file that a document uses is the editor's text once it is open, and the
/// document is read again with it.
#[test]
fn a_file_that_is_open_is_read_as_the_editor_has_it() {
    let scratch = Scratch::new("open");
    let lib = scratch.file("lib.cotl", "let size = 1\n");
    let text = "use \"lib.cotl\" as lib\nlet a = lib.more\n";
    let path = scratch.file("a.cotl", text);
    let (uri, lib_uri) = (format!("file://{path}"), format!("file://{lib}"));
    let mut client = Client::ready();
    client.open(&uri, text);
    let found = client.diagnostics(&uri);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(text_at(&found[0], &["code"]), "no_fact");
    // The disk still holds the file without `more`.
    client.open(&lib_uri, "let size = 1\nlet more = 2\n");
    assert_eq!(client.diagnostics(&uri).len(), 0);
    assert_eq!(client.diagnostics(&lib_uri).len(), 0);
    // A document of another scheme is read as a script, and has no folder.
    client.open("untitled:Untitled-1", "place \"quiet.json\"\nlet a = 1\n");
    let found = client.diagnostics("untitled:Untitled-1");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(text_at(&found[0], &["code"]), "not_here");
    assert_eq!(
        text_at(&found[0], &["message"]),
        "the document is no file, and has no folder to find the files of this line from"
    );
    client.end();
}

/// A place in a file is read at each change of a document that names it: the host of
/// such a document is not kept, as the one of a place of the tool is.
#[test]
fn a_place_in_a_file_is_read_at_each_change() {
    let scratch = Scratch::new("place");
    scratch.file(
        "quiet.json",
        r#"{"place": "quiet", "level": 3, "packs": ["out", "file"]}"#,
    );
    let text = "place \"quiet.json\"\naction main() { out.print \"x\" }\n";
    let path = scratch.file("a.cotl", text);
    let uri = format!("file://{path}");
    let mut client = Client::ready();
    client.open(&uri, text);
    assert_eq!(client.diagnostics(&uri).len(), 0);
    // The place loses the pack of `out.print`, and the document is changed to the
    // text that it had.
    scratch.file(
        "quiet.json",
        r#"{"place": "quiet", "level": 3, "packs": ["file"]}"#,
    );
    let change = |version: u32| {
        format!(
            r#"{{"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {{"textDocument": {{"uri": {}, "version": {version}}}, "contentChanges": [{{"text": {}}}]}}}}"#,
            quoted(&uri),
            quoted(text)
        )
    };
    client.send(&change(2));
    let found = client.diagnostics(&uri);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(text_at(&found[0], &["code"]), "not_here");
    assert_eq!(int_at(&found[0], &["range", "start", "line"]), 1);
    // A document at a place of the tool, changed, is read as before.
    let script = "action main() { out.print \"x\" }\n";
    let other = format!("file://{}", scratch.file("b.cotl", script));
    client.open(&other, script);
    assert_eq!(client.diagnostics(&other).len(), 0);
    client.open(&other, "place run\nlet a = nowhere\n");
    let found = client.diagnostics(&other);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(text_at(&found[0], &["code"]), "no_fact");
    client.end();
}

/// The uses of a name are found in the files of the folder that the editor has
/// open, and the edits that write it in another way leave files that `cotl check`
/// takes: the tool's own disk, with what a folder may hold beside files of cotl.
#[test]
fn a_name_is_written_anew_in_the_files_of_the_open_folder() {
    let scratch = Scratch::new("rename");
    let folder = std::fs::canonicalize(&scratch.0).expect("the folder is there");
    let folder = folder.to_str().expect("a path of UTF-8").to_owned();
    for below in ["sub", ".kept", "sub/deep", "target/debug", "node_modules/p"] {
        std::fs::create_dir_all(scratch.0.join(below)).expect("a folder is made");
    }
    let lib = "let size = 2\nfn double(n, by = 2) = n * by\n";
    let a = "use \"lib.cotl\" as lib\nlet a = lib.double(lib.size, by=3)\n";
    let c = "use \"../../lib.cotl\" as l\nlet c = l.double(1)\n";
    scratch.file("lib.cotl", lib);
    scratch.file("a.cotl", a);
    scratch.file("sub/deep/c.cotl", c);
    // What is not looked through, and what is not read: a folder with a dot first,
    // a link to a folder above, which would be gone through without end, a link to
    // a folder outside, in which a file uses the file, a file that is no UTF-8, and
    // a pipe with the ending of a file of cotl, which nobody writes to. And a link
    // to a file: it is that file, which is read once. And a folder that says that it
    // is a cache, as cargo's does, and the packages of npm.
    scratch.file(".kept/d.cotl", c);
    scratch.file(
        "target/CACHEDIR.TAG",
        "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n",
    );
    scratch.file("target/debug/t.cotl", c);
    scratch.file("node_modules/p/n.cotl", c);
    std::os::unix::fs::symlink(scratch.0.join("a.cotl"), scratch.0.join("sub/again.cotl"))
        .expect("a link is made");
    std::os::unix::fs::symlink(&scratch.0, scratch.0.join("sub/up")).expect("a link is made");
    let outside = Scratch::new("rename-outside");
    outside.file(
        "z.cotl",
        &format!("use \"{folder}/lib.cotl\" as l\nlet z = l.double(1)\n"),
    );
    std::os::unix::fs::symlink(&outside.0, scratch.0.join("sub/out")).expect("a link is made");
    std::fs::write(scratch.0.join("sub/bytes.cotl"), [0xff, 0xfe]).expect("a file is written");
    let pipe = scratch.0.join("sub/pipe.cotl");
    let made = Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo starts").success());

    let mut client = Client::start(&[]);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"capabilities": {{}}, "rootUri": {}}}}}"#,
        quoted(&format!("file://{folder}"))
    ));
    let answer = client.next();
    assert!(matches!(
        at(&answer, &["result", "capabilities", "definitionProvider"]),
        Value::Bool(_)
    ));
    let uri = format!("file://{folder}/a.cotl");
    client.open(&uri, a);
    assert_eq!(client.diagnostics(&uri).len(), 0);
    let about = format!(
        r#""params": {{"textDocument": {{"uri": {}}}, "position": {{"line": 1, "character": 14}}"#,
        quoted(&uri)
    );
    // Where it is given: in the file that is used.
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 1, "method": "textDocument/definition", {about}}}}}"#
    ));
    let answer = client.next();
    assert_eq!(
        text_at(&answer, &["result", "uri"]),
        format!("file://{folder}/lib.cotl")
    );
    assert_eq!(int_at(&answer, &["result", "range", "start", "line"]), 1);
    // Where it is used: there, in the document, and in the file two folders below.
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 2, "method": "textDocument/references", {about}, "context": {{"includeDeclaration": true}}}}}}"#
    ));
    let answer = client.next();
    let uses: Vec<String> = list_at(&answer, &["result"])
        .iter()
        .map(|used| text_at(used, &["uri"]))
        .collect();
    let files = ["lib.cotl", "a.cotl", "sub/deep/c.cotl"];
    assert_eq!(uses, files.map(|file| format!("file://{folder}/{file}")));
    // A name that the file gives already is refused, and says why.
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 4, "method": "textDocument/rename", {about}, "newName": "size"}}}}"#
    ));
    let answer = client.next();
    assert_eq!(int_at(&answer, &["error", "code"]), -32803);
    assert!(
        text_at(&answer, &["error", "message"]).contains("given twice"),
        "{answer:?}"
    );
    // Written in another way: the edits, put into the files, leave files that
    // `cotl check` takes.
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 3, "method": "textDocument/rename", {about}, "newName": "twice"}}}}"#
    ));
    let answer = client.next();
    let Value::Record(changes) = at(&answer, &["result", "changes"]) else {
        panic!("no changes: {answer:?}");
    };
    assert_eq!(changes.len(), 3);
    for (uri, edits) in changes.iter() {
        let path = uri.as_str().strip_prefix("file://").expect("a file");
        let text = std::fs::read_to_string(path).expect("the file is read");
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let Value::List(edits) = edits else {
            panic!("no edits: {edits:?}");
        };
        // The texts are ASCII, and each line has one edit at most.
        for edit in edits.iter() {
            let line = int_at(edit, &["range", "start", "line"]) as usize;
            let from = int_at(edit, &["range", "start", "character"]) as usize;
            let to = int_at(edit, &["range", "end", "character"]) as usize;
            lines[line].replace_range(from..to, &text_at(edit, &["newText"]));
        }
        std::fs::write(path, format!("{}\n", lines.join("\n"))).expect("the file is written");
    }
    for file in files {
        let path = format!("{folder}/{file}");
        let text = std::fs::read_to_string(&path).expect("the file is read");
        assert!(text.contains("twice") && !text.contains("double"), "{text}");
        let checked = cotl(&["check", "--json", &path]);
        assert!(checked.status.success(), "{checked:?}");
        assert_eq!(
            String::from_utf8_lossy(&checked.stdout),
            "{\"kind\": \"summary\", \"files\": 1, \"errors\": 0, \"warnings\": 0}\n"
        );
    }
    let (status, errors) = client.end();
    assert_eq!((status, errors.as_str()), (Some(1), ""));
}

/// What a text names that is no file is not opened, whether the editor has the text
/// open or a rename reads it in the folder: a pipe would be waited for without end,
/// and a device has no end.
#[test]
fn what_a_text_names_that_is_no_file_is_not_opened() {
    let scratch = Scratch::new("no-file");
    let folder = std::fs::canonicalize(&scratch.0).expect("the folder is there");
    let folder = folder.to_str().expect("a path of UTF-8").to_owned();
    let a = "use \"lib.cotl\" as lib\nlet a = lib.double(1)\n";
    let of_pipe = "use \"lib.cotl\" as l\nuse \"pipe.cotl\" as p\nlet c = l.double(1)\n";
    let placed = "place \"pipe.json\"\nuse \"lib.cotl\" as l\nlet c = l.double(1)\n";
    scratch.file("lib.cotl", "fn double(n) = n * 2\n");
    scratch.file("a.cotl", a);
    scratch.file("of-pipe.cotl", of_pipe);
    scratch.file(
        "of-zero.cotl",
        "use \"lib.cotl\" as l\nuse \"zero.cotl\" as z\nlet c = l.double(1)\n",
    );
    scratch.file("placed.cotl", placed);
    for pipe in ["pipe.cotl", "pipe.json"] {
        let made = Command::new("mkfifo").arg(scratch.0.join(pipe)).status();
        assert!(made.expect("mkfifo starts").success());
    }
    std::os::unix::fs::symlink("/dev/zero", scratch.0.join("zero.cotl")).expect("a link is made");

    let mut client = Client::start(&[]);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"capabilities": {{}}, "rootUri": {}}}}}"#,
        quoted(&format!("file://{folder}"))
    ));
    client.next();
    let uri = format!("file://{folder}/a.cotl");
    client.open(&uri, a);
    assert_eq!(client.diagnostics(&uri).len(), 0);
    // A rename reads each text that it would change as `cotl check` does, with the
    // files that the text names: each has the finding that it had, and is written.
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 1, "method": "textDocument/rename", "params": {{"textDocument": {{"uri": {}}}, "position": {{"line": 1, "character": 14}}, "newName": "twice"}}}}"#,
        quoted(&uri)
    ));
    let answer = client.next();
    let Value::Record(changes) = at(&answer, &["result", "changes"]) else {
        panic!("no changes: {answer:?}");
    };
    let mut changed: Vec<String> = changes
        .iter()
        .map(|(uri, _)| uri.as_str().to_owned())
        .collect();
    changed.sort();
    let files = [
        "a.cotl",
        "lib.cotl",
        "of-pipe.cotl",
        "of-zero.cotl",
        "placed.cotl",
    ];
    assert_eq!(changed, files.map(|file| format!("file://{folder}/{file}")));
    // A document that names one of them says so, and the server goes on.
    for (file, text, why) in [
        (
            "of-pipe.cotl",
            of_pipe,
            "the file `pipe.cotl` cannot be used: it is no file",
        ),
        (
            "placed.cotl",
            placed,
            "the file `pipe.json` cannot be taken as a place: it is no file",
        ),
        (
            "packed.cotl",
            "place serve pack \"pipe.json\"\n",
            "the file `pipe.json` cannot be taken as a pack: it is no file",
        ),
    ] {
        let uri = format!("file://{folder}/{file}");
        client.open(&uri, text);
        let found = client.diagnostics(&uri);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(text_at(&found[0], &["message"]), why);
    }
    let (status, errors) = client.end();
    assert_eq!((status, errors.as_str()), (Some(1), ""));
}

/// A folder that the editor reaches through a link has its files where the editor
/// has them: under the folder as the editor named it.
#[test]
fn a_file_is_named_under_the_folder_as_the_editor_named_it() {
    let scratch = Scratch::new("link");
    std::fs::create_dir_all(scratch.0.join("real/sub")).expect("a folder is made");
    let a = "use \"lib.cotl\" as lib\nlet a = lib.double(1)\n";
    scratch.file("real/lib.cotl", "fn double(n) = n * 2\n");
    scratch.file("real/a.cotl", a);
    scratch.file(
        "real/sub/c.cotl",
        "use \"../lib.cotl\" as l\nlet c = l.double(1)\n",
    );
    std::os::unix::fs::symlink(scratch.0.join("real"), scratch.0.join("alias"))
        .expect("a link is made");
    // A link in the folder to a file outside it is a file of the folder.
    let outside = Scratch::new("link-outside");
    let real = std::fs::canonicalize(scratch.0.join("real")).expect("the folder is there");
    let lib = real.join("lib.cotl");
    let z = format!(
        "use \"{}\" as l\nlet z = l.double(1)\n",
        lib.to_str().expect("a path of UTF-8")
    );
    let z = outside.file("z.cotl", &z);
    std::os::unix::fs::symlink(z, scratch.0.join("real/sub/z.cotl")).expect("a link is made");
    let folder = scratch.0.join("alias");
    let folder = folder.to_str().expect("a path of UTF-8").to_owned();

    let mut client = Client::start(&[]);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"capabilities": {{}}, "rootUri": {}}}}}"#,
        quoted(&format!("file://{folder}"))
    ));
    client.next();
    let uri = format!("file://{folder}/a.cotl");
    client.open(&uri, a);
    assert_eq!(client.diagnostics(&uri).len(), 0);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 1, "method": "textDocument/references", "params": {{"textDocument": {{"uri": {}}}, "position": {{"line": 1, "character": 14}}, "context": {{"includeDeclaration": true}}}}}}"#,
        quoted(&uri)
    ));
    let answer = client.next();
    let uses: Vec<String> = list_at(&answer, &["result"])
        .iter()
        .map(|used| text_at(used, &["uri"]))
        .collect();
    let files = ["lib.cotl", "a.cotl", "sub/c.cotl", "sub/z.cotl"];
    assert_eq!(uses, files.map(|file| format!("file://{folder}/{file}")));
    let (status, errors) = client.end();
    assert_eq!((status, errors.as_str()), (Some(1), ""));
}

/// A file of the folder is read at the place that its own line says, and not at the
/// place of the document that gives the name: a file that is longer than a file
/// may be at the document's place uses it all the same.
#[test]
fn a_file_of_the_folder_is_read_at_its_own_place() {
    let scratch = Scratch::new("own-place");
    let folder = std::fs::canonicalize(&scratch.0).expect("the folder is there");
    let folder = folder.to_str().expect("a path of UTF-8").to_owned();
    std::fs::create_dir_all(scratch.0.join("sub")).expect("a folder is made");
    scratch.file(
        "quiet.json",
        r#"{"place": "quiet", "level": 3, "packs": ["file"], "limits": {"file": 80}}"#,
    );
    let lib = "place \"quiet.json\"\nfn double(n) = n * 2\n";
    let user = "use \"lib.cotl\" as lib\nlet a = lib.double(1)\nlet b = lib.double(2)\nlet c = lib.double(3)\n";
    let below = "place \"../quiet.json\"\nuse \"../lib.cotl\" as l\nlet a = l.double(1)\n";
    assert!(lib.len() <= 80 && below.len() <= 80 && user.len() > 80);
    scratch.file("lib.cotl", lib);
    scratch.file("user.cotl", user);
    scratch.file("sub/u.cotl", below);

    let mut client = Client::start(&[]);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {{"capabilities": {{}}, "rootUri": {}}}}}"#,
        quoted(&format!("file://{folder}"))
    ));
    client.next();
    let uri = format!("file://{folder}/lib.cotl");
    client.open(&uri, lib);
    assert_eq!(client.diagnostics(&uri).len(), 0);
    client.send(&format!(
        r#"{{"jsonrpc": "2.0", "id": 1, "method": "textDocument/references", "params": {{"textDocument": {{"uri": {}}}, "position": {{"line": 1, "character": 5}}, "context": {{"includeDeclaration": true}}}}}}"#,
        quoted(&uri)
    ));
    let answer = client.next();
    let uses: Vec<String> = list_at(&answer, &["result"])
        .iter()
        .map(|used| text_at(used, &["uri"]))
        .collect();
    let files = [
        "lib.cotl",
        "user.cotl",
        "user.cotl",
        "user.cotl",
        "sub/u.cotl",
    ];
    assert_eq!(uses, files.map(|file| format!("file://{folder}/{file}")));
    let (status, errors) = client.end();
    assert_eq!((status, errors.as_str()), (Some(1), ""));
}

/// The byte of a position in a text whose lines end with a line feed, with or without
/// a carriage return before it.
fn byte_at(text: &str, line: i64, character: i64) -> usize {
    let mut at = 0;
    for _ in 0..line {
        at += text[at..].find('\n').expect("a line of the text") + 1;
    }
    let mut units = 0;
    for c in text[at..].chars() {
        if units >= character {
            break;
        }
        units += c.len_utf16() as i64;
        at += c.len_utf8();
    }
    assert_eq!(units, character, "a position inside a character");
    at
}

/// Invariant 7: the edit of a layout, put in, makes the text that `cotl fmt` writes
/// of the same text, and a text that `cotl fmt` leaves or refuses has no edit.
#[test]
fn the_layout_of_a_document_is_that_of_fmt() {
    let texts = [
        "let a = 1\nlet   b = [\n1,\n\t2]\nlet c = 3\n",
        "action  main( a ){\nout.print \"\u{e9}\u{1f600}\"   # says it\n\n\n\tif a{\nstop\n}\n}",
        "let a = [\r\n1,\n2]\r\n\r\n\r\nlet \u{4e2d} = \"x\"\r\n",
        "\n\nlet a=1\n\n\n",
        "let a = 1\nlet b = [\n  1,\n  2]\n",
        "let   a = [1,\n",
        "",
    ];
    let mut client = Client::ready();
    for (number, text) in texts.into_iter().enumerate() {
        let uri = format!("file:///w/{number}.cotl");
        client.open(&uri, text);
        client.diagnostics(&uri);
        client.send(&format!(
            r#"{{"jsonrpc": "2.0", "id": 2, "method": "textDocument/formatting", "params": {{"textDocument": {{"uri": {}}}, "options": {{"tabSize": 8, "insertSpaces": false}}}}}}"#,
            quoted(&uri)
        ));
        let answer = client.next();
        let edits = list_at(&answer, &["result"]);
        let mut laid_out = text.to_owned();
        for edit in &edits {
            let end = |name: &str| {
                byte_at(
                    text,
                    int_at(edit, &["range", name, "line"]),
                    int_at(edit, &["range", name, "character"]),
                )
            };
            laid_out.replace_range(end("start")..end("end"), &text_at(edit, &["newText"]));
        }
        // `cotl fmt` of the same text, from its standard input.
        let mut fmt = tool()
            .args(["fmt", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started();
        let mut input = fmt.stdin.take().expect("a pipe");
        input.write_all(text.as_bytes()).expect("the tool reads");
        drop(input);
        let fmt = fmt.ended();
        let written = String::from_utf8(fmt.stdout).expect("UTF-8");
        if fmt.status.success() {
            assert_eq!(laid_out, written, "{text:?}");
            assert_eq!(edits.len(), usize::from(written != text), "{text:?}");
        } else {
            assert_eq!((edits.len(), written.as_str()), (0, ""), "{text:?}");
        }
    }
    client.end();
}

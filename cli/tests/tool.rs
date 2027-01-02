//! The tool as a person starts it: its commands, what they print, and how they end.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

mod common;

use common::{Starts, unread};
use cotl_core::Pack;

fn cotl(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(arguments)
        .ended()
}

/// The tool with its words and with a text to read, where nothing reads its
/// standard error: how it ended, and what it printed.
fn unheard(arguments: &[&str], read: &str) -> Output {
    let mut tool = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(unread())
        .started();
    let mut input = tool.stdin.take().expect("a pipe");
    // A command that reads nothing may have ended: what is written then goes
    // nowhere, and the test asks for the end of the tool alone.
    let _ = input.write_all(read.as_bytes());
    drop(input);
    tool.ended()
}

fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the output is UTF-8")
}

fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("the errors are UTF-8")
}

/// A file of this test alone, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, text: &str) -> Self {
        let path = common::temp_dir().join(format!("cotl-tool-{}-{name}", std::process::id()));
        std::fs::write(&path, text).expect("the file is written");
        Self(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("a path of UTF-8")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn describe_place_prints_the_place_of_cotl_run() {
    let json = cotl(&["describe", "place", "--json"]);
    assert!(json.status.success());
    let lines = out(&json);
    let first = lines.lines().next().expect("a first line");
    assert!(
        first.starts_with(r#"{"kind": "place", "place": "run", "level": 3, "#),
        "{first}"
    );
    assert!(first.contains(r#""versions": {"clock": 0, "#), "{first}");
    assert!(lines.lines().all(|line| line.starts_with("{\"kind\": \"")));
    assert!(lines.contains(r#"{"kind": "action", "pack": "proc", "name": "proc.run", "#));
    // With the name, the same.
    assert_eq!(out(&cotl(&["describe", "--json", "place", "run"])), lines);

    let told = out(&cotl(&["describe", "place"]));
    assert!(told.starts_with("place run\n    level: 3\n"), "{told}");
    assert!(
        told.contains("\naction proc.run command [folder=]"),
        "{told}"
    );
    assert!(
        told.contains("\nfact env(name) gives a text or none\n"),
        "{told}"
    );
    // No run waits for what is only printed, and the pack says so.
    let prints = out(&cotl(&["describe", "action", "out.print"]));
    assert!(
        prints.contains("\n    waits: no, it is done at once\n"),
        "{prints}"
    );
    // The head of a place says where the steps and the functions of the language are.
    for place in ["run", "serve"] {
        let told = out(&cotl(&["describe", "place", place]));
        let head = told.split("\n\n").next().expect("a head");
        let last = head.lines().next_back().expect("a last line");
        assert!(
            last.contains("`wait 5s`") && last.ends_with("`cotl guide language`"),
            "{head}"
        );
    }
}

#[test]
fn a_place_that_is_not_there_ends_with_2() {
    let nowhere = cotl(&["describe", "place", "nowhere"]);
    assert_eq!(nowhere.status.code(), Some(2));
    assert_eq!(
        err(&nowhere),
        "cotl: no place is named `nowhere`\n    nearest: run, serve\n"
    );
    assert!(out(&nowhere).is_empty());
    assert_eq!(
        cotl(&["describe", "place", "run", "more"]).status.code(),
        Some(2)
    );
}

#[test]
fn check_reads_at_the_place_run_where_none_is_named() {
    let script = Scratch::new(
        "todo.cotl",
        "# Prints the lines that still hold a TODO.\n\
         action main(folder = \".\") {\n  \
           proc.read [\"grep\", \"-rn\", \"TODO\", folder] ok=[0, 1] as found\n  \
           if found != \"\" { out.print found }\n\
         }\n",
    );
    let good = cotl(&["check", script.path()]);
    assert_eq!(good.status.code(), Some(0), "{}", out(&good));
    assert_eq!(out(&good), "ok: 1 file\n");
    assert_eq!(
        out(&cotl(&["check", "--place", "run", script.path()])),
        "ok: 1 file\n"
    );

    let wrong = Scratch::new(
        "wrong.cotl",
        "action main() {\n  out.prnt \"x\"\n  proc.run [\"true\"] output=\"hide\"\n}\n",
    );
    let found = cotl(&["check", "--json", wrong.path()]);
    assert_eq!(found.status.code(), Some(1));
    let lines = out(&found);
    let lines: Vec<&str> = lines.lines().collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(
        lines[2],
        r#"{"kind": "summary", "files": 1, "errors": 2, "warnings": 0}"#
    );
    assert!(
        lines[0].contains(r#""code": "no_action""#)
            && lines[0].contains(r#""nearest": ["out.print"]"#)
    );
    assert!(
        lines[1].contains(r#""code": "bad_arguments""#),
        "{}",
        lines[1]
    );

    // A pack beside those of the place `run` is one of a program.
    let both = cotl(&[
        "check",
        script.path(),
        "--place",
        "run",
        "--pack",
        wrong.path(),
    ]);
    assert_eq!(both.status.code(), Some(2));
    assert_eq!(
        err(&both),
        format!(
            "cotl: {}: this begins no value of JSON (at byte 0)\n",
            wrong.path()
        )
    );
}

#[test]
fn describe_prints_the_language_and_its_functions() {
    let all = out(&cotl(&["describe", "--json"]));
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        all.starts_with(&format!(
            "{{\"kind\": \"cotl\", \"version\": \"{version}\", \"language\": 0}}\n"
        )),
        "{all}"
    );
    // The line of the tool, one for each function, and the summary.
    assert_eq!(all.lines().count(), 1 + 100 + 1);
    assert_eq!(
        all.lines().last(),
        Some(r#"{"kind": "summary", "functions": 100}"#)
    );
    // The version of the tool, by a word and by an option.
    for word in ["version", "--version", "-V"] {
        let said = cotl(&[word]);
        assert_eq!(said.status.code(), Some(0), "{word}");
        assert_eq!(out(&said), format!("cotl {version}\n"), "{word}");
    }
    let one = out(&cotl(&["describe", "function", "split"]));
    assert!(one.starts_with("split(t, sep?, max?) gives"), "{one}");
    assert_eq!(
        cotl(&["describe", "function", "nothing"]).status.code(),
        Some(2)
    );
    assert_eq!(cotl(&[]).status.code(), Some(2));
}

/// Who looks for `any` or `starts` as a function is shown the form, which runs as it stands.
#[test]
fn describe_names_the_form_of_what_is_no_function() {
    for word in ["first", "any", "all", "count", "starts", "ends", "matches"] {
        let said = cotl(&["describe", "function", word]);
        assert_eq!(said.status.code(), Some(2), "{word}");
        let said = err(&said);
        let lines: Vec<&str> = said.lines().collect();
        let [first, second] = lines.as_slice() else {
            panic!("{word}: {said}");
        };
        assert_eq!(*first, format!("cotl: no function is named `{word}`"));
        let form = second.split('`').nth(1).expect("a form");
        assert!(
            form.contains(word) && second.ends_with("`cotl guide language`"),
            "{said}"
        );
        let program = format!(
            "action main() {{\n  let xs = [1, 2]\n  let t = \"ab.rs\"\n  out.print f\"{{{form}}}\"\n}}\n"
        );
        let ran = cotl(&["run", "-e", &program]);
        assert_eq!(ran.status.code(), Some(0), "{program}{}", err(&ran));
    }
}

/// A file with what other languages write: two types, a comma, `&&`, `!`, `elif`, and
/// `null`, which is found only when the text is of the grammar.
const HABITS: &str = "action main(name: string, n: integer = 1,) {
  let both = n > 0 && name != \"\"
  if !both {
    fail \"no\"
  } elif n == 2 {
    out.print text(null ?? \"x\")
  }
}
";

#[test]
fn check_with_fix_puts_in_the_fixes_of_errors_and_reads_again() {
    let file = Scratch::new("habits.cotl", HABITS);
    let fixed = cotl(&["check", "--fix", file.path()]);
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        "action main(name: text, n: int = 1) {
  let both = n > 0 and name != \"\"
  if not both {
    fail \"no\"
  } else if n == 2 {
    out.print text(none ?? \"x\")
  }
}
"
    );
    let said = out(&fixed);
    let path = file.path();
    assert!(
        said.starts_with(&format!(
            "{path}:1:19: fixed syntax: `string` is no type\n    fix: text\n"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "{path}:1:41: fixed syntax: a comma with no parameter after it\n    fix: take it away\n"
        )),
        "{said}"
    );
    // The one that a second reading found stands after those of the first.
    assert!(
        said.ends_with(&format!(
            "{path}:6:20: fixed no_fact: `null` is written `none`\n    fix: none\nok: 1 file, 7 fixed\n"
        )),
        "{said}"
    );
    assert_eq!(err(&fixed), "");
    // The file is loaded now, and a second time changes nothing.
    let again = cotl(&["check", "--fix", file.path()]);
    assert_eq!(out(&again), "ok: 1 file\n");
}

#[test]
fn check_with_fix_says_as_json_which_fixes_it_put_in() {
    let file = Scratch::new(
        "fixed.cotl",
        "action main() {\n  if true && false {\n    out.print \"x\"\n  }\n}\n",
    );
    let fixed = cotl(&["check", "--json", "--fix", file.path()]);
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    let path = file.path();
    assert_eq!(
        out(&fixed),
        format!(
            "{{\"kind\": \"finding\", \"file\": \"{path}\", \"line\": 2, \"column\": 11, \
             \"end_line\": 2, \"end_column\": 13, \"level\": \"error\", \"code\": \"syntax\", \
             \"message\": \"`&&` is `and`\", \"fix\": \"and\", \"fixed\": true}}\n\
             {{\"kind\": \"summary\", \"files\": 1, \"errors\": 0, \"warnings\": 0, \"fixed\": 1}}\n"
        )
    );
}

#[test]
fn check_with_fix_gives_a_carriage_return_that_is_alone_its_line_feed() {
    // The lines of an editor, each ended by a carriage return alone. Without the
    // finding the whole file was one comment, and no reader said so.
    let lines = "# Greets.\raction main() {\r  out.print \"hello\"\r}\r";
    let file = Scratch::new("returns.cotl", lines);
    let path = file.path();
    let checked = cotl(&["check", path]);
    assert_eq!(checked.status.code(), Some(1), "{}", out(&checked));
    assert!(
        out(&checked).starts_with(&format!(
            "{path}:1:10: error syntax: a carriage return without a line feed ends no line\n    \
             hint: an editor shows the end of a line here\n    fix: a line feed\n"
        )),
        "{}",
        out(&checked)
    );
    let fixed = cotl(&["check", "--fix", path]);
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    assert!(
        out(&fixed).ends_with("ok: 1 file, 4 fixed\n"),
        "{}",
        out(&fixed)
    );
    assert_eq!(
        std::fs::read_to_string(path).expect("the file is read"),
        lines.replace('\r', "\n")
    );
    // Before a line feed it is a part of the end of the line, and nothing is found.
    let file = Scratch::new("both.cotl", &lines.replace('\r', "\r\n"));
    assert_eq!(out(&cotl(&["check", "--fix", file.path()])), "ok: 1 file\n");
}

#[test]
fn check_with_fix_changes_no_file_that_is_loaded() {
    let text = "action main(name: text) {\n  out.print \"{name}\"\n}\n";
    let file = Scratch::new("loaded.cotl", text);
    let checked = cotl(&["check", "--fix", file.path()]);
    assert_eq!(checked.status.code(), Some(0));
    let said = out(&checked);
    assert!(said.contains(": warning plain_braces: "), "{said}");
    assert!(said.contains("\n    fix: f\"{name}\"\n"), "{said}");
    assert!(said.ends_with("1 file: 0 errors, 1 warning\n"), "{said}");
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        text
    );
    // Beside an error the warning's fix is left as well.
    let file = Scratch::new(
        "beside.cotl",
        "action main(name: text) {\n  if name == \"\" || true {\n    out.print \"{name}\"\n  }\n}\n",
    );
    let checked = cotl(&["check", "--fix", file.path()]);
    assert!(
        out(&checked).ends_with("1 file: 0 errors, 1 warning, 1 fixed\n"),
        "{}",
        out(&checked)
    );
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        "action main(name: text) {\n  if name == \"\" or true {\n    out.print \"{name}\"\n  }\n}\n"
    );
}

#[test]
fn check_with_fix_writes_what_it_fixed_where_an_error_stays() {
    let file = Scratch::new(
        "stays.cotl",
        "action main() {\n  if true && false {\n    out.print text(nothing_here)\n  }\n}\n",
    );
    let checked = cotl(&["check", "--json", "--fix", file.path()]);
    assert_eq!(checked.status.code(), Some(1));
    let said = out(&checked);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 3, "{said}");
    // The summary counts the errors that stay, and what was fixed beside them.
    assert_eq!(
        lines[2],
        r#"{"kind": "summary", "files": 1, "errors": 1, "warnings": 0, "fixed": 1}"#
    );
    assert!(
        lines[0].ends_with(
            "\"level\": \"error\", \"code\": \"syntax\", \"message\": \"`&&` is `and`\", \
             \"fix\": \"and\", \"fixed\": true}"
        ),
        "{said}"
    );
    assert!(lines[1].contains("\"code\": \"no_fact\""), "{said}");
    assert!(!lines[1].contains("\"fixed\""), "{said}");
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        "action main() {\n  if true and false {\n    out.print text(nothing_here)\n  }\n}\n"
    );
    // Without --json, the last line counts what stays and what was put in.
    let file = Scratch::new(
        "stays-said.cotl",
        "action main() {\n  if true && false {\n    out.print text(nothing_here)\n  }\n}\n",
    );
    let checked = cotl(&["check", "--fix", file.path()]);
    assert!(
        out(&checked).ends_with("1 file: 1 error, 0 warnings, 1 fixed\n"),
        "{}",
        out(&checked)
    );
}

#[cfg(unix)]
#[test]
fn check_with_fix_keeps_the_permissions_of_a_file_and_follows_a_link() {
    use std::os::unix::fs::PermissionsExt;

    let file = Scratch::new(
        "kept.cotl",
        "action main() {\n  if true && false {\n    out.print \"x\"\n  }\n}\n",
    );
    std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o640))
        .expect("the permissions are set");
    let link =
        Scratch(common::temp_dir().join(format!("cotl-tool-{}-link.cotl", std::process::id())));
    std::os::unix::fs::symlink(file.path(), link.path()).expect("the link is made");
    let checked = cotl(&["check", "--fix", link.path()]);
    assert_eq!(
        out(&checked),
        format!(
            "{}:2:11: fixed syntax: `&&` is `and`\n    fix: and\nok: 1 file, 1 fixed\n",
            link.path()
        )
    );
    assert!(
        std::fs::symlink_metadata(link.path())
            .expect("the link is there")
            .file_type()
            .is_symlink()
    );
    let about = std::fs::metadata(file.path()).expect("the file is there");
    assert_eq!(about.permissions().mode() & 0o7777, 0o640);
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        "action main() {\n  if true and false {\n    out.print \"x\"\n  }\n}\n"
    );
    // Nothing is left beside the file.
    let left: Vec<_> = std::fs::read_dir(common::temp_dir())
        .expect("the folder is read")
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.contains(&format!("cotl-tool-{}-kept.cotl.fix-", std::process::id()))
        })
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn check_with_fix_says_why_a_file_is_not_written() {
    // A file that is not there is not read: the tool says what the system said.
    let nowhere = "/nowhere/at/all.cotl";
    let no_file = std::fs::read(nowhere).expect_err("no file of that name is there");
    let missing = cotl(&["check", "--fix", nowhere]);
    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(out(&missing), "");
    assert_eq!(err(&missing), format!("cotl: {nowhere}: {no_file}\n"));
    // A pipe with a name is read as a file is, and nothing takes its name: its fix
    // is found and is not written.
    let pipe = Scratch::new("pipe.cotl", "");
    std::fs::remove_file(pipe.path()).expect("the file is removed");
    let made = Command::new("mkfifo").arg(pipe.path()).status();
    assert!(made.expect("mkfifo starts").success());
    let writer = {
        let path = pipe.path().to_owned();
        std::thread::spawn(move || std::fs::write(path, HABITS).expect("the pipe is written"))
    };
    let checked = cotl(&["check", "--fix", pipe.path()]);
    writer.join().expect("the writer ends");
    assert_eq!(checked.status.code(), Some(2));
    assert_eq!(out(&checked), "");
    assert_eq!(
        err(&checked),
        format!(
            "cotl: {}: it is no plain file, and is not written\n",
            pipe.path()
        )
    );
    let kind = std::fs::symlink_metadata(pipe.path()).expect("the pipe is there");
    assert!(!kind.file_type().is_file());
}

#[test]
fn check_finds_an_error_behind_the_warnings_of_a_file() {
    // More warnings than a reading keeps, and then an error of the grammar and a name
    // that nothing has: each is found, and the file is not run.
    let warned = format!("let w = [{}]\n", vec![r"'\n'"; 150].join(", "));
    for (wrong, line, code) in [
        (
            "out.print 1 )",
            "3:15: error syntax: `)` after the end of a step",
            2,
        ),
        (
            "out.print nothing_has_this",
            "3:13: error no_fact: nothing is named",
            2,
        ),
    ] {
        let text = format!("{warned}action main() {{\n  {wrong}\n  out.print 2\n}}\n");
        let file = Scratch::new("masked.cotl", &text);
        let checked = cotl(&["check", file.path()]);
        let printed = out(&checked);
        assert!(
            printed.contains(&format!("{}:{line}", file.path())),
            "{printed}"
        );
        assert!(
            printed.ends_with("1 file: 1 error, 100 warnings\n"),
            "{printed}"
        );
        assert_eq!(checked.status.code(), Some(1));
        let ran = cotl(&["run", file.path()]);
        assert_eq!((out(&ran).as_str(), ran.status.code()), ("", Some(code)));
        assert!(
            err(&ran).contains(&format!("{}:{line}", file.path())),
            "{}",
            err(&ran)
        );
    }
}

/// `--fix` reads every file before it writes one: where a file cannot be read the
/// command ends with nothing done, and the file before it keeps its text.
#[test]
fn check_with_fix_writes_no_file_where_one_cannot_be_read() {
    let file = Scratch::new("first.cotl", HABITS);
    let missing = format!("{}.none", file.path());
    let checked = cotl(&["check", "--fix", file.path(), &missing]);
    assert_eq!(checked.status.code(), Some(2), "{}", out(&checked));
    assert_eq!(out(&checked), "");
    assert!(
        err(&checked).starts_with(&format!("cotl: {missing}: ")),
        "{}",
        err(&checked)
    );
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        HABITS
    );
    // With --json what failed is the one line of the standard output.
    let checked = cotl(&["check", "--json", "--fix", file.path(), &missing]);
    assert_eq!(checked.status.code(), Some(2));
    assert_eq!(err(&checked), "");
    let said = out(&checked);
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.starts_with("{\"kind\": \"error\", \"code\": \"failed\", \"message\": \"cotl: "),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(file.path()).expect("the file is read"),
        HABITS
    );
}

/// With --json the last line of `describe place` counts the lines before it, by their
/// kinds.
#[test]
fn describe_place_ends_with_the_counts_of_its_lines() {
    for place in ["run", "serve"] {
        let all = out(&cotl(&["describe", "--json", "place", place]));
        let mut lines: Vec<&str> = all.lines().collect();
        let summary = lines.pop().expect("a summary");
        let count = |kind: &str| {
            let begins = format!("{{\"kind\": \"{kind}\"");
            lines
                .iter()
                .filter(|line| line.starts_with(&begins))
                .count()
        };
        let (facts, actions, events) = (count("fact"), count("action"), count("event"));
        assert_eq!(
            summary,
            format!(
                "{{\"kind\": \"summary\", \"facts\": {facts}, \"actions\": {actions}, \"events\": {events}}}"
            ),
            "{place}"
        );
        assert!(facts > 0 && actions > 0, "{place}: {summary}");
        assert_eq!(events > 0, place == "serve", "{place}: {summary}");
    }
}

/// Without a word the tool says how it is used on the standard error and ends with 2.
/// Asked for help, it prints the same on the standard output and ends with 0.
#[test]
fn the_usage_is_an_error_without_a_word_and_the_answer_to_help() {
    let bare = cotl(&[]);
    assert_eq!(bare.status.code(), Some(2));
    assert_eq!(out(&bare), "");
    assert!(err(&bare).starts_with("usage: cotl run "), "{}", err(&bare));
    for word in ["help", "--help", "-h"] {
        let asked = cotl(&[word]);
        assert_eq!(asked.status.code(), Some(0), "{word}");
        assert_eq!(err(&asked), "", "{word}");
        assert_eq!(out(&asked), err(&bare), "{word}");
    }
    // Of one command it prints the lines of that command alone.
    let one = cotl(&["help", "effects"]);
    assert_eq!(one.status.code(), Some(0));
    assert!(
        out(&one).starts_with("usage: cotl effects "),
        "{}",
        out(&one)
    );
    assert!(!out(&one).contains("cotl fmt"), "{}", out(&one));
    let none = cotl(&["help", "nothing"]);
    assert_eq!(none.status.code(), Some(2));
    assert_eq!(out(&none), "");
}

/// Where the standard error cannot be written, as with a reader that has gone away,
/// the tool ends with the status that it ends with where it is heard. A macro of the
/// standard library that prints there ends a program with a panic, whose status
/// is 101.
#[test]
fn a_standard_error_that_nothing_reads_changes_no_status() {
    // The usage, for no word at all.
    assert_eq!(unheard(&[], "").status.code(), Some(2));
    // A file that is not there, for `cotl check` and among the files of `cotl fmt`.
    let none = "/no/such/file.cotl";
    assert_eq!(unheard(&["check", none], "").status.code(), Some(2));
    assert_eq!(unheard(&["fmt", none], "").status.code(), Some(2));
    // A text that is not in the layout, and one that the layout does not read.
    let loose = "action main() {\nout.print \"x\"\n}\n";
    let checked = unheard(&["fmt", "--check", "-"], loose);
    assert_eq!(checked.status.code(), Some(1));
    let wrong = unheard(&["fmt", "-"], "action main( {\n");
    assert_eq!(wrong.status.code(), Some(2));
    // The server passes over a header without a length, and ends at `exit`.
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    let said = format!("Foo: 1\r\n\r\nContent-Length: {}\r\n\r\n{exit}", exit.len());
    assert_eq!(unheard(&["lsp"], &said).status.code(), Some(1));
    // It drops a message of more than it reads, and reads on.
    let long = usize::try_from(cotl_lsp::MOST).expect("a length of this machine") + 1;
    let said = format!(
        "Content-Length: {long}\r\n\r\n{}Content-Length: {}\r\n\r\n{exit}",
        " ".repeat(long),
        exit.len()
    );
    assert_eq!(unheard(&["lsp"], &said).status.code(), Some(1));
    // A standard output that cannot be written is said on the standard error.
    let (_held, full) = common::takes_nothing();
    let ended = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .arg("describe")
        .stdin(Stdio::null())
        .stdout(full)
        .stderr(unread())
        .started()
        .ended();
    assert_eq!(ended.status.code(), Some(2));
}

/// An `--assume` is given once for a name, and its value is written as a file writes
/// one: a word without quotes is no text, and the tool says how a text is written.
#[test]
fn an_assume_is_given_once_and_says_how_a_text_is_written() {
    for command in [&["try"][..], &["run", "--dry-run"][..]] {
        let said = format!("cotl {}: ", command[0]);
        let twice = [
            command,
            &["--assume", "n=1", "--assume", "n=2", "none.cotl:1"],
        ]
        .concat();
        let ended = cotl(&twice);
        assert_eq!(ended.status.code(), Some(2), "{command:?}");
        assert_eq!(out(&ended), "");
        assert!(
            err(&ended).starts_with(&format!("{said}--assume n is given twice\n")),
            "{}",
            err(&ended)
        );
        let bare = [command, &["--assume", "name=word", "none.cotl:1"]].concat();
        let ended = cotl(&bare);
        assert_eq!(ended.status.code(), Some(2), "{command:?}");
        let first = err(&ended).lines().next().unwrap_or_default().to_owned();
        assert!(
            first.starts_with(&format!("{said}--assume name: ")),
            "{first}"
        );
        assert!(
            first.ends_with(
                "VALUE is written as a file writes a value, and a text stands in quotes, \
                 as --assume name='\"word\"'"
            ),
            "{first}"
        );
        // A value in quotes that is wrong is told as it is, without the hint.
        let open = [command, &["--assume", "name=\"word", "none.cotl:1"]].concat();
        let ended = cotl(&open);
        assert_eq!(ended.status.code(), Some(2), "{command:?}");
        let first = err(&ended).lines().next().unwrap_or_default().to_owned();
        assert!(!first.contains("VALUE is written"), "{first}");
    }
}

/// `describe` prints one entry of a place by its name, or each of a kind, and takes the
/// place and the packs of `check`.
#[test]
fn describe_prints_the_entries_of_a_place() {
    let stat = out(&cotl(&["describe", "fact", "file.stat"]));
    assert!(stat.starts_with("fact file.stat(path, "), "{stat}");
    assert!(!stat.contains("\n\n"), "{stat}");
    let json = out(&cotl(&["describe", "--json", "fact", "file.stat"]));
    let lines: Vec<&str> = json.lines().collect();
    assert!(
        lines[0].starts_with(r#"{"kind": "fact", "pack": "#)
            && lines[0].contains(r#""name": "file.stat""#),
        "{json}"
    );
    assert_eq!(lines[1..], [r#"{"kind": "summary", "facts": 1}"#]);
    // Each of a kind, as the whole place lists them.
    let whole = out(&cotl(&["describe", "--json", "place", "serve"]));
    for kind in ["fact", "action", "event"] {
        let own = out(&cotl(&["describe", "--json", kind, "--place", "serve"]));
        let head = format!("{{\"kind\": \"{kind}\"");
        let of_whole: Vec<&str> = whole
            .lines()
            .filter(|line| line.starts_with(&head))
            .collect();
        let own: Vec<&str> = own.lines().collect();
        assert_eq!(own[..own.len() - 1], of_whole, "{kind}");
        assert!(!of_whole.is_empty(), "{kind}");
    }
    let none = out(&cotl(&["describe", "event"]));
    assert_eq!(none, "the place `run` has no event\n");

    // What is not there ends with 2, and says where it is.
    for (words, says) in [
        (
            ["fact", "file.sta"],
            "cotl: the place `run` has no fact `file.sta`\n    nearest: file.stat",
        ),
        (
            ["fact", "file.write"],
            "cotl: the place `run` has no fact `file.write`\n    it is there: `cotl describe action file.write`",
        ),
        (
            ["action", "upper"],
            "cotl: the place `run` has no action `upper`\n    it is a function: `cotl describe function upper`",
        ),
    ] {
        let ended = cotl(&["describe", words[0], words[1]]);
        assert_eq!(ended.status.code(), Some(2));
        assert!(err(&ended).starts_with(says), "{}", err(&ended));
    }

    // A pack of one's own, and a place of one's own.
    let pack = Scratch::new(
        "desk.json",
        r#"{"pack": "desk", "version": 1,
            "actions": [{"name": "desk.ring", "description": "Rings."}],
            "events": [{"name": "desk.rang", "fields": {"type": "object", "properties": {"times": {"type": "integer"}}}}]}"#,
    );
    let ring = cotl(&["describe", "action", "desk.ring", "--pack", pack.path()]);
    assert!(
        out(&ring).starts_with("action desk.ring\n"),
        "{}",
        out(&ring)
    );
    let place = out(&cotl(&["describe", "place", "--pack", pack.path()]));
    assert!(place.contains("\nevent desk.rang"), "{place}");
    let named = out(&cotl(&["describe", "place", "--place", "serve"]));
    assert_eq!(named, out(&cotl(&["describe", "place", "serve"])));

    for wrong in [
        &["describe", "place", "run", "--place", "serve"][..],
        &["describe", "--place", "serve"],
        &["describe", "function", "len", "--pack", pack.path()],
        &["describe", "fact", "a", "b"],
        &["describe", "fact", "env", "--pack", "/nowhere.json"],
        &["describe", "nothing"],
    ] {
        assert_eq!(cotl(wrong).status.code(), Some(2), "{wrong:?}");
    }
    let twice = err(&cotl(&["describe", "place", "run", "--place", "serve"]));
    assert!(
        twice.contains("the place is given by its name and by --place"),
        "{twice}"
    );
}

/// `describe pack` prints what `--pack` reads, and nothing beside it.
#[test]
fn describe_prints_a_pack_as_its_file() {
    let names = [
        "clock", "env", "file", "files", "proc", "out", "script", "ask", "http",
    ];
    // They are the packs that a script is given: a new one is described too.
    let packs = cotl_run::packs();
    let mut given: Vec<&str> = packs.iter().map(Pack::name).collect();
    given.sort_by_key(|given| names.iter().position(|name| name == given));
    assert_eq!(given, names);
    for name in names {
        let text = out(&cotl(&["describe", "pack", name]));
        let pack = packs.iter().find(|pack| pack.name() == name);
        assert_eq!(Pack::from_json(&text).ok().as_ref(), pack, "{name}");
        assert_eq!(out(&cotl(&["describe", "--json", "pack", name])), text);
        // One object, which has neither a kind nor a line behind it.
        assert!(text.starts_with(&format!("{{\n  \"pack\": \"{name}\",\n")));
        assert!(text.ends_with("\n}\n") && !text.contains("\n{"), "{name}");
        let file = Scratch::new(&format!("{name}-of-the-tool.json"), &text);
        let place = cotl(&["describe", "place", "--pack", file.path()]);
        assert_eq!(place.status.code(), Some(0), "{}", err(&place));
        assert!(out(&place).contains(&format!("    packs: {name} 0\n")));
    }
    let clock = out(&cotl(&["describe", "pack", "clock"]));
    assert!(clock.contains("\"clock.now\"") && clock.contains("\"clock.tick\""));

    let all = names.map(|name| format!("`{name}`")).join(", ");
    for (words, says) in [
        (
            &["describe", "pack"][..],
            format!("cotl describe: name one pack: {all}\n"),
        ),
        (
            &["describe", "pack", "clocks"],
            format!("cotl: no pack of this tool is named `clocks`\n    the packs: {all}\n"),
        ),
        (
            &["describe", "pack", "clock", "env"],
            "cotl describe: one pack at a time\n".to_owned(),
        ),
    ] {
        let ended = cotl(words);
        assert_eq!(ended.status.code(), Some(2), "{words:?}");
        assert!(err(&ended).starts_with(&says), "{}", err(&ended));
        assert_eq!(out(&ended), "");
    }
}

/// A place that lists more packs than are given is read as one of `cotl serve`, and a
/// fact of its one pack is then not there: the finding says why, and what is wanting.
#[test]
fn a_fact_of_a_pack_that_is_taken_for_a_source_is_told_with_the_reason() {
    let folder = Folder::new(
        "house",
        &[
            (
                "door.json",
                r#"{"pack": "door", "version": 0, "facts": [{"name": "door.open", "type": {"type": "boolean"}}], "events": [{"name": "door.moved", "fields": {"type": "object"}}], "actions": [{"name": "door.close", "effect": ["writes"], "params": {"type": "object"}}]}"#,
            ),
            (
                "house.json",
                r#"{"place": "house", "level": 2, "packs": ["door", "clock"], "units": 1000, "calls": 10}"#,
            ),
            (
                "wide.json",
                r#"{"place": "wide", "level": 2, "packs": ["door", "clock", "env"], "units": 1000, "calls": 10}"#,
            ),
            (
                "own.json",
                r#"{"place": "own", "level": 2, "packs": ["door", "lamp"], "units": 1000, "calls": 10}"#,
            ),
            (
                "rules.cotl",
                "on door.moved when door.open { door.close }\n",
            ),
            (
                "says.cotl",
                "place \"house.json\" pack \"door.json\"\n\non door.moved when door.open { door.close }\n",
            ),
            ("clock.json", &out(&cotl(&["describe", "pack", "clock"]))),
            ("env.json", &out(&cotl(&["describe", "pack", "env"]))),
        ],
    );
    let source = "hint: it is of the pack `door`, which is read as the source of `cotl serve`, and of its facts a source gives streams alone";
    let house = format!(
        "{source}: the place `house` lists packs that were not given, and with `--pack clock.json` as well it is read as that of a host of its own (`cotl describe pack clock` prints such a file)\n"
    );
    let wide = format!(
        "{source}: the place `wide` lists packs that were not given, and with `--pack clock.json --pack env.json` as well it is read as that of a host of its own (`cotl describe pack NAME` prints such a file)\n"
    );
    let plain = format!("{source}\n");
    let check = |options: &[&str], file: &str| {
        let words: Vec<&str> = [&["check"][..], options, &[file]].concat();
        folder.cotl(&words)
    };
    for (options, file, says) in [
        (
            &["--place", "house.json", "--pack", "door.json"][..],
            "rules.cotl",
            &house,
        ),
        (&[], "says.cotl", &house),
        (
            &["--place", "wide.json", "--pack", "door.json"],
            "rules.cotl",
            &wide,
        ),
        (
            &["--place", "serve", "--pack", "door.json"],
            "rules.cotl",
            &plain,
        ),
    ] {
        let told = check(options, file);
        assert_eq!(told.status.code(), Some(1), "{options:?}");
        let text = out(&told);
        assert!(text.contains("does not mount `door.open`"), "{text}");
        assert!(text.contains(says.as_str()), "{text}");
    }
    // A pack that the tool does not have either is told before anything of the file.
    let own = check(
        &["--place", "own.json", "--pack", "door.json"],
        "rules.cotl",
    );
    assert_eq!(own.status.code(), Some(2));
    assert!(err(&own).contains("mounts the pack `lamp`, which was not given\n"));
    // With the pack that was wanting, the file is right.
    let whole = check(
        &[
            "--place",
            "house.json",
            "--pack",
            "door.json",
            "--pack",
            "clock.json",
        ],
        "rules.cotl",
    );
    assert_eq!(whole.status.code(), Some(0), "{}", out(&whole));
    // The place lists the pack of its source, and has it once.
    let place = out(&folder.cotl(&[
        "describe",
        "place",
        "--place",
        "house.json",
        "--pack",
        "door.json",
    ]));
    assert!(place.contains("    packs: door 0, clock 0\n"), "{place}");
}

/// A folder of this test alone, with files in it, which is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let path = common::temp_dir().join(format!("cotl-tool-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).expect("the folder is new");
        for (file, text) in files {
            std::fs::write(path.join(file), text).expect("the file is written");
        }
        Self(path)
    }

    /// The tool, started in the folder.
    fn cotl(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(arguments)
            .current_dir(&self.0)
            .ended()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LIBRARY: &str = r#"use "other.cotl" as other

# The most rows of a table.
let most = 100
let _own = 1
let found = file.exists("x")

# Stands apart from what is under it.

# The width of a column.
#   As many characters as its longest text has.
fn width(column, least: int = 0) = max([least, max([len(cell) for cell in column])])
fn _hidden(x) = x
fn twice(x: num) = x * 2
fn told(name) = other.name(name)
fn never(x) {
  fail f"no {x}"
}

# Builds for one target.
action build(target: "linux" | "mac", flags: words = [
  "--quiet", # says little
  "--locked"
], fast: bool = false, into = none) {
  proc.run ["make", target]
}
action count(names: list) {
  return len(names)
}
action clean() {
  _sweep
}
action _sweep() {
  out.print "swept"
}

example most gives 101
"#;

const OTHER: &str = "fn name(x) = f\"<{x}>\"\nexample name(1) gives \"no\"\n";

/// `describe FILE` prints what a file gives to a file that uses it, and nothing of the
/// file runs: an example that does not hold is not computed.
#[test]
fn describe_prints_what_a_file_gives() {
    let folder = Folder::new(
        "gives",
        &[
            ("library.cotl", LIBRARY),
            ("other.cotl", OTHER),
            (
                "rules.cotl",
                "place serve lines job\nkeep last = none\non job { set last = event.line }\n",
            ),
            ("wrong.cotl", "let a = nothing_of_this\n"),
            ("place", "let here = 1\n"),
            ("sixteen.cotl", "place \"small.json\"\nfn half(x) = x / 2\n"),
            (
                "small.json",
                r#"{"place": "small", "level": 1, "packs": [], "units": 1000}"#,
            ),
        ],
    );
    let told = folder.cotl(&["describe", "library.cotl"]);
    assert_eq!(told.status.code(), Some(0), "{}", err(&told));
    assert_eq!(
        out(&told),
        r#"library.cotl:4: let most gives int
    The most rows of a table.

library.cotl:6: let found gives bool

library.cotl:12: fn width(column, least: int = 0) gives int
    The width of a column.
      As many characters as its longest text has.

library.cotl:14: fn twice(x: num) gives int or num

library.cotl:15: fn told(name) gives text

library.cotl:16: fn never(x)

library.cotl:21: action build(target: "linux" | "mac", flags: words = [ "--quiet", "--locked" ], fast: bool = false, into: text = none)
    Builds for one target.

library.cotl:27: action count(names: list) gives int

library.cotl:30: action clean()
"#
    );

    let json = out(&folder.cotl(&["describe", "--json", "library.cotl", "rules.cotl"]));
    let lines: Vec<&str> = json.lines().collect();
    assert_eq!(lines.len(), 10, "{json}");
    assert_eq!(
        lines[0],
        r#"{"kind": "let", "file": "library.cotl", "line": 4, "name": "most", "gives": "int", "description": "The most rows of a table."}"#
    );
    assert_eq!(
        lines[2],
        r#"{"kind": "function", "file": "library.cotl", "line": 12, "name": "width", "params": [{"name": "column", "optional": false}, {"name": "least", "optional": true, "type": "int", "default": "0"}], "gives": "int", "description": "The width of a column.\n  As many characters as its longest text has."}"#
    );
    assert_eq!(
        lines[5],
        r#"{"kind": "function", "file": "library.cotl", "line": 16, "name": "never", "params": [{"name": "x", "optional": false}], "description": ""}"#
    );
    assert_eq!(
        lines[8],
        r#"{"kind": "action", "file": "library.cotl", "line": 30, "name": "clean", "params": [], "gives": "none", "schema": {"type": "object", "properties": {}, "additionalProperties": false}, "description": ""}"#
    );
    assert_eq!(
        lines[9],
        r#"{"kind": "summary", "files": 2, "actions": 3, "functions": 4, "records": 0, "lets": 2, "errors": 0}"#
    );

    // A file of rules gives no name, and one with an error has its findings.
    let rules = folder.cotl(&["describe", "rules.cotl"]);
    assert_eq!(rules.status.code(), Some(0));
    assert_eq!(
        out(&rules),
        "rules.cotl: no action, no function, no record and no `let` that another file may use\n"
    );
    let wrong = folder.cotl(&["describe", "wrong.cotl", "rules.cotl"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(
        out(&wrong).starts_with("wrong.cotl:1:9: "),
        "{}",
        out(&wrong)
    );
    assert!(out(&wrong).contains("rules.cotl: no action"));

    // The five words come first, and a file with such a name is written with its folder.
    let here = out(&folder.cotl(&["describe", "./place"]));
    assert_eq!(here, "./place:1: let here gives int\n");
    assert!(out(&folder.cotl(&["describe", "place"])).starts_with("place run\n"));
    let sort = folder.cotl(&["describe", "functions"]);
    assert_eq!(sort.status.code(), Some(2));
    assert!(
        err(&sort).ends_with("\n    nearest: function\n"),
        "{}",
        err(&sort)
    );

    // The file is read at its own place, or at the one that is named.
    assert_eq!(
        out(&folder.cotl(&["describe", "sixteen.cotl"])),
        "sixteen.cotl:2: fn half(x) gives num or duration\n"
    );
    let elsewhere = folder.cotl(&["describe", "library.cotl", "--place", "small.json"]);
    assert_eq!(elsewhere.status.code(), Some(2));
    assert!(out(&elsewhere).contains(" not_here"), "{}", out(&elsewhere));
    let lines = folder.cotl(&["describe", "place", "run", "--lines", "job"]);
    assert_eq!(lines.status.code(), Some(2));
    assert!(err(&lines).contains("no file is named"), "{}", err(&lines));
}

/// An action of which its pack does not say what it does is in the list of a file, and
/// the author of the pack is told of it.
#[test]
fn an_action_whose_pack_does_not_say_what_it_does_is_told_of() {
    let pack = r#"{"pack": "it", "facts": [{"name": "it.near", "type": {"type": "string"}}],
 "actions": [
  {"name": "it.wipe", "main": "path", "params": {"type": "object", "properties": {
    "path": {"type": "string"}, "log": {"type": "string", "effect": ["writes"]}}}},
  {"name": "it.rest", "effect": []},
  {"name": "it.put", "effect": ["writes"]}]}"#;
    let folder = Folder::new(
        "unsaid",
        &[
            ("it.json", pack),
            (
                "place.json",
                r#"{"place": "p", "level": 3, "packs": ["it"]}"#,
            ),
            (
                "a.cotl",
                "action a() {\n  it.wipe it.near\n  it.wipe \"b\" log=\"c\"\n  it.rest\n  it.put\n}\n",
            ),
        ],
    );
    let host = ["--place", "place.json", "--pack", "it.json"];
    let effects = |more: &[&str]| {
        let given = folder.cotl(&[&["effects"], &host[..], more].concat());
        assert_eq!(given.status.code(), Some(0), "{}", err(&given));
        out(&given)
    };
    // One that rests is not listed, and neither is a fact without the word. The word of
    // a parameter says nothing of the action.
    let text = effects(&["a.cotl"]);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "a.cotl:2: effect unknown: it.wipe …; in a; at most 1",
            "  path from it.near",
            "a.cotl:3: effect unknown: it.wipe \"b\" log=\"c\"; in a; at most 1",
            "a.cotl:5: writes: it.put; in a; at most 1",
        ]
    );
    let json = effects(&["--json", "a.cotl"]);
    assert!(
        json.contains(r#""name": "it.wipe", "effect": null, "#),
        "{json}"
    );
    // The list is read again, and one that names what the action does is another.
    std::fs::write(folder.0.join("list"), &json).expect("the list is kept");
    assert_eq!(
        effects(&["--since", "list", "a.cotl"]),
        "0 added, 0 gone, 0 with other answers, 3 the same\n"
    );
    std::fs::write(
        folder.0.join("it.json"),
        pack.replace(
            r#"{"name": "it.wipe","#,
            r#"{"name": "it.wipe", "effect": ["removes"],"#,
        ),
    )
    .expect("the pack is changed");
    let since = folder.cotl(&[&["effects"], &host[..], &["--since", "list", "a.cotl"]].concat());
    let since = out(&since);
    let uses: Vec<&str> = since
        .lines()
        .filter(|line| line.starts_with(['-', '+', '~']))
        .collect();
    assert_eq!(
        uses,
        [
            "- a.cotl:2: effect unknown: it.wipe …; in a; at most 1",
            "- a.cotl:3: effect unknown: it.wipe \"b\" log=\"c\"; in a; at most 1",
            "+ a.cotl:2: removes: it.wipe …; in a; at most 1",
            "+ a.cotl:3: removes, writes: it.wipe \"b\" log=\"c\"; in a; at most 1",
        ]
    );

    // The author of the pack.
    std::fs::write(folder.0.join("it.json"), pack).expect("the pack is as before");
    let read = folder.cotl(&["check", "--pack", "it.json"]);
    assert_eq!(read.status.code(), Some(0), "{}", err(&read));
    assert_eq!(
        out(&read),
        "it.json: `it.wipe` has no `effect`: `cotl effects` lists each use of it with \
         `effect unknown`, and `\"effect\": []` says that it does nothing outside the file\n\
         1 pack: 1 action has no `effect`\n"
    );
    assert_eq!(
        out(&folder.cotl(&["check", "--json", "--pack", "it.json"])),
        "{\"kind\": \"no_effect\", \"file\": \"it.json\", \"name\": \"it.wipe\"}\n\
         {\"kind\": \"summary\", \"packs\": 1, \"not_read\": 0, \"not_held\": 0, \
         \"no_effect\": 1}\n"
    );
    // Of a pack with a program the list says at the least that a use starts it, where the
    // host does.
    let begins = pack.trim_start().strip_prefix('{').expect("an object");
    let with_program = format!(r#"{{"program": ["./it"], {begins}"#);
    std::fs::write(folder.0.join("it.json"), with_program).expect("the pack has a program");
    let read = folder.cotl(&["check", "--pack", "it.json"]);
    assert_eq!(
        out(&read),
        "it.json: `it.wipe` has no `effect`: `cotl effects` lists each use of it with \
         `starts` alone where the host starts the `program` of the pack, and with \
         `effect unknown` where it does not; `\"effect\": []` says that it does nothing else \
         outside the file\n\
         1 pack: 1 action has no `effect`\n"
    );
    std::fs::write(folder.0.join("it.json"), pack).expect("the pack is as before");
    let described = folder.cotl(&[&["describe"], &host[..], &["action", "it.wipe"]].concat());
    let described = out(&described);
    let says = "    effect: unknown, since the pack does not say it\n";
    assert!(described.contains(says), "{described}");
}

/// A pack whose fields have names that the reader passes over: one of an action, two that
/// are written wrongly, one that nothing is near to, and two that are its host's own.
const PASSED_OVER: &str = r#"{"pack": "ops", "x-owner": "a", "facts": [
  {"name": "ops.load", "gives": {"type": "number"}, "about": "The load."}],
  "actions": [{"name": "ops.stop", "effct": ["writes"], "effect": [], "colour": 1}]}"#;

#[test]
fn check_of_packs_alone_lists_the_fields_that_are_not_read() {
    let folder = Folder::new("passed-over", &[("ops.json", PASSED_OVER)]);
    let read = folder.cotl(&["check", "--pack", "ops.json"]);
    assert_eq!(read.status.code(), Some(0), "{}", err(&read));
    assert_eq!(
        out(&read),
        "ops.json: facts[0].gives: `gives` is not read; a fact has `type`\n\
         ops.json: facts[0].about: `about` is not read; a fact has `description`\n\
         ops.json: actions[0].effct: `effct` is not read; an action has `effect`\n\
         ops.json: actions[0].colour: `colour` is not read\n\
         1 pack: 4 fields are not read\n"
    );
    let json = folder.cotl(&["check", "--json", "--pack", "ops.json"]);
    let lines = out(&json);
    let lines: Vec<&str> = lines.lines().collect();
    assert_eq!(
        [lines[0], lines[3], lines[4]],
        [
            r#"{"kind": "not_read", "file": "ops.json", "at": "facts[0].gives", "field": "gives", "near": "type"}"#,
            r#"{"kind": "not_read", "file": "ops.json", "at": "actions[0].colour", "field": "colour"}"#,
            r#"{"kind": "summary", "packs": 1, "not_read": 4, "not_held": 0, "no_effect": 0}"#,
        ]
    );
}

/// A pack with a range that is held and three words that are not.
const WIDE: &str = r#"{"pack": "pane", "actions": [{"name": "pane.split", "effect": ["writes"], "params":
  {"type": "object", "properties": {
    "width": {"type": "number", "exclusiveMinimum": 0, "maximum": 1},
    "name": {"type": "string", "pattern": "^[a-z]+$", "title": "Its name"},
    "side": {"anyOf": [{"type": "string", "enum": ["left", "right"]}, {"type": "null"}]}}}}]}"#;

#[test]
fn check_of_packs_alone_lists_the_words_that_are_not_held() {
    let folder = Folder::new(
        "wide",
        &[
            ("wide.json", WIDE),
            ("fine.json", r#"{"pack": "fine"}"#),
            (
                "bad.json",
                r#"{"pack": "bad", "facts": [{"name": "f", "type": {"minimum": 2, "maximum": 1}}]}"#,
            ),
            ("a.cotl", "action a() {\n  pane.split width=5\n}\n"),
        ],
    );
    let at = "actions[0].params.properties";
    let read = folder.cotl(&["check", "--pack", "wide.json", "--pack", "fine.json"]);
    assert_eq!(read.status.code(), Some(0), "{}", err(&read));
    assert_eq!(
        out(&read),
        format!(
            "wide.json: {at}.width: `exclusiveMinimum` is not held\n\
             wide.json: {at}.name: `pattern` is not held\n\
             wide.json: {at}.side.anyOf[0]: `enum` is not held\n\
             2 packs: 3 words are not held\n"
        )
    );
    let json = folder.cotl(&["check", "--json", "--pack", "wide.json"]);
    assert_eq!(json.status.code(), Some(0));
    let lines = out(&json);
    let lines: Vec<&str> = lines.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            r#"{{"kind": "not_held", "file": "wide.json", "at": "{at}.width", "word": "exclusiveMinimum"}}"#
        )
    );
    assert_eq!(
        lines[1..].last(),
        Some(&r#"{"kind": "summary", "packs": 1, "not_read": 0, "not_held": 3, "no_effect": 0}"#)
    );
    assert_eq!(
        out(&folder.cotl(&["check", "--pack", "fine.json"])),
        "ok: 1 pack\n"
    );

    // A pack that is not read is told before a line of another is.
    let bad = folder.cotl(&["check", "--pack", "wide.json", "--pack", "bad.json"]);
    assert_eq!((bad.status.code(), out(&bad).as_str()), (Some(2), ""));
    let says = "facts[0].type: no value is in the range: `minimum` is 2, and `maximum` is 1";
    assert!(err(&bad).contains(says), "{}", err(&bad));

    // A file of cotl is held to the range, and its writer is told of no such word.
    let file = folder.cotl(&["check", "--pack", "wide.json", "a.cotl"]);
    assert_eq!(file.status.code(), Some(1));
    assert_eq!(
        out(&file),
        "a.cotl:2:20: error bad_arguments: `width` of `pane.split` is at most 1, and this is 5\n\
         1 file: 1 error, 0 warnings\n"
    );

    // The other options are of files, which are named then.
    for more in [&["--place", "run"][..], &["--lines", "job"], &["--fix"]] {
        let words = [&["check", "--pack", "wide.json"][..], more].concat();
        let wrong = folder.cotl(&words);
        assert_eq!(wrong.status.code(), Some(2), "{more:?}");
        assert!(err(&wrong).contains("no file is named"), "{more:?}");
    }
}

#[test]
fn a_range_of_the_packs_of_run_is_held_when_a_script_is_read_and_when_it_runs() {
    let folder = Folder::new(
        "ranges",
        &[
            ("empty.cotl", "action main() {\n  proc.run []\n}\n"),
            (
                "written.cotl",
                "action main() {\n  script.fail \"no\" status=300\n}\n",
            ),
            (
                "below.cotl",
                "action main() {\n  script.fail \"no\" status=-1\n}\n",
            ),
            (
                "computed.cotl",
                "action main(n: int) {\n  proc.run [\"true\"]\n  script.fail \"no\" status=n\n}\n",
            ),
            (
                "fits.cotl",
                "action main(n: int) {\n  proc.run [\"true\"]\n  script.fail \"no\" status=3\n}\n",
            ),
        ],
    );
    for (file, says) in [
        (
            "empty.cotl",
            "`command` of `proc.run` has 1 or more elements, and this has none",
        ),
        (
            "written.cotl",
            "`status` of `script.fail` is from 1 to 255, and this is 300",
        ),
        (
            "below.cotl",
            "`status` of `script.fail` is from 1 to 255, and this is -1",
        ),
    ] {
        let check = folder.cotl(&["check", file]);
        assert_eq!(check.status.code(), Some(1), "{file}");
        assert!(
            out(&check).contains(&format!("bad_arguments: {says}\n")),
            "{}",
            out(&check)
        );
    }
    assert_eq!(
        folder.cotl(&["run", "computed.cotl", "7"]).status.code(),
        Some(7)
    );
    let more = folder.cotl(&["run", "computed.cotl", "300"]);
    assert_eq!(more.status.code(), Some(1));
    let says = "bad_arguments: `status` of `script.fail` is from 1 to 255, and this is 300";
    assert!(err(&more).contains(says), "{}", err(&more));

    // The list says that the word may make the step fail, and that a written one does not.
    let fails = |file: &str| {
        let list = folder.cotl(&["effects", "--json", file]);
        assert_eq!(list.status.code(), Some(0), "{file}: {}", out(&list));
        let lines = out(&list);
        let fails = lines.lines().find(|line| line.contains("\"fails\""));
        fails.expect("the action may fail").contains("\"n\"")
    };
    assert!(fails("computed.cotl"));
    assert!(!fails("fits.cotl"));
}

/// Runs that wait, that reach a limit, and that do neither.
const COUNTED: &str = r#"action plain() { out.print "a" }
action waits() {
  for i in range(100) { let x = i }
  wait 1s
  for i in range(10) { let x = i }
}
action spins() {
  defer { out.print "late" }
  while true { let x = 1 }
}
action calls() {
  defer { out.print "late" }
  for i in range(200) { out.print "x" }
}
action main() { let x = 1 }
"#;

/// The last line of a trial has what the run counted toward the limits of its place, each
/// beside its limit where the place has one.
#[test]
fn a_trial_ends_with_what_the_run_counted() {
    let file = Scratch::new("counted.cotl", COUNTED);
    let small = r#"{"place": "small", "level": 3, "packs": ["out"], "units": 1000, "calls": 20}"#;
    let small = Scratch::new("small.json", small);
    let last = |action: &str, more: &[&str]| {
        let target = format!("{}:{action}", file.path());
        let tried = cotl(&[&["try"], more, &[&target]].concat());
        assert_eq!(err(&tried), "");
        let said = out(&tried);
        said.lines().last().expect("a last line").to_owned()
    };
    // The place `run` has no limit of either: nothing is said of one.
    assert_eq!(last("plain", &[]), "used 1 unit, 1 call");
    assert_eq!(last("main", &[]), "used 1 unit, 0 calls");
    // The more of the two parts of a run that a wait divides.
    assert_eq!(last("waits", &[]), "used 303 units, 0 calls");
    let at_small = ["--place", small.path()];
    assert_eq!(
        last("waits", &at_small),
        "used 303 of 1,000 units, 0 of 20 calls"
    );
    // A limit that a run reaches is what it used. What its deferred steps do from then on
    // is beside that, and only the count of the calls that are listed has it.
    assert_eq!(
        last("spins", &at_small),
        "used 1,000 of 1,000 units, 0 of 20 calls"
    );
    assert_eq!(
        last("calls", &at_small),
        "used 245 of 1,000 units, 20 of 20 calls"
    );
    let json = ["--json", at_small[0], at_small[1]];
    assert_eq!(
        last("spins", &json),
        r#"{"kind": "summary", "action": "spins", "calls": 1, "units": 1000}"#
    );
    assert_eq!(
        last("calls", &json),
        r#"{"kind": "summary", "action": "calls", "calls": 21, "units": 245}"#
    );
    assert_eq!(
        last("waits", &["--json"]),
        r#"{"kind": "summary", "action": "waits", "calls": 0, "units": 303}"#
    );
}

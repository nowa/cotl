//! The command line of the tool: the words that every command reads in one way, what
//! is said of a use that failed, and the status where nobody reads what is printed.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn cotl(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(arguments)
        .output()
        .expect("the tool starts")
}

fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the output is UTF-8")
}

fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("the errors are UTF-8")
}

/// The first line of what was said on the standard error.
fn first(output: &Output) -> String {
    err(output).lines().next().unwrap_or_default().to_owned()
}

/// A folder of this test alone, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cotl-words-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).expect("the folder is made");
        Self(path)
    }

    /// A file of the folder with a text, by its path.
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

/// A file without a finding.
const LOADED: &str = "action main(n: int = 1) {
  if n > 1 {
    fail \"no\"
  }
  proc.run [\"true\"]
}
";

/// A file with errors, each of which has a fix.
const HABITS: &str = "action main(name: string, n: integer = 1,) {
  let both = n > 0 && name != \"\"
  if !both {
    fail \"no\"
  }
}
";

/// The one line of JSON that says a use that failed, with nothing on the standard
/// error: its code and its message.
fn error_line(output: &Output) -> (String, String) {
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(err(output), "");
    let said = out(output);
    assert_eq!(said.lines().count(), 1, "{said}");
    let rest = said
        .strip_prefix("{\"kind\": \"error\", \"code\": \"")
        .unwrap_or_else(|| panic!("{said}"));
    let (code, rest) = rest.split_once("\", \"message\": \"").expect("a message");
    let message = rest.strip_suffix("\"}\n").expect("the end of the line");
    (code.to_owned(), message.to_owned())
}

/// What is said of a use that failed is a line of JSON where the command read
/// `--json`, and of a wrong use where `--json` is written among the options: a
/// command that ends at a word has not read the words behind it.
#[test]
fn a_use_that_failed_is_a_line_of_json_where_json_was_asked_for() {
    let scratch = Scratch::new("json");
    let file = scratch.file("a.cotl", LOADED);
    // The word that is wrong stands before `--json`, and behind it.
    for words in [
        &["check", "--nothing", "--json", &file][..],
        &["check", "--json", &file, "--nothing"][..],
        &["effects", "--nothing", "--json", &file][..],
        &["try", "--nothing", "--json", &file][..],
        &["describe", "--nothing", "--json"][..],
    ] {
        let (code, message) = error_line(&cotl(words));
        assert_eq!(code, "bad_arguments", "{words:?}");
        assert_eq!(
            message,
            format!("cotl {}: no option is named --nothing", words[0]),
            "{words:?}"
        );
    }
    // `--json` with a value is a wrong use, and the caller wrote `--json`.
    let (code, message) = error_line(&cotl(&["check", "--json=1", &file]));
    assert_eq!(
        (code.as_str(), message.as_str()),
        ("bad_arguments", "cotl check: --json takes no value")
    );
    // A `--json` after `--` is a file, so a wrong use before it is said in words.
    let said = cotl(&["check", "--nothing", "--", "--json"]);
    assert_eq!(said.status.code(), Some(2));
    assert_eq!(out(&said), "");
    assert_eq!(first(&said), "cotl check: no option is named --nothing");
    // The reader decides what `--json` is. As the value of an option it asks for
    // nothing: the place of that name cannot be read, and that is said in words.
    let said = cotl(&["check", "--place", "--json", &file]);
    assert_eq!(said.status.code(), Some(2));
    assert_eq!(out(&said), "");
    assert!(first(&said).starts_with("cotl: --json: "), "{}", err(&said));
    // And a `--` that is the value of an option ends no options: `--json` behind it
    // is read, and the pack of that name that cannot be read is a line of JSON.
    let (code, message) = error_line(&cotl(&["check", "--pack", "--", "--json", &file]));
    assert_eq!(code, "failed");
    assert!(message.starts_with("cotl: --: "), "{message}");
    // A command that prints no lines of JSON says a wrong use in words.
    let said = cotl(&["fmt", "--nothing", "--json", &file]);
    assert_eq!(said.status.code(), Some(2));
    assert_eq!(out(&said), "");
    assert_eq!(first(&said), "cotl fmt: no option is named --nothing");
}

/// An argument that is no UTF-8 names nothing that the tool reads: no command reads
/// the words, and what is said is a line of JSON where `--json` is written.
#[cfg(unix)]
#[test]
fn an_argument_that_is_no_utf_8_ends_the_tool_before_a_command_reads() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let named = OsStr::from_bytes(b"a\xff.cotl");
    let tool = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(words)
            .arg(named)
            .output()
            .expect("the tool starts")
    };
    let (code, message) = error_line(&tool(&["check", "--json"]));
    assert_eq!(
        (code.as_str(), message.as_str()),
        ("failed", "cotl: an argument is not UTF-8")
    );
    // In words: for a command that prints no lines of JSON, where `--json` stands
    // after `--`, and where the word is that of the command itself.
    for words in [
        &["fmt"][..],
        &["fmt", "--json"][..],
        &["check", "--", "--json"][..],
        &[][..],
    ] {
        let said = tool(words);
        assert_eq!(said.status.code(), Some(2), "{words:?}");
        assert_eq!(out(&said), "", "{words:?}");
        assert_eq!(err(&said), "cotl: an argument is not UTF-8\n", "{words:?}");
    }
}

/// `--help` and `-h` stand behind every command, `help` and `version` among them,
/// and `--help` takes no value.
#[test]
fn help_stands_behind_every_command_and_takes_no_value() {
    let commands = [
        "run", "serve", "check", "effects", "try", "describe", "guide", "fmt", "lsp", "help",
        "version",
    ];
    for command in commands {
        for word in ["--help", "-h"] {
            let asked = cotl(&[command, word]);
            assert_eq!(asked.status.code(), Some(0), "{command} {word}");
            assert_eq!(err(&asked), "", "{command} {word}");
            assert!(
                out(&asked).starts_with(&format!("usage: cotl {command}")),
                "{command} {word}: {}",
                out(&asked)
            );
            // Of that command alone.
            assert_eq!(out(&asked).matches("usage: ").count(), 1, "{command}");
        }
    }
    for command in &commands[..9] {
        let asked = cotl(&[command, "--help=all"]);
        assert_eq!(asked.status.code(), Some(2), "{command}");
        assert_eq!(out(&asked), "", "{command}");
        assert_eq!(
            first(&asked),
            format!("cotl {command}: --help takes no value"),
            "{command}"
        );
    }
    // The other names of the two commands take the word too.
    for words in [["--help", "-h"], ["-h", "--help"]] {
        let asked = cotl(&words);
        assert_eq!(asked.status.code(), Some(0), "{words:?}");
        assert!(out(&asked).starts_with("usage: cotl help"), "{words:?}");
    }
    for words in [["--version", "-h"], ["-V", "--help"]] {
        let asked = cotl(&words);
        assert_eq!(asked.status.code(), Some(0), "{words:?}");
        assert!(out(&asked).starts_with("usage: cotl version"), "{words:?}");
    }
    // More words than the two commands take, and a command that is none.
    let asked = cotl(&["help", "check", "fmt"]);
    assert_eq!(asked.status.code(), Some(2));
    assert_eq!(first(&asked), "cotl help: one command at a time");
    let asked = cotl(&["version", "now"]);
    assert_eq!(asked.status.code(), Some(2));
    assert_eq!(first(&asked), "cotl version: takes no word");
    let asked = cotl(&["nothing"]);
    assert_eq!(asked.status.code(), Some(2));
    assert_eq!(out(&asked), "");
    assert!(
        err(&asked).starts_with("cotl: no command is named `nothing`\nusage: cotl run "),
        "{}",
        err(&asked)
    );
}

/// The reader of the words finds the `--` behind which the source of `serve` stands:
/// a `--` that is the value of an option is none.
#[test]
fn serve_finds_its_source_as_the_words_are_read() {
    let scratch = Scratch::new("serve");
    let file = scratch.file("r.cotl", LOADED);
    // The folder of the first `--state` is `--`, so the second is one too many.
    let twice = cotl(&["serve", "--state", "--", "--state", "kept", &file]);
    assert_eq!(twice.status.code(), Some(2));
    assert_eq!(first(&twice), "cotl serve: --state is given twice");
    // Nothing after the `--` that ends the options, also behind such a value.
    for words in [
        &["serve", &file, "--"][..],
        &["serve", "--pack", "--", &file, "--"][..],
    ] {
        let none = cotl(words);
        assert_eq!(none.status.code(), Some(2), "{words:?}");
        assert_eq!(
            first(&none),
            "cotl serve: a program stands after `--`",
            "{words:?}"
        );
    }
    // The words of the program are its own: an option of the tool among them is none.
    let own = cotl(&["serve", &file, "--", "true", "--nothing"]);
    assert!(!err(&own).contains("no option is named"), "{}", err(&own));
}

/// An option of one value is given once, behind `=` or as the next word.
#[test]
fn an_option_of_one_value_is_given_once() {
    let scratch = Scratch::new("once");
    let file = scratch.file("a.cotl", LOADED);
    let line = format!("{file}:1");
    for words in [
        &["check", "--place", "run", "--place=run", &file][..],
        &["effects", "--lines=a", "--lines", "b", &file][..],
        &["run", "--parallel", "turns", "--parallel=turns", &file][..],
        &["run", "--place=run", "--place", "run", &file][..],
        &["serve", "--state", "a", "--state=b", &file][..],
        &["serve", "--pack=a", "--pack", "b", &file][..],
        &["try", "--event", "{}", "--event={}", &line][..],
    ] {
        let twice = cotl(words);
        assert_eq!(twice.status.code(), Some(2), "{words:?}");
        assert_eq!(out(&twice), "", "{words:?}");
        let option = words[1].split('=').next().unwrap_or_default();
        assert_eq!(
            first(&twice),
            format!("cotl {}: {option} is given twice", words[0]),
            "{words:?}"
        );
    }
}

/// Before the file of `run`, a word of one dash is no file and `-` is refused; after
/// `--` every word is plain, in `run` and in the commands that take files.
#[test]
fn a_word_of_dashes_is_a_file_after_two_dashes_alone() {
    let scratch = Scratch::new("dashes");
    let file = scratch.file("a.cotl", LOADED);
    let wrong = cotl(&["run", "-x", &file]);
    assert_eq!(wrong.status.code(), Some(2));
    assert_eq!(
        first(&wrong),
        "cotl run: no option is named -x: a file of that name is written ./-x"
    );
    let input = cotl(&["run", "-", &file]);
    assert_eq!(input.status.code(), Some(2));
    assert!(
        first(&input).starts_with("cotl run: `-` is the standard input"),
        "{}",
        err(&input)
    );
    // After `--` the word is the file, which is not there.
    for words in [
        &["run", "--", "-x.cotl"][..],
        &["check", "--", "-x.cotl"][..],
        &["effects", "--", "--json"][..],
        &["try", "--", "-x.cotl:1"][..],
        &["fmt", "--", "--check"][..],
    ] {
        let read = cotl(words);
        assert_eq!(read.status.code(), Some(2), "{words:?}");
        assert!(
            !err(&read).contains("no option"),
            "{words:?}: {}",
            err(&read)
        );
        let name = words[2].trim_end_matches(":1");
        assert!(err(&read).contains(name), "{words:?}: {}", err(&read));
    }
}

/// Every word is read before a file is: a word that `check --fix` does not take
/// leaves the files unwritten, and `effects` prints nothing where a later file cannot
/// be read.
#[test]
fn every_word_and_every_file_is_read_before_anything_is_done() {
    let scratch = Scratch::new("before");
    let habits = scratch.file("habits.cotl", HABITS);
    let loaded = scratch.file("a.cotl", LOADED);
    for word in ["-x", "--nothing", "-"] {
        let wrong = cotl(&["check", "--fix", &habits, word]);
        assert_eq!(wrong.status.code(), Some(2), "{word}");
        assert_eq!(out(&wrong), "", "{word}");
        assert_eq!(
            std::fs::read_to_string(&habits).expect("the file is read"),
            HABITS,
            "{word}"
        );
    }
    let missing = format!("{loaded}.none");
    let listed = cotl(&["effects", &loaded, &missing]);
    assert_eq!(listed.status.code(), Some(2));
    assert_eq!(out(&listed), "");
    assert!(
        first(&listed).starts_with(&format!("cotl: {missing}: ")),
        "{}",
        err(&listed)
    );
}

/// A file that is named twice is one file: `check --fix` writes it once and counts
/// its fixes once, however the name is written.
#[test]
fn a_file_that_is_named_twice_is_one_file() {
    let scratch = Scratch::new("twice");
    let file = scratch.file("habits.cotl", HABITS);
    // Another spelling of the same file, which is no other path by its names
    // alone: through the folder above and back.
    let folder = scratch.0.to_str().expect("a path of UTF-8");
    let name = scratch.0.file_name().and_then(|name| name.to_str());
    let other = format!("{folder}/../{}/habits.cotl", name.expect("a name"));
    let fixed = cotl(&["check", "--fix", "--json", &file, &other, &file]);
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    let said = out(&fixed);
    let last = said.lines().last().unwrap_or_default();
    let once = cotl(&["check", "--fix", "--json", &scratch.file("b.cotl", HABITS)]);
    assert_eq!(
        last,
        out(&once).lines().last().unwrap_or_default(),
        "{said}"
    );
    assert!(last.contains("\"files\": 1, "), "{last}");
    assert_eq!(said.lines().count(), out(&once).lines().count(), "{said}");
    assert_eq!(out(&cotl(&["check", &file, &other])), "ok: 1 file\n");
}

/// An output whose reader has gone away: the pipe into a program that has ended.
#[cfg(unix)]
fn gone() -> Stdio {
    let mut ended = Command::new("true")
        .stdin(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let pipe = ended.stdin.take().expect("a pipe");
    ended.wait().expect("the program ends");
    pipe.into()
}

/// A reader of the output that goes away ends what is printed and nothing else: the
/// status is the one that the command would end with, and nothing is said. An output
/// that cannot be written is said, and the status is 2.
#[cfg(unix)]
#[test]
fn the_status_is_the_same_where_nobody_reads_what_is_printed() {
    let scratch = Scratch::new("gone");
    let loaded = scratch.file("a.cotl", LOADED);
    let habits = scratch.file("habits.cotl", HABITS);
    let line = format!("{loaded}:1");
    let failing = format!("{loaded}:1");
    let to = |out: Stdio, words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .args(words)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::piped())
            .output()
            .expect("the tool starts")
    };
    let cases: [(&[&str], i32); 8] = [
        (&["check", &loaded], 0),
        (&["check", "--json", &loaded], 0),
        (&["check", &habits], 1),
        (&["effects", &loaded], 0),
        (&["try", &line], 0),
        (&["try", "--assume", "n=2", &failing], 1),
        (&["describe"], 0),
        (&["help"], 0),
    ];
    for (words, status) in cases {
        // What the command ends with where its output is read.
        let read = cotl(words);
        assert_eq!(
            read.status.code(),
            Some(status),
            "{words:?}: {}",
            err(&read)
        );
        assert_ne!(out(&read), "", "{words:?}");
        let unread = to(gone(), words);
        assert_eq!(unread.status.code(), Some(status), "{words:?}");
        assert_eq!(err(&unread), "", "{words:?}");
        // An output that takes nothing.
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .expect("the device is there");
        let unwritten = to(full.into(), words);
        assert_eq!(unwritten.status.code(), Some(2), "{words:?}");
        let said = err(&unwritten);
        assert_eq!(said.lines().count(), 1, "{words:?}: {said}");
        let command = match words[0] {
            "describe" | "help" => "cotl".to_owned(),
            command => format!("cotl {command}"),
        };
        assert!(
            said.starts_with(&format!("{command}: the standard output: ")),
            "{words:?}: {said}"
        );
    }
    // The layout of the standard input, which nobody reads.
    let laid = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .args(["fmt", "-"])
        .stdin(std::fs::File::open(&loaded).expect("the file is there"))
        .stdout(gone())
        .stderr(Stdio::piped())
        .output()
        .expect("the tool starts");
    assert_eq!(laid.status.code(), Some(0));
    assert_eq!(err(&laid), "");
    // `check --fix` writes its files where nobody reads what it fixed.
    let fixed = to(gone(), &["check", "--fix", &habits]);
    assert_eq!(fixed.status.code(), Some(0));
    assert_eq!(out(&cotl(&["check", &habits])), "ok: 1 file\n");
}

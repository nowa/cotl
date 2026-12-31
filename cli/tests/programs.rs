//! What a script and a program hand each other (RFC 0018, "The pack proc"): the output
//! and the errors that a step keeps, the files that it names, the variables that a
//! program gets, a `for` that does not wait for ever, and an input that stays open.
//!
//! Each script runs in a folder of its own, so its files have short names there.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

mod common;

use common::{Starts, own_time, running};

const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder =
            common::temp_dir().join(format!("cotl-programs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect("the file is written");
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_else(|error| format!("{error}"))
    }

    fn cotl(&self, words: &[&str]) -> Output {
        let mut tool: Command = common::command(env!("CARGO_BIN_EXE_cotl"));
        tool.current_dir(&self.0).args(words).ended()
    }

    /// Runs a script whose `main` has these steps, and gives its status with what it
    /// wrote to its output and to its standard error.
    fn run(&self, steps: &str) -> (i32, String, String) {
        self.file(&format!("action main() {{\n{steps}\n}}\n"))
    }

    /// The same, of a whole file.
    fn file(&self, text: &str) -> (i32, String, String) {
        self.write("s.cotl", text);
        self.told(&["run", "s.cotl"])
    }

    fn told(&self, words: &[&str]) -> (i32, String, String) {
        let ended = self.cotl(words);
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (
            ended.status.code().unwrap_or(-1),
            text(&ended.stdout),
            text(&ended.stderr),
        )
    }

    /// The names of what the folder holds.
    fn names(&self) -> Vec<String> {
        let held = std::fs::read_dir(&self.0).expect("the folder is read");
        let name = |of: std::io::Result<std::fs::DirEntry>| {
            of.expect("a name")
                .file_name()
                .to_string_lossy()
                .into_owned()
        };
        let mut names: Vec<String> = held.map(name).collect();
        names.sort();
        names
    }

    fn pipe(&self, name: &str) {
        let made = Command::new("mkfifo").arg(self.0.join(name)).status();
        assert!(made.expect("mkfifo starts").success());
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn told(status: i32, out: &str, err: &str) -> (i32, String, String) {
    (status, out.to_owned(), err.to_owned())
}

/// The name of a test, the steps of a row, its status, its output, and the lines of its
/// standard error.
type Row = (
    &'static str,
    &'static [&'static str],
    i32,
    &'static str,
    &'static [&'static str],
);

/// The rows of the table "How a run ends" that are of these things, each run as it
/// stands there: its steps, its status, and what it writes.
#[test]
fn the_rows_of_the_specification_end_as_they_say() {
    // The steps of a row are joined by its words, and the lines of the errors are
    // told by the way they begin and end.
    let rows: [Row; 18] = [
        (
            "kept",
            &[
                "proc.run [\"sh\", \"-c\", \"echo out; echo why >&2; exit 3\"] output=\"keep\" errors=\"keep\" ok=[3] as r",
                "out.print json.text(r)",
            ],
            0,
            "{\"exit_status\": 3, \"output\": \"out\", \"errors\": \"why\"}\n",
            &[],
        ),
        (
            "untaken",
            &["proc.run [\"sh\", \"-c\", \"echo why >&2; exit 3\"] errors=\"keep\""],
            3,
            "",
            &["why", "s.cotl:2: exit: sh ended with status 3"],
        ),
        (
            "taken",
            &[
                "proc.run [\"sh\", \"-c\", \"echo why >&2; exit 3\"] errors=\"keep\" else { out.print failed.result.errors }",
            ],
            0,
            "why\n",
            &[],
        ),
        (
            "read",
            &[
                "proc.read [\"sh\", \"-c\", \"echo out; echo why >&2\"] errors=\"keep\" as t",
                "out.print t",
            ],
            0,
            "out\n",
            &[],
        ),
        (
            "bytes",
            &[
                "proc.run [\"sh\", \"-c\", \"printf 'a\\\\377b' >&2\"] errors=\"keep\" as r",
                "out.print r.errors",
            ],
            0,
            "a\u{fffd}b\n",
            &[],
        ),
        (
            "raw",
            &["proc.run [\"true\"] raw=true"],
            1,
            "",
            &[
                "s.cotl:2: bad_arguments: `raw` is of the texts that the step gives, and this one keeps none: `output=\"keep\"` and `errors=\"keep\"` keep them",
            ],
        ),
        (
            "from",
            &["proc.run [\"wc\", \"-l\"] from=\"two-lines.txt\""],
            0,
            "2\n",
            &[],
        ),
        (
            "from-nothing",
            &["proc.run [\"cat\"] from=\"no-such-file\""],
            1,
            "",
            &["s.cotl:2: no_file: no-such-file is not there"],
        ),
        (
            "from-and-input",
            &["proc.run [\"cat\"] from=\"a.txt\" input=\"b\""],
            1,
            "",
            &[
                "s.cotl:2: bad_arguments: `input`, `from` and `input_open` each say what the program reads: one of them",
            ],
        ),
        (
            "one-file",
            &["proc.run [\"true\"] to=\"log\" errors_to=\"./log\""],
            1,
            "",
            &[
                "s.cotl:2: bad_arguments: `to` and `errors_to` are the same file, and each would write over the other: `errors=\"output\"` puts both into the file of `to`",
            ],
        ),
        (
            "env",
            &[
                "proc.read [\"env\"] env={A: \"1\"} inherit_env=false as t",
                "out.print t",
            ],
            0,
            "A=1\n",
            &[],
        ),
        (
            "idle",
            &[
                "proc.start [\"sh\", \"-c\", \"printf ha; sleep 3; echo lf\"] output=\"read\" as p",
                "for line in proc.lines(p, idle=2s) { out.print line ?? \"nothing\" }",
            ],
            0,
            "nothing\nhalf\n",
            &[],
        ),
        (
            "idle-0",
            &[
                "proc.start [\"true\"] output=\"read\" as p",
                "for line in proc.lines(p, idle=0s) { }",
            ],
            1,
            "",
            &["s.cotl:3: bad_arguments: `idle` takes a time of more than nothing"],
        ),
        (
            "sort",
            &[
                "proc.start [\"sort\"] input_open=true to=\"sorted\" as p",
                "proc.write p text=\"b\\na\\n\"",
                "proc.wait p",
            ],
            0,
            "",
            &[],
        ),
        (
            "gone",
            &[
                "proc.start [\"true\"] input_open=true as p",
                "wait 1s",
                "proc.write p text=\"a\" else { out.print failed.code }",
            ],
            0,
            "io\n",
            &[],
        ),
        (
            "closed",
            &[
                "proc.start [\"cat\"] input_open=true as p",
                "proc.write p text=\"a\" close=true",
                "proc.write p text=\"b\"",
            ],
            1,
            // Whether the program came to print what it read before the run ended it
            // is its own matter.
            "?",
            &[
                "s.cotl:4: bad_arguments: the standard input of cat is not open: proc.start opens it with `input_open=true`, and `close=true`, proc.wait and proc.stop close it",
            ],
        ),
        (
            "fail",
            &["proc.run [\"true\"] errors=\"pipe\""],
            1,
            "",
            &[
                "s.cotl:2: bad_arguments: `errors=\"pipe\"` sends what a program writes to its standard error into the program after it, and this step has no `pipe`",
            ],
        ),
        (
            "no-program",
            &["proc.run [\"no-such-program\"]"],
            127,
            "",
            &["?"],
        ),
    ];
    for (name, steps, status, out, err) in rows {
        let cell: Vec<String> = steps.iter().map(|step| format!("`{step}`")).collect();
        let begins = format!("| {} | {status}", cell.join(", then "));
        assert!(RFC_0018.contains(&begins), "no such row: {begins}");
        let scratch = Scratch::new(&format!("row-{name}"));
        scratch.write("two-lines.txt", "a\nb\n");
        scratch.write("a.txt", "a");
        let ended = scratch.run(&steps.join("\n"));
        assert_eq!(ended.0, status, "{name}: {ended:?}");
        // The `wc` of macOS writes spaces before its number.
        let printed = if name == "from" {
            ended.1.trim_start()
        } else {
            &ended.1
        };
        assert!(out == "?" || printed == out, "{name}: {ended:?}");
        let lines: Vec<&str> = ended.2.lines().collect();
        assert!(err == ["?"] || lines == err, "{name}: {ended:?}");
        if name == "sort" {
            assert_eq!(scratch.read("sorted"), "a\nb\n");
        }
        // Nothing was made for a step that was refused.
        assert!(!scratch.0.join("log").exists(), "{name}");
    }
}

#[test]
fn what_is_kept_is_there_under_its_name_and_only_then() {
    let scratch = Scratch::new("kept");
    let ended = scratch.run(
        r#"let both = ["sh", "-c", "printf 'o\n\u{d}\n'; printf 'e\n\n' >&2"]
proc.run both output="keep" errors="drop" as r
out.print json.text(r)
proc.run both output="drop" errors="keep" as r
out.print json.text(r)
proc.run both output="drop" errors="drop" as r
out.print json.text(r)
proc.run both output="keep" errors="keep" raw=true as r
out.print json.text(r)
proc.run ["sh", "-c", "echo o; echo e >&2"] output="keep" errors="output" as r
out.print json.text(r)
proc.run ["true"] output="keep" errors="keep" as r
out.print json.text(r)
# Of a `pipe` the errors are those of all of them, and the output that of the last.
proc.run ["sh", "-c", "echo first >&2; echo o"] pipe=[["sh", "-c", "read a; echo $a$a; echo last >&2"]] output="keep" errors="keep" as r
out.print json.text(r)
# A file for the one and a text of the other.
proc.run both to="o.txt" errors="keep" as r
out.print json.text(r)
proc.run both errors_to="e.txt" output="keep" as r
out.print json.text(r)
# Each byte that is no UTF-8, also where two of them begin one character.
proc.run ["sh", "-c", "printf '\\342\\202x' >&2"] errors="keep" as r
out.print json.text(r)"#,
    );
    let lines = [
        r#"{"exit_status": 0, "output": "o"}"#,
        r#"{"exit_status": 0, "errors": "e"}"#,
        r#"{"exit_status": 0}"#,
        r#"{"exit_status": 0, "output": "o\n\r\n", "errors": "e\n\n"}"#,
        r#"{"exit_status": 0, "output": "o\ne"}"#,
        r#"{"exit_status": 0, "output": "", "errors": ""}"#,
        r#"{"exit_status": 0, "output": "oo", "errors": "first\nlast"}"#,
        r#"{"exit_status": 0, "errors": "e"}"#,
        r#"{"exit_status": 0, "output": "o"}"#,
        "{\"exit_status\": 0, \"errors\": \"\u{fffd}x\"}",
    ];
    assert_eq!(ended, told(0, &(lines.join("\n") + "\n"), ""));
    assert_eq!(scratch.read("o.txt"), "o\n\r\n");
    assert_eq!(scratch.read("e.txt"), "e\n\n");
}

/// More than a pipe holds, on both at a time: neither waits for the other.
#[test]
fn a_program_that_writes_much_on_both_is_kept_whole() {
    let scratch = Scratch::new("much");
    let ended = scratch.run(
        r#"proc.run ["sh", "-c", "head -c 3000000 /dev/zero | tr '\\0' o; head -c 3000000 /dev/zero | tr '\\0' e >&2; printf o"] output="keep" errors="keep" as r
out.print f"{len(r.output)} {len(r.errors)}""#,
    );
    assert_eq!(ended, told(0, "3000001 3000000\n", ""));
}

#[test]
fn a_failure_has_what_was_kept_up_to_there() {
    let scratch = Scratch::new("failure");
    let began = Instant::now();
    let ended = scratch.run(
        r#"proc.run ["sh", "-c", "echo out; echo why >&2; exit 3"] output="keep" errors="keep" else { out.print json.text(failed.result) }
proc.run ["sh", "-c", "echo out; echo why >&2; exit 3"] output="keep" else { out.print json.text(failed.result) }
proc.read ["sh", "-c", "echo out; echo why >&2; exit 3"] errors="keep" else { out.print json.text(failed.result) }
proc.read ["sh", "-c", "echo out; echo why >&2; exit 3"] errors="keep" raw=true else { out.print json.text(failed.result) }
proc.run ["sh", "-c", "echo out; echo why >&2; kill -9 $$"] output="keep" errors="keep" else { out.print json.text(failed.result) }
proc.run ["sh", "-c", "trap 'echo bye >&2; exit 0' TERM; echo out; echo why >&2; while :; do (trap '' TERM; exec sleep 0.05); done"] output="keep" errors="keep" within=1s else { out.print f"{failed.code} {json.text(failed.result)}" }
proc.run ["sh", "-c", "echo out; echo why >&2; printf '\\377'"] output="keep" errors="keep" else { out.print f"{failed.code} {json.text(failed.result)}" }
proc.read ["sh", "-c", "printf 'a\\342\\202'; exit 3"] else { out.print json.text(failed.result) }"#,
    );
    let lines = [
        r#"{"exit_status": 3, "output": "out", "errors": "why"}"#,
        r#"{"exit_status": 3, "output": "out"}"#,
        r#"{"exit_status": 3, "output": "out", "errors": "why"}"#,
        r#"{"exit_status": 3, "output": "out\n", "errors": "why\n"}"#,
        r#"{"signal": "KILL", "output": "out", "errors": "why"}"#,
        // What the program wrote on its way out is there as well. Its `sleep` is sent the
        // same TERM and does not mind it: dash would say `Terminated` of it.
        r#"late {"output": "out", "errors": "why\nbye"}"#,
        r#"not_text {"errors": "why"}"#,
        // An output that ends inside a character is a text up to there.
        r#"{"exit_status": 3, "output": "a"}"#,
    ];
    // The errors of the second step were shown, since it kept the output alone.
    assert_eq!(ended, told(0, &(lines.join("\n") + "\n"), "why\n"));
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_kept_text_over_the_limit_ends_the_program() {
    let scratch = Scratch::new("limit");
    scratch.write(
        "place.json",
        r#"{"place": "run", "level": 3, "packs": ["env", "file", "files", "proc", "out", "script"], "limits": {"text": 1000}}"#,
    );
    let long = own_time(31);
    let of = |steps: &str| {
        scratch.write("s.cotl", &format!("action main() {{\n{steps}\n}}\n"));
        scratch.told(&["run", "--place", "place.json", "s.cotl"])
    };
    // Up to the limit it is a text as any other.
    let ended = of(
        r#"proc.run ["sh", "-c", "head -c 1000 /dev/zero | tr '\\0' e >&2"] errors="keep" as r
out.print len(r.errors)
proc.run ["sh", "-c", "head -c 333 /dev/zero | LC_ALL=C tr '\\0' '\\377' >&2"] errors="keep" as r
out.print len(r.errors)"#,
    );
    assert_eq!(ended, told(0, "1000\n333\n", ""));
    // A failure with the code `limit` is taken by no `else`, so what was kept up to
    // there is told with it.
    let line = "s.cotl:2: limit: sh wrote more to its standard error than a text may hold here, 1000 bytes\n";
    let began = Instant::now();
    let ended = of(&format!(
        r#"proc.run ["sh", "-c", "echo out; head -c 1001 /dev/zero | tr '\\0' e >&2; exec sleep {long}"] output="keep" errors="keep" else pass"#
    ));
    assert_eq!(ended, told(1, "", &format!("{}\n{line}", "e".repeat(1000))));
    assert_eq!(running(&format!("sleep {long}")), "");
    assert!(began.elapsed() < Duration::from_secs(20));
    // Each byte that is no UTF-8 takes three in the text, and that is counted while the
    // program runs, and at its end.
    let kept = "\u{fffd}".repeat(333);
    for then in [&format!("; exec sleep {long}"), ""] {
        let ended = of(&format!(
            r#"proc.run ["sh", "-c", "head -c 334 /dev/zero | LC_ALL=C tr '\\0' '\\377' >&2{then}"] errors="keep""#
        ));
        assert_eq!(ended, told(1, "", &format!("{kept}\n{line}")));
    }
    // A character that only began at the end is counted there.
    let ended = of(
        r#"proc.run ["sh", "-c", "head -c 998 /dev/zero | tr '\\0' e >&2; printf '\\303' >&2"] errors="keep""#,
    );
    assert_eq!(ended, told(1, "", &format!("{}\n{line}", "e".repeat(998))));
    assert_eq!(running(&format!("sleep {long}")), "");
    assert!(began.elapsed() < Duration::from_secs(40));
}

/// A character may come in two pieces, and the rest of one may never come: then what came
/// of it stands as a byte that is no UTF-8.
#[test]
fn a_character_of_the_errors_may_come_in_pieces() {
    let scratch = Scratch::new("pieces");
    let long = own_time(37);
    let ended = scratch.run(&format!(
        r#"proc.run ["sh", "-c", "printf 'a\\303' >&2; sleep 0.3; printf '\\251b\\342\\202' >&2"] errors="keep" as r
out.print r.errors
proc.run ["sh", "-c", "printf 'a\\303' >&2; exec sleep {long}"] errors="keep" within=1s else {{ out.print failed.result.errors }}
# So too where something that the program started holds the pipe open.
proc.run ["sh", "-c", "sleep 4 & printf 'b\\303' >&2; exec sleep {long}"] errors="keep" within=1s else {{ out.print failed.result.errors }}"#
    ));
    let lines = "a\u{e9}b\u{fffd}\na\u{fffd}\nb\u{fffd}\n";
    assert_eq!(ended, told(0, lines, ""));
}

/// Errors that a step kept are written before the line of the failure where nobody took
/// it, from wherever the failure came, and nowhere else.
#[test]
fn kept_errors_that_nobody_took_are_told_with_the_failure() {
    let scratch = Scratch::new("untaken");
    let fails = r#"proc.run ["sh", "-c", "printf 'one\ntwo'>&2; exit 3"] errors="keep""#;
    let line = "exit: sh ended with status 3\n";
    let of_main = format!("one\ntwo\ns.cotl:2: {line}");
    assert_eq!(scratch.run(fails), told(3, "", &of_main));
    // Handed on as it came.
    let ended = scratch.run(&format!("{fails} else {{ fail failed }}"));
    assert_eq!(ended, told(3, "", &of_main));
    // In an action of the file, and in one that a thread does.
    let ended = scratch.file(&format!(
        "action main() {{\n  _one n each n in [1] parallel 2\n}}\n\naction _one(n: int) {{\n  {fails}\n}}\n"
    ));
    assert_eq!(ended, told(3, "", &format!("one\ntwo\ns.cotl:6: {line}")));
    // With the output of a step that gives a text.
    let ended =
        scratch.run(r#"proc.read ["sh", "-c", "echo out; echo why >&2; exit 3"] errors="keep""#);
    assert_eq!(ended, told(3, "", &format!("why\ns.cotl:2: {line}")));
    // Nothing was written: no line for it.
    let ended = scratch.run(r#"proc.run ["sh", "-c", "echo >&2; exit 3"] errors="keep""#);
    assert_eq!(ended, told(3, "", &format!("s.cotl:2: {line}")));
    // Neither what a step dropped, nor what a record of the file's own calls so.
    let ended = scratch.run(r#"proc.run ["sh", "-c", "echo why >&2; exit 3"] errors="drop""#);
    assert_eq!(ended, told(3, "", &format!("s.cotl:2: {line}")));
    let ended = scratch.run(r#"fail {code: "bad", message: "no", result: {errors: "mine"}}"#);
    assert_eq!(ended, told(1, "", "s.cotl:2: bad: no\n"));
    // Taken, and the run fails by something else.
    let ended = scratch.run(&format!("{fails} else {{ fail \"no\" }}"));
    assert_eq!(ended, told(1, "", "s.cotl:2: failed: no\n"));
}

#[test]
fn the_files_of_a_step_are_opened_before_anything_is_changed() {
    let scratch = Scratch::new("files");
    scratch.write("in", "from the file");
    for name in ["out", "err", "both", "added", "added-err"] {
        scratch.write(name, "before\n");
    }
    std::fs::hard_link(scratch.0.join("both"), scratch.0.join("both-too")).expect("a link");
    std::os::unix::fs::symlink("nothing-yet", scratch.0.join("link")).expect("a link");
    let ended = scratch.run(
        r#"let says = ["sh", "-c", "cat; echo; echo why >&2"]
# A `from` that is not there leaves the others as they were.
proc.run says from="none" to="out" errors_to="err" else { out.print failed.code }
out.print file.read("out") + file.read("err")
# So does an `errors_to` that cannot be made.
proc.run says input="" to="out" errors_to="no-folder/err" else { out.print failed.code }
out.print file.read("out")
# So does one file by two names, there or not, and by a link to nothing.
proc.run says input="" to="both" errors_to="both-too" else { out.print failed.code }
out.print file.read("both")
proc.run says input="" to="nothing-yet" errors_to="link" else { out.print failed.code }
proc.run says input="" to="new" errors_to="../" + path.name(script.cwd) + "/new" else { out.print failed.code }
out.print file.exists("new")
proc.run says from="in" to="out" errors_to="err"
proc.run says from="in" to="added" errors_to="added-err" append=true
proc.read says from="in" errors_to="err" append=true as t
out.print t
proc.run ["sh", "-c", "echo o; echo e >&2"] to="out" errors="output" append=true
proc.run says from="none" else { out.print failed.final }
proc.start says from="in" to="started" errors_to="started-err" as p
proc.wait p
# Two of a kind.
proc.run says input="" output="drop" to="x" else { out.print failed.code }
proc.run says input="" errors="show" errors_to="x" else { out.print failed.code }
proc.start says from="in" input_open=true else { out.print failed.code }"#,
    );
    let lines = "no_file\nbefore\nbefore\n\nio\nbefore\n\nbad_arguments\nbefore\n\nbad_arguments\nbad_arguments\nfalse\n\
                 from the file\ntrue\nbad_arguments\nbad_arguments\nbad_arguments\n";
    assert_eq!(ended, told(0, lines, ""));
    assert_eq!(scratch.read("out"), "from the file\no\ne\n");
    assert_eq!(scratch.read("err"), "why\nwhy\n");
    assert_eq!(scratch.read("added"), "before\nfrom the file\n");
    assert_eq!(scratch.read("added-err"), "before\nwhy\n");
    assert_eq!(scratch.read("started"), "from the file\n");
    assert_eq!(scratch.read("started-err"), "why\n");
}

/// A step that fails over its files leaves none that it made: what is not there yet is
/// made last, and only where both can be.
#[test]
fn a_step_that_fails_over_its_files_leaves_no_empty_one() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let scratch = Scratch::new("no-empty");
    scratch.pipe("pipe");
    scratch.write("a-file", "");
    for folder in ["folder", "shut"] {
        std::fs::create_dir(scratch.0.join(folder)).expect("a folder");
    }
    let shut = scratch.0.join("shut");
    std::fs::set_permissions(&shut, PermissionsExt::from_mode(0o555)).expect("its mode");
    for (link, to) in [
        ("link", "new"),
        ("link-2", "folder/../link"),
        ("link-out", "no-folder/err"),
        ("round", "round"),
    ] {
        symlink(to, scratch.0.join(link)).expect("a link");
    }
    let before = scratch.names();
    let mut steps = String::from("let says = [\"sh\", \"-c\", \"echo o; echo e >&2\"]\n");
    let mut lines = String::new();
    for (to, errors_to, code) in [
        ("new", "link", "bad_arguments"),
        ("link", "new", "bad_arguments"),
        ("link", "link-2", "bad_arguments"),
        ("new", "no-folder/err", "io"),
        ("no-folder/err", "new", "io"),
        ("link", "link-out", "io"),
        ("new", "a-file/err", "io"),
        ("new", "folder", "io"),
        ("new", "shut/err", "io"),
        ("new", "round", "io"),
        ("new", "pipe", "late"),
    ] {
        steps += &format!(
            "proc.run says to=\"{to}\" errors_to=\"{errors_to}\" within=300ms else {{ out.print failed.code }}\n"
        );
        lines += code;
        lines += "\n";
    }
    // The person who may do everything makes a file in any folder.
    let is_root = std::fs::write(shut.join("probe"), "").is_ok();
    if is_root {
        return;
    }
    assert_eq!(scratch.run(&steps), told(0, &lines, ""));
    let mut wanted = before;
    wanted.push("s.cotl".to_owned());
    wanted.sort();
    assert_eq!(scratch.names(), wanted);
    // Where both can be, a link to nothing gets the file that it leads to.
    let ended = scratch
        .run("proc.run [\"sh\", \"-c\", \"echo o; echo e >&2\"] to=\"link\" errors_to=\"other\"");
    assert_eq!(ended, told(0, "", ""));
    assert_eq!(
        (scratch.read("new"), scratch.read("other")),
        ("o\n".into(), "e\n".into())
    );
}

#[test]
fn a_mask_is_of_the_file_of_the_errors_as_well() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("mask");
    scratch.write("kept", "");
    let kept = scratch.0.join("kept");
    std::fs::set_permissions(&kept, PermissionsExt::from_mode(0o644)).expect("its mode");
    let ended = scratch.run(
        "proc.run [\"true\"] errors_to=\"e\" to=\"o\" mask=\"077\"\n\
         proc.run [\"true\"] errors_to=\"open\" mask=\"000\"\n\
         proc.run [\"true\"] errors_to=\"kept\" mask=\"077\"",
    );
    assert_eq!(ended, told(0, "", ""));
    let mode = |name: &str| {
        let about = std::fs::metadata(scratch.0.join(name)).expect("it was made");
        about.permissions().mode() & 0o777
    };
    let modes = ["e", "o", "open", "kept"].map(mode);
    assert_eq!(modes, [0o600, 0o600, 0o666, 0o644]);
}

/// A file goes to the program as it is: more than a text may hold, and no text.
#[test]
fn a_file_for_the_input_may_be_long_and_no_text() {
    let scratch = Scratch::new("long");
    let file = std::fs::File::create(scratch.0.join("zeroes")).expect("the file is made");
    file.set_len(200_000_000).expect("it is long");
    let ended = scratch.run(
        "proc.read [\"wc\", \"-c\"] from=\"zeroes\" as n\nout.print trim(n)\n\
         proc.read [\"head\", \"-c\", \"3\"] from=\"zeroes\" pipe=[[\"od\", \"-An\", \"-tu1\"]] as b\nout.print trim(b)",
    );
    assert_eq!(ended, told(0, "200000000\n0   0   0\n", ""));
}

/// A pipe with a name keeps its step waiting until something opens the other end, and
/// nothing else: what goes on beside the step goes on, and `within` and a signal end
/// the wait.
#[test]
fn a_named_pipe_keeps_its_step_waiting_and_nothing_else() {
    let scratch = Scratch::new("named");
    for name in ["a", "b", "c", "d"] {
        scratch.pipe(name);
    }
    let began = Instant::now();
    let ended = scratch.file(
        r#"action main() {
  proc.run ["cat"] from="a" within=300ms else { out.print failed.code }
  # The writer opens the pipe and writes later: the program is there by then.
  proc.start ["sh", "-c", "exec 3>a; until test -e there; do sleep 0.02; done; echo written >&3"]
  proc.run ["sh", "-c", "echo > there; cat"] from="a" within=20s
  # Each of two uses waits for what the other opens.
  _use name each name in ["cat", "echo"] concurrent 2
  proc.start ["cat"] from="c" to="d-read" as p
  out.print "not here"
}

action _use(name) {
  if name == "cat" { proc.run ["cat"] from="b" within=20s }
  if name == "echo" { proc.run ["echo", "through"] to="b" within=20s }
  if name == "cat" { proc.start ["sh", "-c", "sleep 0.2; echo late > c"] }
}
"#,
    );
    assert_eq!(ended, told(0, "late\nwritten\nthrough\nnot here\n", ""));
    // Where the output is a pipe that nobody reads, its time ends the wait too.
    let ended = scratch.run("proc.run [\"echo\"] to=\"d\" within=300ms");
    assert_eq!(ended.0, 1);
    assert!(
        ended.2.contains(": late: echo took longer than"),
        "{ended:?}"
    );
    assert!(began.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_signal_ends_a_run_that_waits_for_a_named_pipe() {
    let scratch = Scratch::new("signal");
    scratch.pipe("a");
    scratch.write(
        "s.cotl",
        "action main() {\n  defer { out.print \"deferred\" }\n  out.print \"waits\"\n  proc.run [\"cat\"] from=\"a\"\n}\n",
    );
    let began = Instant::now();
    let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
    let tool = tool
        .current_dir(&scratch.0)
        .args(["run", "s.cotl"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .started();
    common::takes_signals(tool.id());
    std::thread::sleep(Duration::from_millis(500));
    let sent = Command::new("kill").arg(tool.id().to_string()).status();
    assert!(sent.expect("kill starts").success());
    let ended = tool.ended_within(Duration::from_secs(20));
    assert_eq!(ended.status.code(), Some(143));
    assert_eq!(ended.stdout, b"waits\ndeferred\n");
    assert!(began.elapsed() < Duration::from_secs(15));
}

#[test]
fn a_script_asks_for_the_names_of_the_variables_alone() {
    let scratch = Scratch::new("env-names");
    let inner = "action main() {\n  out.print json.text([n for n in env.names where n starts \"APP_\"])\n}\n";
    scratch.write("inner.cotl", inner);
    // A value of two lines is no other variable, and a name that is not UTF-8 is left out.
    let ended = scratch.run(
        r#"let two = "2\nAPP_NOT=3"
proc.run [script.tool, "run", f"{script.cwd}/inner.cotl"] env={APP_TWO: two, APP_ONE: "1", OTHER: "4"}
out.print f"{"PATH" in env.names} {env.names == sort(env.names)}""#,
    );
    assert_eq!(
        ended,
        told(0, "[\"APP_ONE\", \"APP_TWO\"]\ntrue true\n", "")
    );
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStringExt as _;
        let ended = common::command(env!("CARGO_BIN_EXE_cotl"))
            .args(["run", "inner.cotl"])
            .current_dir(&scratch.0)
            .env("APP_ONE", "1")
            .env(std::ffi::OsString::from_vec(b"APP_\xff".to_vec()), "2")
            .ended();
        assert_eq!(String::from_utf8_lossy(&ended.stderr), "");
        assert_eq!(ended.stdout, b"[\"APP_ONE\"]\n");
    }
}

#[test]
fn a_program_gets_no_variable_but_those_of_the_step() {
    let scratch = Scratch::new("env");
    std::fs::create_dir(scratch.0.join("bin")).expect("a folder");
    scratch.write("bin/own-tool", "#!/bin/sh\necho \"own $A $HOME\"\n");
    let tool = scratch.0.join("bin/own-tool");
    std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("its mode");
    let ended = scratch.run(
        r#"let only = f"{script.cwd}/bin"
let whole = f"{only}:{env("PATH") ?? ""}"
# It is looked for in the PATH that the program gets.
proc.run ["own-tool"] env={PATH: whole, A: "1"} inherit_env=false
proc.run ["own-tool"] env={A: "1"} inherit_env=false else { out.print failed.code }
proc.run ["own-tool"] env={PATH: only} else { out.print failed.code }
# A value of none takes away what is not there.
proc.read ["env"] env={A: "1", HOME: none} inherit_env=false as t
out.print t
proc.read ["env"] inherit_env=false as t
out.print f"[{t}]"
proc.read ["sh", "-c", "echo ${HOME:+home}"] inherit_env=true as t
out.print t
# Each of a `pipe`, and a program that is started.
proc.read ["true"] pipe=[["env"]] env={B: "2"} inherit_env=false as t
out.print t
proc.start ["env"] env={C: "3"} inherit_env=false as p
proc.wait p"#,
    );
    let lines = "own 1 \nno_program\nown  ?\nA=1\n[]\nhome\nB=2\nC=3\n";
    let home = std::env::var("HOME").unwrap_or_default();
    let lines = lines.replace('?', &home);
    assert_eq!(ended, told(0, &lines, ""));
}

/// `idle` counts the time for which the `for` waits, and lines that are there come
/// before it.
#[test]
fn a_for_with_idle_is_given_none_while_nothing_comes() {
    let scratch = Scratch::new("idle");
    let ended = scratch.run(
        r#"proc.start ["sh", "-c", "echo a; echo b; echo c; sleep 1.5; echo d; printf rest"] output="read" as p
for line in proc.lines(p, idle=1s) {
  out.print line ?? "nothing"
  # The steps take longer than the time, and nothing is counted of it: `b` and `c`
  # were there, and are given.
  if line == "a" { wait 1100ms }
}
# With a count, `none` is one of its elements; and with `where` none is given.
proc.start ["sh", "-c", "sleep 0.7; echo x"] output="read" as p
let n = 0
for line in proc.lines(p, idle=200ms) take 2 { set n += 1 }
for line in proc.lines(p, idle=200ms) where line != none { out.print line }
out.print n
# Without `idle` it waits as it did, and so where that is `none`.
proc.start ["sh", "-c", "sleep 0.5; echo y"] output="read" as p
for line in proc.lines(p) { out.print line }
# After the wait the lines are there still, and nothing is waited for.
proc.start ["echo", "z"] output="read" as p
proc.wait p
for line in proc.lines(p, idle=1s) { out.print line }"#,
    );
    let lines = "a\nb\nc\nd\nrest\nx\n2\ny\nz\n";
    // `d` comes 0.4 s after the steps of `a`: nothing of those steps is counted.
    assert_eq!(ended, told(0, lines, ""));
    for (idle, says) in [
        ("-1s", "`idle` takes a time of more than nothing"),
        ("0", "`idle` takes a time of more than nothing"),
        // Less than a clock counts.
        (
            "0.0000000000001",
            "`idle` takes a time of more than nothing",
        ),
    ] {
        let ended = scratch.run(&format!(
            "proc.start [\"true\"] output=\"read\" as p\nfor line in proc.lines(p, idle={idle}) {{ }}"
        ));
        let line = format!("s.cotl:3: bad_arguments: {says}\n");
        assert_eq!(ended, told(1, "", &line));
    }
    // More than a clock holds is a time that does not come.
    let ended = scratch.run(
        r#"proc.start ["sh", "-c", "sleep 0.2; echo a"] output="read" as p
for line in proc.lines(p, idle=1000000000000000000000.0) { out.print line }
proc.run ["true"] within=1000000000000000000000.0"#,
    );
    assert_eq!(ended, told(0, "a\n", ""));
}

/// A line that came while the host was busy with something else is given, though the
/// time of the `for` is over by then.
#[test]
fn a_line_that_is_there_comes_before_the_time() {
    let scratch = Scratch::new("busy");
    scratch.pipe("pipe");
    let ended = scratch.file(
        r#"action main() {
  _use kind each kind in ["lines", "busy"] concurrent 2
}

action _use(kind) {
  if kind == "lines" {
    proc.start ["sh", "-c", "sleep 0.2; echo a; sleep 2; echo b > pipe; sleep 5"] output="read" as p
    for line in proc.lines(p, idle=1s) take 1 { out.print line ?? "nothing" }
    proc.stop p
  } else {
    wait 50ms
    # A fact is read at once, so the host looks at no line until something has
    # written into the pipe.
    out.print trim(file.read("pipe"))
  }
}
"#,
    );
    let either = [told(0, "a\nb\n", ""), told(0, "b\na\n", "")];
    assert!(either.contains(&ended), "{ended:?}");
}

/// A loop that does something at a time of its own, and goes on with the lines.
#[test]
fn a_loop_can_do_something_while_a_program_says_nothing() {
    let scratch = Scratch::new("ticks");
    let ended = scratch.run(
        r#"let from = clock.now
proc.start ["sh", "-c", "sleep 1; echo done"] output="read" as p
let ticks = 0
for line in proc.lines(p, idle=100ms) {
  if line == none { set ticks += 1 } else { out.print line }
}
out.print ticks >= 3 and 100ms * ticks <= clock.now - from"#,
    );
    assert_eq!(ended, told(0, "done\ntrue\n", ""));
}

#[test]
fn a_script_talks_with_a_program() {
    let scratch = Scratch::new("talk");
    let ended = scratch.run(
        r#"proc.start ["cat"] input_open=true output="read" as p
for word in ["one", "two"] {
  proc.write p text=f"{word}\n"
  for line in proc.lines(p) take 1 { out.print f"it says {line}" }
}
proc.write p text=""
proc.write p text="" close=true
proc.wait p as ended
out.print ended.exit_status
# The end of the input is read once it is closed, by each of the three ways.
let count = ["sh", "-c", "wc -c; echo over"]
proc.start count input_open=true output="read" as p
proc.write p text="12345" close=true
for line in proc.lines(p) { out.print trim(line) }
proc.start count input_open=true to="waited" as p
proc.write p text="1234"
proc.wait p within=20s
out.print trim(file.read("waited"))
# A program that ends at the end of its input is ended by it, or by the signal.
proc.start ["cat"] input_open=true as p
proc.stop p
proc.write p text="x" else { out.print failed.code }
# What a program of a `pipe` before the last reads is what is written.
proc.start ["cat"] pipe=[["tr", "a-z", "A-Z"]] input_open=true to="upper" as p
proc.write p text="abc"
proc.wait p
out.print file.read("upper")
# Without an open input there is nothing to write to.
proc.start ["cat"] input="a" output="drop" as p
proc.write p text="x" else { out.print failed.code }
proc.write p else { out.print failed.message }
proc.write {pid: 1} text="x" else { out.print failed.code }"#,
    );
    let lines = "it says one\nit says two\n0\n5\nover\n4\nover\nbad_arguments\nABC\nbad_arguments\n\
                 proc.write takes a `text`, or `close=true`, or both\nbad_arguments\n";
    assert_eq!(ended, told(0, lines, ""));
}

/// A text that the system does not hold waits for the program, with its time, and with
/// what goes on beside it.
#[test]
fn a_long_text_waits_for_the_program_that_reads_it() {
    let scratch = Scratch::new("long-text");
    let long = own_time(32);
    let ended = scratch.file(
        &r#"let long = join(range(40000), "\n")

fn many(letter) = join([letter for _ in range(100000)], "")

action main() {
  proc.start ["sh", "-c", "sleep 0.3; wc -c"] input_open=true output="read" as p
  proc.write p text=long
  proc.write p close=true
  for count in proc.lines(p) { out.print int(trim(count)) == len(long) }
  proc.start ["sleep", "LONG"] input_open=true as p
  proc.write p text=long within=300ms else { out.print failed.code }
  # Of several that write to one program, each writes its text whole.
  proc.start ["sh", "-c", "sleep 0.3; tr -s 'a-c'"] input_open=true output="read" as p
  proc.write p text=many(letter) each letter in ["a", "b", "c"] concurrent 3
  proc.write p close=true
  for line in proc.lines(p) { out.print line }
  # The program goes while the run writes.
  proc.start ["sh", "-c", "sleep 0.3"] input_open=true as p
  proc.write p text=long else { out.print f"{failed.code}: {failed.message}" }
}
"#
        .replace("LONG", &long),
    );
    let lines = "true\nlate\nabc\nio: the input of sh: the program reads no more\n";
    assert_eq!(ended, told(0, lines, ""));
    assert_eq!(running(&format!("sleep {long}")), "");
}

#[test]
fn the_effects_of_a_step_are_those_of_what_it_writes() {
    let scratch = Scratch::new("effects");
    scratch.write(
        "s.cotl",
        r#"action main(log, append: bool = false) {
  proc.run ["make"]
  proc.run ["make"] to="log.txt"
  proc.run ["make"] errors_to=log from="in" append=append
  proc.start ["make"] input_open=true output="read" as p
  proc.write p text="x"
  for line in proc.lines(p, idle=1s) { out.print file.stat("a") ?? file.stat("a", follow=true) }
  out.print script.tool
}
"#,
    );
    let lines = r#"s.cotl:2: starts: proc.run ["make"]; in main; at most 1
s.cotl:3: starts, writes: proc.run ["make"] to="log.txt"; in main; at most 1
s.cotl:4: starts, reads, writes: proc.run ["make"] from="in" errors_to=… append=…; in main; at most 1
  errors_to from the argument log
  append from the argument append
s.cotl:5: starts: proc.start ["make"] input_open=true output="read"; in main; at most 1
s.cotl:6: feeds: proc.write … text="x"; in main; at most 1
  program from the answer of proc.start (line 5)
s.cotl:7: reads: proc.lines(…, 1s); in main; at most 1
  program from the answer of proc.start (line 5)
s.cotl:7: reads: file.stat("a"); in main
  by proc.lines(…, 1s)
s.cotl:7: reads: file.stat("a", true); in main
  by proc.lines(…, 1s), file.stat("a")
s.cotl:7: prints: out.print …; in main
  text from file.stat("a"), file.stat("a", true)
  by proc.lines(…, 1s)
s.cotl:8: prints: out.print …; in main; at most 1
  text from script.tool
"#;
    assert_eq!(scratch.told(&["effects", "s.cotl"]), told(0, lines, ""));
}

/// The use of a fact is written so that a file may hold it: an argument after one that is
/// left out has its name, and where every one is left out the name stands alone, with
/// brackets behind it in the file or without.
#[test]
fn a_use_of_a_fact_is_listed_as_a_file_writes_it() {
    let scratch = Scratch::new("listed");
    scratch.write(
        "p.json",
        r#"{"pack": "p", "facts": [
  {"name": "p.f", "effect": ["reads"], "params": {"type": "object", "properties": {
    "a": {"type": "string"}, "b": {"type": "string"}, "c": {"type": "string"}}}},
  {"name": "p.g", "effect": ["reads"]}]}"#,
    );
    let uses = [
        "p.f()",
        r#"p.f("x")"#,
        r#"p.f(b="x")"#,
        r#"p.f(b="x", c="y")"#,
        r#"p.f("x", c="y")"#,
        r#"p.f("x", "y", "z")"#,
        "p.g",
    ];
    let mut file = String::from("action main() {\n");
    let mut lines = String::new();
    for (at, of) in uses.iter().enumerate() {
        file += &format!("  let v{at} = {of}\n");
        let of = of.trim_end_matches("()");
        lines += &format!("s.cotl:{}: reads: {of}; in main; at most 1\n", at + 2);
    }
    // One that is computed has its place, or its name, as well.
    file += "  let all = p.f(v0, c=v1)\n}\n";
    lines += "s.cotl:9: reads: p.f(…, c=…); in main; at most 1\n";
    lines += "  a from p.f\n  c from p.f(\"x\")\n";
    scratch.write("s.cotl", &file);
    let ended = scratch.told(&["effects", "--pack", "p.json", "s.cotl"]);
    assert_eq!(ended, told(0, &lines, ""));
}

/// The path of the tool, with which a script starts another.
#[test]
fn a_script_starts_another_with_the_tool_that_runs_it() {
    let scratch = Scratch::new("tool");
    scratch.write(
        "other.cotl",
        "action main(name) { out.print f\"hello {name}\" }\n",
    );
    let ended = scratch
        .run("proc.run [script.tool, \"run\", \"other.cotl\", \"you\"]\nout.print script.tool");
    let tool = std::fs::canonicalize(env!("CARGO_BIN_EXE_cotl")).expect("the tool");
    let lines = format!("hello you\n{}\n", tool.display());
    assert_eq!(ended, told(0, &lines, ""));
}

/// The path is the one that the tool had when the run began. An update may move the
/// tool away and put another file there, and the system names the moved one then.
#[test]
fn the_path_of_the_tool_is_asked_for_before_the_run() {
    let scratch = Scratch::new("tool-gone");
    let tool = std::fs::canonicalize(&scratch.0)
        .expect("the folder")
        .join("cotl");
    let said = format!("{}\n", tool.display());
    let run = |words: &[&str]| {
        // Another program copies it: a file that this process writes may still be open
        // in a program that another test starts, and is not started then.
        let copied = Command::new("cp")
            .args([env!("CARGO_BIN_EXE_cotl").as_ref(), tool.as_os_str()])
            .status();
        assert!(copied.expect("cp starts").success());
        let ended = common::command(&said[..said.len() - 1])
            .current_dir(&scratch.0)
            .args(words)
            .ended();
        assert!(!tool.exists());
        (ended.status.code(), ended.stdout, ended.stderr)
    };
    scratch.write(
        "s.cotl",
        "action main() {\n  file.move \"cotl\" to=\"old\"\n  out.print script.tool\n}\n",
    );
    scratch.write("r.cotl", "on line { out.print script.tool }\n");
    let wanted = || (Some(0), said.clone().into_bytes(), Vec::new());
    assert_eq!(run(&["run", "s.cotl"]), wanted());
    // For rules it is the one of the host's beginning: the source moves the tool away
    // before it says its first word.
    scratch.write(
        "p.json",
        r#"{"pack": "p", "version": 1, "events": [{"name": "line", "fields": {"type": "object"}}]}"#,
    );
    let source = r#"mv cotl old
echo '{"kind": "hello", "protocol": 0, "pack": "p", "version": 1}'
read watches
echo '{"kind": "event", "event": 1, "name": "line", "watches": [1], "fields": {}}'"#;
    let words = [
        "serve", "r.cotl", "--pack", "p.json", "--", "sh", "-c", source,
    ];
    assert_eq!(run(&words), wanted());
}

/// What works a run out starts nothing, makes no file and writes to nobody.
#[test]
fn a_run_that_is_worked_out_does_none_of_it() {
    let scratch = Scratch::new("dry");
    scratch.pipe("pipe");
    scratch.write(
        "s.cotl",
        r#"action main() {
  proc.run ["echo"] from="pipe" to="made" errors_to="made-too"
  proc.run ["echo"] output="keep" errors="keep" as r
  proc.start ["cat"] input_open=true output="read" as p
  proc.write p text="x" close=true
  for line in proc.lines(p, idle=1s) { out.print "never" }
}
"#,
    );
    let started = "proc.start={pid: 1}";
    let ended = scratch.told(&["run", "--dry-run", "--assume", started, "s.cotl"]);
    assert_eq!((ended.0, ended.2.as_str()), (0, ""), "{ended:?}");
    assert!(
        ended.1.contains("proc.write") && !ended.1.contains("never"),
        "{ended:?}"
    );
    assert!(!scratch.0.join("made").exists() && !scratch.0.join("made-too").exists());
}

/// What a use comes from, as a program reads it: a source has its words, its kind, its
/// name, its place and the field that is meant, and what may make a run fail stands in
/// an object behind the uses of the action.
#[test]
fn the_sources_of_a_use_are_records() {
    let scratch = Scratch::new("sources");
    scratch.write(
        "s.cotl",
        r#"action main(name) {
  proc.read ["hostname"] as host
  let size = file.stat("a").size
  if name != "" { out.print f"{host} {size}" }
}
"#,
    );
    let (status, lines, _) = scratch.told(&["effects", "--json", "s.cotl"]);
    let mut lines: Vec<&str> = lines.lines().collect();
    assert_eq!(status, 0);
    assert_eq!(lines.len(), 6);
    let named = lines.remove(0);
    let is_named =
        named.starts_with(r#"{"kind": "file", "file": "s.cotl", "role": "named", "sha256": ""#);
    assert!(is_named, "{named}");
    assert!(!lines[0].contains("sources"), "{}", lines[0]);
    let of = r#""sources": {"text": {"from": [{"said": "the answer of proc.read (line 2)", "kind": "answer", "name": "proc.read", "file": "s.cotl", "line": 2, "column": 3}, {"said": "file.stat(\"a\").size", "kind": "fact", "name": "file.stat", "file": "s.cotl", "line": 3, "column": 14, "fields": ["size"]}]}}, "by": [{"said": "the argument name", "kind": "argument", "name": "name"}], "times": 1}"#;
    assert!(lines[2].ends_with(of), "{}", lines[2]);
    assert_eq!(
        lines[3],
        r#"{"kind": "fails", "file": "s.cotl", "line": 1, "in": "main", "from": [{"said": "the answer of proc.read (line 2)", "kind": "answer", "name": "proc.read", "file": "s.cotl", "line": 2, "column": 3}, {"said": "file.stat(\"a\")", "kind": "fact", "name": "file.stat", "file": "s.cotl", "line": 3, "column": 14}, {"said": "the answer of out.print (line 4)", "kind": "answer", "name": "out.print", "file": "s.cotl", "line": 4, "column": 19}, {"said": "the argument name", "kind": "argument", "name": "name"}]}"#
    );
    assert!(
        lines[4].starts_with(r#"{"kind": "summary""#),
        "{}",
        lines[4]
    );
}

/// A file whose list would pass a bound has none, and no part of one: an error stands in
/// its place. The lists of the other files are printed, and the file itself is checked
/// and run as any other.
#[test]
fn a_list_past_its_bound_is_an_error_and_no_part_of_a_list() {
    let scratch = Scratch::new("bound");
    let given = |many: u32| -> String {
        let one = |at| format!("action a{at}() {{ _all }}\n");
        (0..many).map(one).collect()
    };
    let uses = "proc.run [\"true\"]\n".repeat(300);
    scratch.write(
        "uses.cotl",
        &format!("{}action _all() {{\n{uses}}}\n", given(300)),
    );
    // Few uses, with a long argument that is written.
    let long = "x".repeat(400_000);
    let one = format!("action _all() {{ proc.run [\"echo\", \"{long}\"] }}\n");
    scratch.write("written.cotl", &(given(200) + &one));
    // Few uses, with a long source: each line below them names it.
    let named = "proc.run [\"echo\", x]\n".repeat(200);
    let named = format!("action a0() {{\nlet x = env(\"{long}\")\n{named}}}\n");
    scratch.write("named.cotl", &named);
    scratch.write("short.cotl", "action a0() { proc.run [\"true\"] }\n");
    let short = "short.cotl:1: starts: proc.run [\"true\"]; in a0; at most 1\n";
    for (file, bound) in [
        ("uses.cotl", "65,536 uses"),
        ("written.cotl", "64 MiB"),
        ("named.cotl", "64 MiB"),
    ] {
        let (status, list, told) = scratch.told(&["effects", file, "short.cotl"]);
        let says = format!(
            ": error limit: the list of what this file may use passes {bound} with this action, \
             so the file has no list"
        );
        let lines: Vec<&str> = list.lines().collect();
        assert_eq!((status, lines.len(), &*told), (2, 3, ""), "{file}");
        assert!(
            lines[0].starts_with(file) && lines[0].ends_with(&says),
            "{}",
            lines[0]
        );
        assert!(list.ends_with(short), "{file}");
        let (status, list, _) = scratch.told(&["effects", "--json", file, "short.cotl"]);
        let lines: Vec<&str> = list.lines().collect();
        assert_eq!((status, lines.len()), (2, 5), "{file}");
        assert!(
            lines[0].starts_with(r#"{"kind": "finding""#),
            "{}",
            lines[0]
        );
        assert!(lines[0].contains(r#""code": "limit""#), "{}", lines[0]);
        assert_eq!(
            lines[4],
            r#"{"kind": "summary", "files": 2, "effects": 1, "errors": 1}"#
        );
        assert_eq!(scratch.told(&["check", file]).0, 0, "{file}");
    }
}

/// The script of the RFC on `cotl run`, with the list that the two RFCs show of it.
#[test]
fn the_rfcs_show_what_the_tool_lists() {
    for (language, run) in [
        (
            include_str!("../../docs/en/rfcs/0017-a-language-for-rules-and-steps.md"),
            include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md"),
        ),
        (
            include_str!("../../docs/zh/rfcs/0017-a-language-for-rules-and-steps.md"),
            include_str!("../../docs/zh/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md"),
        ),
    ] {
        let begins = run
            .find("#!/usr/bin/env -S cotl run\n")
            .expect("the script");
        let script = run[begins..].split_once("```").expect("its end").0;
        let scratch = Scratch::new("rfc-list");
        scratch.write("deploy.cotl", script);
        let (status, list, _) = scratch.told(&["effects", "deploy.cotl"]);
        assert_eq!(status, 0);
        assert!(run.contains(&list), "{list}");
        let begins = list.find("deploy.cotl:7:").expect("the use that copies");
        let use_ = list[begins..].split("deploy.cotl:9:").next();
        assert!(language.contains(use_.expect("its lines")), "{list}");
    }
}

/// Bytes that are no UTF-8, in each way that a script takes a text: the same text comes
/// of the same bytes, and without `invalid="replace"` each fails as it did.
#[test]
fn what_is_no_utf_8_is_replaced_where_a_script_asks_for_it() {
    let scratch = Scratch::new("replaced");
    let bytes = scratch.0.join("bytes");
    // Two bytes that begin nothing; a character that is not completed; a whole one.
    std::fs::write(&bytes, b"a\xff\xffb\na\xe4\xb8b\n\xe4\xb8\xad\n").expect("a file");
    let ended = scratch.run(&format!(
        r#"let path = "{path}"
  let whole = file.read(path, invalid="replace")
  out.print whole end=""
  proc.read ["cat", path] invalid="replace" raw=true as read
  proc.run ["cat", path] output="keep" invalid="replace" raw=true as ran
  proc.run ["sh", "-c", "cat \"$1\" >&2", "sh", path] errors="keep" raw=true as told
  out.print read == whole and ran.output == whole and told.errors == whole
  let of_file = []
  for line in file.lines(path, invalid="replace") {{ set of_file += [line] }}
  proc.start ["cat", path] output="read" invalid="replace" as program
  let of_program = []
  for line in proc.lines(program) {{ set of_program += [line] }}
  out.print of_file == lines(whole) and of_program == lines(whole)
  proc.read ["cat", path] else {{ out.print failed.code }}
  proc.read ["cat", path] invalid="fail" else {{ out.print failed.code }}
  proc.run ["cat", path] output="drop" invalid="replace" else {{ out.print failed.message }}
  proc.start ["cat", path] invalid="fail" else {{ out.print failed.message }}
  out.print file.read(path, invalid="fail") else {{ out.print failed.code }}"#,
        path = bytes.display()
    ));
    let lines = "a\u{fffd}\u{fffd}b\na\u{fffd}b\n中\n\
         true\n\
         true\n\
         not_text\n\
         not_text\n\
         `invalid` is of the output that the run takes, and this step gives it none: `output=\"keep\"` does\n\
         `invalid` is of the output that the run takes, and this step gives it none: `output=\"read\"` does\n\
         bad_input\n";
    assert_eq!(ended, told(0, lines, ""));
}

#[test]
fn the_lines_of_a_stream_have_their_ends_where_a_script_asks_for_them() {
    assert!(RFC_0018.contains("So all the lines joined are the text."));
    let scratch = Scratch::new("ends");
    std::fs::write(scratch.0.join("text"), "a\r\nb\n\nlast\r").expect("a file");
    std::fs::write(scratch.0.join("none"), "").expect("a file");
    let ended = scratch.run(
        r#"for path in ["text", "none"] {
  let whole = file.read(path)
  let of_file = ""
  for line in file.lines(path, raw=true) { set of_file += line }
  proc.start ["cat", path] output="read" as p
  let of_program = ""
  for line in proc.lines(p, raw=true) { set of_program += line }
  out.print of_file == whole and of_program == whole
}
for line in file.lines("text", raw=true) { out.print json.text(line) }
for line in file.lines("text", raw=false) { out.print json.text(line) }
# One goes on where another left, with the ends or without.
proc.start ["cat", "text"] output="read" as p
for line in proc.lines(p, raw=true) take 1 { out.print json.text(line) }
for line in proc.lines(p) take 1 { out.print json.text(line) }
for line in proc.lines(p, raw=true, idle=20s) { out.print json.text(line) }"#,
    );
    let lines = "true\ntrue\n\"a\\r\\n\"\n\"b\\n\"\n\"\\n\"\n\"last\\r\"\n\"a\"\n\"b\"\n\"\"\n\"last\\r\"\n\"a\\r\\n\"\n\"b\"\n\"\\n\"\n\"last\\r\"\n";
    assert_eq!(ended, told(0, lines, ""));
}

/// Runs a script with this standard input, which is written by a program so that it comes
/// in pieces.
fn with_input(scratch: &Scratch, input: &str, steps: &str) -> (i32, String, String) {
    scratch.write("s.cotl", &format!("action main() {{\n{steps}\n}}\n"));
    let mut tool = common::command("sh");
    let ended = tool
        .current_dir(&scratch.0)
        .args(["-c", &format!("({input}) | \"$0\" run s.cotl")])
        .arg(env!("CARGO_BIN_EXE_cotl"))
        .ended();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (
        ended.status.code().unwrap_or(-1),
        text(&ended.stdout),
        text(&ended.stderr),
    )
}

#[test]
fn the_lines_of_the_input_come_with_their_ends_and_with_a_time() {
    let scratch = Scratch::new("input-idle");
    // The name alone, the brackets, and what stands in them.
    let ended = with_input(
        &scratch,
        "printf 'a\\r\\nb\\nc\\r\\nd'",
        r#"for line in script.lines take 1 { out.print json.text(line) }
for line in script.lines() take 1 { out.print json.text(line) }
for line in script.lines(raw=true) { out.print json.text(line) }"#,
    );
    let lines = "\"a\"\n\"b\"\n\"c\\r\\n\"\n\"d\"\n";
    assert_eq!(ended, told(0, lines, ""));
    // `none` comes each time that no line came for so long, and a line of which a part has
    // come stays where it is. Three times is what a machine with nothing else to do comes to:
    // one that stands still for a while comes to more, and one that looks at once to very many.
    let ended = with_input(
        &scratch,
        "echo a; printf b; sleep 1.5; echo c; printf rest",
        r#"let ticks = 0
for line in script.lines(idle=400ms) {
  if line == none { set ticks += 1 } else { out.print line }
}
out.print ticks >= 1 and ticks <= 30
for line in script.lines(idle=400ms) { out.print "never" }"#,
    );
    assert_eq!(ended, told(0, "a\nbc\nrest\ntrue\n", ""));
    // Two at once: each waits as long as it says.
    let ended = with_input(
        &scratch,
        "sleep 1; echo a",
        r#"for line in script.lines(idle=300ms) take 1 { out.print line ?? "nothing" }
for line in script.lines { out.print line }"#,
    );
    assert_eq!(ended, told(0, "nothing\na\n", ""));
    let ended = with_input(&scratch, "echo a", "for line in script.lines(idle=0s) { }");
    let line = "s.cotl:2: bad_arguments: `idle` takes a time of more than nothing\n";
    assert_eq!(ended, told(1, "", line));
    // The text of the input is what the lines left, however they were taken.
    let ended = with_input(
        &scratch,
        "printf 'a\\r\\nb\\r\\n'",
        r#"for line in script.lines(raw=true, idle=20s) take 1 { out.print json.text(line) }
out.print json.text(script.input)
for line in script.lines(idle=20s) { out.print "never" }"#,
    );
    assert_eq!(ended, told(0, "\"a\\r\\n\"\n\"b\\r\\n\"\n", ""));
}

#[test]
fn what_a_program_wrote_and_nobody_took_is_given_at_its_end() {
    assert!(RFC_0018.contains(
        "the whole text that the program wrote to its standard output and that no `for` has taken"
    ));
    let scratch = Scratch::new("rest");
    let ended = scratch.run(
        r#"proc.start ["printf", "1\n2\r\n3\n\n"] output="read" as p
for line in proc.lines(p) take 1 { out.print line }
proc.wait p output="keep" as ended
out.print json.text(ended)
for line in proc.lines(p) { out.print "never" }
proc.wait p output="keep" as again
out.print json.text(again)
# As it was written.
proc.start ["printf", "1\n2\r\n3\n\n"] output="read" as p
proc.wait p output="keep" raw=true as ended
out.print json.text(ended.output)
# A step without it leaves the lines to a `for`, and keeps `output` out of what it gives.
proc.start ["printf", "1\n2"] output="read" as p
proc.wait p as ended
out.print json.text(ended)
for line in proc.lines(p) { out.print line }
# What a program writes once the signal has come.
proc.start ["sh", "-c", "trap 'echo late; printf end; exit 4' TERM; echo ready; while :; do sleep 0.05; done"] output="read" errors="drop" as p
for line in proc.lines(p) take 1 { out.print line }
proc.stop p output="keep" as ended
out.print json.text(ended)
for line in proc.lines(p) { out.print "never" }
# The status is that of the program, and a signal that ended it is told.
proc.start ["sh", "-c", "echo ready; exec sleep 100"] output="read" as p
for line in proc.lines(p) take 1 { }
proc.stop p output="keep" as ended
out.print json.text(ended)
# A `for` that goes through its lines has them read while the program is waited for: one that
# writes more than a pipe holds before it ends is not held up until it is killed.
proc.start ["sh", "-c", "trap 'head -c 300000 /dev/zero | tr \"\\0\" x; exit 5' TERM; echo ready; while :; do sleep 0.05; done"] output="read" errors="drop" as p
for line in proc.lines(p) {
  proc.stop p output="keep" as ended
  out.print f"{line} {ended.exit_status} {len(ended.output)}"
}"#,
    );
    let lines = "1\n\
         {\"exit_status\": 0, \"output\": \"2\\r\\n3\"}\n\
         {\"exit_status\": 0, \"output\": \"\"}\n\
         \"1\\n2\\r\\n3\\n\\n\"\n\
         {\"exit_status\": 0}\n1\n2\n\
         ready\n\
         {\"exit_status\": 4, \"output\": \"late\\nend\"}\n\
         {\"signal\": \"TERM\", \"output\": \"\"}\n\
         ready 5 300000\n";
    assert_eq!(ended, told(0, lines, ""));
}

#[test]
fn a_wait_that_fails_has_what_the_program_wrote_and_one_that_is_late_takes_nothing() {
    let scratch = Scratch::new("rest-fails");
    std::fs::write(scratch.0.join("bytes"), b"a\xffb\n").expect("a file");
    let ended = scratch.run(
        r#"proc.start ["sh", "-c", "echo out; exit 3"] output="read" as p
proc.wait p output="keep" else { out.print f"{failed.code} {json.text(failed.result)}" }
proc.start ["sh", "-c", "echo out; kill -KILL $$"] output="read" as p
proc.wait p output="keep" else { out.print f"{failed.code} {json.text(failed.result)}" }
# A program that writes more than a pipe holds goes on writing while the step waits.
proc.start ["sh", "-c", "echo first; sleep 0.6; head -c 300000 /dev/zero | tr '\\0' x"] output="read" as p
proc.wait p output="keep" within=200ms else { out.print failed.code }
for line in proc.lines(p) take 1 { out.print line }
proc.wait p output="keep" as ended
out.print len(ended.output)
# No text, unless the program was started so.
proc.start ["cat", "bytes"] output="read" as p
proc.wait p output="keep" else { out.print f"{failed.code} {json.text(failed.result)}" }
for line in proc.lines(p) { out.print "never" }
proc.start ["cat", "bytes"] output="read" as p
proc.stop p output="keep" within=20s signal="CONT" else { out.print failed.code }
proc.start ["cat", "bytes"] output="read" invalid="replace" as p
proc.wait p output="keep" as ended
out.print ended.output"#,
    );
    let lines = "exit {\"exit_status\": 3, \"output\": \"out\"}\n\
         signal {\"signal\": \"KILL\", \"output\": \"out\"}\n\
         late\nfirst\n300000\n\
         not_text {\"exit_status\": 0}\n\
         not_text\n\
         a\u{fffd}b\n";
    assert_eq!(ended, told(0, lines, ""));
    // For a program of which the run takes nothing there is nothing to give.
    for (start, step, says) in [
        (
            "",
            "proc.wait p output=\"keep\"",
            "`output=\"keep\"` gives what no `for` took of the output, and that of true is not read: proc.start takes `output=\"read\"` for that",
        ),
        (
            "",
            "proc.stop p output=\"keep\" raw=true",
            "`output=\"keep\"` gives what no `for` took of the output, and that of true is not read: proc.start takes `output=\"read\"` for that",
        ),
        (
            " output=\"read\"",
            "proc.wait p raw=true",
            "`raw` is of the text that the step gives, and this one keeps none: `output=\"keep\"` keeps it",
        ),
        (
            " output=\"read\"",
            "proc.stop p raw=true",
            "`raw` is of the text that the step gives, and this one keeps none: `output=\"keep\"` keeps it",
        ),
    ] {
        let ended = scratch.run(&format!("proc.start [\"true\"]{start} as p\n{step}"));
        assert_eq!(
            ended,
            told(1, "", &format!("s.cotl:3: bad_arguments: {says}\n"))
        );
    }
}

#[test]
fn a_rest_over_the_limit_fails_and_the_program_is_ended() {
    let scratch = Scratch::new("rest-limit");
    scratch.write(
        "place.json",
        r#"{"place": "run", "level": 3, "packs": ["env", "file", "files", "proc", "out", "script"], "limits": {"text": 1000}}"#,
    );
    let of = |steps: &str| {
        scratch.write("s.cotl", &format!("action main() {{\n{steps}\n}}\n"));
        scratch.told(&["run", "--place", "place.json", "s.cotl"])
    };
    let ended = of(
        r#"proc.start ["sh", "-c", "head -c 1000 /dev/zero | tr '\\0' e"] output="read" as p
proc.wait p output="keep" as ended
out.print len(ended.output)"#,
    );
    assert_eq!(ended, told(0, "1000\n", ""));
    // Many lines of which each is short, and one long one; at a wait and at a stop.
    let long = own_time(33);
    for writes in ["yes | head -n 501", "head -c 1001 /dev/zero | tr '\\\\0' e"] {
        for step in ["proc.wait p", "proc.stop p"] {
            let ended = of(&format!(
                r#"defer {{ out.print "deferred" }}
proc.start ["sh", "-c", "{writes}; echo done >&2; test $1 = wait || exec sleep {long}", "sh", "{which}"] output="read" errors="drop" as p
wait 300ms
{step} output="keep" else pass"#,
                which = if step == "proc.wait p" {
                    "wait"
                } else {
                    "stop"
                },
            ));
            let line = "s.cotl:5: limit: what sh wrote while no `for` took its lines is more than a text may hold here, 1000 bytes, and the lines after those were let go\n";
            assert_eq!(ended, told(1, "deferred\n", line), "{writes} {step}");
            assert_eq!(running(&format!("sleep {long}")), "");
        }
    }
}

/// In a `defer` there is no `for` over a stream: this is how a script that is interrupted
/// has what its program writes then.
#[test]
fn a_script_that_is_interrupted_has_what_its_program_writes_then() {
    let scratch = Scratch::new("rest-int");
    scratch.write(
        "s.cotl",
        r#"action main() {
  let log = "log"
  file.write log text=""
  proc.start ["sh", "-c", "trap 'printf \"stopped\\r\\nsum 3\"; exit 0' INT; printf 'one\\r\\n'; while :; do sleep 0.05; done"] output="read" as p
  defer {
    proc.stop p signal="INT" within=20s output="keep" raw=true as ended
    file.write log text=ended.output append=true
    out.print ended.exit_status
  }
  for line in proc.lines(p, raw=true) {
    file.write log text=line append=true
    out.print "taken"
  }
}
"#,
    );
    let mut tool = common::command(env!("CARGO_BIN_EXE_cotl"));
    let mut tool = tool
        .current_dir(&scratch.0)
        .args(["run", "s.cotl"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .started();
    let mut first = [0; 6];
    let output = tool.stdout.as_mut().expect("the output is a pipe");
    std::io::Read::read_exact(output, &mut first).expect("the first line was taken");
    let pid = tool.id().to_string();
    let sent = Command::new("kill").args(["-INT", &pid]).status();
    assert!(sent.expect("kill starts").success());
    let ended = tool.ended_within(Duration::from_secs(20));
    assert_eq!(
        (ended.status.code(), &*ended.stdout),
        (Some(130), &b"0\n"[..]),
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
    assert_eq!(scratch.read("log"), "one\r\nstopped\r\nsum 3");
}

/// The list of effects names a stream as it did, where nothing is given to it.
#[test]
fn a_stream_that_is_given_nothing_is_listed_by_its_name() {
    let scratch = Scratch::new("listed-bare");
    let of = |stream: &str| {
        scratch.write(
            "s.cotl",
            &format!("action main() {{\n  for line in {stream} {{ }}\n}}\n"),
        );
        scratch.told(&["effects", "s.cotl"])
    };
    let bare = of("script.lines");
    assert_eq!(bare.0, 0);
    assert!(
        bare.1.contains("script.lines") && !bare.1.contains("script.lines("),
        "{bare:?}"
    );
    assert_eq!(of("script.lines()"), bare);
    assert!(of("script.lines(idle=1s)").1.contains("script.lines(1s)"));
    assert!(
        of("script.lines(raw=true)")
            .1
            .contains("script.lines(raw=true)")
    );
}

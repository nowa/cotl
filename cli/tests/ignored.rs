//! A signal that ends a run and that the tool is started with as ignored stays
//! ignored: the tool does not end at it, and neither does a program that it starts.
//! Whoever starts the tool so says that it is to go on, as `nohup` does, and a shell
//! for what it starts behind `&`.
//!
//! No test here sends a signal: the program of the script does, to the tool that
//! started it and to itself.

use std::fs::File;
use std::path::PathBuf;
use std::process::Stdio;

mod common;

use common::{Starts, WITHIN};

/// The signals that end a run.
const ENDS: [&str; 3] = ["HUP", "INT", "TERM"];

/// A script whose program sends a signal to the tool, then to itself, and says
/// that it went on.
fn script(signal: &str) -> String {
    let sends = format!("kill -{signal} $PPID; kill -{signal} $$; echo both went on");
    format!("action main() {{\n  proc.run [\"/bin/sh\", \"-c\", \"{sends}\"]\n}}\n")
}

/// A folder of one test, made anew and removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cotl-ignored-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).expect("the folder is made, and was not there");
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        std::fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    /// The tool for a script, started by a shell that does `before` first: what it
    /// wrote, and its status. Nothing of the environment of the one who runs the
    /// tests reaches it, and of the signals that end a run it has ignored what
    /// `before` says, and no other. What it writes goes to files, so that a tool
    /// which does not end is one that the test can wait for and end.
    fn cotl(&self, before: &str, file: &str) -> (String, String, Option<i32>) {
        let (out, err) = (self.path("out"), self.path("err"));
        let made = |path: &PathBuf| File::create(path).expect("the file is made");
        let ended = common::command("/bin/sh")
            .env_clear()
            .args(["-c", &format!("{before}exec \"$0\" \"$@\"")])
            .args([env!("CARGO_BIN_EXE_cotl"), "run", file])
            .stdin(Stdio::null())
            .stdout(made(&out))
            .stderr(made(&err))
            .started()
            .ended_within_or(WITHIN, || format!("; it was started as {before}{file}"));
        let said = |path: &PathBuf| std::fs::read_to_string(path).expect("what the tool wrote");
        (said(&out), said(&err), ended.status.code())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_signal_that_the_tool_was_started_with_as_ignored_stays_ignored() {
    let scratch = Scratch::new("stays");
    for signal in ENDS {
        let file = scratch.file(&format!("{signal}.cotl"), &script(signal));
        let done = scratch.cotl(&format!("trap '' {signal}; "), &file);
        let went_on = ("both went on\n".to_owned(), String::new(), Some(0));
        assert_eq!(done, went_on, "{signal}");
    }
}

#[test]
fn a_signal_that_is_ignored_leaves_another_to_end_the_run() {
    let scratch = Scratch::new("another");
    // HUP is ignored, and the tool ends at TERM as ever: at its own signal, or
    // with the program that the signal ended, whichever it finds first. The
    // status is the same, and the program said nothing in either case.
    let file = scratch.file("TERM.cotl", &script("TERM"));
    let (out, _, ended) = scratch.cotl("trap '' HUP; ", &file);
    assert_eq!((out.as_str(), ended), ("", Some(143)));
}

#[test]
fn the_end_of_a_program_is_taken_where_the_tool_was_started_with_it_ignored() {
    let scratch = Scratch::new("ends");
    // With CHLD ignored the system keeps nothing of a program that has ended, and
    // tells nobody: the tool takes the signal in any case, and knows how its
    // program ended.
    let text = "action main() {\n  proc.run [\"/bin/sh\", \"-c\", \"echo went; exit 3\"]\n}\n";
    let file = scratch.file("ends.cotl", text);
    let (out, _, ended) = scratch.cotl("trap '' CHLD; ", &file);
    assert_eq!((out.as_str(), ended), ("went\n", Some(3)));
}

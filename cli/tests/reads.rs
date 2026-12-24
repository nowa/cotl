//! What the tool reads whole, a file of cotl, a place, a pack and its standard
//! input, it reads up to a bound: a device that has no end, and a file that is
//! longer than the bound, end the command with a sentence.
//!
//! The tool is started with a limit on its memory, so that one which read on
//! without an end would fail here, and would not take the memory of the machine.

use std::fs::File;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

mod common;

use common::Starts;

/// The most bytes that the tool reads of one file.
const READ: u64 = 64 << 20;

/// A device that gives bytes without an end.
const ENDLESS: &str = "/dev/zero";

/// A file that the reader takes.
const SCRIPT: &str = "action main() {\n  out.print \"hi\"\n}\n";

/// The tool, with at most 1 GiB of memory where the system holds a program to
/// that, and with what it is given as its standard input. Nothing of the
/// environment of the one who runs the tests reaches it.
fn cotl(arguments: &[&str], input: Stdio) -> (String, String, Option<i32>) {
    let limited = "ulimit -v 1048576 2>/dev/null; exec \"$0\" \"$@\"";
    let done: Output = Command::new("/bin/sh")
        .env_clear()
        .args(["-c", limited, env!("CARGO_BIN_EXE_cotl")])
        .args(arguments)
        .ended_reading(input);
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (text(&done.stdout), text(&done.stderr), done.status.code())
}

/// What the tool says of a file that is longer than it reads.
fn over(what: &str) -> String {
    format!("{what}: the file is over {READ} bytes, the most that is read of one\n")
}

/// The command lines that read `file` whole, as a file of cotl, as the file of a
/// place and as the file of a pack, each with the words that begin what the tool
/// says of it. `script` is a file that the reader takes.
fn reads<'a>(file: &'a str, script: &'a str) -> [(Vec<&'a str>, &'static str); 8] {
    [
        (vec!["check", file], "cotl"),
        (vec!["run", file], "cotl run"),
        (vec!["serve", file], "cotl serve"),
        (vec!["check", "--place", file, script], "cotl"),
        (vec!["check", "--pack", file, script], "cotl"),
        (vec!["run", "--place", file, script], "cotl run"),
        (vec!["serve", script, "--place", file], "cotl serve"),
        (
            vec!["serve", script, "--pack", file, "--", "true"],
            "cotl serve",
        ),
    ]
}

/// A folder of one test, made anew and removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cotl-reads-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).expect("the folder is made, and was not there");
        Self(path)
    }

    fn path(&self, name: &str) -> String {
        let path = self.0.join(name);
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        std::fs::write(&path, text).expect("the file is written");
        path
    }

    /// A file of so many bytes, all of them zero, which takes no room on the disk
    /// where the system writes no block that was never written.
    fn long(&self, name: &str, bytes: u64) -> String {
        let path = self.path(name);
        let file = File::create(&path).expect("the file is made");
        file.set_len(bytes).expect("the file has its length");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_device_without_an_end_ends_each_command_with_a_sentence() {
    let scratch = Scratch::new("endless");
    let script = scratch.file("ok.cotl", SCRIPT);
    for (words, by) in reads(ENDLESS, &script) {
        let done = cotl(&words, Stdio::null());
        let said = over(&format!("{by}: {ENDLESS}"));
        assert_eq!(done, (String::new(), said, Some(2)), "{words:?}");
    }
    // The layout counts the file among those that it could not do.
    let done = cotl(&["fmt", ENDLESS], Stdio::null());
    let said = over(&format!("cotl: {ENDLESS}"));
    assert_eq!(done, ("1 file: 1 failed\n".to_owned(), said, Some(2)));
    // The standard input is read to the same bound.
    let input = File::open(ENDLESS).expect("the device is there");
    let done = cotl(&["fmt", "-"], Stdio::from(input));
    let said =
        format!("cotl fmt: the standard input is over {READ} bytes, the most that is read\n");
    assert_eq!(done, (String::new(), said, Some(2)));
}

#[test]
fn a_file_that_a_file_uses_is_read_to_the_bound() {
    let scratch = Scratch::new("used");
    std::os::unix::fs::symlink(ENDLESS, scratch.path("endless.cotl")).expect("the link is made");
    let text = format!("use \"endless.cotl\" as other\n{SCRIPT}");
    let file = scratch.file("uses.cotl", &text);
    let finding = format!(
        "{file}:1:5: error syntax: the file `endless.cotl` cannot be used: \
         the file is over {READ} bytes, the most that is read of one\n"
    );
    let (out, err, status) = cotl(&["check", &file], Stdio::null());
    assert_eq!(out, format!("{finding}1 file: 1 error, 0 warnings\n"));
    assert_eq!((err.as_str(), status), ("", Some(1)));
    let done = cotl(&["run", &file], Stdio::null());
    assert_eq!(done, (String::new(), finding, Some(2)));
}

#[test]
fn what_is_no_utf_8_is_said_in_the_same_words_of_each_file() {
    let scratch = Scratch::new("bytes");
    let script = scratch.file("ok.cotl", SCRIPT);
    let bytes = scratch.path("bytes.cotl");
    std::fs::write(&bytes, [b'a', 0xff, b'\n']).expect("the file is written");
    for (words, by) in reads(&bytes, &script) {
        let done = cotl(&words, Stdio::null());
        let said = format!("{by}: {bytes}: the file is not UTF-8\n");
        assert_eq!(done, (String::new(), said, Some(2)), "{words:?}");
    }
    // A file that a file uses.
    let text = format!("use \"bytes.cotl\" as other\n{SCRIPT}");
    let file = scratch.file("uses.cotl", &text);
    let finding = format!(
        "{file}:1:5: error syntax: the file `bytes.cotl` cannot be used: the file is not UTF-8\n"
    );
    let done = cotl(&["run", &file], Stdio::null());
    assert_eq!(done, (String::new(), finding, Some(2)));
    // The standard input.
    let input = File::open(&bytes).expect("the file is there");
    let done = cotl(&["fmt", "-"], Stdio::from(input));
    let said = "cotl fmt: the standard input is not UTF-8\n".to_owned();
    assert_eq!(done, (String::new(), said, Some(2)));
}

#[test]
fn a_file_of_the_most_bytes_goes_to_the_reader_and_a_byte_more_does_not() {
    let scratch = Scratch::new("long");
    // The bound is of what is read, and the limit of a file is the reader's: a
    // file of the most bytes is read, and the reader says that it is over the
    // limit of its place.
    let most = scratch.long("most.cotl", READ);
    let (out, err, status) = cotl(&["check", &most], Stdio::null());
    let finding =
        format!("{most}:1:1: error syntax: the file is over the limit of 1048576 bytes\n");
    assert_eq!(out, format!("{finding}1 file: 1 error, 0 warnings\n"));
    assert_eq!((err.as_str(), status), ("", Some(1)));
    // One byte more is not read to its end.
    let more = scratch.long("more.cotl", READ + 1);
    let done = cotl(&["check", &more], Stdio::null());
    assert_eq!(
        done,
        (String::new(), over(&format!("cotl: {more}")), Some(2))
    );
    // A file that the reader takes is read as it was.
    let script = scratch.file("ok.cotl", SCRIPT);
    let done = cotl(&["run", &script], Stdio::null());
    assert_eq!(done, ("hi\n".to_owned(), String::new(), Some(0)));
}

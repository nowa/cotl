//! `cotl fmt` as a person starts it (RFC 0021): which files it writes, what it prints,
//! and how it ends.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// The tool with what stands on its standard input. Nothing of the environment of the
/// one who runs the tests reaches it.
fn cotl(arguments: &[&str], input: &str) -> Output {
    let mut tool = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the tool starts");
    let mut stdin = tool.stdin.take().expect("a pipe");
    stdin
        .write_all(input.as_bytes())
        .expect("the input is written");
    drop(stdin);
    tool.wait_with_output().expect("the tool ends")
}

/// What the tool printed, what it said, and its status.
fn said(output: &Output) -> (String, String, Option<i32>) {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).expect("UTF-8");
    (
        text(&output.stdout),
        text(&output.stderr),
        output.status.code(),
    )
}

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("cotl-fmt-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).expect("the folder is made");
        Self(path)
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

const CARELESS: &str =
    "#!/usr/bin/env -S cotl run\naction main( n:int=1 ) {\n      out.print n+1   # one more\n}\n";
const LAID_OUT: &str =
    "#!/usr/bin/env -S cotl run\naction main(n: int = 1) {\n  out.print n + 1 # one more\n}\n";

#[test]
fn a_file_is_written_anew_once_and_keeps_what_it_may() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("anew");
    let file = scratch.file("a.cotl", CARELESS);
    let mode = std::fs::Permissions::from_mode(0o750);
    std::fs::set_permissions(&file, mode).expect("the mode is set");
    let done = cotl(&["fmt", &file], "");
    assert_eq!(
        said(&done),
        (
            format!("{file}: laid out\n1 file: 1 laid out\n"),
            String::new(),
            Some(0)
        )
    );
    assert_eq!(std::fs::read_to_string(&file).expect("read"), LAID_OUT);
    let mode = std::fs::metadata(&file)
        .expect("there")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o750);
    // A file that is in the layout is not written: it is the file that it was.
    let before = std::fs::metadata(&file)
        .expect("there")
        .modified()
        .expect("a time");
    let again = cotl(&["fmt", &file], "");
    assert_eq!(
        said(&again),
        ("ok: 1 file\n".to_owned(), String::new(), Some(0))
    );
    let after = std::fs::metadata(&file)
        .expect("there")
        .modified()
        .expect("a time");
    assert_eq!(before, after);
    // Nothing is left beside it.
    let held: Vec<_> = std::fs::read_dir(&scratch.0).expect("a folder").collect();
    assert_eq!(held.len(), 1);
}

#[test]
fn a_link_is_followed_and_stays_a_link() {
    let scratch = Scratch::new("link");
    let file = scratch.file("a.cotl", CARELESS);
    let link = scratch.0.join("b.cotl");
    std::os::unix::fs::symlink("a.cotl", &link).expect("a link");
    let link = link.to_str().expect("UTF-8").to_owned();
    assert_eq!(cotl(&["fmt", &link], "").status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&file).expect("read"), LAID_OUT);
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("there")
            .is_symlink()
    );
}

#[test]
fn with_check_no_file_is_written_and_each_that_would_be_is_named() {
    let scratch = Scratch::new("check");
    let careless = scratch.file("a.cotl", CARELESS);
    let laid_out = scratch.file("b.cotl", LAID_OUT);
    let done = cotl(&["fmt", "--check", &careless, &laid_out], "");
    assert_eq!(
        said(&done),
        (
            format!("{careless}: not in the layout\n2 files: 1 not in the layout\n"),
            String::new(),
            Some(1)
        )
    );
    assert_eq!(std::fs::read_to_string(&careless).expect("read"), CARELESS);
    let done = cotl(&["fmt", &laid_out, "--check"], "");
    assert_eq!(
        said(&done),
        ("ok: 1 file\n".to_owned(), String::new(), Some(0))
    );
}

#[test]
fn a_file_that_the_grammar_refuses_is_left_and_the_others_are_laid_out() {
    let scratch = Scratch::new("refused");
    let wrong = scratch.file("a.cotl", "let a   = true && false\nlet b =\n");
    let careless = scratch.file("b.cotl", CARELESS);
    let done = cotl(&["fmt", &wrong, &careless], "");
    let (out, err, status) = said(&done);
    assert_eq!(
        out,
        format!(
            "{wrong}:1:16: error syntax: `&&` is `and`\n    fix: and\n\
             {wrong}:3:1: error syntax: the end of the file where a value was expected\n\
             {careless}: laid out\n2 files: 1 laid out, 1 with errors\n"
        )
    );
    // A file that is left for its errors was not laid out: 2, as for a file that
    // cannot be read, and 1 is what `--check` answers alone.
    assert_eq!((err.as_str(), status), ("", Some(2)));
    assert_eq!(
        std::fs::read_to_string(&wrong).expect("read"),
        "let a   = true && false\nlet b =\n"
    );
    assert_eq!(std::fs::read_to_string(&careless).expect("read"), LAID_OUT);
    // A name that nothing gives is no matter of the layout: no place is read for it.
    let unknown = scratch.file("c.cotl", "place \"nowhere.json\"\nlet a   = no.such(1)\n");
    assert_eq!(cotl(&["fmt", &unknown], "").status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&unknown).expect("read"),
        "place \"nowhere.json\"\nlet a = no.such(1)\n"
    );
}

#[test]
fn the_standard_input_is_written_anew_on_the_standard_output() {
    assert_eq!(
        said(&cotl(&["fmt", "-"], CARELESS)),
        (LAID_OUT.to_owned(), String::new(), Some(0))
    );
    // What is said goes to the standard error: the output is the text, or nothing.
    assert_eq!(
        said(&cotl(&["fmt", "-"], "let a =\n")),
        (
            String::new(),
            "-:2:1: error syntax: the end of the file where a value was expected\n".to_owned(),
            Some(2)
        )
    );
    assert_eq!(
        said(&cotl(&["fmt", "--check", "-"], CARELESS)),
        (String::new(), "-: not in the layout\n".to_owned(), Some(1))
    );
    assert_eq!(
        said(&cotl(&["fmt", "--check", "-"], LAID_OUT)),
        (String::new(), String::new(), Some(0))
    );
}

#[test]
fn a_wrong_use_says_how_the_command_is_used() {
    for arguments in [
        &["fmt"][..],
        &["fmt", "--json", "a.cotl"],
        &["fmt", "-", "a.cotl"],
        &["fmt", "--check=yes", "a.cotl"],
        &["fmt", "-c", "a.cotl"],
    ] {
        let (out, err, status) = said(&cotl(arguments, ""));
        assert_eq!((out.as_str(), status), ("", Some(2)), "{arguments:?}");
        assert!(
            err.contains("usage: cotl fmt [--check] FILE … | -\n"),
            "{arguments:?}: {err}"
        );
        // The lines of this command alone follow, and where the rest is said.
        assert!(!err.contains("cotl check"), "{arguments:?}: {err}");
        assert!(
            err.ends_with("`cotl help fmt` says what the command does.\n"),
            "{arguments:?}: {err}"
        );
    }
    let first = |arguments: &[&str]| {
        let err = said(&cotl(arguments, "")).1;
        err.lines().next().unwrap_or_default().to_owned()
    };
    assert_eq!(first(&["fmt"]), "cotl fmt: no file is named");
    assert_eq!(
        first(&["fmt", "--json", "a.cotl"]),
        "cotl fmt: no option is named --json"
    );
    assert_eq!(
        first(&["fmt", "--check=yes", "a.cotl"]),
        "cotl fmt: --check takes no value"
    );
    assert_eq!(
        first(&["fmt", "-c", "a.cotl"]),
        "cotl fmt: no option is named -c: a file of that name is written ./-c"
    );
    // A file that is not there, and one that is no text.
    let scratch = Scratch::new("use");
    let missing = scratch.0.join("none.cotl");
    let (out, err, status) = said(&cotl(&["fmt", missing.to_str().expect("UTF-8")], ""));
    assert_eq!((out.as_str(), status), ("1 file: 1 failed\n", Some(2)));
    assert!(err.starts_with("cotl: "), "{err}");
    let bytes = scratch.0.join("bytes.cotl");
    std::fs::write(&bytes, [0xff, 0xfe]).expect("written");
    let (_, err, status) = said(&cotl(&["fmt", bytes.to_str().expect("UTF-8")], ""));
    assert_eq!(status, Some(2));
    assert!(err.ends_with("the file is not UTF-8\n"), "{err}");
}

/// More warnings than a reading keeps, each of the tokens.
fn warned() -> String {
    format!("let w = [{}]\n", vec![r"'\n'"; 150].join(", "))
}

#[test]
fn an_error_behind_the_warnings_of_a_file_refuses_it() {
    let scratch = Scratch::new("masked");
    // The reader leaves `min` out of its tokens: laid out, the file would lose it.
    let text = format!("{}action main() {{\n  wait   10min\n}}\n", warned());
    let wrong = scratch.file("a.cotl", &text);
    let (out, err, status) = said(&cotl(&["fmt", &wrong], ""));
    assert!(
        out.starts_with(&format!(
            "{wrong}:3:12: error syntax: `min` directly after a number"
        )),
        "{out}"
    );
    assert!(out.ends_with("1 file: 1 with errors\n"), "{out}");
    assert_eq!((err.as_str(), status), ("", Some(2)));
    assert_eq!(std::fs::read_to_string(&wrong).expect("read"), text);
    // The warnings alone refuse nothing.
    let fine = scratch.file("b.cotl", &format!("{}let   a = 1\n", warned()));
    assert_eq!(cotl(&["fmt", &fine], "").status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&fine).expect("read"),
        format!("{}let a = 1\n", warned())
    );
}

#[test]
fn a_file_that_fails_is_said_and_the_others_are_laid_out() {
    let scratch = Scratch::new("failed");
    let first = scratch.file("a.cotl", CARELESS);
    let missing = scratch.0.join("none.cotl");
    let missing = missing.to_str().expect("UTF-8");
    let bytes = scratch.0.join("bytes.cotl");
    std::fs::write(&bytes, [0xff, 0xfe]).expect("written");
    let bytes = bytes.to_str().expect("UTF-8");
    let last = scratch.file("z.cotl", CARELESS);
    let (out, err, status) = said(&cotl(&["fmt", &first, missing, bytes, &last], ""));
    assert_eq!(
        out,
        format!("{first}: laid out\n{last}: laid out\n4 files: 2 laid out, 2 failed\n")
    );
    let said_of: Vec<&str> = err.lines().collect();
    assert_eq!(said_of.len(), 2, "{err}");
    assert!(
        said_of[0].starts_with(&format!("cotl: {missing}: ")),
        "{err}"
    );
    assert_eq!(said_of[1], format!("cotl: {bytes}: the file is not UTF-8"));
    assert_eq!(status, Some(2));
    assert_eq!(std::fs::read_to_string(&first).expect("read"), LAID_OUT);
    assert_eq!(std::fs::read_to_string(&last).expect("read"), LAID_OUT);
}

/// A word that the command does not take ends it before a file is read or written:
/// an option that was written with one dash is no file, and the files that stand
/// beside it stay as they are.
#[test]
fn a_word_that_is_no_option_leaves_every_file_as_it_is() {
    let scratch = Scratch::new("no-option");
    let careless = scratch.file("a.cotl", CARELESS);
    for arguments in [
        &["fmt", "-c", careless.as_str()][..],
        &["fmt", careless.as_str(), "-check"],
        &["fmt", careless.as_str(), "--chek"],
        &["fmt", careless.as_str(), "--check=1"],
    ] {
        let (out, err, status) = said(&cotl(arguments, ""));
        assert_eq!((out.as_str(), status), ("", Some(2)), "{arguments:?}");
        assert!(err.starts_with("cotl fmt: "), "{arguments:?}: {err}");
        assert_eq!(
            std::fs::read_to_string(&careless).expect("read"),
            CARELESS,
            "{arguments:?}"
        );
    }
    // After `--` every word is a file, whatever it begins with; so is `./-c`.
    scratch.file("-c", CARELESS);
    scratch.file("--check", CARELESS);
    let within = |arguments: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .current_dir(&scratch.0)
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .expect("the tool runs");
        said(&done)
    };
    assert_eq!(
        within(&["fmt", "--check", "--", "-c", "--check"]),
        (
            "-c: not in the layout\n--check: not in the layout\n2 files: 2 not in the layout\n"
                .to_owned(),
            String::new(),
            Some(1)
        )
    );
    assert_eq!(
        within(&["fmt", "./-c"]),
        (
            "./-c: laid out\n1 file: 1 laid out\n".to_owned(),
            String::new(),
            Some(0)
        )
    );
    let read = |name: &str| std::fs::read_to_string(scratch.0.join(name)).expect("read");
    assert_eq!(read("-c"), LAID_OUT);
    assert_eq!(read("--check"), CARELESS);
    // The usage, on the standard output and with 0.
    for arguments in [&["fmt", "--help"][..], &["fmt", "-h"], &["help", "fmt"]] {
        let (out, err, status) = said(&cotl(arguments, ""));
        assert_eq!((err.as_str(), status), ("", Some(0)), "{arguments:?}");
        assert!(
            out.starts_with("usage: cotl fmt [--check] FILE … | -\n\nfmt writes each file anew"),
            "{arguments:?}: {out}"
        );
    }
}

#[test]
fn a_layout_over_the_limit_of_a_file_is_an_error_of_the_file() {
    let scratch = Scratch::new("long");
    let mut text = String::from("let a = ");
    text.push_str(&"[\n".repeat(60));
    text.push_str(&"1,\n".repeat(9_000));
    text.push_str("1\n");
    text.push_str(&"]\n".repeat(60));
    let deep = scratch.file("deep.cotl", &text);
    let careless = scratch.file("b.cotl", CARELESS);
    let (out, err, status) = said(&cotl(&["fmt", &deep, &careless], ""));
    assert_eq!(
        out,
        format!(
            "{deep}: error: the layout of the file is over the limit of 1048576 bytes: \
             its lines stand many levels in\n\
             {careless}: laid out\n2 files: 1 laid out, 1 with errors\n"
        )
    );
    assert_eq!((err.as_str(), status), ("", Some(2)));
    assert_eq!(std::fs::read_to_string(&deep).expect("read"), text);
    // The standard input: the same line, where what is said of it goes.
    let (out, err, status) = said(&cotl(&["fmt", "-"], &text));
    assert_eq!((out.as_str(), status), ("", Some(2)));
    assert!(
        err.starts_with("-: error: the layout of the file is over the limit"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn the_files_are_laid_out_where_nobody_reads_what_is_printed() {
    let scratch = Scratch::new("unread");
    let files: Vec<String> = (0..40)
        .map(|at| scratch.file(&format!("{at}.cotl"), CARELESS))
        .collect();
    let laid_out = |files: &[String]| {
        let all = files.iter();
        all.filter(|file| std::fs::read_to_string(file).expect("read") == LAID_OUT)
            .count()
    };
    let tool = |out: Stdio, files: &[String]| {
        Command::new(env!("CARGO_BIN_EXE_cotl"))
            .env_clear()
            .arg("fmt")
            .args(files)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::piped())
            .spawn()
            .expect("the tool starts")
    };
    // An output that takes nothing: the files are written, and the failure is said.
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("the device is there");
    let done = tool(full.into(), &files[..20]);
    let done = done.wait_with_output().expect("the tool ends");
    assert_eq!(laid_out(&files[..20]), 20);
    assert_eq!(done.status.code(), Some(2));
    let said_of = String::from_utf8(done.stderr).expect("UTF-8");
    assert!(
        said_of.starts_with("cotl fmt: the standard output: "),
        "{said_of}"
    );
    assert_eq!(said_of.lines().count(), 1, "{said_of}");
    // A reader that goes away: nothing is said, and the files are written all the same.
    let mut done = tool(Stdio::piped(), &files[20..]);
    drop(done.stdout.take());
    let done = done.wait_with_output().expect("the tool ends");
    assert_eq!(laid_out(&files[20..]), 20);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(String::from_utf8(done.stderr).expect("UTF-8"), "");
}

#[cfg(unix)]
#[test]
fn what_is_no_plain_file_is_not_written_and_a_long_name_is() {
    use std::os::unix::ffi::OsStrExt;

    let scratch = Scratch::new("kinds");
    // A pipe with a name: it is read as a file is, and nothing takes its name.
    let pipe = scratch.0.join("pipe.cotl");
    let made = Command::new("mkfifo").arg(&pipe).status().expect("mkfifo");
    assert!(made.success());
    let writer = {
        let pipe = pipe.clone();
        std::thread::spawn(move || std::fs::write(pipe, CARELESS).expect("the pipe is written"))
    };
    let named = pipe.to_str().expect("UTF-8");
    let (out, err, status) = said(&cotl(&["fmt", named], ""));
    writer.join().expect("the writer ends");
    assert_eq!((out.as_str(), status), ("1 file: 1 failed\n", Some(2)));
    assert_eq!(
        err,
        format!("cotl: {named}: it is no plain file, and is not written\n")
    );
    let kind = std::fs::symlink_metadata(&pipe).expect("the pipe is there");
    assert!(!kind.file_type().is_file());
    // A name as long as a name may be: the file beside it has a shorter one.
    let long = scratch.file(&format!("{}.cotl", "a".repeat(250)), CARELESS);
    let (out, err, status) = said(&cotl(&["fmt", &long], ""));
    assert_eq!((err.as_str(), status), ("", Some(0)), "{out}");
    assert_eq!(std::fs::read_to_string(&long).expect("read"), LAID_OUT);
    let left: Vec<_> = std::fs::read_dir(&scratch.0)
        .expect("read")
        .flatten()
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    // An argument that is no UTF-8 names no file.
    let done = Command::new(env!("CARGO_BIN_EXE_cotl"))
        .env_clear()
        .arg("fmt")
        .arg(std::ffi::OsStr::from_bytes(b"\xff.cotl"))
        .output()
        .expect("the tool starts");
    assert_eq!(done.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&done.stderr),
        "cotl: an argument is not UTF-8\n"
    );
}

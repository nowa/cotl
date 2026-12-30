//! Questions of a script to the person at its terminal (RFC 0018, "The pack ask"). Each test
//! is the person: it opens a terminal, starts the script in it, reads what stands there and
//! types.

mod common;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use common::{Running, Starts};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let at = common::temp_dir().join(format!("cotl-asks-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir(&at).expect("a folder of its own");
        Self(at)
    }

    fn steps(&self, name: &str, steps: &str) {
        let text = format!("action main() {{\n{steps}\n}}\n");
        fs::write(self.0.join(name), text).expect("a file");
    }

    /// The tool, in a session of its own. It has no terminal so, wherever the tests run.
    fn cotl(&self, words: &[&str]) -> Command {
        let mut cotl = common::command(env!("CARGO_BIN_EXE_cotl"));
        cotl.args(words)
            .current_dir(&self.0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: `setsid` may be called between the fork and the start of the program.
        unsafe {
            cotl.pre_exec(|| match libc::setsid() {
                -1 => Err(std::io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        cotl
    }

    /// Runs it to its end where there is no terminal: its status, and what it wrote.
    fn alone(&self, words: &[&str]) -> (Option<i32>, String, String) {
        let ended = self.cotl(words).ended();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (
            ended.status.code(),
            text(&ended.stdout),
            text(&ended.stderr),
        )
    }

    /// Starts it in a terminal of its own.
    fn at_a_terminal(&self, words: &[&str], set: impl FnOnce(&mut Command, &OwnedFd)) -> Person {
        let (mut person, mut program) = (-1, -1);
        // SAFETY: `openpty` writes two numbers, and takes no name, no form and no size here.
        let made = unsafe {
            libc::openpty(
                &raw mut person,
                &raw mut program,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(made, 0, "{}", std::io::Error::last_os_error());
        // No program of another test holds this terminal open, and no read of the person waits.
        // SAFETY: `fcntl` takes a number that is open, and two others.
        let done = unsafe {
            [
                libc::fcntl(person, libc::F_SETFD, libc::FD_CLOEXEC),
                libc::fcntl(program, libc::F_SETFD, libc::FD_CLOEXEC),
                libc::fcntl(person, libc::F_SETFL, libc::O_RDWR | libc::O_NONBLOCK),
            ]
        };
        assert_eq!(done, [0; 3], "{}", std::io::Error::last_os_error());
        // SAFETY: the system has just opened both, and nothing else has their numbers.
        let (side, terminal) =
            unsafe { (File::from_raw_fd(person), OwnedFd::from_raw_fd(program)) };
        let mut cotl = self.cotl(words);
        set(&mut cotl, &terminal);
        let number = terminal.as_raw_fd();
        // SAFETY: `ioctl` may be called there as well, and the file is open in the parent.
        unsafe {
            cotl.pre_exec(move || match libc::ioctl(number, libc::TIOCSCTTY as _, 0) {
                -1 => Err(std::io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        Person {
            side,
            _terminal: terminal,
            seen: String::new(),
            run: Some(cotl.started()),
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The person at the terminal of a script.
struct Person {
    side: File,
    /// Open for as long as the person sits there: a terminal that nothing has open is gone.
    _terminal: OwnedFd,
    /// All that the terminal has shown.
    seen: String,
    run: Option<Running>,
}

impl Person {
    /// Reads until the terminal ends with this text, and then types.
    fn types(&mut self, behind: &str, text: &str) {
        self.sees(behind);
        self.side.write_all(text.as_bytes()).expect("it is typed");
    }

    /// Reads until the terminal ends with this text, for as long as the script runs.
    fn sees(&mut self, last: &str) {
        let began = std::time::Instant::now();
        while !self.seen.ends_with(last) {
            assert!(
                began.elapsed() < common::WITHIN,
                "{last:?}: {:?}",
                self.seen
            );
            if !self.looks(100) && self.has_ended() {
                let ended = self.ended();
                panic!("{last:?}: {:?}, and then {ended:?}", self.seen);
            }
        }
    }

    /// Reads what the terminal shows, where it shows more within so many milliseconds. A
    /// terminal whose script has ended is taken back on macOS: it can be read then, and gives
    /// nothing.
    fn looks(&mut self, millis: i32) -> bool {
        let mut file = libc::pollfd {
            fd: self.side.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `poll` has one entry, whose file is open.
        if unsafe { libc::poll(&raw mut file, 1, millis) } < 1 {
            return false;
        }
        let mut room = [0; 1024];
        let read = self.side.read(&mut room).unwrap_or(0);
        self.seen.push_str(&String::from_utf8_lossy(&room[..read]));
        read > 0
    }

    fn has_ended(&mut self) -> bool {
        let run = self.run.as_mut().expect("it runs");
        run.try_wait().expect("it is waited for").is_some()
    }

    /// The status of the script and what it wrote, once it has ended. The person looks on
    /// until then: on macOS a program does not end before its terminal has shown everything.
    fn ended(&mut self) -> (Option<i32>, String, String) {
        let began = std::time::Instant::now();
        while !self.has_ended() {
            assert!(began.elapsed() < common::WITHIN, "{:?}", self.seen);
            self.looks(10);
        }
        while self.looks(0) {}
        let ended = self.run.take().expect("it runs").ended();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (
            ended.status.code(),
            text(&ended.stdout),
            text(&ended.stderr),
        )
    }
}

#[test]
fn a_script_asks_at_the_terminal_whatever_its_input_and_output_are() {
    let folder = Folder::new("pipes");
    fs::write(folder.0.join("input"), "one\ntwo\n").expect("a file");
    folder.steps(
        "a.cotl",
        r#"  for line in script.lines {
    ask.confirm f"Take {line}?" else { out.print f"not {line}: {failed.code}" }
    ask.text "As" initial=line as name
    out.print name
  }"#,
    );
    let mut person = folder.at_a_terminal(&["run", "a.cotl"], |cotl, _| {
        let input = File::open(folder.0.join("input")).expect("the file");
        cotl.stdin(input);
    });
    person.types("Take one? [y/N] ", "y\n");
    person.types("As [one]: ", "eins\n");
    person.types("Take two? [y/N] ", "what\n");
    person.types("what\r\nTake two? [y/N] ", "\n");
    person.types("As [two]: ", "\n");
    let ended = person.ended();
    assert_eq!(
        ended,
        (
            Some(0),
            "eins\nnot two: cancelled\ntwo\n".to_owned(),
            String::new()
        )
    );
    // What the terminal shows is the questions, and what the person typed.
    assert_eq!(
        person.seen,
        "Take one? [y/N] y\r\nAs [one]: eins\r\nTake two? [y/N] what\r\nTake two? [y/N] \r\nAs [two]: \r\n"
    );
}

/// What a script has printed stands before its question, also a line without its end.
#[test]
fn a_question_stands_behind_what_was_printed_before_it() {
    let folder = Folder::new("behind");
    folder.steps(
        "a.cotl",
        r#"  out.print "Two files. " end=""
  ask.confirm "Go on?"
  out.print "Done.""#,
    );
    let mut person = folder.at_a_terminal(&["run", "a.cotl"], |cotl, terminal| {
        cotl.stdout(terminal.try_clone().expect("the terminal once more"));
    });
    person.types("Two files. Go on? [y/N] ", "y\n");
    person.sees("[y/N] y\r\nDone.\r\n");
    assert_eq!(person.ended().0, Some(0));
}

/// Of steps side by side that ask, one waits for the other, so that a line is the answer to the
/// question that stands before it.
#[test]
fn one_question_stands_at_the_terminal_at_a_time() {
    let folder = Folder::new("one");
    folder.steps(
        "s.cotl",
        r#"  one n each n in ["a", "b", "c"] concurrent 3
}

action one(n) {
  ask.confirm f"Delete {n}?" else {
    out.print f"{n} stays"
    return none
  }
  out.print f"{n} goes""#,
    );
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types("Delete a? [y/N] ", "n\n");
    person.types("n\r\nDelete b? [y/N] ", "y\n");
    person.types("y\r\nDelete c? [y/N] ", "n\n");
    let ended = person.ended();
    assert_eq!(
        ended,
        (
            Some(0),
            "a stays\nb goes\nc stays\n".to_owned(),
            String::new()
        )
    );
    // Where the script ends meanwhile, those that were not shown leave nothing there.
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types("Delete a? [y/N] ", "\u{3}");
    assert_eq!(person.ended().0, Some(130));
    let shown = person.seen.replace("^C", "");
    assert_eq!(shown.trim_end(), "Delete a? [y/N]", "{shown:?}");
    // Without a terminal each fails at once.
    let (status, out, err) = folder.alone(&["run", "s.cotl"]);
    assert_eq!(
        (status, out.as_str()),
        (Some(0), "a stays\nb stays\nc stays\n"),
        "{err}"
    );
}

/// A script that nobody watches does not go on as if somebody had said yes.
#[test]
fn without_a_terminal_a_question_fails() {
    let folder = Folder::new("nobody");
    for (step, says) in [
        ("ask.confirm \"Go?\"", "s.cotl:2: not_there: "),
        (
            "ask.text \"Name\" initial=\"x\" as name",
            "s.cotl:2: not_there: ",
        ),
    ] {
        folder.steps("s.cotl", &format!("  {step}\n  out.print \"went on\""));
        let (status, out, err) = folder.alone(&["run", "s.cotl"]);
        assert_eq!((status, out.as_str()), (Some(1), ""), "{err}");
        assert!(err.starts_with(says), "{err}");
    }
    folder.steps(
        "s.cotl",
        "  ask.confirm \"Go?\" else { out.print failed.code }",
    );
    assert_eq!(
        folder.alone(&["run", "s.cotl"]),
        (Some(0), "not_there\n".to_owned(), String::new())
    );
}

#[test]
fn a_question_is_taken_back_with_the_keys_of_the_terminal() {
    let folder = Folder::new("keys");
    folder.steps(
        "s.cotl",
        "  defer { out.print \"tidied\" }\n  ask.text \"Name\" retry 3 as name\n  out.print \"went on\"",
    );
    // Ctrl+D ends the question, and `retry` does not ask again. macOS shows the key.
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types("Name: ", "\u{4}");
    person.sees("\r\n");
    assert_eq!(
        person.ended(),
        (
            Some(1),
            "tidied\n".to_owned(),
            "s.cotl:3: cancelled: the question was not answered\n".to_owned()
        )
    );
    // Ctrl+C ends the script, and what it writes then begins a line.
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types("Name: ", "\u{3}");
    person.sees("\r\n");
    let (status, out, _) = person.ended();
    assert_eq!((status, out.as_str()), (Some(130), "tidied\n"));
}

/// The answers are in the recording, and a replay has nobody to ask.
#[test]
fn a_recording_has_the_answers_and_a_dry_run_asks_nothing() {
    let folder = Folder::new("recorded");
    folder.steps(
        "s.cotl",
        "  ask.confirm \"Go?\"\n  ask.text \"Name\" as name\n  out.print name",
    );
    let mut person = folder.at_a_terminal(&["run", "--record", "rec", "s.cotl"], |_, _| {});
    person.types("Go? [y/N] ", "y\n");
    person.types("Name: ", "Ada\n");
    let ended = person.ended();
    assert_eq!(ended, (Some(0), "Ada\n".to_owned(), String::new()));
    assert_eq!(folder.alone(&["run", "--replay", "rec", "s.cotl"]), ended);
    let (status, out, err) =
        folder.alone(&["run", "--dry-run", "--assume", "ask.text=\"Bea\"", "s.cotl"]);
    assert_eq!(status, Some(0), "{err}");
    for line in [
        "ask.confirm \"Go?\"",
        "ask.text \"Name\"",
        "out.print \"Bea\"",
    ] {
        assert!(
            out.contains(line) || err.contains(line),
            "{line}: {out}{err}"
        );
    }
}

/// A dry run would wait for a person who was asked for nothing, so the standard input that is
/// a terminal has nothing for it, as a text and as bytes.
#[test]
fn a_dry_run_reads_nothing_at_a_terminal() {
    let folder = Folder::new("dry-input");
    folder.steps(
        "s.cotl",
        "  out.print len(script.input) + len(script.bytes)",
    );
    let mut person = folder.at_a_terminal(&["run", "--dry-run", "s.cotl"], |cotl, terminal| {
        cotl.stdin(terminal.try_clone().expect("the terminal"));
    });
    // What a run that reads would be given, with the key that ends the input.
    person.types("", "typed\n\u{4}");
    let (status, out, err) = person.ended();
    assert_eq!((status, err.as_str()), (Some(0), ""), "{out}");
    assert!(out.contains("out.print 0"), "{out}");
}

/// A message of several lines, as it is typed or pasted: what stands behind its end answers the
/// next question, the recording has it as it is, and nothing is left on the line of an end that
/// was typed at the beginning of one.
#[test]
fn an_answer_may_have_several_lines() {
    let folder = Folder::new("several");
    folder.steps(
        "s.cotl",
        "  ask.text \"Message\" initial=\"wip\" lines=true as message\n  ask.text \"Name\" as name\n  out.print json.text([message, name])",
    );
    let prompt = "Message [wip] (Ctrl+D ends):\r\n";
    let mut person = folder.at_a_terminal(&["run", "--record", "rec", "s.cotl"], |_, _| {});
    person.types(prompt, "Mend it\n\nIt was broken.\n\u{4}Ada\n");
    let ended = person.ended();
    let printed = "[\"Mend it\\n\\nIt was broken.\", \"Ada\"]\n";
    assert_eq!(ended, (Some(0), printed.to_owned(), String::new()));
    assert_eq!(folder.alone(&["run", "--replay", "rec", "s.cotl"]), ended);
    let assumed = "ask.text=\"a\\nb\"";
    let (status, out, err) = folder.alone(&["run", "--dry-run", "--assume", assumed, "s.cotl"]);
    assert_eq!(status, Some(0), "{err}");
    assert!(format!("{out}{err}").contains("\\nb"), "{out}{err}");
    // Before anything was typed the key takes the question back, and at an empty line it is
    // what is there already.
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types(prompt, "\u{4}");
    let (status, _, err) = person.ended();
    assert_eq!(status, Some(1));
    assert_eq!(err, "s.cotl:2: cancelled: the question was not answered\n");
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types(prompt, "\n\u{4}");
    person.types("Name: ", "Ada\n");
    let (status, out, _) = person.ended();
    assert_eq!((status, &*out), (Some(0), "[\"wip\", \"Ada\"]\n"));
    // A script that is ended begins a line of its own behind the key.
    let mut person = folder.at_a_terminal(&["run", "s.cotl"], |_, _| {});
    person.types(prompt, "one\n");
    person.types("one\r\n", "\u{3}");
    person.sees("\r\n");
    assert_eq!(person.ended().0, Some(130));
}

/// Nobody is there while a host of rules runs, and two questions do not stand side by side.
#[test]
fn rules_and_steps_side_by_side_cannot_ask() {
    let folder = Folder::new("places");
    let text = "place serve\n\non clock.tick 1s {\n  ask.confirm \"Go?\"\n}\n";
    fs::write(folder.0.join("r.cotl"), text).expect("a file");
    let (status, out, err) = folder.alone(&["check", "r.cotl"]);
    assert_eq!(status, Some(1), "{out}{err}");
    let says = "the place `serve` does not mount";
    assert!(out.contains(says) || err.contains(says), "{out}{err}");
    let text = "action main() {\n  one n each n in [1, 2] parallel 2\n}\n\naction one(n) {\n  ask.confirm f\"{n}?\"\n}\n";
    fs::write(folder.0.join("p.cotl"), text).expect("a file");
    let (status, out, err) = folder.alone(&["check", "p.cotl"]);
    assert_eq!(status, Some(1), "{out}{err}");
    assert!((out + &err).contains("`ask.confirm`"));
}

//! `ask.confirm` and `ask.text`: a question at the terminal that the script runs in, and the
//! line that the person answers with (RFC 0018, "The pack ask").
//!
//! The host asks `/dev/tty` and neither its standard input nor its standard output, so that a
//! script whose input or output is a pipe can ask as well. The line is read as the loop of the
//! host has its turn, and no read waits: the run hears its signals while it asks. What is
//! written waits where the terminal takes no more, as whatever a script prints there.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

use cotl_core::{Failure, FailureCode, Fallible, Record, Reply, Value};

/// What a line of the person is taken for.
#[derive(Debug)]
enum Wants {
    /// `ask.confirm`: a yes or a no.
    Yes,
    /// `ask.text`: the line, and what an empty one stands for.
    Line { initial: String },
}

/// How long the loop waits before it looks again for an answer, where the system lets it wait
/// for none: a person does not see the difference, and may be away for hours.
pub(crate) const LOOK: Duration = Duration::from_millis(100);

/// A question that was asked and has no answer yet.
#[derive(Debug)]
pub(crate) struct Question {
    /// The terminal, opened once to write to it and once to read from it without waiting: a
    /// file that does not wait would refuse a part of a long question.
    shows: File,
    hears: File,
    prompt: String,
    wants: Wants,
    /// The part of the line that has come.
    line: Vec<u8>,
    /// The bytes that a text may hold here.
    limit: u64,
    /// Whether the prompt was shown. One question stands at the terminal at a time, and one
    /// that a step beside asks is shown once that has its answer.
    is_asked: bool,
    /// Whether the prompt stands at the end of what the terminal shows.
    is_open: bool,
}

impl Question {
    /// What a use of `ask.confirm` or `ask.text` is given to ask. Its first turn asks it.
    pub(crate) fn new(action: &str, args: &Record, limit: u64) -> Fallible<Self> {
        let open = |options: &mut OpenOptions, flags: i32| {
            let options = options.custom_flags(flags | libc::O_NOCTTY);
            options.open("/dev/tty").map_err(|error| nobody(&error))
        };
        let shows = open(OpenOptions::new().write(true), 0)?;
        let hears = open(OpenOptions::new().read(true), libc::O_NONBLOCK)?;
        Ok(Self::at(shows, hears, action, args, limit))
    }

    /// The same at a terminal that is open.
    fn at(shows: File, hears: File, action: &str, args: &Record, limit: u64) -> Self {
        let text = |name: &str| match args.get_str(name) {
            Some(Value::Text(text)) => Some(text.as_str()),
            _ => None,
        };
        let title = shown(text("title").unwrap_or_default());
        let (prompt, wants) = if action == "ask.confirm" {
            (format!("{title} [y/N] "), Wants::Yes)
        } else {
            let initial = text("initial").unwrap_or_default().to_owned();
            let prompt = if initial.is_empty() {
                format!("{title}: ")
            } else {
                format!("{title} [{}]: ", shown(&initial))
            };
            (prompt, Wants::Line { initial })
        };
        Self {
            shows,
            hears,
            prompt,
            wants,
            line: Vec::new(),
            limit,
            is_asked: false,
            is_open: false,
        }
    }

    fn show(&mut self) -> Fallible<()> {
        (self.is_asked, self.is_open) = (true, true);
        let shown = self.shows.write_all(self.prompt.as_bytes());
        shown.map_err(|error| nobody(&error))
    }

    /// The terminal, which can be read once the person has ended a line. macOS lets nobody
    /// wait for that at `/dev/tty`, and the loop looks again from time to time there.
    pub(crate) fn file(&self) -> Option<BorrowedFd<'_>> {
        (!cfg!(target_os = "macos")).then(|| self.hears.as_fd())
    }

    /// Shows the question where it was not shown yet, and gives what came of it, where the
    /// person has answered it by now.
    pub(crate) fn turn(&mut self) -> Option<Reply> {
        if !self.is_asked
            && let Err(failure) = self.show()
        {
            return Some(Reply::Failed(failure));
        }
        let mut room = [0; 4096];
        loop {
            let read = match self.hears.read(&mut room) {
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return None,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Some(Reply::Failed(nobody(&error))),
            };
            let came = &room[..read];
            let end = came.iter().position(|byte| *byte == b'\n');
            self.line.extend_from_slice(&came[..end.unwrap_or(read)]);
            if end.is_some() {
                // The person ended the line, and the terminal shows that.
                self.is_open = false;
            } else if read > 0 && self.line.len() as u64 <= self.limit {
                continue;
            } else if self.line.is_empty() {
                return Some(Reply::Failed(cancelled("the question was not answered")));
            }
            let line = std::mem::take(&mut self.line);
            if let Some(reply) = self.taken(line) {
                return Some(reply);
            }
            if let Err(failure) = self.show() {
                return Some(Reply::Failed(failure));
            }
        }
    }

    /// What a line answers. Nothing, where it is neither a yes nor a no.
    fn taken(&self, line: Vec<u8>) -> Option<Reply> {
        let initial = match &self.wants {
            Wants::Yes => {
                let line = line.trim_ascii().to_ascii_lowercase();
                return match line.as_slice() {
                    b"y" | b"yes" => Some(Reply::Gave(Value::None)),
                    b"" | b"n" | b"no" => Some(Reply::Failed(cancelled("the person answered no"))),
                    _ => None,
                };
            }
            Wants::Line { initial } => initial,
        };
        Some(if line.is_empty() {
            Reply::Gave(Value::text(initial))
        } else if line.len() as u64 > self.limit {
            let limit = self.limit;
            Reply::Failed(Failure::new(
                FailureCode::Limit,
                format!("the answer is longer than a text may be here, {limit} bytes"),
            ))
        } else {
            String::from_utf8(line).map_or_else(
                |_| {
                    let message = "the answer is not UTF-8".to_owned();
                    Reply::Failed(Failure::new(FailureCode::BadInput, message))
                },
                |line| Reply::Gave(Value::text(line)),
            )
        })
    }
}

impl Drop for Question {
    /// What the terminal shows next begins a line of its own, also where the question was
    /// taken back or the run ended while it stood there.
    fn drop(&mut self) {
        if self.is_open {
            let _ = self.shows.write_all(b"\n");
        }
    }
}

/// A text on one line that steers no terminal: control characters, and those that turn the
/// direction of what follows, stand as escapes.
fn shown(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for c in text.chars() {
        let turns = matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if c.is_control() || turns || matches!(c, '\u{2028}' | '\u{2029}') {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
    }
    line
}

fn nobody(error: &io::Error) -> Box<Failure> {
    let message = format!("there is no terminal at which the script could ask: {error}");
    Failure::new(FailureCode::NotThere, message)
}

fn cancelled(message: &str) -> Box<Failure> {
    let mut failure = Failure::new(FailureCode::Other("cancelled".into()), message.to_owned());
    failure.is_final = true;
    failure
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys;

    /// A question at a terminal whose person is the test.
    struct Asked {
        question: Question,
        person: File,
    }

    impl Asked {
        fn new(action: &str, given: &[(&str, &str)], limit: u64) -> Self {
            let (person, terminal) = sys::terminal();
            let open = |options: &mut OpenOptions| options.open(&terminal).expect("the terminal");
            let shows = open(OpenOptions::new().write(true).custom_flags(libc::O_NOCTTY));
            let flags = libc::O_NOCTTY | libc::O_NONBLOCK;
            let hears = open(OpenOptions::new().read(true).custom_flags(flags));
            let mut args = Record::default();
            for (name, value) in given {
                args.set((*name).into(), Value::text(*value));
            }
            let mut question = Question::at(shows, hears, action, &args, limit);
            assert!(question.turn().is_none(), "nobody has typed yet");
            Self { question, person }
        }

        /// Types a text and gives what came of the question, or nothing where it stands.
        fn types(&mut self, text: &[u8]) -> Option<Reply> {
            self.person.write_all(text).expect("it is typed");
            // What a terminal was given is there at once on one system and soon on another.
            for _ in 0..20 {
                if let Some(reply) = self.question.turn() {
                    return Some(reply);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            None
        }

        /// What the terminal shows since the last look.
        fn shown(&mut self) -> String {
            let mut shown = Vec::new();
            while sys::wait(&[self.person.as_fd()], Some(20))[0] {
                let mut room = [0; 1024];
                let read = self.person.read(&mut room).expect("it is read");
                shown.extend_from_slice(&room[..read]);
            }
            String::from_utf8(shown).expect("a text")
        }
    }

    fn told(reply: Option<Reply>) -> String {
        match reply {
            None => "<asks>".to_owned(),
            Some(Reply::Gave(Value::None)) => "<yes>".to_owned(),
            Some(Reply::Gave(Value::Text(line))) => line.as_str().to_owned(),
            Some(Reply::Failed(failure)) => {
                let last = if failure.is_final { "!" } else { "" };
                format!("<{}{last}>", failure.code.as_str())
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_yes_is_one_that_was_typed() {
        for (typed, comes) in [
            ("y\n", "<yes>"),
            ("YES\n", "<yes>"),
            (" Yes \n", "<yes>"),
            ("n\n", "<cancelled!>"),
            ("No\n", "<cancelled!>"),
            ("\n", "<cancelled!>"),
            ("  \n", "<cancelled!>"),
            ("\u{4}", "<cancelled!>"),
            ("yep\n", "<asks>"),
            ("да\n", "<asks>"),
            ("y", "<asks>"),
            ("yep\ny\n", "<yes>"),
            ("yep\n\n", "<cancelled!>"),
        ] {
            let mut asked = Asked::new("ask.confirm", &[("title", "Go?")], 100);
            assert_eq!(asked.shown(), "Go? [y/N] ");
            assert_eq!(told(asked.types(typed.as_bytes())), comes, "{typed:?}");
            let again = usize::from(typed.starts_with("yep") || typed.starts_with("да"));
            let shown = asked.shown();
            assert_eq!(
                shown.matches("Go? [y/N] ").count(),
                again,
                "{typed:?}: {shown:?}"
            );
        }
    }

    #[test]
    fn a_line_is_given_as_it_was_typed() {
        let plain: &[(&str, &str)] = &[("title", "Name")];
        let with: &[(&str, &str)] = &[("title", "Name"), ("initial", "main")];
        for (given, typed, comes) in [
            (plain, &b" a b \n"[..], " a b "),
            (plain, b"\n", ""),
            (with, b"\n", "main"),
            (with, b" \n", " "),
            (with, "中\n".as_bytes(), "中"),
            (plain, b"\x04", "<cancelled!>"),
            (with, b"\x04", "<cancelled!>"),
            // Behind a part of a line the key hands that over, and a second one ends it.
            (plain, b"ab\x04", "<asks>"),
            (plain, b"ab\x04c\n", "abc"),
            (plain, b"ab\x04\x04", "ab"),
            (plain, b"a\xff\n", "<bad_input>"),
            (plain, b"12345678\n", "12345678"),
            (plain, b"123456789\n", "<limit!>"),
        ] {
            let mut asked = Asked::new("ask.text", given, 8);
            assert_eq!(told(asked.types(typed)), comes, "{typed:?}");
        }
        for (given, prompt) in [(plain, "Name: "), (with, "Name [main]: ")] {
            assert_eq!(Asked::new("ask.text", given, 100).shown(), prompt);
        }
    }

    /// One line is one answer: what was typed ahead stays for the next question.
    #[test]
    fn a_line_that_was_typed_ahead_is_of_the_next_question() {
        let mut asked = Asked::new("ask.text", &[("title", "One")], 100);
        assert_eq!(told(asked.types(b"first\nsecond\n")), "first");
        let (shows, hears) = (&asked.question.shows, &asked.question.hears);
        let again = |file: &File| file.try_clone().expect("the terminal");
        let mut args = Record::default();
        args.set("title".into(), Value::text("Two"));
        let next = Question::at(again(shows), again(hears), "ask.text", &args, 100);
        asked.question = next;
        assert_eq!(told(asked.types(b"")), "second");
    }

    /// What was put into a question does not steer the terminal and forges no line.
    #[test]
    fn a_question_is_one_line_and_steers_nothing() {
        let given = [
            ("title", "a\nb\r\t\u{1b}[2J\u{7}\u{9b}\u{202e}c\u{2028}é中"),
            ("initial", "\u{2066}x\u{7f}"),
        ];
        assert_eq!(
            Asked::new("ask.text", &given, 100).shown(),
            r"a\nb\r\t\u{1b}[2J\u{7}\u{9b}\u{202e}c\u{2028}é中 [\u{2066}x\u{7f}]: "
        );
        // The text itself is given as it is.
        let mut asked = Asked::new("ask.text", &given, 100);
        assert_eq!(told(asked.types(b"\n")), "\u{2066}x\u{7f}");
    }

    /// What comes next on the terminal begins a line of its own, and an answer that ended its
    /// line leaves none empty.
    #[test]
    fn a_question_that_is_let_go_ends_its_line() {
        for (typed, ends) in [(&b""[..], true), (b"\x04", true), (b"y\n", false)] {
            let mut asked = Asked::new("ask.confirm", &[("title", "Go?")], 100);
            asked.types(typed);
            asked.shown();
            let Asked { question, person } = asked;
            drop(question);
            let there = sys::wait(&[person.as_fd()], Some(100))[0];
            assert_eq!(there, ends, "{typed:?}");
        }
    }
}

//! Messages out of what a program that speaks the protocol writes (RFC 0019, "The
//! protocol"): each is a line of JSON, and where both sides agreed on it, the bytes that
//! the line says to follow.
//!
//! Where a line cannot be read so far as how much follows it, the bytes behind it may be
//! what another person gave, as an uploaded file. They would be taken for lines, and could
//! say what they like. So nothing more of such a program is read.

use cotl_core::{Failure, Limits, Record, Reply, Value};

use crate::lines::Lines;
use crate::protocol::{self, Passed};

/// What stands behind the line of a message.
#[derive(Debug)]
pub(crate) enum Pieces {
    /// Nothing, for the two sides did not agree on it: bytes are a text in base64.
    Never,
    /// These bytes, each piece a value.
    Here(Vec<Value>),
    /// So many bytes together that no text of the place may be as long. They were passed
    /// over.
    Over(u64),
}

/// A message: its object, or why it is passed over, and what stood behind its line.
#[derive(Debug)]
pub(crate) struct Message {
    pub(crate) object: Result<Record, Passed>,
    pub(crate) pieces: Pieces,
}

impl Message {
    /// The message of a line behind which nothing can stand.
    pub(crate) fn of(line: &str, limits: Limits) -> Self {
        Self {
            object: protocol::object_of(line, limits),
            pieces: Pieces::Never,
        }
    }
}

/// What comes next.
#[derive(Debug)]
pub(crate) enum Next {
    Message(Message),
    /// A line that is longer than a text may be, or no text, with its beginning. The next
    /// line is a message again.
    Lost {
        head: String,
        failure: Box<Failure>,
    },
    /// Nobody knows where the next message begins: why.
    Astray(String),
    /// What the program writes has ended.
    Ended {
        /// Whether it ended before all the bytes of a message had come.
        short: bool,
    },
}

/// The messages of a program.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    /// Whether bytes may follow a line.
    agreed: bool,
    /// The message whose bytes have not all come.
    open: Option<Open>,
}

#[derive(Debug)]
struct Open {
    object: Result<Record, Passed>,
    /// How long the pieces are that have not come as a whole, the next one last.
    left: Vec<u64>,
    pieces: Vec<Value>,
    /// What has come of the next one. Its room grows with that, and not by the length that
    /// is written.
    piece: Vec<u8>,
    /// How many bytes follow the line, where they are more than may be: none of them is kept.
    over: Option<u64>,
}

impl Messages {
    /// Both sides said that bytes may follow a line, from the next line on.
    pub(crate) fn agree(&mut self, lines: &mut Lines) {
        self.agreed = true;
        lines.one_by_one();
    }

    /// The next of them, or nothing where more must be read first.
    pub(crate) fn next(&mut self, lines: &mut Lines, limits: Limits) -> Option<Next> {
        if let Some(open) = &mut self.open {
            if !open.takes(lines) {
                return lines.has_ended().then_some(Next::Ended { short: true });
            }
            return self.open.take().map(Open::whole);
        }
        let line = match lines.next("what the program wrote", false)? {
            Reply::Gave(Value::Text(line)) => line,
            Reply::Failed(failure) if self.agreed => return Some(Next::Astray(failure.message)),
            Reply::Failed(failure) => {
                let head = lines.head();
                return Some(Next::Lost { head, failure });
            }
            _ => return Some(Next::Ended { short: false }),
        };
        if !self.agreed {
            return Some(Next::Message(Message::of(line.as_str(), limits)));
        }
        let object = protocol::object_of(line.as_str(), limits);
        let mut left = match protocol::follows(line.as_str(), &object, limits) {
            Ok(lengths) => lengths,
            Err(why) => return Some(Next::Astray(why)),
        };
        let all = left
            .iter()
            .fold(0u64, |all, length| all.saturating_add(*length));
        left.reverse();
        self.open = Some(Open {
            object,
            left,
            pieces: Vec::new(),
            piece: Vec::new(),
            over: (all > limits.text).then_some(all),
        });
        // All of it may be here already, and is for most.
        self.next(lines, limits)
    }
}

impl Open {
    /// Takes what is here of its bytes. Whether that was all of them.
    fn takes(&mut self, lines: &mut Lines) -> bool {
        while let Some(left) = self.left.last_mut() {
            if *left > 0 {
                let came = lines.take(*left);
                if came.is_empty() {
                    return false;
                }
                *left -= came.len() as u64;
                if self.over.is_none() {
                    self.piece.extend_from_slice(came);
                }
                if *left > 0 {
                    return false;
                }
            }
            self.left.pop();
            if self.over.is_none() {
                let mut piece = std::mem::take(&mut self.piece);
                piece.shrink_to_fit();
                self.pieces.push(Value::bytes(piece));
            }
        }
        true
    }

    fn whole(self) -> Next {
        Next::Message(Message {
            object: self.object,
            pieces: match self.over {
                Some(all) => Pieces::Over(all),
                None => Pieces::Here(self.pieces),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Said;

    fn limits() -> Limits {
        let mut limits = Limits::default();
        (limits.text, limits.list) = (200, 8);
        limits
    }

    /// What a program said that wrote these bytes, which came in such pieces: a word for each.
    /// What it says after its `hello` may have bytes behind it where `agreed`.
    fn told<'b>(parts: impl Iterator<Item = &'b [u8]>, agreed: bool) -> Vec<String> {
        let mut lines = Lines::new(limits().text, false);
        let mut messages = Messages::default();
        let mut told = Vec::new();
        let mut parts = parts;
        loop {
            let Some(next) = messages.next(&mut lines, limits()) else {
                match parts.next() {
                    Some(part) => lines.feed(part),
                    None => lines.end(),
                }
                continue;
            };
            let message = match next {
                Next::Message(message) => message,
                Next::Lost { head, failure } => {
                    told.push(format!("lost {} {head}", failure.code.as_str()));
                    continue;
                }
                Next::Astray(why) => {
                    told.push(format!("astray: {why}"));
                    return told;
                }
                Next::Ended { short } => {
                    told.push(if short { "short" } else { "end" }.to_owned());
                    return told;
                }
            };
            let shown = |pieces: &Option<Vec<Value>>| {
                let pieces = pieces.as_ref().map(|all| all.iter().map(Value::written));
                pieces.map_or_else(
                    || "never".to_owned(),
                    |all| all.collect::<Vec<_>>().join(" "),
                )
            };
            told.push(match protocol::said(message, limits()) {
                Ok(Said::Hello { bytes, .. }) => {
                    if bytes && agreed {
                        messages.agree(&mut lines);
                    }
                    format!("hello {bytes}")
                }
                Ok(Said::Event(event)) => format!("{} [{}]", event.name, shown(&event.pieces)),
                Ok(Said::Done { call, pieces, .. }) => format!("done {call} [{}]", shown(&pieces)),
                Ok(other) => format!("{other:?}"),
                Err(passed) => {
                    let event = passed.event.map(|(id, name)| (id.written(), name));
                    format!("passed: {} {event:?} {:?}", passed.why, passed.of_number)
                }
            });
        }
    }

    /// The same whatever the parts are in which the bytes come: each one by itself, all at
    /// once, and in two at every place.
    fn all_ways(written: &[u8]) -> Vec<String> {
        let whole = told(std::iter::once(written), true);
        assert_eq!(told(written.chunks(1), true), whole);
        assert_eq!(told(written.chunks(7), true), whole);
        for at in 0..=written.len() {
            let (one, other) = written.split_at(at);
            assert_eq!(told([one, other].into_iter(), true), whole, "cut at {at}");
        }
        whole
    }

    const HELLO: &[u8] =
        b"{\"kind\": \"hello\", \"protocol\": 0, \"pack\": \"cam\", \"version\": 1, \"bytes\": true}\n";

    fn after_hello(written: &[&[u8]]) -> Vec<String> {
        let mut told = all_ways(&[HELLO, &written.concat()].concat());
        assert_eq!(told.remove(0), "hello true");
        told
    }

    #[test]
    fn bytes_stand_behind_the_line_as_they_are() {
        // What looks like a line is none, and the line behind the bytes begins where they end.
        let told = after_hello(&[
            b"{\"kind\": \"event\", \"name\": \"a\", \"bytes\": [5, 0, 2]}\n\n{}\r\n\xff\n",
            b"{\"kind\": \"event\", \"name\": \"b\"}\n",
            b"{\"kind\": \"done\", \"call\": 3, \"bytes\": [0]}\r\n",
            b"{\"kind\": \"event\", \"name\": \"c\", \"bytes\": null}\n",
            b"{\"bytes\": [1], \"kind\": \"done\", \"call\": 4}\n{",
        ]);
        assert_eq!(
            told,
            [
                r#"a [x"0a7b7d0d0a" x"" x"ff0a"]"#,
                "b []",
                r#"done 3 [x""]"#,
                "c []",
                r#"done 4 [x"7b"]"#,
                "end"
            ]
        );
    }

    #[test]
    fn a_line_of_which_nobody_knows_what_follows_is_the_last() {
        for (line, why) in [
            (&b"no JSON"[..], "the line is no object of JSON"),
            (b"", "the line is no object of JSON"),
            (b"[1]", "the line is no object of JSON"),
            (b"{\"kind\": \"event\", \"name\": \"\xff\"}", "is not UTF-8"),
            (b"{\"bytes\": 4}", "no list of lengths"),
            (b"{\"bytes\": [-1]}", "no list of lengths"),
            (b"{\"bytes\": [1.5]}", "no list of lengths"),
            (b"{\"bytes\": [\"4\"]}", "no list of lengths"),
            (b"{\"bytes\": [9223372036854775808]}", "no list of lengths"),
            // Two of them, and a list of more than a list of the place may have.
            (
                b"{\"bytes\": [1], \"bytes\": [2]}",
                "the line is no object of JSON",
            ),
            (
                b"{\"bytes\": [0, 0, 0, 0, 0, 0, 0, 0, 0]}",
                "no list of lengths",
            ),
            // What passes a limit says what follows all the same, where that can be read.
            (
                b"{\"of\": [0, 0, 0, 0, 0, 0, 0, 0, 0], \"bytes\": [1]",
                "the line is no object of JSON",
            ),
            (
                b"{\"of\": [0, 0, 0, 0, 0, 0, 0, 0, 0], \"byt\\u0065s\": [1]}",
                "limit",
            ),
            (
                b"{\"of\": [0, 0, 0, 0, 0, 0, 0, 0, 0], \"bytes\": [-1]}",
                "no list of lengths",
            ),
        ] {
            let told = after_hello(&[line, b"\n{\"kind\": \"event\", \"name\": \"never\"}\n"]);
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(
                told[0].starts_with("astray: ") && told[0].contains(why),
                "{told:?}"
            );
        }
        let long = format!("{{\"kind\": \"event\", \"name\": \"{}\"}}", "x".repeat(200));
        let told = after_hello(&[
            long.as_bytes(),
            b"\n{\"kind\": \"event\", \"name\": \"never\"}\n",
        ]);
        assert!(
            told.len() == 1 && told[0].contains("longer than a text"),
            "{told:?}"
        );
    }

    #[test]
    fn more_bytes_than_a_text_may_have_are_passed_over() {
        let event = |lengths: &str, bytes: usize| {
            let line = format!(
                "{{\"kind\": \"event\", \"event\": 7, \"name\": \"a\", \"bytes\": [{lengths}]}}\n"
            );
            [line.into_bytes(), vec![b'\n'; bytes]].concat()
        };
        let told = after_hello(&[
            &event("150, 51", 201),
            &event("150, 50", 200),
            b"{\"kind\": \"done\", \"call\": 3, \"bytes\": [300]}\n",
            &[0; 300],
            // It passes a limit beside, and says how much follows.
            b"{\"kind\": \"done\", \"call\": 4, \"gives\": [0, 0, 0, 0, 0, 0, 0, 0, 0], \"bytes\": [3]}\n{}\n",
            b"{\"kind\": \"cancel\", \"event\": 1, \"bytes\": [201]}\n",
            &[b'{'; 201],
        ]);
        let over = "passed: the bytes behind the line are";
        assert_eq!(
            told[0],
            format!(
                r#"{over} 201, and a text of the place has at most 200 Some(("7", Some("a"))) None"#
            )
        );
        assert!(told[1].starts_with("a [x\"0a0a"), "{told:?}");
        assert_eq!(
            told[2],
            format!("{over} 300, and a text of the place has at most 200 None Some(Call(3))")
        );
        assert!(told[3].ends_with("None Some(Call(4))"), "{told:?}");
        assert!(told[4].starts_with("Cancel"), "{told:?}");
        assert_eq!(told[5..], ["end"]);
        // The lengths are added up without a wrap, which would make these few.
        let most = i64::MAX;
        let lengths = format!("{most}, {most}, 2");
        assert_eq!(after_hello(&[&event(&lengths, 9)]), ["short"]);
        let mut lines = Lines::new(limits().text, false);
        let mut messages = Messages::default();
        messages.agree(&mut lines);
        lines.feed(&event(&lengths, 9));
        assert!(messages.next(&mut lines, limits()).is_none());
        assert_eq!(messages.open.and_then(|open| open.over), Some(u64::MAX));
    }

    #[test]
    fn an_output_that_ends_in_the_midst_of_the_bytes_says_nothing_of_them() {
        let line = b"{\"kind\": \"event\", \"name\": \"a\", \"bytes\": [3, 4]}";
        assert_eq!(after_hello(&[line, b"\n123123"]), ["short"]);
        assert_eq!(after_hello(&[line, b"\n"]), ["short"]);
        assert_eq!(after_hello(&[line]), ["short"]);
        // A last line without its end is one, as in any file.
        assert_eq!(
            after_hello(&[b"{\"kind\": \"event\", \"name\": \"b\"}"]),
            ["b []", "end"]
        );
    }

    #[test]
    fn without_the_word_of_both_what_follows_is_a_line() {
        let written = [
            HELLO,
            b"{\"kind\": \"event\", \"name\": \"a\", \"bytes\": [3]}\n{}\n",
            b"{\"kind\": \"event\", \"name\": \"b\"}\n\xff\n",
            b"{\"kind\": \"event\", \"name\": \"c\"}\n",
        ];
        let told = told(written.concat().chunks(5), false);
        assert_eq!(
            told,
            [
                "hello true",
                "a [never]",
                "passed: the object has no `kind` that is a text None None",
                "b [never]",
                "lost bad_input ",
                "c [never]",
                "end"
            ]
        );
    }

    /// Whatever the bytes are, and wherever what is read is cut, the messages are those that
    /// were written.
    #[test]
    fn what_was_written_is_read_however_it_is_cut() {
        // xorshift64*: the same rounds each time.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut below = |most: usize| {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let drawn = state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33;
            usize::try_from(drawn).expect("31 bits") % most
        };
        for round in 0..3_000 {
            let (mut written, mut wanted) = (HELLO.to_vec(), vec!["hello true".to_owned()]);
            for name in 0..1 + below(5) {
                // Up to 300 bytes, of which 200 are allowed, and most like a line.
                let lengths: Vec<usize> = (0..below(4))
                    .map(|_| {
                        let most = 1 + below(101);
                        below(most)
                    })
                    .collect();
                let pieces: Vec<Vec<u8>> = lengths
                    .iter()
                    .map(|length| {
                        (0..*length)
                            .map(|_| b"\n\n{}\"\\,:[] 0x\r\x00\xff"[below(16)])
                            .collect()
                    })
                    .collect();
                let bytes = if lengths.is_empty() && below(2) == 0 {
                    String::new()
                } else {
                    format!(", \"bytes\": {lengths:?}")
                };
                let line =
                    format!("{{\"kind\": \"event\", \"event\": {name}, \"name\": \"a\"{bytes}}}\n");
                written.extend_from_slice(line.as_bytes());
                written.extend(pieces.iter().flatten());
                let all: usize = lengths.iter().sum();
                wanted.push(if all > 200 {
                    format!(
                        r#"passed: the bytes behind the line are {all}, and a text of the place has at most 200 Some(("{name}", Some("a"))) None"#
                    )
                } else {
                    let pieces = pieces.iter().map(|piece| Value::bytes(piece.clone()).written());
                    format!("a [{}]", pieces.collect::<Vec<_>>().join(" "))
                });
            }
            wanted.push("end".to_owned());
            let mut parts = Vec::new();
            let mut rest = written.as_slice();
            let most = 1 + below(90);
            while !rest.is_empty() {
                let (part, after) = rest.split_at(rest.len().min(1 + below(most)));
                parts.push(part);
                rest = after;
            }
            assert_eq!(told(parts.into_iter(), true), wanted, "round {round}");
        }
    }
}

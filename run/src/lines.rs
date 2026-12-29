//! Lines out of bytes as they come: what a `for` over `file.lines`, `script.lines` or
//! `proc.lines` takes, one at a time (RFC 0018, "Terms and invariants").
//!
//! A line ends with a line feed, and a carriage return before that is no part of it,
//! as the function `lines` of the language has it. What stands after the last line
//! feed is a line where it is not empty. Only what was read and not yet given is
//! held, so a source of any length is gone through in the room of its longest line.

use cotl_core::{Failure, FailureCode, Reply, Value};
use cotl_std::replaced;

use crate::sys::line_feed;

/// The bytes of a source that were read and not yet given as lines.
#[derive(Debug)]
pub(crate) struct Lines {
    bytes: Vec<u8>,
    /// Where the next line begins.
    from: usize,
    /// Whole lines that came before those bytes and are a text: whether bytes are one is
    /// found much faster for many lines together than for each by itself.
    ready: String,
    /// Up to where these were given.
    given: usize,
    /// Up to where no end of a line was found.
    looked: usize,
    /// Whether the source has ended: nothing more is read.
    ended: bool,
    /// Whether lines after those that are held were let go: whoever goes on to them is
    /// told so.
    lost: bool,
    /// Whether the rest of a line that was too long is still to be passed over.
    passing: bool,
    /// The most bytes of a line: the limit of a text.
    limit: u64,
    /// Whether a line has U+FFFD for what is no UTF-8 in it, and does not fail by that.
    replaces: bool,
    /// How the last line that was given as a failure begins.
    head: Vec<u8>,
}

/// How much of such a line is kept.
const HEAD: usize = 4096;

/// How many bytes are looked at together, whether they are a text.
const AHEAD: usize = 65536;

impl Lines {
    pub(crate) fn new(limit: u64, replaces: bool) -> Self {
        Self {
            bytes: Vec::new(),
            from: 0,
            ready: String::new(),
            given: 0,
            looked: 0,
            ended: false,
            lost: false,
            passing: false,
            limit,
            replaces,
            head: Vec::new(),
        }
    }

    /// Takes bytes that the source gave.
    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        // Where the lines that were a text are all given, their room is taken again: a
        // source is read in one room, and not in two by turns.
        if self.given == self.ready.len() && self.ready.capacity() > self.bytes.capacity() {
            let mut room = std::mem::take(&mut self.ready).into_bytes();
            room.clear();
            room.extend_from_slice(&self.bytes[self.from..]);
            self.bytes = room;
            self.looked -= self.from;
            self.from = 0;
            self.given = 0;
        }
        // What was given is let go before more is held: all of it where every line
        // was taken, and otherwise once it is the larger part.
        if self.from == self.bytes.len() {
            self.bytes.clear();
            self.looked = 0;
            self.from = 0;
        } else if self.from > self.bytes.len() / 2 {
            self.bytes.drain(..self.from);
            self.looked -= self.from;
            self.from = 0;
        }
        self.bytes.extend_from_slice(bytes);
    }

    /// What was read before anybody asked for it is kept up to the most that a text may
    /// hold. Where more came, this keeps the whole lines of that much and lets go of the
    /// rest, and of all that comes: then it gives no.
    pub(crate) fn keep(&mut self) -> bool {
        let most = usize::try_from(self.limit).unwrap_or(usize::MAX);
        if self.ready.len() - self.given + self.bytes.len() - self.from <= most {
            return true;
        }
        self.takes_back();
        let kept = &self.bytes[self.from..self.from + most];
        let end = kept.iter().rposition(|byte| *byte == b'\n');
        self.bytes.truncate(self.from + end.map_or(0, |at| at + 1));
        self.looked = self.from;
        self.ended = true;
        self.lost = true;
        false
    }

    /// The source has ended.
    pub(crate) fn end(&mut self) {
        self.ended = true;
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.ended
    }

    /// Lets go of everything that was not given, and of whatever comes: no line is
    /// given any more.
    pub(crate) fn drop_all(&mut self) {
        self.bytes = Vec::new();
        self.from = 0;
        self.ready = String::new();
        self.given = 0;
        self.looked = 0;
        self.passing = false;
        self.ended = true;
        self.lost = false;
    }

    /// What was read and not given, as bytes: after this nothing is held.
    pub(crate) fn rest(&mut self) -> Vec<u8> {
        self.takes_back();
        let mut rest = std::mem::take(&mut self.bytes);
        rest.drain(..self.from);
        self.from = 0;
        self.looked = 0;
        self.passing = false;
        rest
    }

    /// Puts the lines that were found to be a text and not given before the other bytes.
    fn takes_back(&mut self) {
        if self.given < self.ready.len() {
            let mut all = self.ready.as_bytes()[self.given..].to_vec();
            all.extend_from_slice(&self.bytes[self.from..]);
            self.bytes = all;
            self.from = 0;
            self.looked = 0;
        }
        self.ready.clear();
        self.given = 0;
    }

    /// Takes the whole lines that are held, up to the first that is no text and some at the
    /// most. Whether there was one.
    fn looks_ahead(&mut self) -> bool {
        let until = self.bytes.len().min(self.from + AHEAD);
        if self.passing || self.looked >= until {
            return false;
        }
        let end_in = |bytes: &[u8]| bytes.iter().rposition(|byte| *byte == b'\n');
        let Some(last) = end_in(&self.bytes[self.looked..until]) else {
            self.looked = until;
            return false;
        };
        let end = self.looked + last + 1;
        if self.moves_ahead(end) {
            return true;
        }
        let lines = &self.bytes[self.from..end];
        let lines = match std::str::from_utf8(lines) {
            Ok(lines) => lines,
            Err(error) => {
                let valid = &lines[..error.valid_up_to()];
                let whole = end_in(valid).map_or(0, |last| last + 1);
                std::str::from_utf8(&valid[..whole]).unwrap_or_default()
            }
        };
        self.ready.clear();
        self.ready.push_str(lines);
        self.given = 0;
        self.from += lines.len();
        self.looked = self.looked.max(self.from);
        !self.ready.is_empty()
    }

    /// Takes the lines up to `end` with the room that they stand in, and copies what is
    /// behind them. So it does where they are all that is held but the lesser part, and are
    /// a text: whether it did.
    fn moves_ahead(&mut self, end: usize) -> bool {
        if self.from > 0 || self.bytes.len() - end > end {
            return false;
        }
        let behind = self.bytes.split_off(end);
        match String::from_utf8(std::mem::take(&mut self.bytes)) {
            Ok(lines) => {
                self.ready = lines;
                self.given = 0;
                self.bytes = behind;
                self.looked = 0;
                true
            }
            Err(error) => {
                self.bytes = error.into_bytes();
                self.bytes.extend_from_slice(&behind);
                false
            }
        }
    }

    /// The next line; that there is none any more; or a failure, for a line that is
    /// no text or is longer than a text may be. Nothing where more must be read
    /// before any of these is known. `what` names the source in a message.
    pub(crate) fn next(&mut self, what: &str) -> Option<Reply> {
        if self.given < self.ready.len() || self.looks_ahead() {
            return Some(self.ready_line(what));
        }
        loop {
            let Some(found) = line_feed(&self.bytes[self.looked..]) else {
                self.looked = self.bytes.len();
                let held = self.bytes.len() - self.from;
                if self.passing {
                    // The line that was too long is still not at its end.
                    self.from = self.bytes.len();
                    self.passing = !self.ended;
                } else if held as u64 > self.limit {
                    self.keep_head(self.from, self.bytes.len());
                    self.from = self.bytes.len();
                    self.passing = !self.ended;
                    return Some(Reply::Failed(self.too_long(what)));
                }
                if !self.ended {
                    return None;
                }
                if self.from == self.bytes.len() {
                    if self.lost {
                        return Some(Reply::Failed(self.were_let_go(what)));
                    }
                    return Some(Reply::Ended);
                }
                let from = std::mem::replace(&mut self.from, self.bytes.len());
                return Some(self.as_text(from, self.bytes.len(), what));
            };
            let end = self.looked + found;
            let (from, passing) = (self.from, self.passing);
            self.from = end + 1;
            self.looked = self.from;
            self.passing = false;
            if passing {
                continue;
            }
            if (end - from) as u64 > self.limit {
                self.keep_head(from, end);
                return Some(Reply::Failed(self.too_long(what)));
            }
            let is_return = self.bytes[from..end].last() == Some(&b'\r');
            return Some(self.as_text(from, end - usize::from(is_return), what));
        }
    }

    /// The next of the lines that were found to be a text.
    fn ready_line(&mut self, what: &str) -> Reply {
        let rest = &self.ready[self.given..];
        let end = line_feed(rest.as_bytes()).unwrap_or(rest.len());
        let line = &rest[..end];
        self.given += end + 1;
        if end as u64 > self.limit {
            self.head = line.as_bytes()[..end.min(HEAD)].to_vec();
            return Reply::Failed(self.too_long(what));
        }
        Reply::Gave(Value::text(line.strip_suffix('\r').unwrap_or(line)))
    }

    /// How the line begins that was last given as a failure, as far as it is a text:
    /// who takes the lines may read there what the line was about.
    pub(crate) fn head(&mut self) -> String {
        let head = std::mem::take(&mut self.head);
        let valid = match std::str::from_utf8(&head) {
            Ok(_) => head.len(),
            Err(error) => error.valid_up_to(),
        };
        String::from_utf8_lossy(&head[..valid]).into_owned()
    }

    fn keep_head(&mut self, from: usize, end: usize) {
        self.head = self.bytes[from..end.min(from + HEAD)].to_vec();
    }

    fn as_text(&mut self, from: usize, end: usize, what: &str) -> Reply {
        if let Ok(line) = std::str::from_utf8(&self.bytes[from..end]) {
            return Reply::Gave(Value::text(line));
        }
        if self.replaces {
            if let Some(line) = replaced(&self.bytes[from..end], self.limit) {
                return Reply::Gave(Value::text(line));
            }
            self.keep_head(from, end);
            return Reply::Failed(self.too_long(what));
        }
        self.keep_head(from, end);
        Reply::Failed(Failure::new(
            FailureCode::BadInput,
            format!("a line of {what} is not UTF-8"),
        ))
    }

    fn were_let_go(&self, what: &str) -> Box<Failure> {
        Failure::new(
            FailureCode::Limit,
            format!(
                "{what} while no `for` took its lines is more than a text may hold here, {} bytes, and the lines after those were let go",
                self.limit
            ),
        )
    }

    fn too_long(&self, what: &str) -> Box<Failure> {
        Failure::new(
            FailureCode::Limit,
            format!(
                "a line of {what} is longer than a text may be here, {} bytes",
                self.limit
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the lines give, each as a word: the line, `<end>`, a failure's code, or
    /// `<more>` where more must be read.
    fn told(lines: &mut Lines) -> String {
        match lines.next("the test") {
            Some(Reply::Gave(Value::Text(line))) => line.as_str().to_owned(),
            Some(Reply::Ended) => "<end>".to_owned(),
            Some(Reply::Failed(failure)) => format!("<{}>", failure.code.as_str()),
            None => "<more>".to_owned(),
            Some(other) => panic!("{other:?}"),
        }
    }

    fn all(lines: &mut Lines) -> Vec<String> {
        let mut given = Vec::new();
        loop {
            let one = told(lines);
            let over = one == "<end>" || one == "<more>";
            given.push(one);
            if over {
                return given;
            }
        }
    }

    #[test]
    fn lines_are_given_as_the_function_of_the_language_gives_them() {
        let mut lines = Lines::new(100, false);
        lines.feed(b"a\nb\r\n\nc\r");
        assert_eq!(all(&mut lines), ["a", "b", "", "<more>"]);
        lines.end();
        // A carriage return with no line feed after it is of the line.
        assert_eq!(all(&mut lines), ["c\r", "<end>"]);
        assert_eq!(told(&mut lines), "<end>");

        let mut none = Lines::new(100, false);
        none.end();
        assert_eq!(told(&mut none), "<end>");
        let mut ends_with_a_line_end = Lines::new(100, false);
        ends_with_a_line_end.feed(b"a\n");
        ends_with_a_line_end.end();
        assert_eq!(all(&mut ends_with_a_line_end), ["a", "<end>"]);
    }

    #[test]
    fn a_line_comes_whole_however_its_bytes_come() {
        let text = "one\ntwo two\r\n\nthree\nlast";
        for cut in 1..text.len() {
            let mut lines = Lines::new(100, false);
            let mut given = Vec::new();
            for piece in text.as_bytes().chunks(cut) {
                lines.feed(piece);
                given.extend(all(&mut lines).into_iter().filter(|one| one != "<more>"));
            }
            lines.end();
            given.extend(all(&mut lines));
            assert_eq!(
                given,
                ["one", "two two", "", "three", "last", "<end>"],
                "in pieces of {cut}"
            );
        }
    }

    /// Many lines are looked at together, and are given as one by one: also where one of
    /// them is no text or too long, where they come in pieces that are cut anywhere, and
    /// where they are more than are looked at together.
    #[test]
    fn lines_that_are_looked_at_together_are_given_as_each_alone() {
        const LIMIT: usize = 3000;
        let mut state = 7u64;
        let mut next = move |below: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % below
        };
        for replaces in [false, true] {
            for most in [40, 5000, 300_000] {
                let mut bytes = Vec::new();
                let mut told_of = Vec::new();
                for _ in 0..600 {
                    let mut line = match next(40) {
                        0 => "x".repeat(next(LIMIT * 2)),
                        1 => "é中".repeat(next(100)),
                        _ => "a line of text ".repeat(next(8)),
                    }
                    .into_bytes();
                    if next(60) == 0 {
                        line.push(b"\xff\xe4"[next(2)]);
                        line.extend_from_slice(b" after");
                    }
                    told_of.push(match String::from_utf8(line.clone()) {
                        _ if line.len() > LIMIT => "<limit>".to_owned(),
                        Ok(text) => text,
                        Err(_) if replaces => String::from_utf8_lossy(&line).into_owned(),
                        Err(_) => "<bad_input>".to_owned(),
                    });
                    line.extend_from_slice([&b"\n"[..], b"\r\n"][next(2)]);
                    bytes.extend(line);
                }
                let mut lines = Lines::new(LIMIT as u64, replaces);
                let mut given = Vec::new();
                let mut left = bytes.as_slice();
                while !left.is_empty() {
                    let (piece, rest) = left.split_at(left.len().min(1 + next(most)));
                    left = rest;
                    lines.feed(piece);
                    // Not all that is there is taken each time, and what is not is whole.
                    for _ in 0..next(400) {
                        match told(&mut lines) {
                            more if more == "<more>" => break,
                            line => given.push(line),
                        }
                    }
                    if next(20) == 0 && !lines.passing {
                        let held = lines.rest();
                        lines.feed(&held);
                    }
                }
                lines.end();
                given.extend(all(&mut lines));
                assert_eq!(given.pop().as_deref(), Some("<end>"));
                assert_eq!(given.len(), told_of.len());
                for (at, (given, told)) in given.iter().zip(&told_of).enumerate() {
                    assert_eq!(given, told, "the line {at}, in pieces of {most}");
                }
            }
        }
    }

    #[test]
    fn a_line_that_is_no_text_or_too_long_fails_and_the_next_is_given() {
        let mut lines = Lines::new(4, false);
        lines.feed(b"ab\n\xff\xfe\ncd\n12345\nef\n1234\n");
        assert_eq!(
            all(&mut lines),
            ["ab", "<bad_input>", "cd", "<limit>", "ef", "1234", "<more>"]
        );
        // One that is too long before its end is seen fails then, and what follows
        // of it is passed over, in as many pieces as it comes.
        lines.feed(b"123456");
        assert_eq!(told(&mut lines), "<limit>");
        assert_eq!(told(&mut lines), "<more>");
        lines.feed(b"789");
        assert_eq!(told(&mut lines), "<more>");
        lines.feed(b"0\nok\n");
        assert_eq!(all(&mut lines), ["ok", "<more>"]);
        // And one that the source ends inside.
        lines.feed(b"1234567");
        assert_eq!(told(&mut lines), "<limit>");
        lines.end();
        assert_eq!(told(&mut lines), "<end>");
    }

    #[test]
    fn a_line_has_what_is_no_text_replaced_where_it_is_asked_for() {
        let bytes = b"a\xff\xffb\r\na\xe4\xb8b\n\xe4\xb8\xad\n\xe4\xb8\n\xff\xff\xff\xff\nabc\xe4";
        for size in 1..=bytes.len() {
            let mut lines = Lines::new(9, true);
            let mut given = Vec::new();
            for piece in bytes.chunks(size) {
                lines.feed(piece);
                given.extend(all(&mut lines).into_iter().filter(|one| one != "<more>"));
            }
            lines.end();
            given.extend(all(&mut lines));
            // The limit is of the line with what was put in.
            assert_eq!(
                given,
                [
                    "a\u{fffd}\u{fffd}b",
                    "a\u{fffd}b",
                    "中",
                    "\u{fffd}",
                    "<limit>",
                    "abc\u{fffd}",
                    "<end>"
                ],
                "in pieces of {size}"
            );
        }
    }

    #[test]
    fn what_was_not_given_is_handed_over_or_let_go() {
        let mut lines = Lines::new(100, false);
        lines.feed(b"a\nb\nc");
        assert_eq!(told(&mut lines), "a");
        assert_eq!(lines.rest(), b"b\nc");
        assert_eq!(told(&mut lines), "<more>");
        lines.feed(b"d\n");
        assert_eq!(told(&mut lines), "d");
        lines.feed(b"e\nf\n");
        lines.drop_all();
        assert!(lines.has_ended());
        assert_eq!(told(&mut lines), "<end>");
    }

    #[test]
    fn what_was_given_is_not_held() {
        let mut lines = Lines::new(100, false);
        for _ in 0..1000 {
            lines.feed(&[b'x'; 50]);
            lines.feed(b"\n");
            assert_eq!(told(&mut lines).len(), 50);
            assert_eq!(told(&mut lines), "<more>");
        }
        assert!(lines.bytes.capacity() < 1000, "{}", lines.bytes.capacity());
    }
}

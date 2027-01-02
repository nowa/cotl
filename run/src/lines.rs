//! Lines out of bytes as they come: what a `for` over `file.lines`, `script.lines` or
//! `proc.lines` takes, one at a time (RFC 0018, "Terms and invariants").
//!
//! A line ends with a line feed, and a carriage return before that is no part of it,
//! as the function `lines` of the language has it. What stands after the last line
//! feed is a line where it is not empty. Who takes a line may have it with its end, as
//! it came. Only what was read and not yet given is held, so a source of any length is
//! gone through in the room of its longest line.

use cotl_core::{Failure, FailureCode, Fallible, Reply, Value};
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
    /// Where the last of the lines ends that were looked at together, where one of them was
    /// no text: that end is not looked for again for each line before it.
    together: usize,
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
    /// Whether what stands behind a line may be no line: then none is looked at before it is
    /// asked for.
    one_by_one: bool,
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
            together: 0,
            ended: false,
            lost: false,
            passing: false,
            limit,
            replaces,
            one_by_one: false,
            head: Vec::new(),
        }
    }

    /// From here on bytes that are no line may stand behind a line: [`Lines::take`] takes
    /// them.
    pub(crate) fn one_by_one(&mut self) {
        self.takes_back();
        self.one_by_one = true;
    }

    /// Takes what is held behind the line that was given last, as it is and up to so many
    /// bytes. Nothing where more must be read first, or where the source has ended.
    pub(crate) fn take(&mut self, most: u64) -> &[u8] {
        debug_assert!(self.one_by_one, "a line may have been looked at before");
        let from = self.from;
        let held = self.bytes.len() - from;
        self.from += usize::try_from(most).map_or(held, |most| most.min(held));
        self.looked = self.from;
        &self.bytes[from..self.from]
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
            self.together = self.together.saturating_sub(self.from);
            self.from = 0;
            self.given = 0;
        }
        // What was given is let go before more is held: all of it where every line
        // was taken, and otherwise once it is the larger part.
        if self.from == self.bytes.len() {
            self.bytes.clear();
            self.looked = 0;
            self.together = 0;
            self.from = 0;
        } else if self.from > self.bytes.len() / 2 {
            self.bytes.drain(..self.from);
            self.looked -= self.from;
            self.together = self.together.saturating_sub(self.from);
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
        self.together = 0;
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
        self.together = 0;
    }

    /// Takes the whole lines that are held, up to the first that is no text and some at the
    /// most. Whether there was one.
    fn looks_ahead(&mut self) -> bool {
        if self.passing || self.one_by_one {
            return false;
        }
        let end_in = |bytes: &[u8]| bytes.iter().rposition(|byte| *byte == b'\n');
        let end = if self.together > self.from {
            self.together
        } else {
            let until = self.bytes.len().min(self.from + AHEAD);
            if self.looked >= until {
                return false;
            }
            let Some(last) = end_in(&self.bytes[self.looked..until]) else {
                self.looked = until;
                return false;
            };
            self.looked + last + 1
        };
        if self.moves_ahead(end) {
            return true;
        }
        let lines = &self.bytes[self.from..end];
        let lines = match std::str::from_utf8(lines) {
            Ok(lines) => lines,
            Err(error) => {
                self.together = end;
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
                self.together = 0;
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
    /// before any of these is known. `what` names the source in a message, and with
    /// `ends` the line has its line end, which counts for the limit then.
    pub(crate) fn next(&mut self, what: &str, ends: bool) -> Option<Reply> {
        if self.given < self.ready.len() || self.looks_ahead() {
            return Some(self.ready_line(what, ends));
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
            let whole = end + usize::from(ends);
            if (whole - from) as u64 > self.limit {
                self.keep_head(from, end);
                return Some(Reply::Failed(self.too_long(what)));
            }
            let is_return = !ends && self.bytes[from..end].last() == Some(&b'\r');
            return Some(self.as_text(from, whole - usize::from(is_return), what));
        }
    }

    /// The next of the lines that were found to be a text.
    fn ready_line(&mut self, what: &str, ends: bool) -> Reply {
        if ends {
            return self.ready_whole(what);
        }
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

    /// The same with its line end.
    fn ready_whole(&mut self, what: &str) -> Reply {
        let rest = &self.ready[self.given..];
        let line = rest.split_inclusive('\n').next().unwrap_or(rest);
        self.given += line.len();
        if line.len() as u64 > self.limit {
            let end = line.strip_suffix('\n').unwrap_or(line);
            self.head = end.as_bytes()[..end.len().min(HEAD)].to_vec();
            return Reply::Failed(self.too_long(what));
        }
        Reply::Gave(Value::text(line))
    }

    /// All that was read and not given, as one text with its line ends. It fails where a
    /// part of it was let go, where it is longer than a text may be, and where it is no
    /// text. After it nothing is held, and no line is given any more.
    pub(crate) fn whole(&mut self, what: &str) -> Fallible<String> {
        let let_go = self.lost || self.passing;
        let rest = self.rest();
        self.drop_all();
        if let_go || rest.len() as u64 > self.limit {
            return Err(self.were_let_go(what));
        }
        if self.replaces {
            return replaced(&rest, self.limit).ok_or_else(|| self.were_let_go(what));
        }
        String::from_utf8(rest).map_err(|_| {
            let message = format!("{what} is not UTF-8");
            let mut failure = Failure::new(FailureCode::Other("not_text".into()), message);
            failure.is_final = true;
            failure
        })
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
        shown(lines.next("the test", false))
    }

    fn shown(next: Option<Reply>) -> String {
        match next {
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

    /// Where the lines are no text and the next end of a line is far, no line looks for that
    /// end anew: a log of such lines is gone through in time in proportion to its bytes.
    #[test]
    fn lines_that_are_no_text_are_not_looked_through_for_each_of_them() {
        const EACH: usize = 1 << 15;
        let mut piece = b"\xff\n".repeat(EACH);
        piece.extend(vec![b'x'; AHEAD - 1]);
        piece.push(b'\n');
        let mut lines = Lines::new(1 << 20, true);
        let began = std::time::Instant::now();
        let mut count = 0;
        for _ in 0..8 {
            lines.feed(&piece);
            count += all(&mut lines).len() - 1;
        }
        assert_eq!(count, 8 * (EACH + 1));
        // It is a small part of a second, and was half a minute.
        assert!(began.elapsed().as_secs() < 10, "{:?}", began.elapsed());
    }

    /// An end that was found beyond a line which is no text counts for the bytes that are
    /// held then, and not for those that stand there after some were let go.
    #[test]
    fn an_end_that_was_found_ahead_goes_with_its_bytes() {
        let begun = || {
            let mut lines = Lines::new(4, false);
            lines.feed(b"\xff\n1\n2\n3\n");
            assert_eq!(told(&mut lines), "<bad_input>");
            lines
        };
        let mut lines = begun();
        assert!(!lines.keep());
        assert_eq!([(); 3].map(|()| told(&mut lines)), ["1", "2", "<limit>"]);
        let mut lines = begun();
        lines.drop_all();
        assert_eq!(all(&mut lines), ["<end>"]);
        let mut lines = begun();
        assert_eq!(lines.rest(), b"1\n2\n3\n");
        lines.feed(b"a\nb");
        assert_eq!(all(&mut lines), ["a", "<more>"]);
        // All of them were taken, and other bytes stand in their place.
        let mut lines = Lines::new(100, false);
        lines.feed(b"\xff\n1\n\xff\n");
        assert_eq!(
            all(&mut lines),
            ["<bad_input>", "1", "<bad_input>", "<more>"]
        );
        lines.feed(b"ab");
        assert_eq!(told(&mut lines), "<more>");
        lines.feed(b"c\nd\n");
        assert_eq!(all(&mut lines), ["abc", "d", "<more>"]);
        // The line before it was given with its room, and what is behind it is no line yet.
        let mut lines = Lines::new(100, false);
        lines.feed(b"\xff\xff\n1\n");
        assert_eq!(told(&mut lines), "<bad_input>");
        lines.feed(b"ab");
        assert_eq!(all(&mut lines), ["1", "<more>"]);
    }

    /// With their ends the lines are the text, however its bytes come, and a `for` that
    /// takes them so goes on where one without them left.
    #[test]
    fn the_lines_with_their_ends_are_the_text() {
        let text = "a\nb\r\n\nc\r\rd\n\r\n中\r";
        let apart = ["a\n", "b\r\n", "\n", "c\r\rd\n", "\r\n", "中\r"];
        for size in 1..=text.len() {
            for without in 0..=2 {
                let mut lines = Lines::new(100, false);
                let mut given = Vec::new();
                let mut take = |lines: &mut Lines| {
                    loop {
                        let ends = given.len() >= without;
                        match shown(lines.next("the test", ends)).as_str() {
                            "<more>" | "<end>" => return,
                            line => given.push(line.to_owned()),
                        }
                    }
                };
                for piece in text.as_bytes().chunks(size) {
                    lines.feed(piece);
                    take(&mut lines);
                }
                lines.end();
                take(&mut lines);
                let mut wanted = apart.map(str::to_owned);
                for line in &mut wanted[..without] {
                    *line = line.trim_end_matches(['\r', '\n']).to_owned();
                }
                assert_eq!(given, wanted, "in pieces of {size}, {without} without");
            }
        }
        // The limit is of the line with its end, and the next line is whole.
        for (ends, wanted) in [
            (false, ["1234", "123", "<limit>", "ok", "<end>"]),
            (true, ["<limit>", "<limit>", "<limit>", "ok\n", "<end>"]),
        ] {
            let mut lines = Lines::new(4, false);
            lines.feed(b"1234\n123\r\n1234\r\nok\n");
            lines.end();
            let given = wanted.map(|_| shown(lines.next("the test", ends)));
            assert_eq!(given, wanted, "{ends}");
        }
        // And so of a line that is looked at alone, since it is no text.
        for (ends, wanted) in [(false, "<bad_input>"), (true, "<limit>")] {
            let mut lines = Lines::new(4, false);
            lines.feed(b"123\xff\n");
            assert_eq!(shown(lines.next("the test", ends)), wanted, "{ends}");
        }
        // U+FFFD stands for each byte that is no text, and the end is as it came.
        let mut lines = Lines::new(100, true);
        lines.feed(b"a\xff\r\n\xe4\xb8\n\xff");
        lines.end();
        for wanted in ["a\u{fffd}\r\n", "\u{fffd}\n", "\u{fffd}", "<end>"] {
            assert_eq!(shown(lines.next("the test", true)), wanted);
        }
    }

    /// What `whole` gives: the text, or the code of the failure.
    fn whole(lines: &mut Lines) -> String {
        match lines.whole("the test") {
            Ok(text) => text,
            Err(failure) => format!("<{}>", failure.code.as_str()),
        }
    }

    #[test]
    fn what_was_not_given_is_one_text_or_a_failure_and_never_a_part() {
        let mut lines = Lines::new(8, false);
        lines.feed(b"a\nb\r\nc");
        assert_eq!(told(&mut lines), "a");
        // A line of which a part came is in it, and after it there is none.
        assert_eq!(whole(&mut lines), "b\r\nc");
        assert_eq!(told(&mut lines), "<end>");
        assert_eq!(whole(&mut lines), "");
        // As much as a text may hold, and more.
        for (bytes, wanted) in [
            (&b"12345678"[..], "12345678"),
            (b"123456789", "<limit>"),
            (b"1\n2\n3\n4\n5", "<limit>"),
            (b"ab\xff", "<not_text>"),
        ] {
            let mut lines = Lines::new(8, false);
            lines.feed(bytes);
            assert_eq!(whole(&mut lines), wanted, "{bytes:?}");
        }
        // Lines were let go while nobody took them: what is kept is a part.
        let mut lines = Lines::new(8, false);
        lines.feed(b"1\n2\n3\n4\n5\n");
        assert!(!lines.keep());
        assert_eq!(told(&mut lines), "1");
        assert_eq!(whole(&mut lines), "<limit>");
        // And so of a line that was too long and is not at its end.
        let mut lines = Lines::new(4, false);
        lines.feed(b"123456");
        assert_eq!(told(&mut lines), "<limit>");
        lines.feed(b"78");
        assert_eq!(whole(&mut lines), "<limit>");
        // What is put in for bytes that are no text is counted.
        for (bytes, wanted) in [(&b"a\xffbc"[..], "a\u{fffd}bc"), (b"a\xffbcde", "<limit>")] {
            let mut lines = Lines::new(6, true);
            lines.feed(bytes);
            assert_eq!(whole(&mut lines), wanted);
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

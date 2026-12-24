//! A message on a stream: a header and a body, as the base protocol has it.

use std::io::{self, BufRead, Read, Write};

/// The most bytes of the body of a message that is read.
pub const MOST: u64 = 16 << 20;

/// The most bytes of one line of a header that are read at a time.
const LINE: u64 = 8 << 10;

/// What stood on a stream where a message was looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The body of a message.
    Body(Vec<u8>),
    /// A body of so many bytes, more than [`MOST`], which was read and dropped.
    TooLong(u64),
    /// A header that says no length: what follows it is no message.
    NoLength,
}

/// The number that a field of the length says: digits of ASCII with spaces or tabs
/// around them, and nothing else. A sign is no part of it, and no digit at all is
/// no number, which the reading of the digits says.
fn length_of(value: &str) -> Option<u64> {
    let digits = value.trim_matches([' ', '\t']);
    let written = digits.bytes().all(|byte| byte.is_ascii_digit());
    written.then(|| digits.parse().ok()).flatten()
}

/// What stands after the colon of a line that is a field of the length: one whose name
/// is `Content-Length`, in letters of either case, with spaces or tabs around it.
fn length_field(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    let (name, value) = line.split_once(':')?;
    let named = name
        .trim_matches([' ', '\t'])
        .eq_ignore_ascii_case("content-length");
    named.then(|| value.to_owned())
}

/// Whether a line may be a field of the length, by its beginning: it is one, or the
/// name is not whole there and is `Content-Length` as far as it goes. A line of spaces
/// alone is so too, since the name may stand behind them.
fn may_be_length_field(beginning: &[u8]) -> bool {
    if beginning.contains(&b':') {
        return length_field(beginning).is_some();
    }
    let line = String::from_utf8_lossy(beginning);
    let name = line.trim_matches([' ', '\t']).to_ascii_lowercase();
    "content-length".starts_with(&name)
}

/// Reads one message from a stream: the fields of its header, of which
/// `Content-Length` is the one that counts, an empty line, and that many bytes.
/// Nothing at the end of the stream, also where it ends inside a message.
///
/// A line ends with a line feed, and one carriage return before it is of its end.
/// A header says a length where each `Content-Length` of it says the same number:
/// one that is no number, or two that differ, and the header says none. A line that
/// is longer than is read at a time is a field that is passed over, and where it may be
/// a `Content-Length`, it is one that is no number.
pub fn framed(input: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut length: Option<u64> = None;
    // Whether a field of the length said no number, or another one than the first.
    let mut unsure = false;
    let mut fields = 0usize;
    let mut line = Vec::new();
    // Whether what is read next is the rest of a line that is longer than is read at
    // a time. Such a line is a field that is passed over.
    let mut rest = false;
    loop {
        line.clear();
        if input.by_ref().take(LINE).read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        let whole = line.last() == Some(&b'\n');
        if std::mem::replace(&mut rest, !whole) {
            continue;
        }
        if !whole {
            // The beginning of a line that is longer than is read at a time.
            fields += 1;
            unsure |= may_be_length_field(&line);
            continue;
        }
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.is_empty() {
            // An empty line before any field is passed over.
            if fields == 0 {
                continue;
            }
            break;
        }
        fields += 1;
        if let Some(value) = length_field(&line) {
            match (length_of(&value), length) {
                (Some(said), None) => length = Some(said),
                (Some(said), Some(first)) if said == first => {}
                _ => unsure = true,
            }
        }
    }
    match length.filter(|_| !unsure) {
        None => Ok(Some(Frame::NoLength)),
        Some(length) if length > MOST => {
            let dropped = io::copy(&mut input.by_ref().take(length), &mut io::sink())?;
            Ok((dropped == length).then_some(Frame::TooLong(length)))
        }
        Some(length) => {
            let mut body = Vec::new();
            input.by_ref().take(length).read_to_end(&mut body)?;
            Ok((body.len() as u64 == length).then_some(Frame::Body(body)))
        }
    }
}

/// Writes one message: its header and its body.
pub fn frame(out: &mut impl Write, body: &str) -> io::Result<()> {
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(mut input: &[u8]) -> Vec<Frame> {
        let mut frames = Vec::new();
        while let Some(frame) = framed(&mut input).expect("a slice gives no error") {
            frames.push(frame);
        }
        frames
    }

    #[test]
    fn a_message_is_a_header_and_a_body() {
        let body = |text: &str| Frame::Body(text.as_bytes().to_vec());
        assert_eq!(
            all(b"Content-Length: 2\r\n\r\n{}content-length:3\r\nContent-Type: x\r\n\r\n[1]"),
            [body("{}"), body("[1]")]
        );
        // A line feed alone ends a line as well, and empty lines before a header are
        // passed over.
        assert_eq!(all(b"\r\n\nContent-Length: 1\n\n7"), [body("7")]);
        // What is written is read back.
        let mut written = Vec::new();
        frame(&mut written, "{\"a\": \"é\"}").unwrap();
        assert_eq!(all(&written), [body("{\"a\": \"é\"}")]);
    }

    #[test]
    fn what_is_no_message_does_not_end_the_reading() {
        let body = |text: &str| Frame::Body(text.as_bytes().to_vec());
        // A header without a length, and one whose length is no number.
        assert_eq!(
            all(b"Content-Type: x\r\n\r\nContent-Length: two\r\n\r\nContent-Length: 1\r\n\r\n1"),
            [Frame::NoLength, Frame::NoLength, body("1")]
        );
        // A line of a header that is longer than is read at a time is no field.
        let mut long = vec![b'x'; 3 * LINE as usize];
        long.extend_from_slice(b"\r\nContent-Length: 1\r\n\r\n1");
        assert_eq!(all(&long), [body("1")]);
        // A body that is too long is read and dropped, and the next message is read.
        let mut input = format!("Content-Length: {}\r\n\r\n", MOST + 1).into_bytes();
        input.extend(std::iter::repeat_n(b' ', MOST as usize + 1));
        input.extend_from_slice(b"Content-Length: 1\r\n\r\n1");
        assert_eq!(all(&input), [Frame::TooLong(MOST + 1), body("1")]);
        // The end of the stream inside a message is the end.
        assert_eq!(all(b"Content-Length: 5\r\n\r\n123"), []);
        assert_eq!(all(b"Content-Length: 5\r\n"), []);
        assert_eq!(
            all(b"Content-Length: 99999999999999999999\r\n\r\n"),
            [Frame::NoLength]
        );
        assert_eq!(all(b"Content-Length: 18446744073709551615\r\n\r\nabc"), []);
    }

    #[test]
    fn a_line_of_a_header_ends_with_a_line_feed_and_one_carriage_return() {
        let body = |text: &str| Frame::Body(text.as_bytes().to_vec());
        // Two carriage returns before a line feed are no empty line: the header
        // goes on, and its end is the empty line after.
        assert_eq!(
            all(b"Content-Length: 1\r\n\r\r\nContent-Type: x\r\n\r\n7"),
            [body("7")]
        );
        // Carriage returns as far as is read at a time, with no line feed, are a
        // long line and no empty one.
        let mut long = b"Content-Length: 1\r\n".to_vec();
        long.extend(std::iter::repeat_n(b'\r', LINE as usize));
        long.extend_from_slice(b"\r\n\r\n7");
        assert_eq!(all(&long), [body("7")]);
        // A line feed as the first byte after what is read at a time ends the long
        // line, and is no empty line of its own.
        let mut long = b"Content-Length: 1\r\n".to_vec();
        long.extend(std::iter::repeat_n(b'x', LINE as usize));
        long.extend_from_slice(b"\n\r\n7");
        assert_eq!(all(&long), [body("7")]);
        // A long line is a field: the empty line after it ends a header, which says
        // no length.
        let mut long = vec![b'x'; LINE as usize];
        long.extend_from_slice(b"\r\n\r\nContent-Length: 1\r\n\r\n1");
        assert_eq!(all(&long), [Frame::NoLength, body("1")]);
        // And it is passed over, also where it begins as a length does.
        let mut long = b"Content-Length: 1".to_vec();
        long.extend(std::iter::repeat_n(b' ', LINE as usize));
        long.extend_from_slice(b"\r\n\r\nContent-Length: 1\r\n\r\n1");
        assert_eq!(all(&long), [Frame::NoLength, body("1")]);
        // Beside a length that is a number it is one that is none, as a short line is:
        // the two may differ, and the header says no length.
        let mut long = b"Content-Length: 1".to_vec();
        long.extend(std::iter::repeat_n(b' ', LINE as usize));
        long.extend_from_slice(b"\r\nContent-Length: 2\r\n\r\nContent-Length: 1\r\n\r\n1");
        assert_eq!(all(&long), [Frame::NoLength, body("1")]);
        // So it is where the line is cut before its colon: in the spaces before the
        // name, within the name, and in the spaces after it.
        for before in [
            " ".repeat(LINE as usize) + "Content-Length",
            "\t".repeat(LINE as usize - 7) + "content-length",
            " ".repeat(LINE as usize - 14) + "Content-Length",
            "Content-Length".to_owned() + &" ".repeat(LINE as usize),
        ] {
            let long =
                format!("{before}: 1\r\nContent-Length: 2\r\n\r\nContent-Length: 1\r\n\r\n1");
            assert_eq!(all(long.as_bytes()), [Frame::NoLength, body("1")]);
        }
        // Another name is passed over, also one that begins so.
        for name in ["Content-Lengths", "Content-Type", "x"] {
            let long = format!(
                "{name}{}: 1\r\nContent-Length: 1\r\n\r\n7",
                " ".repeat(LINE as usize)
            );
            assert_eq!(all(long.as_bytes()), [body("7")], "{name}");
        }
    }

    #[test]
    fn a_header_says_a_length_where_each_of_its_lengths_is_the_same_number() {
        let body = |text: &str| Frame::Body(text.as_bytes().to_vec());
        let next = b"Content-Length: 1\r\n\r\n1";
        let then = |header: &str| {
            let mut input = header.as_bytes().to_vec();
            input.extend_from_slice(next);
            all(&input)
        };
        // Spaces and tabs around the digits, and the same number twice.
        assert_eq!(
            then("Content-Length:\t 1 \t\r\n\r\n7"),
            [body("7"), body("1")]
        );
        assert_eq!(
            then("Content-Length: 1\r\ncontent-length: 01\r\n\r\n7"),
            [body("7"), body("1")]
        );
        // They stand around the name of a field as well, and no other white space does.
        assert_eq!(
            then("\tContent-Length : 1\r\n\r\n7"),
            [body("7"), body("1")]
        );
        for before in ["\u{a0}", "\u{b}", "\r"] {
            assert_eq!(
                then(&format!("{before}Content-Length: 1\r\n\r\n")),
                [Frame::NoLength, body("1")],
                "{before:?}"
            );
        }
        // A sign, a letter, nothing, a space inside, and a digit that is not of
        // ASCII are no number.
        for value in ["+1", "-1", "1x", "0x1", "", " ", "1 0", "１", "\u{a0}1"] {
            assert_eq!(
                then(&format!("Content-Length:{value}\r\n\r\n")),
                [Frame::NoLength, body("1")],
                "{value:?}"
            );
        }
        // One that is no number beside one that is, before it and after it, and two
        // numbers that differ.
        for lengths in [["two", "1"], ["1", "two"], ["1", "2"], ["2", "1"]] {
            let header = format!(
                "Content-Length: {}\r\nContent-Length: {}\r\n\r\n",
                lengths[0], lengths[1]
            );
            assert_eq!(then(&header), [Frame::NoLength, body("1")], "{lengths:?}");
        }
    }
}

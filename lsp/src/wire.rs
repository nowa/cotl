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

/// Reads one message from a stream: the fields of its header, of which
/// `Content-Length` is the one that counts, an empty line, and that many bytes.
/// Nothing at the end of the stream, also where it ends inside a message.
pub fn framed(input: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut length: Option<u64> = None;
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
        while matches!(line.last(), Some(b'\n' | b'\r')) {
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
        if !whole {
            continue;
        }
        let field = String::from_utf8_lossy(&line);
        if let Some((name, value)) = field.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    match length {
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
}

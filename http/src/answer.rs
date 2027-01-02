//! An answer, read as its bytes come.

use std::fmt;

use crate::request::is_of_name;

/// The most bytes that the heads of an answer have together, with what stands behind a body
/// that comes in chunks.
pub const HEADS: usize = 256 * 1024;

/// The most bytes of the line before a chunk. It has a number, and what nobody here reads.
pub(crate) const CHUNK_LINE: usize = 4 * 1024;

/// What was asked. It decides whether a body comes with the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Asked {
    /// A request whose answer has a body, as `GET`, `POST` or `DELETE`.
    Get,
    /// `HEAD`: the answer has the head alone, whatever that says of a length.
    Head,
    /// `CONNECT`: behind the head of an answer that says yes, the bytes are those of the host
    /// that was asked for.
    Connect,
}

/// The head of an answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Answer {
    /// The status, from 200 on. One below is passed over, and the answer behind it is read.
    pub status: u16,
    /// The headers, in their order.
    pub headers: Vec<Header>,
}

/// A header of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Header {
    /// The name, in small letters.
    pub name: String,
    /// The value, without the white space around it. It is no text by rule.
    pub value: Vec<u8>,
}

/// What a use of [`Reader::read`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// All bytes are read, and more must come.
    More,
    /// The head is there.
    Head(Answer),
    /// Bytes of the body. There is one at least.
    Body(&'a [u8]),
    /// The answer has ended. What stands behind it is no part of it.
    End,
}

/// Why an answer is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Wrong {
    /// It does not begin as an answer of HTTP/1.1 does.
    Start,
    /// A header cannot be read.
    Header,
    /// The heads are longer than [`HEADS`].
    Heads,
    /// It does not say how long it is, or in two ways.
    Length,
    /// A chunk does not begin or end as it must.
    Chunk,
    /// It goes over to another protocol, which nobody asked for.
    Switched,
    /// The connection ended before the answer did.
    Cut,
}

impl fmt::Display for Wrong {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::Start => "the answer is not HTTP/1.1",
            Self::Header => "the answer has a header that cannot be read",
            Self::Heads => "the headers of the answer have more than 256 KiB",
            Self::Length => "the answer does not say its length, or in two ways",
            Self::Chunk => "the answer has a chunk that cannot be read",
            Self::Switched => "the answer goes over to another protocol",
            Self::Cut => "the connection ended before the answer did",
        })
    }
}

impl std::error::Error for Wrong {}

/// Reads one answer.
#[derive(Debug)]
pub struct Reader {
    asked: Asked,
    at: At,
    /// A line of which the end has not come.
    line: Vec<u8>,
    /// How many bytes of the heads may still come.
    room: usize,
    answer: Answer,
    /// Whether the answer is of HTTP/1.1, and not of 1.0.
    is_one_one: bool,
    stays_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Start,
    Headers,
    /// The head has been given, and nothing comes behind it.
    Nothing,
    /// As many bytes of the body are still to come.
    Bytes(u64),
    /// The body goes on to the end of the connection.
    Open,
    /// The line before a chunk.
    Size,
    Chunk(u64),
    /// The line end behind a chunk.
    Behind,
    /// The headers behind the last chunk.
    Trailer,
    Ended,
}

impl Reader {
    /// A reader of the answer to one request.
    #[must_use]
    pub fn new(asked: Asked) -> Self {
        Self {
            asked,
            at: At::Start,
            line: Vec::new(),
            room: HEADS,
            answer: Answer::default(),
            is_one_one: false,
            stays_open: false,
        }
    }

    /// Whether the connection may be used for another request: the answer has ended, and the
    /// other side has not said that it closes the connection.
    #[must_use]
    pub fn stays_open(&self) -> bool {
        self.stays_open && self.at == At::Ended
    }

    /// Reads on in `bytes`, which are those that came and have not been read. It gives how
    /// many of them it has read, and what it found.
    ///
    /// # Errors
    ///
    /// Why the answer is not taken. Nothing more of it is to be read then.
    pub fn read<'a>(&mut self, bytes: &'a [u8]) -> Result<(usize, Part<'a>), Wrong> {
        let mut read = 0;
        loop {
            let rest = &bytes[read..];
            match self.at {
                At::Nothing | At::Bytes(0) | At::Ended => {
                    self.at = At::Ended;
                    return Ok((read, Part::End));
                }
                _ if rest.is_empty() => return Ok((read, Part::More)),
                At::Bytes(left) => {
                    let (part, left) = first(rest, left);
                    self.at = At::Bytes(left);
                    return Ok((read + part.len(), Part::Body(part)));
                }
                At::Chunk(left) => {
                    let (part, left) = first(rest, left);
                    self.at = if left == 0 {
                        At::Behind
                    } else {
                        At::Chunk(left)
                    };
                    return Ok((read + part.len(), Part::Body(part)));
                }
                At::Open => return Ok((bytes.len(), Part::Body(rest))),
                At::Start | At::Headers | At::Size | At::Behind | At::Trailer => {
                    let end = rest.iter().position(|byte| *byte == b'\n');
                    let of_line = &rest[..end.map_or(rest.len(), |end| end + 1)];
                    read += of_line.len();
                    self.room_for(of_line.len())?;
                    self.line.extend_from_slice(of_line);
                    if end.is_none() {
                        return Ok((read, Part::More));
                    }
                    let line = std::mem::take(&mut self.line);
                    let given = self.line(&line)?;
                    // The next line goes into the same memory.
                    self.line = line;
                    self.line.clear();
                    if let Some(answer) = given {
                        return Ok((read, Part::Head(answer)));
                    }
                }
            }
        }
    }

    /// Takes note that the connection has ended, once all its bytes are read.
    ///
    /// # Errors
    ///
    /// [`Wrong::Cut`] where more of the answer had to come.
    pub fn closed(&mut self) -> Result<(), Wrong> {
        self.stays_open = false;
        match self.at {
            At::Nothing | At::Bytes(0) | At::Open | At::Ended => {
                self.at = At::Ended;
                Ok(())
            }
            _ => Err(Wrong::Cut),
        }
    }

    /// Counts bytes that are no body.
    fn room_for(&mut self, count: usize) -> Result<(), Wrong> {
        if matches!(self.at, At::Size | At::Behind) {
            // A long body has many chunks, so these lines have a bound each.
            return match self.line.len() + count <= CHUNK_LINE {
                true => Ok(()),
                false => Err(Wrong::Chunk),
            };
        }
        self.room = self.room.checked_sub(count).ok_or(Wrong::Heads)?;
        Ok(())
    }

    /// Reads a line, with its line end. What it gives is the head, where the line ends that.
    fn line(&mut self, line: &[u8]) -> Result<Option<Answer>, Wrong> {
        let line = &line[..line.len() - 1];
        let (line, has_return) = match line.strip_suffix(b"\r") {
            Some(line) => (line, true),
            None => (line, false),
        };
        match self.at {
            At::Size | At::Behind if !has_return => return Err(Wrong::Chunk),
            At::Size => {
                let size = size_of(line).ok_or(Wrong::Chunk)?;
                self.at = if size == 0 {
                    At::Trailer
                } else {
                    At::Chunk(size)
                };
            }
            At::Behind if line.is_empty() => self.at = At::Size,
            At::Behind => return Err(Wrong::Chunk),
            _ if line.iter().any(|byte| matches!(byte, b'\r' | 0)) => {
                let is_start = self.at == At::Start;
                return Err(if is_start {
                    Wrong::Start
                } else {
                    Wrong::Header
                });
            }
            At::Start => {
                let (status, is_one_one) = started(line).ok_or(Wrong::Start)?;
                self.answer = Answer {
                    status,
                    headers: Vec::new(),
                };
                self.is_one_one = is_one_one;
                self.at = At::Headers;
            }
            // Nobody is told of these, so they are not read.
            At::Trailer if line.is_empty() => self.at = At::Ended,
            At::Trailer => {}
            _ if line.is_empty() => return self.head_ended(),
            _ => self.header(line)?,
        }
        Ok(None)
    }

    fn header(&mut self, line: &[u8]) -> Result<(), Wrong> {
        // A line that begins with white space goes on with the header before it.
        if matches!(line[0], b' ' | b'\t') {
            let before = self.answer.headers.last_mut().ok_or(Wrong::Header)?;
            let more = line.trim_ascii();
            if !before.value.is_empty() && !more.is_empty() {
                before.value.push(b' ');
            }
            before.value.extend_from_slice(more);
            return Ok(());
        }
        let colon = line
            .iter()
            .position(|byte| *byte == b':')
            .ok_or(Wrong::Header)?;
        let (name, value) = (&line[..colon], &line[colon + 1..]);
        if name.is_empty() || !name.iter().copied().all(is_of_name) {
            return Err(Wrong::Header);
        }
        self.answer.headers.push(Header {
            name: String::from_utf8_lossy(name).to_ascii_lowercase(),
            value: value.trim_ascii().to_vec(),
        });
        Ok(())
    }

    /// The head has ended: what comes behind it follows from it.
    fn head_ended(&mut self) -> Result<Option<Answer>, Wrong> {
        let answer = std::mem::take(&mut self.answer);
        match answer.status {
            101 => return Err(Wrong::Switched),
            // The answer itself comes behind this one.
            100..200 => {
                self.at = At::Start;
                return Ok(None);
            }
            _ => {}
        }
        let says = |name: &str, word: &str| {
            let of_name = answer.headers.iter().filter(|header| header.name == name);
            let mut words = of_name.flat_map(|header| header.value.split(|byte| *byte == b','));
            words.any(|one| one.trim_ascii().eq_ignore_ascii_case(word.as_bytes()))
        };
        self.stays_open = match self.is_one_one {
            true => !says("connection", "close"),
            false => says("connection", "keep-alive"),
        };
        let is_tunnel = self.asked == Asked::Connect && (200..300).contains(&answer.status);
        self.at = if is_tunnel || self.asked == Asked::Head || matches!(answer.status, 204 | 304) {
            At::Nothing
        } else {
            let mut of_coding = answer
                .headers
                .iter()
                .filter(|one| one.name == "transfer-encoding");
            let length = length_of(&answer.headers)?;
            match (of_coding.next(), length) {
                (None, Some(length)) => At::Bytes(length),
                (None, None) => At::Open,
                (Some(coding), None)
                    if coding.value.eq_ignore_ascii_case(b"chunked")
                        && of_coding.next().is_none() =>
                {
                    // An answer of 1.0 has no chunks. One that says so may have been passed on
                    // by a program that does not know them, and nothing is asked behind it.
                    self.stays_open &= self.is_one_one;
                    At::Size
                }
                _ => return Err(Wrong::Length),
            }
        };
        Ok(Some(answer))
    }
}

/// The first of some bytes, at most `left`, and how many are left then.
pub(crate) fn first(bytes: &[u8], left: u64) -> (&[u8], u64) {
    let count = usize::try_from(left).map_or(bytes.len(), |left| left.min(bytes.len()));
    (&bytes[..count], left - count as u64)
}

/// The status of an answer, and whether it is of HTTP/1.1.
fn started(line: &[u8]) -> Option<(u16, bool)> {
    let behind = line.strip_prefix(b"HTTP/1.")?;
    let [minor @ b'0'..=b'9', b' ', status @ ..] = behind else {
        return None;
    };
    let (status, reason) = status.split_at_checked(3)?;
    // The reason is for nobody.
    if !reason.is_empty() && reason[0] != b' ' {
        return None;
    }
    let status = u16::try_from(number(status, 10)?).ok()?;
    (status >= 100).then_some((status, *minor != b'0'))
}

/// The length that the headers say. It may stand there twice where it is the same.
fn length_of(headers: &[Header]) -> Result<Option<u64>, Wrong> {
    let mut length = None;
    for header in headers
        .iter()
        .filter(|header| header.name == "content-length")
    {
        for one in header.value.split(|byte| *byte == b',') {
            let one = number(one.trim_ascii(), 10).ok_or(Wrong::Length)?;
            if length.replace(one).is_some_and(|before| before != one) {
                return Err(Wrong::Length);
            }
        }
    }
    Ok(length)
}

/// The size of a chunk. What stands behind a `;` is for nobody.
fn size_of(line: &[u8]) -> Option<u64> {
    let size = line.split(|byte| *byte == b';').next()?;
    number(size.trim_ascii_end(), 16)
}

/// A number of digits alone.
pub(crate) fn number(digits: &[u8], radix: u32) -> Option<u64> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0_u64, |number, byte| {
        let digit = char::from(*byte).to_digit(radix)?;
        number.checked_mul(radix.into())?.checked_add(digit.into())
    })
}

#[cfg(test)]
mod tests;

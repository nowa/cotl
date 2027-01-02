//! The side of HTTP/1.1 that is asked: the head of a request and its body as their bytes come,
//! and the head of the answer.
//!
//! A request goes through other programs before it is here, as a reverse proxy that lets some
//! pass and not others. What two programs could read in two ways is refused for this, and
//! never guessed at.

use std::fmt;

use crate::answer::{CHUNK_LINE, Header, first, number};
use crate::request::{Unfit, is_name, is_of_name, is_value};

/// The head of a request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Head {
    /// The method, as it was written: `GET`.
    pub method: String,
    /// What is asked for, as it was written. It has visible characters of ASCII alone.
    pub target: String,
    /// Whether the request is of HTTP/1.1, and not of 1.0.
    pub is_one_one: bool,
    /// The headers, in their order.
    pub headers: Vec<Header>,
    /// What comes behind the head.
    pub body: Body,
    /// Whether the client waits for `100 Continue` before it sends the body.
    pub waits: bool,
    /// Whether the client lets the connection be used for another request.
    pub stays_open: bool,
}

/// What comes behind the head of a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Nothing.
    #[default]
    None,
    /// So many bytes, one at least.
    Bytes(u64),
    /// Chunks, each of which says its length.
    Chunks,
}

/// What a use of [`Reader::read`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// All bytes are read, and more must come.
    More,
    /// The head is there.
    Head(Head),
    /// Bytes of the body. There is one at least.
    Body(&'a [u8]),
    /// The request has ended. What stands behind it is the next one.
    End,
}

/// Why a request is not taken. Where the next one begins is not known then, so the connection
/// is of no more use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Wrong {
    /// Its first line is none of a request.
    Start,
    /// It is of another version than HTTP/1.
    Version,
    /// A header cannot be read, or goes on in a second line.
    Header,
    /// The head is longer than was said to [`Reader::new`].
    Long,
    /// A request of HTTP/1.1 names no host, one names two, or one that is none.
    Host,
    /// It says its length in two ways, or in one that is none.
    Length,
    /// A chunk does not begin or end as it must.
    Chunk,
}

impl Wrong {
    /// The status of the answer that says so.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::Long => 431,
            Self::Version => 505,
            _ => 400,
        }
    }
}

impl fmt::Display for Wrong {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::Start => "the first line is none of a request",
            Self::Version => "the request is not HTTP/1.1",
            Self::Header => "the request has a header that cannot be read",
            Self::Long => "the head of the request is too long",
            Self::Host => "the request does not name one host",
            Self::Length => "the request says its length in two ways, or in one that is none",
            Self::Chunk => "the request has a chunk that cannot be read",
        })
    }
}

impl std::error::Error for Wrong {}

/// Reads the requests of one connection, one behind another.
#[derive(Debug)]
pub struct Reader {
    at: At,
    /// A line of which the end has not come.
    line: Vec<u8>,
    /// The most bytes of a head.
    most: usize,
    /// How many of them may still come, and behind a body in chunks how many of the headers
    /// that stand there.
    room: usize,
    head: Head,
    /// Whether an empty line stood before the request.
    was_empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Start,
    Headers,
    /// As many bytes of the body are still to come.
    Bytes(u64),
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
    /// A reader of the requests of a connection, whose heads have at most so many bytes each.
    #[must_use]
    pub fn new(most: usize) -> Self {
        Self {
            at: At::Start,
            line: Vec::new(),
            most,
            room: most,
            head: Head::default(),
            was_empty: false,
        }
    }

    /// Whether a part of a request has been read, and not its end.
    #[must_use]
    pub fn is_within(&self) -> bool {
        self.at != At::Start || !self.line.is_empty()
    }

    /// Reads on in `bytes`, which are those that came and have not been read. It gives how
    /// many of them it has read, and what it found. Behind [`Part::End`] it reads the next
    /// request.
    ///
    /// # Errors
    ///
    /// Why the request is not taken. Nothing more of the connection is to be read then.
    pub fn read<'a>(&mut self, bytes: &'a [u8]) -> Result<(usize, Part<'a>), Wrong> {
        let mut read = 0;
        loop {
            let rest = &bytes[read..];
            match self.at {
                At::Bytes(0) | At::Ended => {
                    self.at = At::Start;
                    self.room = self.most;
                    self.was_empty = false;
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
                    if let Some(head) = given {
                        return Ok((read, Part::Head(head)));
                    }
                }
            }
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
        self.room = self.room.checked_sub(count).ok_or(Wrong::Long)?;
        Ok(())
    }

    /// Reads a line, with its line end. What it gives is the head, where the line ends that.
    fn line(&mut self, line: &[u8]) -> Result<Option<Head>, Wrong> {
        // A line feed alone ends a line for some programs, and for others it does not.
        let (line, wrong) = (
            line.strip_suffix(b"\r\n"),
            match self.at {
                At::Start => Wrong::Start,
                At::Size | At::Behind => Wrong::Chunk,
                _ => Wrong::Header,
            },
        );
        let line = line.ok_or(wrong)?;
        // White space within a line is a space or a tab, and a header may have both.
        let is_tab = |byte: u8| byte == b'\t' && self.at != At::Start;
        if line
            .iter()
            .any(|byte| byte.is_ascii_control() && !is_tab(*byte))
        {
            return Err(wrong);
        }
        match self.at {
            // Some clients end a body with a line end that is no part of it, so one is let
            // through (RFC 9112, 2.2).
            At::Start if line.is_empty() && !self.was_empty => self.was_empty = true,
            At::Start => {
                self.head = started(line)?;
                self.at = At::Headers;
            }
            At::Headers if line.is_empty() => return self.head_ended().map(Some),
            At::Headers => self.head.headers.push(header(line)?),
            At::Size => {
                // What stands behind a `;` is for nobody, and white space may stand before it
                // alone.
                let size = match line.iter().position(|byte| *byte == b';') {
                    Some(end) => line[..end].trim_ascii_end(),
                    None => line,
                };
                let size = number(size, 16).ok_or(Wrong::Chunk)?;
                self.at = if size == 0 {
                    self.room = self.most;
                    At::Trailer
                } else {
                    At::Chunk(size)
                };
            }
            At::Behind if line.is_empty() => self.at = At::Size,
            At::Behind => return Err(Wrong::Chunk),
            At::Trailer if line.is_empty() => self.at = At::Ended,
            // Nobody is told of these, and they are held to the same form.
            At::Trailer => drop(header(line)?),
            At::Bytes(_) | At::Chunk(_) | At::Ended => {}
        }
        Ok(None)
    }

    /// The head has ended: what comes behind it follows from it.
    fn head_ended(&mut self) -> Result<Head, Wrong> {
        let mut head = std::mem::take(&mut self.head);
        let all = |name: &'static str| {
            let of_name = head.headers.iter().filter(move |one| one.name == name);
            of_name.map(|one| one.value.as_slice())
        };
        let mut hosts = all("host");
        match (hosts.next(), hosts.next()) {
            (Some(host), None) if is_host(host) => {}
            (None, None) if !head.is_one_one => {}
            _ => return Err(Wrong::Host),
        }
        let (mut lengths, mut codings) = (all("content-length"), all("transfer-encoding"));
        head.body = match (lengths.next(), codings.next()) {
            (None, None) => Body::None,
            (Some(length), None) => match number(length, 10).ok_or(Wrong::Length)? {
                0 => Body::None,
                length => Body::Bytes(length),
            },
            (None, Some(coding)) if head.is_one_one && coding.eq_ignore_ascii_case(b"chunked") => {
                Body::Chunks
            }
            _ => return Err(Wrong::Length),
        };
        if lengths.next().is_some() || codings.next().is_some() {
            return Err(Wrong::Length);
        }
        let says = |name: &'static str, word: &str| {
            let mut words = all(name).flat_map(|value| value.split(|byte| *byte == b','));
            words.any(|one| one.trim_ascii().eq_ignore_ascii_case(word.as_bytes()))
        };
        head.stays_open = head.is_one_one && !says("connection", "close");
        head.waits = head.is_one_one && head.body != Body::None && says("expect", "100-continue");
        self.at = match head.body {
            Body::None => At::Ended,
            Body::Bytes(length) => At::Bytes(length),
            Body::Chunks => At::Size,
        };
        Ok(head)
    }
}

/// The first line of a request.
fn started(line: &[u8]) -> Result<Head, Wrong> {
    let mut words = line.split(|byte| *byte == b' ');
    let (Some(method), Some(target), Some(version), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return Err(Wrong::Start);
    };
    let is_target = !target.is_empty() && target.iter().all(u8::is_ascii_graphic);
    let is_method = !method.is_empty() && method.iter().copied().all(is_of_name);
    if !is_method || !is_target {
        return Err(Wrong::Start);
    }
    let is_one_one = match version.strip_prefix(b"HTTP/") {
        // One of 1.2 would be read as 1.1 by whoever knows that alone.
        Some([b'1', b'.', minor @ b'0'..=b'9']) => *minor != b'0',
        Some([b'0'..=b'9', b'.', b'0'..=b'9']) => return Err(Wrong::Version),
        _ => return Err(Wrong::Start),
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok(Head {
        method: text(method),
        target: text(target),
        is_one_one,
        ..Head::default()
    })
}

/// A header. One that begins with white space goes on with the one before it, and is none.
fn header(line: &[u8]) -> Result<Header, Wrong> {
    let colon = line.iter().position(|byte| *byte == b':');
    let (name, value) = line.split_at(colon.ok_or(Wrong::Header)?);
    if name.is_empty() || !name.iter().copied().all(is_of_name) {
        return Err(Wrong::Header);
    }
    Ok(Header {
        name: String::from_utf8_lossy(name).to_ascii_lowercase(),
        value: value[1..].trim_ascii().to_vec(),
    })
}

/// Whether a value may be the host of a request, with its port. It may be empty, where the
/// address of the client has none.
fn is_host(value: &[u8]) -> bool {
    let may_stand =
        |byte: &u8| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=%:[]".contains(byte);
    value.iter().all(may_stand)
}

/// The head of an answer.
#[derive(Clone, Copy, Debug)]
pub struct Reply<'a> {
    /// The status, from 200 to 599.
    pub status: u16,
    /// The headers, in their order. The date, the length and whether the connection is closed
    /// are written without them.
    pub headers: &'a [(&'a str, &'a str)],
    /// How many bytes the body has. An answer to `HEAD` says how many it would have.
    pub length: u64,
    /// Seconds since the beginning of 1970.
    pub now: u64,
    /// Whether the connection is closed behind the answer.
    pub closes: bool,
}

impl Reply<'_> {
    /// The head as it is sent, with the empty line at its end.
    ///
    /// # Errors
    ///
    /// The number of a header whose name or value may not stand in a head, or whose name is
    /// one of those that are written without it.
    pub fn head(&self) -> Result<Vec<u8>, Unfit> {
        let status = self.status;
        let mut head = format!(
            "HTTP/1.1 {status} {}\r\ndate: {}\r\n",
            reason(status),
            date(self.now)
        );
        for (at, (name, value)) in self.headers.iter().enumerate() {
            if !is_name(name) || is_own(name) {
                return Err(Unfit::Name(at));
            }
            if !is_value(value) {
                return Err(Unfit::Value(at));
            }
            for part in [name, ": ", value, "\r\n"] {
                head.push_str(part);
            }
        }
        if has_body(status) {
            head.push_str(&format!("content-length: {}\r\n", self.length));
        }
        if self.closes {
            head.push_str("connection: close\r\n");
        }
        head.push_str("\r\n");
        Ok(head.into_bytes())
    }
}

/// Whether a header is one that [`Reply::head`] writes without being told.
#[must_use]
pub fn is_own(name: &str) -> bool {
    ["connection", "content-length", "date", "transfer-encoding"]
        .iter()
        .any(|own| own.eq_ignore_ascii_case(name))
}

/// Whether an answer with this status says a length. One of 1xx or 204 may say none (RFC 9110,
/// 8.6), and one of 304 would say the length of what it does not send.
#[must_use]
pub const fn has_body(status: u16) -> bool {
    !matches!(status, 100..=199 | 204 | 304)
}

/// The words that the specifications have for a status, or nothing for one that they do not
/// name.
#[must_use]
pub const fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        203 => "Non-Authoritative Information",
        204 => "No Content",
        205 => "Reset Content",
        206 => "Partial Content",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        511 => "Network Authentication Required",
        _ => "",
    }
}

/// A moment as `date` has it: `Sun, 06 Nov 1994 08:49:37 GMT`.
fn date(seconds: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    // The days are counted from the first of March of the year 0, so that the day of a leap
    // year is the last of its year, and a cycle of 400 years has 146,097 of them.
    let shifted = days + 719_468;
    let (cycle, of_cycle) = (shifted / 146_097, shifted % 146_097);
    let year = (of_cycle - of_cycle / 1_460 + of_cycle / 36_524 - of_cycle / 146_096) / 365;
    let of_year = of_cycle - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    // The month is counted from March.
    let (month, later) = if month < 10 {
        (month + 2, 0)
    } else {
        (month - 10, 1)
    };
    let year = cycle * 400 + year + later;
    format!(
        "{}, {day:02} {} {year:04} {:02}:{:02}:{:02} GMT",
        DAYS[(days % 7) as usize],
        MONTHS[month as usize],
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

#[cfg(test)]
mod tests;

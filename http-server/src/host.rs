//! The host at the other side: `cotl serve`, which starts this program as its source, and
//! speaks with it in lines of JSON over its standard input and output.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, RawFd};

use cotl_core::{Limits, Record, Value};

use crate::sys;

/// How long a line may be, and what stands behind it, where the host does not say so.
const USUAL: u64 = 64 << 20;
/// How much is read at once, and how often before the connections have their turn.
const PIECE: usize = 64 << 10;
const PIECES: usize = 16;

/// A line of the host, with the bytes that stood behind it.
#[derive(Debug)]
pub(crate) struct Message {
    pub(crate) said: Record,
    pub(crate) pieces: Vec<Vec<u8>>,
}

#[derive(Debug)]
pub(crate) struct Host {
    reads: File,
    writes: File,
    /// What came and was not taken. The first `looked` of it have no line end.
    came: Vec<u8>,
    looked: usize,
    /// A line whose bytes have not all come, with how many each piece has.
    begun: Option<(Record, Vec<usize>)>,
    /// What is to be written, and how much of the first is.
    says: VecDeque<Vec<u8>>,
    written: usize,
    /// How many bytes wait in `says`.
    waits: usize,
    /// How long a line may be.
    most: u64,
}

impl Host {
    /// The host behind the standard input and output.
    pub(crate) fn new() -> io::Result<Self> {
        let (reads, writes) = (io::stdin(), io::stdout());
        let (reads, writes) = (reads.as_fd(), writes.as_fd());
        sys::no_wait(reads)?;
        sys::no_wait(writes)?;
        Ok(Self {
            reads: reads.try_clone_to_owned()?.into(),
            writes: writes.try_clone_to_owned()?.into(),
            came: Vec::new(),
            looked: 0,
            begun: None,
            says: VecDeque::new(),
            written: 0,
            waits: 0,
            most: USUAL,
        })
    }

    pub(crate) fn reads(&self) -> RawFd {
        self.reads.as_raw_fd()
    }

    pub(crate) fn writes(&self) -> RawFd {
        self.writes.as_raw_fd()
    }

    /// How many bytes wait to be written.
    pub(crate) fn waits(&self) -> usize {
        self.waits
    }

    /// How many bytes a line may have, and what stands behind it together.
    pub(crate) fn most(&self) -> u64 {
        self.most
    }

    /// Takes note of what `watches` says of the bounds of the host.
    pub(crate) fn is_bounded_by(&mut self, watches: &Record) {
        let Some(Value::Record(limits)) = watches.get_str("limits") else {
            return;
        };
        if let Some(Value::Int(text)) = limits.get_str("text") {
            self.most = u64::try_from(*text).unwrap_or(USUAL);
        }
    }

    /// Says a line, with a piece of bytes behind it. It goes out as the host takes it. The
    /// piece is a body, of which no more than [`Host::most`] was read.
    ///
    /// # Errors
    ///
    /// The line is longer than the host takes. It is not said then.
    pub(crate) fn say(&mut self, said: &Record, piece: Option<&[u8]>) -> Result<(), TooLong> {
        let mut limits = Limits::default();
        (limits.text, limits.list) = (self.most, u64::MAX);
        let line = said.to_json(&cotl_core::Ahead(0), limits);
        let mut line = line.map_err(|_| TooLong)?.into_bytes();
        let piece = piece.unwrap_or_default();
        line.reserve_exact(1 + piece.len());
        line.push(b'\n');
        line.extend_from_slice(piece);
        self.waits += line.len();
        self.says.push_back(line);
        Ok(())
    }

    /// Writes what the host takes now.
    pub(crate) fn send(&mut self) -> io::Result<()> {
        while let Some(line) = self.says.front() {
            match self.writes.write(&line[self.written..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => {
                    self.waits -= count;
                    self.written += count;
                    if self.written == line.len() {
                        self.says.pop_front();
                        self.written = 0;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Reads what the host has said. It gives whether the host says no more.
    pub(crate) fn receive(&mut self) -> io::Result<bool> {
        for _ in 0..PIECES {
            let before = self.came.len();
            self.came.resize(before + PIECE, 0);
            let read = self.reads.read(&mut self.came[before..]);
            self.came
                .truncate(before + read.as_ref().map_or(0, |count| *count));
            match read {
                Ok(0) => return Ok(true),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        Ok(false)
    }

    /// The messages that have come whole.
    pub(crate) fn messages(&mut self) -> io::Result<Vec<Message>> {
        let came = std::mem::take(&mut self.came);
        let (mut at, mut messages) = (0, Vec::new());
        loop {
            let (said, lengths) = match self.begun.take() {
                Some(begun) => begun,
                None => {
                    let rest = &came[at..];
                    let end = rest[self.looked..].iter().position(|byte| *byte == b'\n');
                    let Some(end) = end.map(|end| end + self.looked) else {
                        self.looked = rest.len();
                        break;
                    };
                    self.looked = 0;
                    at += end + 1;
                    begun(&rest[..end])?
                }
            };
            let all: usize = lengths.iter().sum();
            if came.len() - at < all {
                self.begun = Some((said, lengths));
                break;
            }
            let pieces = lengths.iter().map(|length| {
                at += length;
                came[at - length..at].to_vec()
            });
            let pieces = pieces.collect();
            messages.push(Message { said, pieces });
        }
        self.came = came;
        self.came.drain(..at);
        Ok(messages)
    }
}

/// A line was longer than the host takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TooLong;

/// A line of the host, and the lengths of the pieces behind it.
fn begun(line: &[u8]) -> io::Result<(Record, Vec<usize>)> {
    let wrong = || io::Error::other("it wrote a line that is none of the protocol");
    // The host holds what it says to its own bounds.
    let mut limits = Limits::default();
    (limits.text, limits.list) = (u64::MAX, u64::MAX);
    let line = std::str::from_utf8(line).map_err(|_| wrong())?;
    let said = Record::from_json(line, limits).map_err(|_| wrong())?;
    let length = |value: &Value| match value {
        Value::Int(length) => usize::try_from(*length).ok(),
        _ => None,
    };
    let lengths = match said.get_str("bytes") {
        Some(Value::List(lengths)) => lengths.iter().map(length).collect(),
        _ => Some(Vec::new()),
    };
    Ok((said, lengths.ok_or_else(wrong)?))
}

//! What `gzip.decode`, `zlib.decode` and `zstd.decode` read: the formats of RFC 1952, RFC 1950
//! and RFC 8878, each written here with no library and no `unsafe`.
//!
//! The data comes from anywhere, so a reader checks every rule of its format, and it writes no
//! more than it may: it counts what it writes while it does, and asks for memory by what it has
//! written and never by a length that the data declares.

mod inflate;
mod zstd;

use crate::failure::{Failure, Fallible, Work};

/// What a block of compressed data counts beside its bytes: one of a few bytes may bring a
/// whole set of tables, which have to be built.
const OF_A_BLOCK: u64 = 64;

/// What each 64 bytes count that are written, as they do in `hash.sha256`.
const OF_WHAT_IT_GIVES: u64 = 4;

/// Why data was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    /// It does not begin as the format does.
    NotOne,
    /// It ends before its format does.
    Truncated,
    /// It has something behind its end.
    Behind,
    /// It needs a dictionary.
    Dictionary,
    /// It needs a larger window than any decoder has to have.
    Window,
    /// It breaks a rule of its format, which the text names.
    Malformed(&'static str),
    /// What was written is not what the checksum is of.
    Checksum,
    /// It gives more than the most that was asked for.
    Most,
    /// The work has reached a limit, or was ended: [`Meter`] has the failure.
    Work,
}

/// What a reader counts with, and the most that it may write.
#[derive(Debug)]
struct Meter<'w> {
    work: &'w mut Work,
    most: usize,
    /// The units that were counted for what was written.
    counted: u64,
    failure: Option<Box<Failure>>,
}

impl Meter<'_> {
    fn count(&mut self, units: u64) -> Result<(), Error> {
        self.work.count(units).map_err(|failure| {
            self.failure = Some(failure);
            Error::Work
        })
    }

    /// A block begins.
    fn begins_a_block(&mut self) -> Result<(), Error> {
        self.count(OF_A_BLOCK)
    }

    /// So many bytes are written by now.
    fn has_written(&mut self, bytes: usize) -> Result<(), Error> {
        let units = OF_WHAT_IT_GIVES * (bytes as u64).div_ceil(64);
        let more = units - self.counted;
        self.counted = units;
        self.count(more)
    }
}

/// The formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Gzip,
    Zlib,
    Zstd,
}

/// Why nothing came of data.
#[derive(Debug)]
pub(crate) enum Unread {
    Data(Error),
    Work(Box<Failure>),
}

/// What the data gives, which may be `most` bytes. The data itself counts a unit for each 64
/// bytes.
pub(crate) fn unpacks(
    format: Format,
    data: &[u8],
    most: usize,
    work: &mut Work,
) -> Result<Vec<u8>, Unread> {
    let counted: Fallible<()> = work.through_text(data.len());
    counted.map_err(Unread::Work)?;
    let mut meter = Meter {
        work,
        most,
        counted: 0,
        failure: None,
    };
    let read = match format {
        Format::Gzip => inflate::gzip(data, &mut meter),
        Format::Zlib => inflate::zlib(data, &mut meter),
        Format::Zstd => zstd::frames(data, &mut meter),
    };
    read.map_err(|error| match meter.failure.take() {
        Some(failure) => Unread::Work(failure),
        None => Unread::Data(error),
    })
}

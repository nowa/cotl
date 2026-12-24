//! The files that a host reads whole: a file of cotl, a place, a pack.
//!
//! Each is read up to a bound and no further. What a host is given as a file may be
//! a device that has no end, or a file of another kind and of any length: it takes
//! no more memory than the bound, and the host says that it is too long.

use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// The most bytes that a host reads of one file: 64 MiB, which is the most that a
/// text holds at the place `run`.
///
/// A file of cotl is 1 MiB at most where a place sets no other limit, and the
/// reader says so of a longer one. A place may set a higher limit, and none that a
/// host of this crate keeps is higher than this.
pub const READ: u64 = 64 << 20;

/// Why a file was not read as a text.
#[derive(Debug)]
#[non_exhaustive]
pub enum NotRead {
    /// The system did not give the bytes. The error says of itself what the
    /// system said.
    Io(io::Error),
    /// The file has more bytes than a host reads of one, which is the number.
    Over(u64),
    /// The bytes are no UTF-8.
    NotUtf8,
}

impl fmt::Display for NotRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Over(most) => {
                write!(
                    f,
                    "the file is over {most} bytes, the most that is read of one"
                )
            }
            Self::NotUtf8 => f.write_str("the file is not UTF-8"),
        }
    }
}

impl Error for NotRead {
    /// What the system's error has under it: the error itself is what this one
    /// says, and is not said twice.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => error.source(),
            Self::Over(_) | Self::NotUtf8 => None,
        }
    }
}

impl From<io::Error> for NotRead {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<NotRead> for cotl_core::UseError {
    fn from(error: NotRead) -> Self {
        Self::new(error.to_string())
    }
}

/// The text of a file, of [`READ`] bytes at most.
///
/// # Errors
///
/// [`NotRead`]: the file cannot be opened or read, it is longer than [`READ`]
/// bytes, or it is no UTF-8.
pub fn text_of(path: impl AsRef<Path>) -> Result<String, NotRead> {
    text_within(File::open(path)?, READ)
}

/// The text that a reader gives to its end, of `most` bytes at most. One byte past
/// the most is read and no more, so that a reader without an end is left there.
///
/// # Errors
///
/// [`NotRead`]: the reader fails, it gives more than `most` bytes, or what it
/// gives is no UTF-8. More than the most is said before the bytes are looked at,
/// since the last character may be cut.
pub fn text_within(from: impl Read, most: u64) -> Result<String, NotRead> {
    let mut bytes = Vec::new();
    from.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(NotRead::Over(most));
    }
    String::from_utf8(bytes).map_err(|_| NotRead::NotUtf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that never ends, and counts what was taken from it. It fails once
    /// far more was taken than any of these tests may take, so that a test of a
    /// read without a bound fails, and takes no memory without an end.
    struct Endless(u64);

    impl Read for Endless {
        fn read(&mut self, room: &mut [u8]) -> io::Result<usize> {
            if self.0 > 1 << 20 {
                return Err(io::Error::other("read on without an end"));
            }
            room.fill(b'a');
            self.0 += room.len() as u64;
            Ok(room.len())
        }
    }

    #[test]
    fn a_text_of_the_most_bytes_is_read_and_a_longer_one_is_not() {
        assert_eq!(text_within(&b"abcd"[..], 4).expect("read"), "abcd");
        assert_eq!(text_within(&b""[..], 0).expect("read"), "");
        let over = text_within(&b"abcde"[..], 4).expect_err("too long");
        assert!(matches!(over, NotRead::Over(4)), "{over:?}");
        assert_eq!(
            over.to_string(),
            "the file is over 4 bytes, the most that is read of one"
        );
        assert!(over.source().is_none());
    }

    #[test]
    fn a_reader_without_an_end_is_left_one_byte_past_the_most() {
        let mut endless = Endless(0);
        let over = text_within(&mut endless, 1000).expect_err("too long");
        assert!(matches!(over, NotRead::Over(1000)), "{over:?}");
        assert_eq!(endless.0, 1001);
        // The most that a number holds is no reason to read without an end.
        assert!(matches!(
            text_within(&b"ab"[..], u64::MAX),
            Ok(text) if text == "ab"
        ));
    }

    #[test]
    fn more_than_the_most_is_said_before_what_is_no_utf_8() {
        // The byte past the most is the first of a character of two bytes: what was
        // read is no UTF-8, and the text that was cut there is.
        let cut = "aaaaé".as_bytes();
        assert_eq!(cut.len(), 6);
        assert!(std::str::from_utf8(&cut[..5]).is_err());
        let over = text_within(cut, 4).expect_err("too long");
        assert!(matches!(over, NotRead::Over(4)), "{over:?}");
        let not = text_within(&[b'a', 0xff][..], 4).expect_err("no text");
        assert!(matches!(not, NotRead::NotUtf8), "{not:?}");
        assert_eq!(not.to_string(), "the file is not UTF-8");
    }

    #[test]
    fn what_the_system_said_is_what_the_error_says() {
        let none = text_of("/nonexistent/cotl/read/none.cotl").expect_err("no file");
        let NotRead::Io(error) = &none else {
            panic!("{none:?}");
        };
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(none.to_string(), error.to_string());
        // The error of the system is what this one says, and is no source of it
        // that would be said a second time.
        assert!(none.source().is_none());
        // A use of a file says the same words.
        let said = none.to_string();
        let of_a_use = cotl_core::UseError::from(none);
        assert_eq!(of_a_use.message(), said);
    }
}

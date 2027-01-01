//! Where the bytes of a stream go.

use crate::unpack::{Error, Meter};

/// How many bytes are written at the most before they are counted, but for a stored block.
const STEP: usize = 4 << 10;

/// The bytes that the data gave so far.
#[derive(Debug)]
pub(super) struct Output<'m, 'w> {
    bytes: Vec<u8>,
    /// Where the part begins that is read: no copy reaches back before it.
    start: usize,
    /// Up to here the bytes may be written without another look at the meter.
    next: usize,
    meter: &'m mut Meter<'w>,
}

impl<'m, 'w> Output<'m, 'w> {
    pub(super) fn new(meter: &'m mut Meter<'w>) -> Self {
        Self {
            bytes: Vec::new(),
            start: 0,
            next: 0,
            meter,
        }
    }

    /// What is given from here on is a part of its own.
    pub(super) fn begins_a_part(&mut self) {
        self.start = self.bytes.len();
    }

    pub(super) fn begins_a_block(&mut self) -> Result<(), Error> {
        self.meter.begins_a_block()
    }

    /// What the part that is read has given.
    pub(super) fn part(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    /// All that the data gave.
    pub(super) fn ends(self) -> Result<Vec<u8>, Error> {
        self.meter.has_written(self.bytes.len())?;
        Ok(self.bytes)
    }

    /// Whether `more` bytes may be given.
    #[inline]
    fn room(&mut self, more: usize) -> Result<(), Error> {
        if more > self.next - self.bytes.len() {
            return self.look(more);
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn look(&mut self, more: usize) -> Result<(), Error> {
        let written = self.bytes.len();
        self.meter.has_written(written)?;
        if more > self.meter.most - written {
            return Err(Error::Most);
        }
        self.next = self.meter.most.min(written + STEP.max(more));
        Ok(())
    }

    /// Gives a byte.
    #[inline]
    pub(super) fn push(&mut self, byte: u8) -> Result<(), Error> {
        self.room(1)?;
        self.bytes.push(byte);
        Ok(())
    }

    /// Gives bytes, as a stored block has them.
    pub(super) fn extend(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.room(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    /// Gives `length` bytes again from `distance` bytes back. Where the distance is the
    /// shorter, the bytes that the copy itself gives are given again.
    #[inline]
    pub(super) fn copy(&mut self, distance: usize, length: usize) -> Result<(), Error> {
        let given = self.bytes.len();
        if distance > given - self.start {
            return Err(Error::Malformed("a copy reaches before its first byte"));
        }
        self.room(length)?;
        let from = given - distance;
        if distance >= length {
            self.bytes.extend_from_within(from..from + length);
        } else if distance == 1 {
            let byte = self.bytes[from];
            self.bytes.resize(given + length, byte);
        } else {
            for at in from..from + length {
                let byte = self.bytes[at];
                self.bytes.push(byte);
            }
        }
        Ok(())
    }
}

//! The bits of a deflate stream, which are read from the least significant bit of each
//! byte on (RFC 1951, section 3.1.1).

use crate::unpack::Error;

/// A reader of bits over the input.
///
/// `hold` has the next `held` bits of the stream in its low bits. What it has above
/// them is either nothing or the bits that the input has next, which a fill puts
/// there again: nothing reads them as held.
#[derive(Debug)]
pub(crate) struct Bits<'a> {
    input: &'a [u8],
    /// The first byte of the input that the hold does not count.
    at: usize,
    hold: u64,
    held: u32,
}

impl<'a> Bits<'a> {
    pub(crate) const fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            at: 0,
            hold: 0,
            held: 0,
        }
    }

    /// Fills the hold: it has 56 bits or more behind this, or all that the input
    /// still has.
    #[inline]
    pub(crate) fn fill(&mut self) {
        let rest = self.input.get(self.at..).unwrap_or_default();
        if let Some(word) = rest.first_chunk::<8>() {
            self.hold |= u64::from_le_bytes(*word) << self.held;
            let whole = (63 - self.held) / 8;
            self.at += whole as usize;
            self.held += whole * 8;
            return;
        }
        for &byte in rest {
            if self.held > 56 {
                break;
            }
            self.hold |= u64::from(byte) << self.held;
            self.held += 8;
            self.at += 1;
        }
    }

    /// The next 16 bits without taking them, with zeros for those that the input does
    /// not have. A fill comes first.
    #[inline]
    pub(crate) const fn peek(&self) -> u16 {
        self.hold as u16
    }

    /// Whether no bit is held: behind a fill, that the input has no more.
    pub(crate) const fn is_empty(&self) -> bool {
        self.held == 0
    }

    /// Takes `count` bits that were held, which is 16 at the most.
    #[inline]
    pub(crate) fn take(&mut self, count: u32) -> Result<(), Error> {
        if count > self.held {
            return Err(Error::Truncated);
        }
        self.hold >>= count;
        self.held -= count;
        Ok(())
    }

    /// Reads a number of `count` bits, which is 16 at the most.
    #[inline]
    pub(crate) fn read(&mut self, count: u32) -> Result<u32, Error> {
        if self.held < count {
            self.fill();
        }
        let value = self.hold & ((1 << count) - 1);
        self.take(count)?;
        Ok(value as u32)
    }

    /// Leaves the bits of a byte that was begun.
    pub(crate) fn align(&mut self) {
        let begun = self.held % 8;
        self.hold >>= begun;
        self.held -= begun;
    }

    /// The bytes of the input that were read, where the reader stands between two
    /// bytes: a byte whose bits are all held is not read.
    pub(crate) const fn read_bytes(&self) -> usize {
        self.at - (self.held / 8) as usize
    }

    /// Takes `count` whole bytes, where the reader stands between two bytes.
    pub(crate) fn bytes(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let from = self.read_bytes();
        let bytes = self.input.get(from..).and_then(|rest| rest.get(..count));
        let bytes = bytes.ok_or(Error::Truncated)?;
        self.at = from + count;
        self.hold = 0;
        self.held = 0;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::Bits;
    use crate::unpack::Error;

    #[test]
    fn bits_are_read_from_the_least_significant_of_each_byte() {
        let mut bits = Bits::new(&[0b1010_0110, 0b0000_0001, 0xFF]);
        assert_eq!(bits.read(1), Ok(0));
        assert_eq!(bits.read(2), Ok(0b11));
        assert_eq!(bits.read(0), Ok(0));
        // Across two bytes: the bits of the later byte are the higher ones.
        assert_eq!(bits.read(6), Ok(0b1_10100));
        bits.align();
        assert_eq!(bits.read_bytes(), 2);
        assert_eq!(bits.read(8), Ok(0xFF));
        assert_eq!(bits.read(1), Err(Error::Truncated));
        assert_eq!(bits.read(0), Ok(0));
    }

    /// A long input is read alike whether a fill takes a word or single bytes, and the
    /// bytes read are counted right at every place.
    #[test]
    fn a_fill_by_words_reads_what_a_fill_by_bytes_reads() {
        let input: Vec<u8> = (0..64_u32).map(|i| (i * 37 + 11) as u8).collect();
        let bit = |at: usize| u32::from(input[at / 8] >> (at % 8) & 1);
        for step in 1..=16_u32 {
            let mut bits = Bits::new(&input);
            let mut at = 0;
            while at + step as usize <= input.len() * 8 {
                let expected = (0..step).fold(0, |value, i| value | bit(at + i as usize) << i);
                assert_eq!(bits.read(step), Ok(expected), "{step} bits at {at}");
                at += step as usize;
            }
            assert_eq!(bits.read(step), Err(Error::Truncated));
        }
    }

    #[test]
    fn whole_bytes_are_taken_from_where_the_bits_stand() {
        let input: Vec<u8> = (0..40).collect();
        let mut bits = Bits::new(&input);
        assert_eq!(bits.read(3), Ok(0));
        bits.align();
        // The fill held bytes that were not read: they are taken as bytes.
        assert_eq!(bits.bytes(4), Ok(&input[1..5]));
        assert_eq!(bits.read(8), Ok(5));
        assert_eq!(bits.bytes(0), Ok(&input[6..6]));
        assert_eq!(bits.bytes(35), Err(Error::Truncated));
        assert_eq!(bits.bytes(34), Ok(&input[6..40]));
        assert_eq!(bits.read_bytes(), 40);
        assert_eq!(bits.bytes(1), Err(Error::Truncated));
    }
}

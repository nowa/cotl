//! The bitstreams of zstd's entropy coders, which are written forward and read backward:
//! the last byte holds a final 1 bit above 0 to 7 bits of padding, and the reader starts
//! there, taking fields from the highest bits down.

use crate::unpack::Error;

/// What a reload found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reload {
    /// The container holds at least 57 bits not yet read.
    Full,
    /// The stream's first byte is in the container, so fewer bits may be left.
    Start,
    /// More bits were read than the stream holds.
    Overflow,
}

/// A reader of a bitstream backward, as the reference library reads it: a container of
/// 64 bits loaded from the last 8 bytes of `head`, the stream up to where reading has
/// reached, of which the highest `used` bits are read already. A stream shorter than 8
/// bytes is loaded once, with the missing bytes above it counted as read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backward<'a> {
    head: &'a [u8],
    container: u64,
    used: u32,
}

impl<'a> Backward<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Self, Error> {
        let Some(&last) = data.last() else {
            return Err(Error::Malformed("a bitstream is empty"));
        };
        if last == 0 {
            return Err(Error::Malformed("a bitstream has no final bit"));
        }
        let used = last.leading_zeros() + 1;
        Ok(match data.last_chunk::<8>() {
            Some(word) => Self {
                head: data,
                container: u64::from_le_bytes(*word),
                used,
            },
            None => {
                let mut bytes = [0; 8];
                bytes[..data.len()].copy_from_slice(data);
                Self {
                    head: data,
                    container: u64::from_le_bytes(bytes),
                    used: used + 8 * (8 - data.len() as u32),
                }
            }
        })
    }

    /// The next `count` bits, at most 56, without reading them. Bits past the stream's
    /// start are 0.
    #[inline(always)]
    pub(crate) fn look(&self, count: u32) -> u64 {
        // Shifting in two steps keeps every amount below 64, so a count of 0 gives 0;
        // the masks keep a reader that overflowed from shifting by 64 or more.
        ((self.container << (self.used & 63)) >> 1) >> ((63 - count) & 63)
    }

    #[inline(always)]
    pub(crate) fn skip(&mut self, count: u32) {
        self.used += count;
    }

    #[inline(always)]
    pub(crate) fn read(&mut self, count: u32) -> u64 {
        let value = self.look(count);
        self.skip(count);
        value
    }

    /// Loads the container again from where reading has reached.
    #[inline(always)]
    pub(crate) fn reload(&mut self) -> Reload {
        if self.used > 64 {
            return Reload::Overflow;
        }
        if self.head.len() >= 16 {
            self.head = &self.head[..self.head.len() - (self.used >> 3) as usize];
            self.used &= 7;
            self.load();
            return Reload::Full;
        }
        self.reload_start()
    }

    #[inline(always)]
    fn reload_start(&mut self) -> Reload {
        if self.head.len() <= 8 {
            return Reload::Start;
        }
        let bytes = ((self.used >> 3) as usize).min(self.head.len() - 8);
        self.head = &self.head[..self.head.len() - bytes];
        self.used -= 8 * bytes as u32;
        self.load();
        if self.head.len() == 8 {
            Reload::Start
        } else {
            Reload::Full
        }
    }

    #[inline(always)]
    fn load(&mut self) {
        if let Some(word) = self.head.last_chunk::<8>() {
            self.container = u64::from_le_bytes(*word);
        }
    }

    /// Whether every bit of the stream has been read, and no more.
    pub(crate) fn finished(&self) -> bool {
        self.head.len() <= 8 && self.used == 64
    }
}

/// A reader of a bitstream forward, from its first byte's lowest bit, as FSE's table
/// descriptions are written. Bits past the end read as 0; the caller checks how many
/// bytes it used.
#[derive(Debug)]
pub(crate) struct Forward<'a> {
    data: &'a [u8],
    /// Bits read from the start.
    at: usize,
}

impl<'a> Forward<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    /// The next 32 bits, the lowest first.
    pub(crate) fn look(&self) -> u32 {
        let byte = self.at / 8;
        let mut bytes = [0; 8];
        let end = self.data.len().min(byte + 8);
        if byte < end {
            bytes[..end - byte].copy_from_slice(&self.data[byte..end]);
        }
        (u64::from_le_bytes(bytes) >> (self.at % 8)) as u32
    }

    pub(crate) fn skip(&mut self, count: u32) {
        self.at += count as usize;
    }

    pub(crate) fn read(&mut self, count: u32) -> u32 {
        let value = self.look() & ((1u64 << count) - 1) as u32;
        self.skip(count);
        value
    }

    /// The bytes that the bits read so far take.
    pub(crate) fn bytes(&self) -> usize {
        self.at.div_ceil(8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_backward_from_the_final_bit() {
        // The stream of the format's Huffman example: codes of 1, 2, 4 and 4 bits, then
        // the final bit.
        let mut bits = Backward::new(&[0b0001_0000, 0b0000_1101]).unwrap();
        assert_eq!(bits.read(1), 1);
        assert_eq!(bits.read(2), 0b01);
        assert_eq!(bits.read(4), 0b0001);
        assert_eq!(bits.read(4), 0b0000);
        assert!(bits.finished());
        assert_eq!(bits.reload(), Reload::Start);
        bits.skip(1);
        assert_eq!(bits.reload(), Reload::Overflow);
    }

    #[test]
    fn long_streams_reload_to_their_start() {
        // Bits 0, 1, 2, ... in fields of 7, then the final bit: read back as 99, ..., 0.
        let fields = 100;
        let mut data = vec![0u8; (fields * 7 + 1usize).div_ceil(8)];
        let mut at = 0;
        for value in 0..fields {
            for bit in 0..7 {
                if value >> bit & 1 == 1 {
                    data[(at + bit) / 8] |= 1 << ((at + bit) % 8);
                }
            }
            at += 7;
        }
        data[at / 8] |= 1 << (at % 8);
        let mut bits = Backward::new(&data).unwrap();
        for value in (0..fields).rev() {
            assert_eq!(bits.read(7), value as u64);
            assert_ne!(bits.reload(), Reload::Overflow);
        }
        assert!(bits.finished());
    }

    #[test]
    fn refuses_streams_without_a_final_bit() {
        assert!(Backward::new(&[]).is_err());
        assert!(Backward::new(&[1, 0]).is_err());
    }

    #[test]
    fn reads_forward() {
        let mut bits = Forward::new(&[0b1010_0101, 0b0000_0011]);
        assert_eq!(bits.read(4), 0b0101);
        assert_eq!(bits.read(6), 0b11_1010);
        assert_eq!(bits.bytes(), 2);
        assert_eq!(bits.read(8), 0);
    }
}

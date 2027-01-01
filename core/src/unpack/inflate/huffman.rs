//! The prefix codes of deflate (RFC 1951, section 3.2.2): a code is given by the
//! length of each symbol's code alone, and the codes of one length are consecutive
//! numbers in the order of their symbols.
//!
//! A symbol is found in a table of the next nine bits where its code is no longer
//! than that, and by the first code of each length where it is longer.

use super::bits::Bits;
use crate::unpack::Error;

/// The longest code, in bits.
const LONGEST: usize = 15;
/// The bits by which the table of short codes is read.
const SHORT: u32 = 9;
/// The most symbols of a code: the literals and lengths of a fixed block.
const SYMBOLS: usize = 288;

/// What a code is for. A set of lengths that leaves codes unused is refused, as zlib
/// refuses it, but for one that has a single code of one bit, which an encoder writes
/// for a block with a single distance; and the code of the lengths themselves may not
/// leave any unused.
///
/// A set with no code at all is taken, as zlib takes it, and what is read by it is
/// what zlib reads, so that a stream that is cut short is found cut short by both.
/// Bits that are read by such a code of symbols begin with no code, once there is a
/// bit. By such a code of lengths every bit is the length 0: the block then has no
/// code for its end, and is refused where its lengths end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The code of the lengths of a dynamic block.
    Lengths,
    /// The literals and lengths of a block, or its distances.
    Symbols,
}

/// A code, made to be read.
#[derive(Debug)]
pub(crate) struct Table {
    /// By the next nine bits: the length of the code that they begin with, above the
    /// nine bits of its symbol, or 0 where they begin with no code that short.
    short: [u16; 1 << SHORT],
    /// Of each length, the first code.
    first_code: [u16; LONGEST + 1],
    /// Of each length, the place of its first symbol in `symbols`.
    first_symbol: [u16; LONGEST + 1],
    /// Of each length, the first number above its codes, with the code's first bit as
    /// bit 15: sixteen bits of the stream, the first one highest, begin with a code of
    /// the first length whose number is above them.
    above: [u32; LONGEST + 2],
    /// The symbols, by their codes, and the length of each.
    symbols: [u16; SYMBOLS],
    lengths: [u8; SYMBOLS],
}

impl Table {
    /// The code of the symbols whose lengths these are; 0 is the length of a symbol
    /// that has no code.
    pub(crate) fn new(lengths: &[u8], kind: Kind) -> Result<Self, Error> {
        if lengths.len() > SYMBOLS {
            return Err(Error::Malformed("more symbols than a code of deflate has"));
        }
        let mut counts = [0_u16; LONGEST + 1];
        for &length in lengths {
            let Some(count) = counts.get_mut(usize::from(length)) else {
                return Err(Error::Malformed("a code of more than 15 bits"));
            };
            *count += 1;
        }
        counts[0] = 0;
        let longest = counts.iter().rposition(|&count| count > 0).unwrap_or(0);
        // The codes that are left of each length, as zlib counts them.
        let mut left = 1_i32;
        for &count in &counts[1..] {
            left = (left << 1) - i32::from(count);
            if left < 0 {
                return Err(Error::Malformed("more codes than their lengths leave"));
            }
        }
        if left > 0 && longest > 0 && (kind == Kind::Lengths || longest > 1) {
            return Err(Error::Malformed("lengths that leave codes unused"));
        }
        let mut table = Self {
            short: [0; 1 << SHORT],
            first_code: [0; LONGEST + 1],
            first_symbol: [0; LONGEST + 1],
            above: [0; LONGEST + 2],
            symbols: [0; SYMBOLS],
            lengths: [0; SYMBOLS],
        };
        let mut next = [0_u16; LONGEST + 1];
        let (mut code, mut place) = (0_u32, 0_u16);
        for length in 1..=LONGEST {
            // No more than 32,768 codes went before those of the longest length.
            table.first_code[length] = code as u16;
            table.first_symbol[length] = place;
            next[length] = code as u16;
            code += u32::from(counts[length]);
            table.above[length] = code << (16 - length);
            code <<= 1;
            place += counts[length];
        }
        table.above[LONGEST + 1] = 1 << 16;
        if longest == 0 && kind == Kind::Lengths {
            table.short = [1 << SHORT; 1 << SHORT];
        }
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let bits = usize::from(length);
            let code = next[bits];
            next[bits] += 1;
            let place = usize::from(code - table.first_code[bits] + table.first_symbol[bits]);
            table.symbols[place] = symbol as u16;
            table.lengths[place] = length;
            if u32::from(length) <= SHORT {
                // Every nine bits that begin with the code, whose first bit is read
                // first and so is the lowest.
                let entry = u16::from(length) << SHORT | symbol as u16;
                let begins = usize::from(code.reverse_bits() >> (16 - bits));
                for short in table.short.iter_mut().skip(begins).step_by(1 << bits) {
                    *short = entry;
                }
            }
        }
        Ok(table)
    }

    /// Reads a symbol.
    #[inline]
    pub(crate) fn read(&self, bits: &mut Bits<'_>) -> Result<u16, Error> {
        bits.fill();
        let next = bits.peek();
        let short = self.short[usize::from(next) & ((1 << SHORT) - 1)];
        if short != 0 {
            bits.take(u32::from(short >> SHORT))?;
            return Ok(short & ((1 << SHORT) - 1));
        }
        self.long(bits, next)
    }

    /// Reads a symbol whose code is longer than nine bits, or finds that the bits
    /// begin with no code: that takes a bit, and where the input has none it ended.
    fn long(&self, bits: &mut Bits<'_>, next: u16) -> Result<u16, Error> {
        const NONE: Error = Error::Malformed("a code that its block does not have");
        if bits.is_empty() {
            return Err(Error::Truncated);
        }
        let code = u32::from(next.reverse_bits());
        let mut longer = self.above.iter().enumerate().skip(SHORT as usize + 1);
        let length = longer.find(|&(_, &above)| code < above);
        let Some((length, _)) = length.filter(|&(length, _)| length <= LONGEST) else {
            return Err(NONE);
        };
        let first = usize::from(self.first_code[length]);
        let Some(place) = ((code >> (16 - length)) as usize).checked_sub(first) else {
            return Err(NONE);
        };
        let place = place + usize::from(self.first_symbol[length]);
        match (self.symbols.get(place), self.lengths.get(place)) {
            (Some(&symbol), Some(&bits_of)) if usize::from(bits_of) == length => {
                bits.take(length as u32)?;
                Ok(symbol)
            }
            _ => Err(NONE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bits::Bits;
    use super::{Kind, Table};
    use crate::unpack::Error;

    /// Writes codes as a stream has them: each from its first bit on, into the bytes
    /// from the lowest bit on.
    fn stream(codes: &[(u16, u32)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut at = 0;
        for &(code, length) in codes {
            for bit in (0..length).rev() {
                if at % 8 == 0 {
                    bytes.push(0);
                }
                *bytes.last_mut().unwrap() |= ((code >> bit & 1) as u8) << (at % 8);
                at += 1;
            }
        }
        bytes
    }

    /// The codes of lengths, as RFC 1951 assigns them: consecutive within a length, in
    /// the order of the symbols, the shorter lengths first.
    fn codes(lengths: &[u8]) -> Vec<(u16, u32)> {
        let mut codes = vec![(0, 0); lengths.len()];
        let mut code = 0_u16;
        for length in 1..=15_u8 {
            for (symbol, _) in lengths.iter().enumerate().filter(|&(_, &l)| l == length) {
                codes[symbol] = (code, u32::from(length));
                code += 1;
            }
            code <<= 1;
        }
        codes
    }

    #[test]
    fn the_example_of_the_specification_is_read() {
        // RFC 1951, section 3.2.2: the lengths 3, 3, 3, 3, 3, 2, 4, 4 of A to H give
        // the codes 010, 011, 100, 101, 110, 00, 1110, 1111.
        let lengths = [3, 3, 3, 3, 3, 2, 4, 4];
        let expected = [
            (0b010, 3),
            (0b011, 3),
            (0b100, 3),
            (0b101, 3),
            (0b110, 3),
            (0b00, 2),
            (0b1110, 4),
            (0b1111, 4),
        ];
        assert_eq!(codes(&lengths), expected);
        let table = Table::new(&lengths, Kind::Symbols).unwrap();
        let order = [7_u16, 0, 5, 6, 1, 2, 3, 4, 5, 5, 7];
        let written: Vec<_> = order.iter().map(|&s| expected[usize::from(s)]).collect();
        let bytes = stream(&written);
        let mut bits = Bits::new(&bytes);
        for symbol in order {
            assert_eq!(table.read(&mut bits), Ok(symbol));
        }
    }

    /// Codes of every length to 15 are read, the short ones by the table and the long
    /// ones by their numbers, each alone and all in a row.
    #[test]
    fn codes_of_every_length_are_read() {
        // One code of each length from 1 to 14, and two of 15: a full set.
        let mut lengths: Vec<u8> = (1..=15).collect();
        lengths.push(15);
        // And a full set of 286 symbols, as many as a block has: 60 of 7 bits, 80 of
        // 8, 78 of 9 and 68 of 10, the lengths not in the order of the symbols.
        let mut many = vec![10_u8; 286];
        many[..60].fill(7);
        many[60..140].fill(8);
        many[140..218].fill(9);
        many.rotate_left(100);
        for lengths in [lengths, many] {
            let table = Table::new(&lengths, Kind::Symbols).unwrap();
            let codes = codes(&lengths);
            for (symbol, &code) in codes.iter().enumerate() {
                let bytes = stream(&[code]);
                let mut bits = Bits::new(&bytes);
                assert_eq!(table.read(&mut bits), Ok(symbol as u16), "symbol {symbol}");
            }
            let bytes = stream(&codes);
            let mut bits = Bits::new(&bytes);
            for symbol in 0..codes.len() {
                assert_eq!(table.read(&mut bits), Ok(symbol as u16), "symbol {symbol}");
            }
        }
    }

    #[test]
    fn a_set_with_more_codes_than_its_lengths_leave_is_refused() {
        for lengths in [&[1_u8, 1, 1][..], &[1, 2, 2, 2], &[2, 2, 2, 2, 15]] {
            let made = Table::new(lengths, Kind::Symbols).map(|_| ());
            let expected = Error::Malformed("more codes than their lengths leave");
            assert_eq!(made, Err(expected), "{lengths:?}");
        }
        let long = Table::new(&[16], Kind::Symbols).map(|_| ());
        assert_eq!(long, Err(Error::Malformed("a code of more than 15 bits")));
    }

    /// A set that leaves codes unused is refused, but for one code of one bit among
    /// the symbols of a block, and but for no code at all.
    #[test]
    fn a_set_that_leaves_codes_unused_is_refused_but_for_one_code_of_one_bit() {
        let unused = Err(Error::Malformed("lengths that leave codes unused"));
        let made = |lengths: &[u8], kind| Table::new(lengths, kind).map(|_| ());
        assert_eq!(made(&[2, 2, 2], Kind::Symbols), unused);
        assert_eq!(made(&[0, 2], Kind::Symbols), unused);
        assert_eq!(made(&[1, 15], Kind::Symbols), unused);
        assert_eq!(made(&[0, 1], Kind::Lengths), unused);
        assert_eq!(made(&[1, 0, 0], Kind::Symbols), Ok(()));
        assert_eq!(made(&[0, 0, 0], Kind::Symbols), Ok(()));
        assert_eq!(made(&[0, 0, 0], Kind::Lengths), Ok(()));
        assert_eq!(made(&[], Kind::Symbols), Ok(()));
    }

    /// Bits that begin with no code of the set are refused, and bits that end inside
    /// a code say that the input ended.
    #[test]
    fn bits_that_begin_with_no_code_are_refused() {
        let none = Err(Error::Malformed("a code that its block does not have"));
        // One code of one bit, 0: a 1 begins no code.
        let one = Table::new(&[0, 1], Kind::Symbols).unwrap();
        assert_eq!(one.read(&mut Bits::new(&[0b10])), Ok(1));
        assert_eq!(one.read(&mut Bits::new(&[0b01])), none);
        assert_eq!(one.read(&mut Bits::new(&[0xFF, 0xFF])), none);
        assert_eq!(one.read(&mut Bits::new(&[])), Err(Error::Truncated));
        // No code at all.
        let empty = Table::new(&[0, 0], Kind::Symbols).unwrap();
        assert_eq!(empty.read(&mut Bits::new(&[0, 0])), none);
        assert_eq!(empty.read(&mut Bits::new(&[])), Err(Error::Truncated));
        // No code at all among the lengths: every bit is the length 0.
        let zeros = Table::new(&[0; 19], Kind::Lengths).unwrap();
        let mut bits = Bits::new(&[0b101]);
        for _ in 0..8 {
            assert_eq!(zeros.read(&mut bits), Ok(0));
        }
        assert_eq!(zeros.read(&mut bits), Err(Error::Truncated));
        // A full set, whose longest code has 15 bits: 14 of them are not a symbol.
        let mut lengths: Vec<u8> = (1..=15).collect();
        lengths.push(15);
        let full = Table::new(&lengths, Kind::Symbols).unwrap();
        assert_eq!(full.read(&mut Bits::new(&[0xFF, 0x7F])), Ok(15));
        assert_eq!(full.read(&mut Bits::new(&[0xFF, 0x3F])), Ok(14));
        assert_eq!(full.read(&mut Bits::new(&[0xFF])), Err(Error::Truncated));
        assert_eq!(full.read(&mut Bits::new(&[0x03])), Ok(2));
    }
}

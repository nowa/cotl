//! The Huffman codes of literals: their tree descriptions, and the coding of one stream
//! or four, as RFC 8878 section 4.2 describes.

use super::bits::{Backward, Reload};
use super::fse::{self, Distribution, State};
use crate::unpack::Error;

/// The longest code the format allows.
const LOG_MAX: u32 = 11;
const SIZE: usize = 1 << LOG_MAX;

/// A decoding table: for each value of the next 11 bits, the symbol whose code they
/// start with in the low byte, and the length of the code in the high one.
#[derive(Clone, Debug)]
pub(crate) struct Huffman {
    table: [u16; SIZE],
}

impl Huffman {
    pub(crate) fn new() -> Self {
        Self { table: [0; SIZE] }
    }

    /// Reads a tree description at the start of `input` and builds its table. Returns
    /// the bytes it took.
    pub(crate) fn read(&mut self, input: &[u8]) -> Result<usize, Error> {
        let mut weights = [0u8; 256];
        let (mut count, used) = read_weights(input, &mut weights)?;
        // The weights' sum, each as 2 to the weight less one, completed to a power of 2
        // by the last symbol's, which is not written.
        let mut total = 0u32;
        let mut ranks = [0u32; LOG_MAX as usize + 1];
        for &weight in &weights[..count] {
            if u32::from(weight) > LOG_MAX {
                return Err(Error::Malformed("a Huffman weight is above 11"));
            }
            if weight > 0 {
                total += 1 << (weight - 1);
                ranks[usize::from(weight)] += 1;
            }
        }
        if total == 0 {
            return Err(Error::Malformed("a Huffman code has one symbol"));
        }
        let log = 32 - total.leading_zeros();
        if log > LOG_MAX {
            return Err(Error::Malformed("a Huffman code is longer than 11 bits"));
        }
        let rest = (1 << log) - total;
        if !rest.is_power_of_two() {
            return Err(Error::Malformed("Huffman weights do not complete a code"));
        }
        let last = rest.trailing_zeros() + 1;
        weights[count] = last as u8;
        ranks[last as usize] += 1;
        count += 1;
        if ranks[1] < 2 || ranks[1] % 2 != 0 {
            return Err(Error::Malformed(
                "a Huffman code has no pair of longest codes",
            ));
        }

        // The codes of the lowest weight come first, in the order of their symbols. The
        // table is laid out for codes of 11 bits whatever the longest is, so that a
        // lookup always takes the next 11.
        let scale = (LOG_MAX - log) as usize;
        let mut start = [0u32; LOG_MAX as usize + 1];
        let mut next = 0;
        for weight in 1..=log as usize {
            start[weight] = next;
            next += ranks[weight] << (weight - 1 + scale);
        }
        for (symbol, &weight) in weights[..count].iter().enumerate() {
            if weight == 0 {
                continue;
            }
            let weight = usize::from(weight);
            let length = 1 << (weight - 1 + scale);
            let entry = symbol as u16 | ((log as u16 + 1 - weight as u16) << 8);
            let first = start[weight] as usize;
            self.table[first..first + length].fill(entry);
            start[weight] += length as u32;
        }
        Ok(used)
    }

    /// Decodes one stream into `out`, which it fills, and checks that the stream is read
    /// to its last bit.
    // This and the four streams' decoding are kept out of line, so that their loops
    // have the registers to themselves.
    #[inline(never)]
    pub(crate) fn decode(&self, data: &[u8], out: &mut [u8]) -> Result<(), Error> {
        let mut bits = Backward::new(data)?;
        self.finish(&mut bits, out)
    }

    /// Decodes the rest of a stream into `out`, and checks that it is read to its end.
    fn finish(&self, bits: &mut Backward<'_>, out: &mut [u8]) -> Result<(), Error> {
        let (chunks, rest) = out.as_chunks_mut::<4>();
        for chunk in chunks {
            // Four codes of 11 bits at most fit in the 57 a reload gives.
            bits.reload();
            for slot in chunk {
                *slot = self.symbol(bits);
            }
        }
        for slot in rest {
            bits.reload();
            *slot = self.symbol(bits);
        }
        bits.reload();
        if !bits.finished() {
            return Err(Error::Malformed("a Huffman stream is not read to its end"));
        }
        Ok(())
    }

    /// Decodes four streams after their jump table into `out`, a quarter each, rounded
    /// up, and the rest to the last.
    #[inline(never)]
    pub(crate) fn decode_four(&self, data: &[u8], out: &mut [u8]) -> Result<(), Error> {
        if out.len() < 6 {
            return Err(Error::Malformed(
                "four Huffman streams hold fewer than 6 literals",
            ));
        }
        let Some((jump, streams)) = data.split_first_chunk::<6>() else {
            return Err(Error::Malformed("a jump table passes the literals' end"));
        };
        let sizes = [
            usize::from(u16::from_le_bytes([jump[0], jump[1]])),
            usize::from(u16::from_le_bytes([jump[2], jump[3]])),
            usize::from(u16::from_le_bytes([jump[4], jump[5]])),
        ];
        if sizes.iter().sum::<usize>() >= streams.len() {
            return Err(Error::Malformed("a jump table passes the literals' end"));
        }
        let quarter = out.len().div_ceil(4);
        let (one, rest) = streams.split_at(sizes[0]);
        let (two, rest) = rest.split_at(sizes[1]);
        let (three, four) = rest.split_at(sizes[2]);
        let mut bits = [
            Backward::new(one)?,
            Backward::new(two)?,
            Backward::new(three)?,
            Backward::new(four)?,
        ];
        let (out_one, rest) = out.split_at_mut(quarter);
        let (out_two, rest) = rest.split_at_mut(quarter);
        let (out_three, out_four) = rest.split_at_mut(quarter);

        // The four streams in step, four symbols of each at a time, so that their
        // chains of reads overlap, for as long as the last and shortest has a whole
        // four left; then each to its end.
        let together = out_four.len() / 4 * 4;
        let chunks = out_one[..together]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(out_two[..together].as_chunks_mut::<4>().0)
            .zip(out_three[..together].as_chunks_mut::<4>().0)
            .zip(out_four[..together].as_chunks_mut::<4>().0);
        let [bits_one, bits_two, bits_three, bits_four] = &mut bits;
        for (((one, two), three), four) in chunks {
            bits_one.reload();
            bits_two.reload();
            bits_three.reload();
            bits_four.reload();
            for index in 0..4 {
                one[index] = self.symbol(bits_one);
                two[index] = self.symbol(bits_two);
                three[index] = self.symbol(bits_three);
                four[index] = self.symbol(bits_four);
            }
        }
        self.finish(bits_one, &mut out_one[together..])?;
        self.finish(bits_two, &mut out_two[together..])?;
        self.finish(bits_three, &mut out_three[together..])?;
        self.finish(bits_four, &mut out_four[together..])
    }

    #[inline(always)]
    fn symbol(&self, bits: &mut Backward<'_>) -> u8 {
        let entry = self.table[bits.look(LOG_MAX) as usize & (SIZE - 1)];
        bits.skip(u32::from(entry >> 8));
        entry as u8
    }
}

/// Reads the weights of a tree description into `weights`: all but the last symbol's.
/// Returns how many there are, and the bytes the description took.
fn read_weights(input: &[u8], weights: &mut [u8; 256]) -> Result<(usize, usize), Error> {
    let Some((&header, rest)) = input.split_first() else {
        return Err(Error::Malformed("a Huffman tree passes the literals' end"));
    };
    let header = usize::from(header);
    if header >= 128 {
        // Four bits each, the first in the high half of a byte.
        let count = header - 127;
        let Some(data) = rest.get(..count.div_ceil(2)) else {
            return Err(Error::Malformed("a Huffman tree passes the literals' end"));
        };
        for (index, weight) in weights[..count].iter_mut().enumerate() {
            let byte = data[index / 2];
            *weight = if index % 2 == 0 { byte >> 4 } else { byte & 15 };
        }
        return Ok((count, 1 + data.len()));
    }

    // Coded with FSE: a table description, then a stream that two states take turns
    // to read, until it runs out of bits.
    let Some(data) = rest.get(..header) else {
        return Err(Error::Malformed("a Huffman tree passes the literals' end"));
    };
    let (distribution, used) = Distribution::read(data, 6, 255)?;
    if used >= data.len() {
        return Err(Error::Malformed("a Huffman tree's weights have no stream"));
    }
    let mut table = [State::default(); 64];
    fse::build(&distribution, &mut table)?;
    let mut bits = Backward::new(&data[used..])?;
    let log = distribution.log;
    let mut states = [bits.read(log) as usize, bits.read(log) as usize];
    if bits.reload() == Reload::Overflow {
        return Err(Error::Malformed(
            "a Huffman tree's weights have no first states",
        ));
    }
    let mut count = 0;
    let mut turn = 0;
    loop {
        if count > 253 {
            return Err(Error::Malformed("a Huffman tree has more than 255 weights"));
        }
        let state = table[states[turn] & 63];
        weights[count] = state.symbol;
        count += 1;
        states[turn] = usize::from(state.base) + bits.read(u32::from(state.bits)) as usize;
        turn ^= 1;
        if bits.reload() == Reload::Overflow {
            // The bits ran out: the other state gives the last weight.
            weights[count] = table[states[turn] & 63].symbol;
            count += 1;
            break;
        }
    }
    Ok((count, 1 + header))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The format's example: weights A 4, B 3, C 2, D 0, E 1, and F's completed to 1,
    /// written directly for symbols 0 to 'E'.
    #[test]
    fn builds_the_code_of_the_format_example() {
        let mut description = vec![128 + 69];
        let mut weights = vec![0u8; 65];
        weights.extend([4, 3, 2, 0, 1]);
        for pair in weights.chunks(2) {
            description.push(pair[0] << 4 | pair.get(1).copied().unwrap_or(0));
        }
        let mut huffman = Huffman::new();
        assert_eq!(huffman.read(&description).unwrap(), description.len());
        // E 0000, F 0001, C 001x, B 01xx, A 1xxx, followed by 7 bits of any value.
        let symbol = |index: usize| huffman.table[index << 7] as u8;
        let bits = |index: usize| huffman.table[index << 7] >> 8;
        assert_eq!((symbol(0), bits(0)), (b'E', 4));
        assert_eq!((symbol(1), bits(1)), (b'F', 4));
        assert_eq!((symbol(2), bits(2)), (b'C', 3));
        assert_eq!((symbol(4), bits(4)), (b'B', 2));
        assert_eq!((symbol(8), bits(15)), (b'A', 1));

        // "ABEF", written backward: the format's example of a stream gives E the code
        // 0001 and F 0000, the other way round from its table of codes, which the
        // reference library follows.
        let stream = [0b0000_0001, 0b0000_1101];
        let mut out = [0; 4];
        huffman.decode(&stream, &mut out).unwrap();
        assert_eq!(&out, b"ABEF");
        assert!(huffman.decode(&stream, &mut [0; 3]).is_err());
    }
}

//! FSE, zstd's coder of finite states: its table descriptions, and the decoding and
//! encoding tables built from them, as RFC 8878 section 4.1 describes.

use super::bits::Forward;
use crate::unpack::Error;

/// The largest accuracy any table of the format takes: 9 bits, for literal and match
/// lengths.
pub(crate) const LOG_MAX: u32 = 9;

/// A distribution of symbols `0..len`: each one's count of the table's `1 << log`
/// states, where -1 stands for "less than 1", which takes one state.
#[derive(Clone, Debug)]
pub(crate) struct Distribution {
    pub(crate) counts: [i16; 256],
    pub(crate) len: usize,
    pub(crate) log: u32,
}

impl Distribution {
    /// A distribution given as it is, as the predefined ones are.
    pub(crate) fn of(counts: &[i16], log: u32) -> Self {
        let mut all = [0; 256];
        all[..counts.len()].copy_from_slice(counts);
        Self {
            counts: all,
            len: counts.len(),
            log,
        }
    }

    /// Reads a table description at the start of `input`, of an accuracy of `log_max`
    /// bits or less and symbols up to `symbol_max`. Returns it with the bytes it took.
    pub(crate) fn read(
        input: &[u8],
        log_max: u32,
        symbol_max: usize,
    ) -> Result<(Self, usize), Error> {
        let mut bits = Forward::new(input);
        let log = bits.read(4) + 5;
        if log > log_max {
            return Err(Error::Malformed("an FSE table is too accurate"));
        }
        let mut counts = [0i16; 256];
        // The points left to give, plus one; a count is read in as many bits as can hold
        // it, and the smaller values take one bit less.
        let mut remaining = (1i32 << log) + 1;
        let mut threshold = 1i32 << log;
        let mut width = log + 1;
        let mut symbol = 0;
        let mut after_zero = false;
        while remaining > 1 && symbol <= symbol_max {
            if after_zero {
                // Two bits at a time say how many more symbols have a count of 0; 3 says
                // that another two bits follow.
                loop {
                    let repeat = bits.read(2) as usize;
                    symbol += repeat;
                    if repeat < 3 {
                        break;
                    }
                }
                if symbol > symbol_max {
                    break;
                }
            }
            let look = bits.look() as i32;
            let max = 2 * threshold - 1 - remaining;
            let value = if look & (threshold - 1) < max {
                bits.skip(width - 1);
                look & (threshold - 1)
            } else {
                bits.skip(width);
                let value = look & (2 * threshold - 1);
                if value >= threshold {
                    value - max
                } else {
                    value
                }
            };
            let count = value - 1;
            remaining -= count.abs();
            counts[symbol] = count as i16;
            symbol += 1;
            after_zero = count == 0;
            while remaining < threshold && remaining > 1 {
                width -= 1;
                threshold >>= 1;
            }
        }
        if remaining != 1 {
            return Err(Error::Malformed("an FSE table's counts do not fill it"));
        }
        let used = bits.bytes();
        if used > input.len() {
            return Err(Error::Truncated);
        }
        Ok((
            Self {
                counts,
                len: symbol,
                log,
            },
            used,
        ))
    }
}

/// A state of a decoding table: the symbol it gives, and how to reach the next state:
/// read `bits` bits and add them to `base`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) symbol: u8,
    pub(crate) bits: u8,
    pub(crate) base: u16,
}

/// Builds the decoding table of `distribution` into the first `1 << log` states of
/// `table`, as section 4.1.1 lays them out.
pub(crate) fn build(distribution: &Distribution, table: &mut [State]) -> Result<(), Error> {
    let size = 1usize << distribution.log;
    let table = &mut table[..size];
    let counts = &distribution.counts[..distribution.len];
    // Symbols of "less than 1" take the last states, one each.
    let mut high = size;
    let mut next = [0u16; 256];
    for (symbol, &count) in counts.iter().enumerate() {
        if count == -1 {
            high -= 1;
            table[high].symbol = symbol as u8;
            next[symbol] = 1;
        } else {
            next[symbol] = count.max(0) as u16;
        }
    }
    // The others are spread over the rest with a step that visits every state once.
    let step = (size >> 1) + (size >> 3) + 3;
    let mask = size - 1;
    let mut position = 0;
    for (symbol, &count) in counts.iter().enumerate() {
        for _ in 0..count.max(0) {
            table[position].symbol = symbol as u8;
            position = (position + step) & mask;
            while position >= high {
                position = (position + step) & mask;
            }
        }
    }
    if position != 0 {
        return Err(Error::Malformed("an FSE table's counts do not fill it"));
    }
    // A symbol's states, in order, each take a share of the table: the first ones a
    // double share, which costs one bit more.
    for state in table.iter_mut() {
        let symbol = usize::from(state.symbol);
        let count = next[symbol];
        next[symbol] += 1;
        let bits = distribution.log - (15 - count.leading_zeros());
        state.bits = bits as u8;
        state.base = ((u32::from(count) << bits) - size as u32) as u16;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The predefined distribution of literal lengths, and the first rows of its table in
    /// the format's Appendix A.
    #[test]
    fn builds_the_predefined_table_of_appendix_a() {
        let distribution = Distribution::of(
            &[
                4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1,
                1, 1, 1, 1, -1, -1, -1, -1,
            ],
            6,
        );
        let mut table = [State::default(); 64];
        build(&distribution, &mut table).unwrap();
        let rows = [
            (0, 0, 4, 0),
            (1, 0, 4, 16),
            (2, 1, 5, 32),
            (3, 3, 5, 0),
            (10, 14, 6, 0),
            (17, 25, 5, 32),
            (38, 25, 4, 0),
            (39, 25, 4, 16),
            (43, 0, 4, 48),
            (60, 35, 6, 0),
            (63, 32, 6, 0),
        ];
        for (state, symbol, bits, base) in rows {
            assert_eq!(table[state], State { symbol, bits, base }, "state {state}");
        }
    }

    /// A description written by hand: an accuracy of 5, then two symbols of 16 each.
    #[test]
    fn reads_what_a_description_says() {
        // Bits 0-3: 0, the accuracy less 5. With 33 points left, 17 (a count of 16, plus
        // one) is a small value, read in 5 bits; then 17 left, and 17 is read as 31 in
        // 5 bits, less 14.
        let (distribution, used) = Distribution::read(&[0x10, 0x3F], 9, 35).unwrap();
        assert_eq!(distribution.log, 5);
        assert_eq!(&distribution.counts[..distribution.len], &[16, 16]);
        assert_eq!(used, 2);
    }
}

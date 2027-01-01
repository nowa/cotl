//! The blocks of a deflate stream (RFC 1951, section 3.2): stored bytes, or literals
//! and copies in the fixed codes or in codes that the block brings.

use super::bits::Bits;
use super::huffman::{Kind, Table};
use super::output::Output;
use crate::unpack::Error;

/// Of each code of a length, the least length and the bits that follow the code
/// (RFC 1951, section 3.2.5).
const LENGTHS: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];

/// Of each code of a distance, the least distance and the bits that follow the code.
const DISTANCES: [(u16, u8); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 1),
    (7, 1),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 4),
    (49, 4),
    (65, 5),
    (97, 5),
    (129, 6),
    (193, 6),
    (257, 7),
    (385, 7),
    (513, 8),
    (769, 8),
    (1_025, 9),
    (1_537, 9),
    (2_049, 10),
    (3_073, 10),
    (4_097, 11),
    (6_145, 11),
    (8_193, 12),
    (12_289, 12),
    (16_385, 13),
    (24_577, 13),
];

/// The order in which a dynamic block gives the lengths of the code of its lengths
/// (RFC 1951, section 3.2.7).
const ORDER: [u8; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// The symbol that ends a block.
const END: u16 = 256;
/// The most literals and lengths that a dynamic block may bring, and the most
/// distances.
const LITERALS: usize = 286;
const FAR: usize = 30;

/// The codes of a block: of its literals and lengths, and of its distances.
type Codes = (Table, Table);

/// Reads the blocks of a stream, to the end of its last one.
pub(crate) fn read(bits: &mut Bits<'_>, output: &mut Output<'_, '_>) -> Result<(), Error> {
    let mut fixed = None;
    loop {
        output.begins_a_block()?;
        let last = bits.read(1)? == 1;
        match bits.read(2)? {
            0 => stored(bits, output)?,
            1 => {
                // Built at the first fixed block of a stream, and where they are kept:
                // a stream may have a block in every ten bits.
                let codes = match &mut fixed {
                    Some(codes) => codes,
                    none => none.insert(fixed_codes()?),
                };
                compressed(bits, output, codes)?;
            }
            2 => {
                let codes = dynamic(bits)?;
                compressed(bits, output, &codes)?;
            }
            _ => return Err(Error::Malformed("a block of the type that is kept back")),
        }
        if last {
            return Ok(());
        }
    }
}

/// A stored block: its length twice, the second time with every bit turned, and its
/// bytes, from the next whole byte on.
fn stored(bits: &mut Bits<'_>, output: &mut Output<'_, '_>) -> Result<(), Error> {
    bits.align();
    let length = bits.read(16)?;
    let turned = bits.read(16)?;
    if length != !turned & 0xFFFF {
        return Err(Error::Malformed("a stored block whose two lengths differ"));
    }
    let length = length as usize;
    output.extend(bits.bytes(length)?)
}

/// The codes of a fixed block (RFC 1951, section 3.2.6).
fn fixed_codes() -> Result<Codes, Error> {
    let mut literals = [8_u8; 288];
    literals[144..256].fill(9);
    literals[256..280].fill(7);
    Ok((
        Table::new(&literals, Kind::Symbols)?,
        Table::new(&[5; 32], Kind::Symbols)?,
    ))
}

/// The codes that a dynamic block brings (RFC 1951, section 3.2.7).
fn dynamic(bits: &mut Bits<'_>) -> Result<Codes, Error> {
    let literals = bits.read(5)? as usize + 257;
    let far = bits.read(5)? as usize + 1;
    let given = bits.read(4)? as usize + 4;
    if literals > LITERALS || far > FAR {
        return Err(Error::Malformed(
            "more lengths or distances than deflate has",
        ));
    }
    let mut of_lengths = [0_u8; ORDER.len()];
    for &symbol in ORDER.iter().take(given) {
        of_lengths[usize::from(symbol)] = bits.read(3)? as u8;
    }
    let code = Table::new(&of_lengths, Kind::Lengths)?;
    let mut lengths = [0_u8; LITERALS + FAR];
    let all = literals + far;
    let mut at = 0;
    while at < all {
        let (length, times) = match code.read(bits)? {
            16 => {
                // zlib reads how many times before it looks for the length.
                let times = 3 + bits.read(2)? as usize;
                let Some(&before) = at.checked_sub(1).and_then(|at| lengths.get(at)) else {
                    return Err(Error::Malformed("a repeat with no length before it"));
                };
                (before, times)
            }
            17 => (0, 3 + bits.read(3)? as usize),
            18 => (0, 11 + bits.read(7)? as usize),
            length => (length as u8, 1),
        };
        let Some(run) = lengths[..all].get_mut(at..at + times) else {
            return Err(Error::Malformed("a repeat past the last length"));
        };
        run.fill(length);
        at += times;
    }
    if lengths[usize::from(END)] == 0 {
        return Err(Error::Malformed("no code for the end of the block"));
    }
    let (literals, far) = lengths[..all].split_at(literals);
    Ok((
        Table::new(literals, Kind::Symbols)?,
        Table::new(far, Kind::Symbols)?,
    ))
}

/// The literals and copies of a block, to its end.
fn compressed(
    bits: &mut Bits<'_>,
    output: &mut Output<'_, '_>,
    codes: &Codes,
) -> Result<(), Error> {
    let (literals, far) = codes;
    loop {
        let symbol = literals.read(bits)?;
        if let Ok(byte) = u8::try_from(symbol) {
            output.push(byte)?;
            continue;
        }
        if symbol == END {
            return Ok(());
        }
        let Some(&(least, more)) = LENGTHS.get(usize::from(symbol - END - 1)) else {
            return Err(Error::Malformed("a length that deflate does not have"));
        };
        let length = usize::from(least) + bits.read(u32::from(more))? as usize;
        let Some(&(least, more)) = DISTANCES.get(usize::from(far.read(bits)?)) else {
            return Err(Error::Malformed("a distance that deflate does not have"));
        };
        let distance = usize::from(least) + bits.read(u32::from(more))? as usize;
        output.copy(distance, length)?;
    }
}

//! Deflate (RFC 1951) and the two formats that carry it: zlib's (RFC 1950) and gzip's
//! (RFC 1952). Data is taken or refused as zlib takes or refuses it.

mod bits;
mod blocks;
mod huffman;
mod output;
mod sums;

use bits::Bits;
use output::Output;

use super::{Error, Meter};

/// What zlib's format holds: a header of two bytes, blocks, and the Adler-32 of what they give.
pub(super) fn zlib(data: &[u8], meter: &mut Meter<'_>) -> Result<Vec<u8>, Error> {
    let Some((&[method, flags], blocks)) = data.split_first_chunk::<2>() else {
        return Err(Error::Truncated);
    };
    if (u16::from(method) << 8 | u16::from(flags)) % 31 != 0 || method & 0x0F != 8 {
        return Err(Error::NotOne);
    }
    if method >> 4 > 7 {
        return Err(Error::Malformed("its window is over 32 KiB"));
    }
    if flags & 0x20 != 0 {
        return Err(Error::Dictionary);
    }
    let mut output = Output::new(meter);
    let mut bits = Bits::new(blocks);
    blocks::read(&mut bits, &mut output)?;
    bits.align();
    let sum = bits.bytes(4)?;
    if sum != sums::adler32(output.part()).to_be_bytes() {
        return Err(Error::Checksum);
    }
    if bits.read_bytes() != blocks.len() {
        return Err(Error::Behind);
    }
    output.ends()
}

/// What gzip's format holds: members one behind another, of which each is a header, blocks, and
/// the CRC-32 and the length of what they give.
pub(super) fn gzip(mut data: &[u8], meter: &mut Meter<'_>) -> Result<Vec<u8>, Error> {
    let mut output = Output::new(meter);
    let mut is_first = true;
    loop {
        let blocks = match header(data) {
            Err(Error::NotOne) if !is_first => return Err(Error::Behind),
            read => read?,
        };
        output.begins_a_part();
        let mut bits = Bits::new(blocks);
        blocks::read(&mut bits, &mut output)?;
        bits.align();
        let end = bits.bytes(8)?;
        let (sum, length) = end.split_at(4);
        let part = output.part();
        if sum != sums::crc32(part).to_le_bytes() || length != (part.len() as u32).to_le_bytes() {
            return Err(Error::Checksum);
        }
        data = &blocks[bits.read_bytes()..];
        if data.is_empty() {
            return output.ends();
        }
        is_first = false;
    }
}

/// What stands behind the header of a member (RFC 1952, section 2.3).
fn header(data: &[u8]) -> Result<&[u8], Error> {
    const CHECKED: u8 = 1 << 1;
    const MORE: u8 = 1 << 2;
    const NAME: u8 = 1 << 3;
    const COMMENT: u8 = 1 << 4;
    const MAGIC: [u8; 2] = [0x1F, 0x8B];
    if !data.starts_with(&MAGIC) {
        let begins = data.len() < MAGIC.len() && MAGIC.starts_with(data);
        return Err(if begins {
            Error::Truncated
        } else {
            Error::NotOne
        });
    }
    let Some((&[_, _, method, flags, ..], mut rest)) = data.split_first_chunk::<10>() else {
        return Err(Error::Truncated);
    };
    if method != 8 {
        return Err(Error::Malformed("its method is other than deflate"));
    }
    if flags & 0xE0 != 0 {
        return Err(Error::Malformed("a flag of its header is kept back"));
    }
    if flags & MORE != 0 {
        let (length, more) = rest.split_first_chunk::<2>().ok_or(Error::Truncated)?;
        let length = usize::from(u16::from_le_bytes(*length));
        rest = more.get(length..).ok_or(Error::Truncated)?;
    }
    for text in [NAME, COMMENT] {
        if flags & text != 0 {
            let end = rest.iter().position(|byte| *byte == 0);
            rest = &rest[end.ok_or(Error::Truncated)? + 1..];
        }
    }
    if flags & CHECKED != 0 {
        let header = &data[..data.len() - rest.len()];
        let (sum, more) = rest.split_first_chunk::<2>().ok_or(Error::Truncated)?;
        if *sum != (sums::crc32(header) as u16).to_le_bytes() {
            return Err(Error::Malformed("the checksum of its header is another"));
        }
        rest = more;
    }
    Ok(rest)
}

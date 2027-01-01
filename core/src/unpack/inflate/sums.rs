//! The checksums: Adler-32 (RFC 1950, section 8.2) and CRC-32 (RFC 1952, section 8).

use std::sync::OnceLock;

/// The largest prime below 65,536.
const BASE: u32 = 65_521;
/// The most bytes that are added before the sums are reduced: with more, the second sum could
/// pass 32 bits.
const MOST: usize = 5_552;

pub(super) fn adler32(bytes: &[u8]) -> u32 {
    let (mut first, mut second) = (1_u32, 0_u32);
    for some in bytes.chunks(MOST) {
        for &byte in some {
            first += u32::from(byte);
            second += first;
        }
        first %= BASE;
        second %= BASE;
    }
    second << 16 | first
}

/// What a byte makes of the sum with so many bytes of zero behind it, from none to seven: eight
/// bytes are taken at a time. They are worked out once in a process, since as a part of it they
/// would be 8 KiB that hardly pack.
type Tables = [[u32; 256]; 8];

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Box<Tables>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut tables = Box::new([[0; 256]; 8]);
        for (byte, entry) in (0..).zip(&mut tables[0]) {
            *entry = (0..8).fold(byte, |sum: u32, _| {
                (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg())
            });
        }
        for behind in 1..8 {
            for byte in 0..256 {
                let before = tables[behind - 1][byte];
                tables[behind][byte] = (before >> 8) ^ tables[0][(before & 0xFF) as usize];
            }
        }
        tables
    })
}

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let tables = tables();
    let mut sum = !0_u32;
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        let word = u64::from_le_bytes(*word) ^ u64::from(sum);
        sum = word
            .to_le_bytes()
            .iter()
            .zip(tables.iter().rev())
            .fold(0, |sum, (byte, table)| sum ^ table[usize::from(*byte)]);
    }
    for byte in rest {
        sum = (sum >> 8) ^ tables[0][usize::from(sum as u8 ^ byte)];
    }
    !sum
}

#[cfg(test)]
mod tests {
    use super::{BASE, MOST, adler32, crc32};

    #[test]
    fn the_sums_are_those_of_the_specifications() {
        for (text, adler, crc) in [
            ("", 1, 0),
            ("a", 0x0062_0062, 0xE8B7_BE43),
            ("hello", 0x062C_0215, 0x3610_A686),
            ("123456789", 0x091E_01DE, 0xCBF4_3926),
            ("Wikipedia", 0x11E6_0398, 0xADAA_C02E),
        ] {
            assert_eq!(adler32(text.as_bytes()), adler, "{text}");
            assert_eq!(crc32(text.as_bytes()), crc, "{text}");
        }
    }

    /// The bytes one after another, at each length that a word and a piece may end at.
    #[test]
    fn a_sum_of_pieces_is_that_of_the_bytes() {
        for length in (0..40).chain([MOST - 1, MOST, MOST + 1, 3 * MOST + 7]) {
            for bytes in [
                vec![0xFF; length],
                (0..length)
                    .map(|i| ((i * i) >> 3) as u8)
                    .collect::<Vec<u8>>(),
            ] {
                let (mut first, mut second, mut crc) = (1_u32, 0_u32, !0_u32);
                for &byte in &bytes {
                    first = (first + u32::from(byte)) % BASE;
                    second = (second + first) % BASE;
                    crc ^= u32::from(byte);
                    for _ in 0..8 {
                        crc = if crc & 1 == 1 {
                            crc >> 1 ^ 0xEDB8_8320
                        } else {
                            crc >> 1
                        };
                    }
                }
                assert_eq!(adler32(&bytes), second << 16 | first, "{length}");
                assert_eq!(crc32(&bytes), !crc, "{length}");
            }
        }
    }
}

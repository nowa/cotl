//! XXH64, as the [xxHash specification] describes it: the hash that a frame's checksum
//! takes the low 32 bits of, with a seed of 0, and that the kernel writes after a
//! checkpoint.
//!
//! [xxHash specification]: https://github.com/Cyan4973/xxHash/blob/dev/doc/xxhash_spec.md

const PRIME_1: u64 = 0x9E37_79B1_85EB_CA87;
const PRIME_2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const PRIME_3: u64 = 0x1656_67B1_9E37_79F9;
const PRIME_4: u64 = 0x85EB_CA77_C2B2_AE63;
const PRIME_5: u64 = 0x27D4_EB2F_1656_67C5;

/// The XXH64 of `bytes` with `seed`.
pub(super) fn xxh64(bytes: &[u8], seed: u64) -> u64 {
    let (stripes, mut rest) = bytes.as_chunks::<32>();
    let mut hash = if bytes.len() >= 32 {
        let mut lanes = [
            seed.wrapping_add(PRIME_1).wrapping_add(PRIME_2),
            seed.wrapping_add(PRIME_2),
            seed,
            seed.wrapping_sub(PRIME_1),
        ];
        for stripe in stripes {
            for (lane, word) in lanes.iter_mut().zip(stripe.as_chunks::<8>().0) {
                *lane = round(*lane, u64::from_le_bytes(*word));
            }
        }
        let [one, two, three, four] = lanes;
        let mut hash = one
            .rotate_left(1)
            .wrapping_add(two.rotate_left(7))
            .wrapping_add(three.rotate_left(12))
            .wrapping_add(four.rotate_left(18));
        for lane in lanes {
            hash = (hash ^ round(0, lane))
                .wrapping_mul(PRIME_1)
                .wrapping_add(PRIME_4);
        }
        hash
    } else {
        seed.wrapping_add(PRIME_5)
    };
    hash = hash.wrapping_add(bytes.len() as u64);

    while let Some((word, after)) = rest.split_first_chunk::<8>() {
        hash ^= round(0, u64::from_le_bytes(*word));
        hash = hash
            .rotate_left(27)
            .wrapping_mul(PRIME_1)
            .wrapping_add(PRIME_4);
        rest = after;
    }
    if let Some((word, after)) = rest.split_first_chunk::<4>() {
        hash ^= u64::from(u32::from_le_bytes(*word)).wrapping_mul(PRIME_1);
        hash = hash
            .rotate_left(23)
            .wrapping_mul(PRIME_2)
            .wrapping_add(PRIME_3);
        rest = after;
    }
    for &byte in rest {
        hash ^= u64::from(byte).wrapping_mul(PRIME_5);
        hash = hash.rotate_left(11).wrapping_mul(PRIME_1);
    }

    hash ^= hash >> 33;
    hash = hash.wrapping_mul(PRIME_2);
    hash ^= hash >> 29;
    hash = hash.wrapping_mul(PRIME_3);
    hash ^ (hash >> 32)
}

fn round(lane: u64, word: u64) -> u64 {
    lane.wrapping_add(word.wrapping_mul(PRIME_2))
        .rotate_left(31)
        .wrapping_mul(PRIME_1)
}

#[cfg(test)]
mod tests {
    use super::xxh64;

    /// Values that the reference implementation's `xxhsum -H64` gives: short texts, and
    /// the first bytes of a fixed pattern at each length the stripes and the rest of
    /// the algorithm meet.
    #[test]
    fn known_values() {
        assert_eq!(xxh64(b"", 0), 0xEF46_DB37_51D8_E999);
        assert_eq!(xxh64(b"a", 0), 0xD24E_C4F1_A98C_6E5B);
        assert_eq!(xxh64(b"abc", 0), 0x44BC_2CF5_AD77_0999);
        assert_eq!(
            xxh64(b"Nobody inspects the spammish repetition", 0),
            0xFBCE_A83C_8A37_8BF1
        );

        let pattern: Vec<u8> = (0..2367u64)
            .map(|i| ((i * i * 31 + i * 7 + 3) >> 2) as u8)
            .collect();
        let known = [
            (1, 0xE934_A84A_DB05_2768),
            (4, 0x6FDA_DE1A_97C8_8DC8),
            (7, 0x0BBE_98E3_4258_7A61),
            (8, 0x499A_48B9_4F0E_0894),
            (14, 0x0AB9_00D0_FB44_D99C),
            (31, 0x5544_742A_63AE_6592),
            (32, 0xECDC_D2EC_5AEC_5A14),
            (33, 0xFD9F_EEC3_B55C_8BF9),
            (63, 0x5D94_D76E_653F_BC22),
            (64, 0x3CE0_AA2A_C45E_64B3),
            (100, 0x9C3E_234B_8CA5_6848),
            (222, 0x9782_38A2_20E2_4095),
            (2367, 0x1CCC_81DC_4B22_87F6),
        ];
        for (length, hash) in known {
            assert_eq!(xxh64(&pattern[..length], 0), hash, "length {length}");
        }
    }
}

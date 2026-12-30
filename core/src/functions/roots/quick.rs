//! The quick way to a logarithm: with whole numbers of 128 bits. It is off by a little,
//! and it is known by how much at most. Where that could change which `num` is the
//! nearest, it says nothing, and the way with more places in [`super`] is taken. That is
//! rare. So the result is the same as if there were no quick way.
//!
//! A number is `2^h * p` with a `p` from 1 up to 2. The first six bits of `p` behind the
//! point tell a `c` of [`INVERSES`] for which `r = p * c / 1024` is next to 1, and `r` is
//! exact in 64 bits. Then the logarithm is
//!
//! ```text
//! h * log(2) + log(1024 / c) + log(r)
//! ```
//!
//! The first two are of [`LOGS`], and the last is `2 * atanh((r - 1) / (r + 1))`. A number
//! next to 1 has a `c` of 1024 with an `h` of 0, or a `c` of 512 with an `h` of -1. Both
//! ways the first two are 0 together, and nothing is lost of a logarithm next to 0.
//!
//! # How far off it is
//!
//! In last places of the 128 bits, of which the highest is set.
//!
//! - **`log(r)`.** `(r - 1) / (r + 1)` is below 1/128 on either side of 0, so its square `z`
//!   is below 2^-14. The quotient is too small by less than 1, `z` by less than 2, and
//!   each sum of its powers by less than 2 as well. The powers that are left out begin
//!   with `z^9 / 19`, and are less than 1 together. Then the logarithm is too small by less
//!   than 4, and by less than 8 once its highest bit is set.
//! - **The sum,** where it is one. Of its 116 places behind the point, a logarithm of the
//!   table is off by half of the last at most, and `log(r)` loses less than one. With an
//!   `h` of -1, 0 or 1, that is less than 2.1 places, of a logarithm that is 2^-7 at the
//!   least: 2.1 * 2^-109 of it. With another `h`, it is less than 4 * 2^-116 of it.
//! - **The quotient of two** is off by twice that part, and by less than 4 for what is left
//!   out as it is worked out. 2^128 is more than any size, so it is off by less than 2^21.1.

/// The most that a result is off, as a power of 2.
const OFF: u32 = 22;

/// How many places behind the point a logarithm of the table has. There are 11 bits before
/// it, for up to 1,074 times the logarithm of 2, and the sign.
const PLACES: i32 = 116;

/// `c` for each of the 64 parts of the numbers from 1 up to 2: 1024 by the middle of the
/// part, to the nearest whole number. For the first and the last part it is by their ends
/// at 1 and at 2.
const INVERSES: [u16; 64] = [
    1024, 1001, 986, 971, 957, 943, 930, 917, 904, 892, 880, 868, 857, 846, 835, 824, 814, 804,
    794, 785, 776, 767, 758, 749, 741, 732, 724, 716, 708, 701, 694, 686, 679, 672, 665, 659, 652,
    646, 639, 633, 627, 621, 615, 610, 604, 599, 593, 588, 583, 577, 572, 567, 563, 558, 553, 548,
    544, 539, 535, 531, 526, 522, 518, 512,
];

/// The logarithm of 1024 / c for each `c` of [`INVERSES`]. The last is that of 2.
const LOGS: [u128; 64] = [
    0x0000_0000_0000_0000_0000_0000_0000_0000,
    0x0000_5d0c_874f_401b_4a69_0fe9_4778_40b9,
    0x0000_9ae4_5fd5_0983_57d5_ef9e_b355_78b9,
    0x0000_d9ae_ecda_c5d5_674d_6cf5_58e4_3106,
    0x0001_152b_799b_b3cc_89ad_f1f9_efad_e027,
    0x0001_5188_7422_6130_a1d9_6258_b3d8_a8f8,
    0x0001_8a64_77a9_1dc2_8c0a_f9bd_6df6_f7b8,
    0x0001_c40d_6425_a5cb_1121_d193_0dc8_acd0,
    0x0001_fe89_139d_bd56_594d_82f7_a81b_1b25,
    0x0002_3545_6fc4_7ee5_3c72_21c4_c9a2_1033,
    0x0002_6cbf_9602_b202_c5f5_0469_6e51_2b2a,
    0x0002_a4fc_bc94_36b1_9f47_2b4b_ee35_2015,
    0x0002_d93a_0fa4_07f8_e301_4099_348d_8c1c,
    0x0003_0e24_26ea_1d32_8eb4_2f9a_f751_4ff3,
    0x0003_43bf_881e_36fe_1f0f_fb0c_87f3_80bd,
    0x0003_7a10_e707_7b15_a1dd_355f_6a51_6d74,
    0x0003_ac14_2ff2_06a2_91f9_03df_2c72_4311,
    0x0003_deb5_bc9b_9ffc_bbdd_5348_8e3d_d7e6,
    0x0004_11f9_8337_a0ed_ef88_69cb_f9e3_4426,
    0x0004_40ab_028d_7307_0211_0101_4bcd_1676,
    0x0004_6fe6_58d6_9ae5_376a_8a3d_edb6_ee58,
    0x0004_9fae_bd63_6327_33bf_fa5a_12c9_b4b0,
    0x0004_d007_84ab_b2e8_38ca_a91d_6e2e_4fe7,
    0x0005_00f4_21b3_a9e6_ef57_4487_3083_25a4,
    0x0005_2cf0_1dc9_9fa6_92e5_fbeb_5185_07e9,
    0x0005_5efd_d4f2_347e_b7b7_b975_03ba_4e73,
    0x0005_8c00_c2ce_ab12_4ee0_c672_8fff_cca4,
    0x0005_b983_b9ab_c65c_8595_f088_b61a_335f,
    0x0005_e789_9a1f_3ecf_63e9_77e8_bbc0_dd9d,
    0x0006_103c_7849_99fc_03bd_dc7f_3609_4966,
    0x0006_3957_e6cd_26e0_de27_6376_3baf_fc04,
    0x0006_68d5_70ce_f5ae_7353_5438_beab_1371,
    0x0006_92d8_291b_9774_b330_fba6_2d45_4a28,
    0x0006_bd4a_5492_3374_19d5_6c45_dd3e_8677,
    0x0006_e82e_48b9_d3c8_67ef_d85e_59ca_7f54,
    0x0007_0d4e_0f22_142b_cb77_b679_8b6c_7f12,
    0x0007_390b_c601_91d0_d079_8270_b29f_38ed,
    0x0007_5ee9_eb67_9f67_eea2_3bae_6d24_c121,
    0x0007_8b8a_34f5_c073_05cd_3898_919c_ab02,
    0x0007_b22e_81b4_56b6_2365_a50b_440e_bab2,
    0x0007_d931_052e_49b1_207a_3e09_a97d_288e,
    0x0008_0093_8f38_b0ac_32f4_5d83_da5b_8417,
    0x0008_2857_fd2b_38d2_b19c_3547_71dd_d849,
    0x0008_49c7_d72e_c74d_7ee0_a1ce_c12a_6bc7,
    0x0008_7244_c308_e670_a660_1e00_5d06_dbfb,
    0x0008_9451_278e_cd7f_9cf4_df37_5e65_0292,
    0x0008_bd8d_60be_5ead_89d5_b93a_4b78_4a3d,
    0x0008_e03c_24d7_3003_959b_ddae_1ccc_e248,
    0x0009_0336_bba0_39bf_32e8_28f9_c6bd_61ab,
    0x0009_2d96_2ae6_abb1_2374_01ea_5015_d92a,
    0x0009_513c_3687_6083_695f_3cbc_416a_2418,
    0x0009_7532_61fc_bb2a_5945_bea3_7cce_c73d,
    0x0009_9231_f5ee_9a74_f78e_e4d2_b60d_fa58,
    0x0009_b6bb_f4e9_a7eb_5f9e_af9e_ea07_1993,
    0x0009_db9a_25f2_0188_bb69_43a0_5214_fc46,
    0x000a_00ce_1092_e549_8c36_7879_c5a3_0cd1,
    0x000a_1ecf_f97c_91e2_67b0_b7ef_ae08_e598,
    0x000a_44a2_2f7f_fe65_f306_a23d_cbcd_d9ff,
    0x000a_6324_d7f8_770a_d8c8_b656_4c15_11cf,
    0x000a_81e2_1e6c_75b4_01f8_72c6_5971_0845,
    0x000a_a8a2_7ede_5eb1_3acd_4ca4_5c1e_0797,
    0x000a_c7e6_ee70_0261_c6ff_cba5_7a2d_279f,
    0x000a_e768_f0be_1ae2_ad02_5415_58cf_bbb3,
    0x000b_1721_7f7d_1cf7_9abc_9e3b_3980_3f2f,
];

/// The size of a logarithm: `bits * 2^(exponent - 128)`, with the highest bit set.
struct Size {
    bits: u128,
    exponent: i32,
}

impl Size {
    /// A size that is not 0, from bits of which the highest need not be set.
    fn new(bits: u128, exponent: i32) -> Self {
        let up = bits.leading_zeros();
        Self {
            bits: bits << up,
            exponent: exponent - up as i32,
        }
    }
}

/// The `num` nearest to the logarithm of `x` to the base, or to the natural one, where
/// that is sure. Both are above 0, and the base is not 1.
pub(super) fn nearest_log(x: f64, base: Option<f64>) -> Option<f64> {
    if x == 1.0 {
        return Some(0.0);
    }
    let (mut below, mut size) = log_of(x);
    if let Some(base) = base {
        let (base_below, base) = log_of(base);
        below ^= base_below;
        // What is divided has to be less than what it is divided by.
        let more = size.bits >= base.bits;
        let bits = quotient(size.bits >> u32::from(more), base.bits);
        size = Size::new(bits, size.exponent - base.exponent + i32::from(more));
    }
    let (whole, rest) = (size.bits >> 75, size.bits & ((1 << 75) - 1));
    if rest.abs_diff(1 << 74) < 1 << OFF {
        return None;
    }
    let whole = whole as u64 + u64::from(rest >> 74 != 0);
    let scale = f64::from_bits(((size.exponent - 53 + 1023) as u64) << 52);
    let nearest = whole as f64 * scale;
    Some(if below { -nearest } else { nearest })
}

/// The natural logarithm of a number above 0 other than 1: whether it is below 0, and its
/// size.
fn log_of(x: f64) -> (bool, Size) {
    const HIDDEN: u64 = 1 << 52;
    const ONE: u64 = 1 << 62;
    let bits = x.to_bits();
    let (mut part, mut halved) = (bits & (HIDDEN - 1), (bits >> 52) as i32 - 1023);
    if halved == -1023 {
        // A number too small for a hidden bit is shifted until it has one.
        let shift = part.leading_zeros() - 11;
        part <<= shift;
        halved += 1 - shift as i32;
    } else {
        part |= HIDDEN;
    }
    let at = (part >> 46) as usize & 63;
    // `part` has 52 places and the inverse 10, so `ONE` is 1.
    let r = part * u64::from(INVERSES[at]);
    let sum = i128::from(halved) * LOGS[63] as i128 + LOGS[at] as i128;
    if r == ONE {
        return (sum < 0, Size::new(sum.unsigned_abs(), 128 - PLACES));
    }
    let (left_below, left) = (r < ONE, twice_atanh(r.abs_diff(ONE), r + ONE));
    if sum == 0 {
        return (left_below, left);
    }
    // `left` is below 1/64 and not below 2^-62, so this shifts by 18 to 74.
    let left = (left.bits >> (128 - PLACES - left.exponent)) as i128;
    let sum = if left_below { sum - left } else { sum + left };
    (sum < 0, Size::new(sum.unsigned_abs(), 128 - PLACES))
}

/// `2 * atanh(n / d)` for an `n / d` above 0 and below 1/128: twice the sum of s, s^3/3,
/// s^5/5 and so on, up to s^17/17.
fn twice_atanh(n: u64, d: u64) -> Size {
    /// 1/17, 1/15 and so on down to 1/3, all of whose bits are behind the point.
    const PARTS: [u128; 8] = [
        u128::MAX / 17,
        u128::MAX / 15,
        u128::MAX / 13,
        u128::MAX / 11,
        u128::MAX / 9,
        u128::MAX / 7,
        u128::MAX / 5,
        u128::MAX / 3,
    ];
    let (n_up, d_up) = (n.leading_zeros(), d.leading_zeros());
    let (mut n, d) = (u128::from(n << n_up), u128::from(d << d_up));
    let mut exponent = d_up as i32 - n_up as i32;
    if n >= d {
        // The lowest bit is 0, since `n` is below 2^56 and was shifted up.
        n >>= 1;
        exponent += 1;
    }
    let (first, rest) = ((n << 64) / d, (n << 64) % d);
    let s = (first << 64) | ((rest << 64) / d);
    // `n` is 1 at the least and `d` has 64 bits, so this shifts by 126 at the most.
    let square = upper(s, s) >> (-2 * exponent);
    let more = PARTS
        .iter()
        .fold(0, |more, part| upper(square, part + more));
    Size::new((s >> 1) + (upper(s, more) >> 1), exponent + 2)
}

/// The upper half of the product of two numbers.
fn upper(a: u128, b: u128) -> u128 {
    let halves = |of: u128| (of >> 64, u128::from(of as u64));
    let ((a, a_low), (b, b_low)) = (halves(a), halves(b));
    let (one, one_low) = halves(a * b_low + ((a_low * b_low) >> 64));
    let other = a_low * b + one_low;
    a * b + one + (other >> 64)
}

/// `a / b` with all of its 128 bits behind the point, for an `a` below `b` and a `b` whose
/// highest bit is set.
fn quotient(a: u128, b: u128) -> u128 {
    let (b_high, b_low) = (b >> 64, u128::from(b as u64));
    let mut left = a;
    let mut next = || {
        // 64 bits by the upper half of `b` alone: too many by 2 at the most.
        let (mut of, mut rest) = (left / b_high, left % b_high);
        while of >> 64 != 0 || of * b_low > rest << 64 {
            of -= 1;
            rest += b_high;
            if rest >> 64 != 0 {
                break;
            }
        }
        // Both products are past 128 bits, and what is left of them is not.
        left = (left << 64).wrapping_sub(of.wrapping_mul(b));
        of
    };
    let first = next();
    first << 64 | next()
}

#[cfg(test)]
mod tests {
    use super::super::{LIMBS, Log, nearest_log_with as with_limbs, shift_up, take};
    use super::*;

    /// Numbers of every part of the table, from its first to its last, and of every kind of
    /// size, with those next to 1, to a power of 2 and to the ends.
    fn numbers() -> Vec<f64> {
        let mut numbers = Vec::new();
        for halved in [
            -1074_i32, -1000, -500, -3, -2, -1, 0, 1, 2, 3, 500, 1000, 1023,
        ] {
            let two = 2_f64.powi(halved.max(-1022)) * 2_f64.powi((halved + 1022).min(0));
            for at in 0..64_u64 {
                for low in [0, 1, 2, 3, 0x1234_5678_9abc, (1 << 46) - 2, (1 << 46) - 1] {
                    let part = f64::from_bits((1023 << 52) | at << 46 | low);
                    numbers.push(part * two);
                }
            }
        }
        numbers.retain(|x| *x != 1.0 && *x > 0.0);
        numbers.extend([f64::from_bits(1), f64::from_bits(2), f64::MAX]);
        numbers
    }

    /// How far a size is off from the one with many more places, in its own last ones.
    fn off(size: &Size, exact: &Log) -> u128 {
        let mut limbs = exact.size.clone();
        // The first limb of the exact one is before the point.
        let exponent = 64 - shift_up(&mut limbs) as i32;
        let bits = u128::from(limbs[LIMBS]) << 64 | u128::from(limbs[LIMBS - 1]);
        match size.exponent - exponent {
            0 => size.bits.abs_diff(bits),
            // One of the two is just past a power of 2, where the other is not.
            1 => (size.bits - (1 << 127)) + (bits.wrapping_neg() >> 1),
            -1 => size.bits.wrapping_neg() + (bits - (1 << 127)) * 2,
            _ => u128::MAX,
        }
    }

    #[test]
    fn the_table_is_the_one_that_is_worked_out() {
        for (at, (c, log)) in INVERSES.into_iter().zip(LOGS).enumerate() {
            let middle = 1024.0 * 128.0 / (129 + 2 * at) as f64;
            let by_rule = match at {
                0 => 1024,
                63 => 512,
                _ => middle.round() as u16,
            };
            assert_eq!(c, by_rule, "{at}");
            let mut exact = Log::of(1024.0, LIMBS).size;
            take(&mut exact, &Log::of(f64::from(c), LIMBS).size);
            // Of the first two limbs behind the point, the highest place that the table
            // has not says which of its numbers is the nearest.
            let two = u128::from(exact[LIMBS - 1]) << 64 | u128::from(exact[LIMBS - 2]);
            assert_eq!(log, (two >> 12) + (two >> 11 & 1), "{at}");
        }
    }

    /// As far off as the text above says, at the most.
    #[test]
    fn a_logarithm_is_no_further_off_than_is_said() {
        for x in numbers() {
            let ((below, size), exact) = (log_of(x), Log::of(x, LIMBS));
            assert_eq!(below, exact.below, "{x:e}");
            let next_to_1 = (1.0 - 1.0 / 128.0..1.0 + 1.0 / 64.0).contains(&x);
            let most = if next_to_1 { 8 } else { (21 << 19) / 10 };
            let off = off(&size, &exact);
            assert!(off < most, "{x:e}: {off}");
        }
    }

    #[test]
    fn what_is_said_is_the_nearest() {
        let numbers = numbers();
        let any = |at: usize| Some(numbers[at % numbers.len()]);
        for (at, x) in numbers.iter().enumerate() {
            let bases = [
                None,
                Some(2.0),
                Some(10.0),
                any(at * 7 + 1),
                any(at * 611 + 1),
            ];
            for base in bases {
                if let Some(nearest) = nearest_log(*x, base) {
                    let exact = with_limbs(*x, base, LIMBS);
                    assert_eq!(nearest.to_bits(), exact.to_bits(), "{x:e} {base:?}");
                }
            }
        }
    }

    /// These lie so near to the middle between two numbers that 128 bits do not tell. All
    /// that were found to do so are next to 1, and so is their base, where they have one.
    #[test]
    fn what_is_not_sure_is_left_open() {
        let below_1 = |by: u64| f64::from_bits(1_f64.to_bits() - by);
        for (x, base) in [
            (below_1(2), None),
            (below_1(1), Some(below_1(2))),
            (below_1(2), Some(1.0 + 4.0 * f64::EPSILON)),
        ] {
            assert_eq!(nearest_log(x, base), None, "{x:e} {base:?}");
        }
    }

    #[test]
    fn the_product_and_the_quotient_are_exact_but_for_what_is_left_out() {
        let ends = [
            1,
            2,
            (1 << 64) - 1,
            1 << 64,
            (1 << 64) + 1,
            1 << 127,
            u128::MAX - 1,
            u128::MAX,
        ];
        for a in ends {
            for b in ends {
                // The lower halves of the four parts, and the upper half of their sum.
                let [a, b] = [a, b].map(|of| [of >> 64, u128::from(of as u64)]);
                let lower = a[1] * b[1];
                let middle = [a[0] * b[1], a[1] * b[0], lower >> 64];
                let carry = middle.iter().map(|of| u128::from(*of as u64)).sum::<u128>() >> 64;
                let exact = a[0] * b[0] + middle.iter().map(|of| of >> 64).sum::<u128>() + carry;
                let [a, b] = [a, b].map(|of| of[0] << 64 | of[1]);
                assert_eq!(upper(a, b), exact, "{a} {b}");
                if a < b && b >> 127 == 1 {
                    // a * 2^128 = q * b + r with an r below b, by the lower halves alone,
                    // where the upper ones say that no more than one is missing.
                    let q = quotient(a, b);
                    assert!(upper(q, b) <= a && a - upper(q, b) <= 1, "{a} {b}");
                    assert!(q.wrapping_mul(b).wrapping_neg() < b, "{a} {b}");
                }
            }
        }
    }
}

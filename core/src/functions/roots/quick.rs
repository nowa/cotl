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
//!
//! # Powers
//!
//! `x` at the power `y` is *e* at the power `y * log(x)`, and that is 2 at the power
//! `y * log(x) / log(2)`: a whole `h`, by which the result is doubled, and an `f` from 0 up to
//! 1. Of a result that a `num` may hold, the power of 2 is within 1,100 of 0.
//!
//! - **The power** is off by less than 2^-107.7 of itself: by that much for the logarithm, and
//!   by a few last places for the two products. That is less than 2^-97.5, whatever it is.
//! - **2 at `f`** is off by as much of itself, times the logarithm of 2, and by fewer than 40
//!   last places for the products and for what is left out of the sum. With 127 places
//!   behind the point it is below 2, so it is off by less than 2^30 of its last.
//!
//! *e* at a power is less far off, for there is no logarithm.

pub(super) mod angles;

use super::{parts, two_to};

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
    let nearest = told(&size)?;
    Some(if below { -nearest } else { nearest })
}

/// The `num` nearest to a size that is off by no more than [`OFF`] says, where that is sure.
/// It is neither too small nor too large for a `num` with all its bits.
fn told(size: &Size) -> Option<f64> {
    let (whole, rest) = (size.bits >> 75, size.bits & ((1 << 75) - 1));
    if rest.abs_diff(1 << 74) < 1 << OFF {
        return None;
    }
    let whole = whole as u64 + u64::from(rest >> 74 != 0);
    let scale = f64::from_bits(((size.exponent - 53 + 1023) as u64) << 52);
    Some(whole as f64 * scale)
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

/// 1 / log(2), as the bits of a [`Size`] with the exponent 1.
const INVERSE_OF_LOG_2: u128 = 0xb8aa_3b29_5c17_f0bb_be87_fed0_691d_3e88;

/// The logarithm of 2, all of whose bits are behind the point.
const LOG_OF_2: u128 = 0xb172_17f7_d1cf_79ab_c9e3_b398_03f2_f6af;

/// 2 at a power of 0/64, 1/64 and so on up to 63/64, with 127 places behind the point and
/// what is behind those left out.
const POWERS: [u128; 64] = [
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0x8164_d1f3_bc03_0773_7be5_6527_bd14_def4,
    0x82cd_8698_ac2b_a1d7_3e2a_475b_4652_0bff,
    0x843a_28c3_acde_4046_1af9_2eca_13fd_1582,
    0x85aa_c367_cc48_7b14_c5c9_5b8c_2154_c1b2,
    0x871f_6196_9e8d_1010_3a17_27c5_7b52_a956,
    0x8898_0e80_92da_8527_5df8_d76c_98c6_7562,
    0x8a14_d575_496e_fd9a_080c_a1d9_2c36_80c2,
    0x8b95_c1e3_ea8b_d6e6_fbe4_6287_58a5_3c90,
    0x8d1a_df5b_7e5b_a9e5_b4c7_b496_8e41_ad36,
    0x8ea4_398b_45cd_53c0_2dc0_144c_8783_d4c5,
    0x9031_dc43_1466_b1dc_7758_14a8_494e_87e2,
    0x91c3_d373_ab11_c336_0fd6_d8e0_ae5a_c9d8,
    0x935a_2b2f_13e6_e92b_d339_940e_9d92_4ee7,
    0x94f4_efa8_fef7_0961_2e8a_fad1_2551_de54,
    0x9694_2d37_2018_5a00_48ea_9b68_3a9c_22c4,
    0x9837_f051_8db8_a96f_46ad_2318_2e42_f6f6,
    0x99e0_4593_20b7_fa64_e430_86cb_34b5_fcae,
    0x9b8d_39b9_d54e_5538_a2a8_17a2_a3cc_3f1f,
    0x9d3e_d9a7_2cff_b750_de49_4cf0_50e9_9b0b,
    0x9ef5_3260_91a1_11ad_a091_1f09_ebb9_fdd1,
    0xa0b0_510f_b971_4fc2_192d_c79e_db0f_d9a9,
    0xa270_4303_0c49_6818_9b7a_04ef_80cf_dea7,
    0xa435_15ae_09e6_809e_0d1d_b483_1781_e1ee,
    0xa5fe_d6a9_b151_38ea_1cbd_7f62_1710_701b,
    0xa7cd_93b4_e965_3569_9ec5_b4d5_039f_72af,
    0xa9a1_5ab4_ea7c_0ef8_541e_24ec_3531_fa73,
    0xab7a_39b5_a93e_d337_6580_23b2_759e_0079,
    0xad58_3eea_42a1_4ac6_4980_a8c8_f59a_2ec4,
    0xaf3b_78ad_690a_4374_df26_101c_cbb3_5032,
    0xb123_f581_d2ac_258f_87d0_37e9_6d21_5d8e,
    0xb311_c412_a911_2489_3ecf_14dc_798a_519b,
    0xb504_f333_f9de_6484_597d_89b3_754a_be9f,
    0xb6fd_91e3_28d1_7791_0716_5f0d_dd54_1a59,
    0xb8fb_af47_62fb_9ee9_1b87_9778_566b_65a1,
    0xbaff_5ab2_133e_45fb_74d5_19d2_4593_838c,
    0xbd08_a39f_580c_36be_a881_1fb6_6d0f_af7a,
    0xbf17_99b6_7a73_1082_e815_d0ab_cbf0_b850,
    0xc12c_4cca_6670_9456_7c45_7d59_a500_87b5,
    0xc346_ccda_2497_6407_20ec_8561_28b8_3a42,
    0xc567_2a11_5506_dadd_3e2a_d0c9_64dd_9f37,
    0xc78d_74c8_abb9_b15c_c13a_2e39_76c0_277e,
    0xc9b9_bd86_6e2f_27a2_80e1_f92a_0511_697e,
    0xcbec_14fe_f272_7c5c_f490_7c8f_45eb_f6dc,
    0xce24_8c15_1f84_80e3_e235_838f_95f2_c6ed,
    0xd063_33da_ef2b_2594_d6d4_5c65_59a4_d502,
    0xd2a8_1d91_f12a_e45a_1224_8e57_c3de_4028,
    0xd4f3_5aab_cfed_fa1f_5921_deff_a626_2c5a,
    0xd744_fcca_d69d_6af4_39a6_8bb9_902d_3fde,
    0xd99d_15c2_78af_d7b5_fe87_3dec_a3e1_2bab,
    0xdbfb_b797_daf2_3755_3d84_0d5a_9e29_aa64,
    0xde60_f482_5e0e_9123_dd07_a2d9_e846_6859,
    0xe0cc_deec_2a94_e111_0658_9504_8dd3_33ca,
    0xe33f_8972_be8a_5a51_09bf_e907_9598_0eec,
    0xe5b9_06e7_7c83_48a8_1e5e_8f4a_4edb_b0ec,
    0xe839_6a50_3c4b_dc68_7917_90d0_ac70_c7dd,
    0xeac0_c6e7_dd24_392e_d02d_75b3_706e_54fa,
    0xed4f_301e_d994_2b84_600d_2db6_a64b_fb12,
    0xefe4_b99b_dcda_f5cb_4656_1cf6_948d_b912,
    0xf281_773c_59ff_b139_e898_0a9c_c8f4_7a4b,
    0xf525_7d15_2486_cc2c_7b9d_0c7a_ed98_0fc3,
    0xf7d0_df73_0ad1_3bb8_fe90_d496_d60f_b6ea,
    0xfa83_b2db_722a_033a_7c25_bb14_315d_7fcc,
    0xfd3e_0c0c_f486_c174_853f_3a59_31e0_ee03,
];

/// The most that a power is off, as a power of 2. The text above says why.
const OFF_OF_A_POWER: u32 = 31;

/// The `num` nearest to *e* at a power other than 0, where that is sure: infinite where it
/// is past the range.
pub(super) fn nearest_exp(x: f64) -> Option<f64> {
    nearest(x < 0.0, raised(x < 0.0, &size_of(x)))
}

/// The `num` nearest to a number above 0 other than 1 at a power other than 0, where that is
/// sure: infinite where it is past the range.
pub(super) fn nearest_power(x: f64, power: f64) -> Option<f64> {
    let (below, size) = power_of_e(x, power);
    nearest(below, raised(below, &size))
}

/// The power of *e* that a number at a power is: whether it is below 0, and its size.
fn power_of_e(x: f64, power: f64) -> (bool, Size) {
    let (below, log) = log_of(x);
    let by = size_of(power);
    let size = Size::new(upper(log.bits, by.bits), log.exponent + by.exponent);
    (below != (power < 0.0), size)
}

/// The size of a number that is not 0, as it is.
fn size_of(x: f64) -> Size {
    let (part, exponent) = parts(x);
    Size::new(u128::from(part), exponent + 128)
}

/// *e* at a power, as `bits * 2^(h - 127)` of which the highest bit is set, or `None` for
/// one that is past 2^11: both ends of the range are within 1,100 of 0. It is 2 at the power
/// `h + f`, with a whole `h` and an `f` from 0 up to 1.
fn raised(below: bool, size: &Size) -> Option<(u128, i32)> {
    if size.exponent > 11 {
        return None;
    }
    let bits = upper(size.bits, INVERSE_OF_LOG_2);
    // `bits` are of 2^(exponent - 128).
    let exponent = size.exponent + 1;
    let (mut h, mut f) = match exponent {
        1.. => ((bits >> (128 - exponent)) as i32, bits << exponent),
        -127..=0 => (0, bits >> -exponent),
        _ => (0, 0),
    };
    if below {
        h = -h - i32::from(f != 0);
        f = f.wrapping_neg();
    }
    Some((two_at(f), h))
}

/// 2 at a power from 0 up to 1, all of whose bits are behind the point: with 127 places
/// behind its own, so that the highest bit is set. It is 2 at a power of [`POWERS`], times
/// *e* at a `t` below 1/92: `1 + t + t^2/2! + t^3/3!` and so on, up to `t^14/14!`.
fn two_at(power: u128) -> u128 {
    /// 1/14!, 1/13! and so on up to 1/2!, all of whose bits are behind the point.
    const PARTS: [u128; 13] = {
        let (mut parts, mut at, mut factorial) = ([0; 13], 13, 1);
        while at > 0 {
            factorial *= 15 - at as u128;
            at -= 1;
            parts[at] = u128::MAX / factorial;
        }
        parts
    };
    let first = POWERS[(power >> 122) as usize];
    let t = upper(power & ((1 << 122) - 1), LOG_OF_2);
    let more = PARTS.iter().fold(0, |more, part| part + upper(t, more));
    first + upper(first, t + upper(t, upper(t, more)))
}

/// The `num` nearest to what [`raised`] gives for a power that is below 0 or is not, where
/// that is sure.
fn nearest(below: bool, raised: Option<(u128, i32)>) -> Option<f64> {
    let Some((bits, h)) = raised else {
        return Some(if below { 0.0 } else { f64::INFINITY });
    };
    if h > 1023 {
        return Some(f64::INFINITY);
    }
    // One below the normal numbers has fewer bits, down to none.
    let held = (h + 1075).min(53);
    if held < 0 {
        // One just below half of the least number may be that half, or more.
        let is_sure = held < -1 || u128::MAX - bits >= 1 << OFF_OF_A_POWER;
        return is_sure.then_some(0.0);
    }
    let (whole, rest) = match held {
        0 => (0, bits),
        _ => (bits >> (128 - held), bits & (u128::MAX >> held)),
    };
    let half = 1 << (127 - held);
    if rest.abs_diff(half) < 1 << OFF_OF_A_POWER {
        return None;
    }
    let whole = whole as u64 + u64::from(rest > half);
    Some(whole as f64 * two_to(h - held + 1))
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
    use super::super::powers::{self, Raised};
    use super::super::{LIMBS, Log, nearest_log_with as with_limbs, shift_up, take};
    use super::*;

    /// All that is below half of the least number is 0, where it is known to be below it.
    #[test]
    fn half_of_the_least_number_is_not_told() {
        assert_eq!(nearest(true, Some((u128::MAX, -1077))), Some(0.0));
        assert_eq!(nearest(true, Some((1 << 127, -1076))), Some(0.0));
        assert_eq!(nearest(true, Some((u128::MAX << 32, -1076))), Some(0.0));
        assert_eq!(nearest(true, Some((u128::MAX << 31, -1076))), None);
        assert_eq!(nearest(true, Some((u128::MAX, -1076))), None);
        assert_eq!(nearest(true, Some((1 << 127, -1075))), None);
        let above = 1 << 127 | 1 << 31;
        assert_eq!(nearest(true, Some((above, -1075))), Some(two_to(-1074)));
    }

    /// A power of 2 comes out as a little more than it is, or as a little less, whose highest
    /// bit then is of half its size. Both say the same number.
    #[test]
    fn a_power_of_2_is_told_from_either_side() {
        for h in -1074..=1024 {
            let two = if h == 1024 { f64::INFINITY } else { two_to(h) };
            for off in [0, 1, (1 << OFF_OF_A_POWER) - 1] {
                assert_eq!(nearest(true, Some((1 << 127 | off, h))), Some(two), "{h}");
                let less = Some((u128::MAX - off, h - 1));
                assert_eq!(nearest(true, less), Some(two), "{h}");
            }
        }
        let mut sides = [0, 0];
        for (at, by) in (-1074..1024)
            .step_by(3)
            .flat_map(|at| [(at, 2), (at, 3), (at, -5)])
        {
            let (x, h) = (two_to(at), at * by);
            if at == 0 || !(-1074..1024).contains(&h) {
                continue;
            }
            assert_eq!(
                nearest_power(x, f64::from(by)),
                Some(two_to(h)),
                "{at} {by}"
            );
            let (below, size) = power_of_e(x, f64::from(by));
            let said = raised(below, &size).expect("in the range").1;
            sides[usize::from(said == h)] += 1;
        }
        assert!(sides.iter().all(|side| *side > 100), "{sides:?}");
    }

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
    pub(super) fn off(size: &Size, exact: &[u64]) -> u128 {
        let mut limbs = exact.to_vec();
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
            let off = off(&size, &exact.size);
            assert!(off < most, "{x:e}: {off}");
        }
    }

    #[test]
    fn the_powers_of_the_table_are_the_ones_that_are_worked_out() {
        for (at, power) in POWERS.into_iter().enumerate().skip(1) {
            let exact = powers::of(2.0, at as f64 / 64.0, LIMBS).raised(LIMBS);
            let exact = exact.expect("a power below 1");
            assert_eq!((power, 0), (upper_bits(&exact), exact.h), "{at}");
        }
        assert_eq!(POWERS[0], 1 << 127);
    }

    fn upper_bits(of: &Raised) -> u128 {
        u128::from(of.bits[LIMBS]) << 64 | u128::from(of.bits[LIMBS - 1])
    }

    /// As far off as the text above says, at the most: numbers of every size at powers that
    /// bring them to every part of the range, and *e* at those.
    #[test]
    fn a_power_is_no_further_off_than_is_said() {
        let hold = |quick: (u128, i32), exact: &Raised, what: (f64, f64)| {
            assert_eq!(quick.1, exact.h, "{what:?}");
            let off = quick.0.abs_diff(upper_bits(exact));
            assert!(off < 1 << 30, "{what:?}: {off}");
        };
        let of_e = [-744.0, -300.5, -2.75, -1e-9, 1e-3, 0.7, 33.3, 709.0];
        for (at, x) in numbers().into_iter().enumerate() {
            let by_e = of_e[at % 8] * (1.0 - 1.0 / (at + 2) as f64);
            let quick = raised(by_e < 0.0, &size_of(by_e)).expect("in the range");
            let exact = powers::of_e(by_e, LIMBS).raised(LIMBS);
            hold(quick, &exact.expect("in the range"), (1_f64.exp(), by_e));
            let power = by_e / x.ln();
            if power.is_finite() && power != 0.0 {
                let (below, size) = power_of_e(x, power);
                let quick = raised(below, &size).expect("in the range");
                let exact = powers::of(x, power, LIMBS).raised(LIMBS);
                hold(quick, &exact.expect("in the range"), (x, power));
            }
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

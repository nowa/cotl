//! The quick way to a sine, to a cosine and to the angle of a point, with whole numbers of
//! 128 bits as in [`super`]. It says nothing where what it is off by could change which
//! `num` is the nearest.
//!
//! # A sine and a cosine
//!
//! An angle is so many quarters of a turn and an `r` of an eighth of one at the most, to
//! either side. Then the result is the sine or the cosine of `r`, or one of them with the
//! other sign. The angle is a whole number `m` below 2^53, times 2 at a power `e`, and
//! what counts is `m * 2^e * 2/pi` without the whole fours in it. So the bits of `2/pi`
//! that only make fours are left out, and the 256 behind them are taken. Those that follow
//! are less than 2^-201 of a quarter. No `num` but 0 is nearer than 2^-62 or so to a whole
//! number of quarters, so what is left has all of its 128 bits.
//!
//! In last places of 128 bits, `r` is off by less than 4: by the bits that are left out,
//! and by one product. The sums of its powers end where the next one is less than 1, and
//! they lose less than 2 with each step but the last few, where what is lost is multiplied
//! by the square of `r`, which is below 0.62, again and again. So a result is off by less
//! than 2^5.
//!
//! # The angle of a point
//!
//! The lesser of the two sides divided by the greater is a `t` of 1 at the most. It is near
//! to one of the 17 sixteenths `c`, and
//!
//! ```text
//! atan(t) = atan(c) + atan((t - c) / (1 + t * c))
//! ```
//!
//! The first is of [`ATANS`]. The second is of a fraction of two whole numbers, which is
//! 1/32 or so at the most, and is worked out by its powers. Where the first is not there,
//! and nothing is taken away from a half or a quarter of a turn, the second is the result,
//! and is off by less than 2^3 of its last places. Otherwise there is a sum with 125 places
//! behind the point, off by less than 4 of the last. It is 2^-5 at the least, so it is off
//! by less than 2^10 of its own last places.

use super::super::parts;
use super::{Size, quotient, size_of, told, upper};

/// 2 divided by pi, after 64 bits before the point: as many as the largest `num` needs.
const TWO_BY_PI: [u64; 21] = [
    0,
    0xa2f9_836e_4e44_1529,
    0xfc27_57d1_f534_ddc0,
    0xdb62_9599_3c43_9041,
    0xfe51_63ab_debb_c561,
    0xb724_6e3a_424d_d2e0,
    0x0649_2eea_09d1_921c,
    0xfe1d_eb1c_b129_a73e,
    0xe882_35f5_2ebb_4484,
    0xe99c_7026_b45f_7e41,
    0x3991_d639_8353_39f4,
    0x9c84_5f8b_bdf9_283b,
    0x1ff8_97ff_de05_980f,
    0xef2f_118b_5a0a_6d1f,
    0x6d36_7ecf_27cb_09b7,
    0x4f46_3f66_9e5f_ea2d,
    0x7527_bac7_ebe5_f17b,
    0x3d07_39f7_8a52_92ea,
    0x6bfb_5fb1_1f8d_5d08,
    0x5603_3046_fc7b_6bab,
    0xf0cf_bc20_9af4_361d,
];

/// Half of pi, as the bits of a [`Size`] with the exponent 1.
const HALF_OF_PI: u128 = 0xc90f_daa2_2168_c234_c4c6_628b_80dc_1cd1;

/// How many places behind the point an angle of [`ATANS`] has. There are two bits before
/// it, for pi, and the sign.
const PLACES: i32 = 125;

/// Pi with so many places.
const PI: i128 = 0x6487_ed51_10b4_611a_6263_3145_c06e_0e69;

/// The angles whose tangents are 0/16, 1/16 and so on up to 1, with so many places.
const ATANS: [i128; 17] = [
    0x0000_0000_0000_0000_0000_0000_0000_0000,
    0x01ff_55bb_72cf_de9c_6d96_4f25_b81c_5c1b,
    0x03fa_b753_5585_edb8_cb22_5e62_7cfa_223c,
    0x05ee_5ed2_f396_c089_a3d8_5a7c_40e4_e3a4,
    0x07d6_dd7e_4b20_3758_ab6e_3cf7_afbd_10bf,
    0x09b1_3b9b_83f5_e5e6_9c5a_bb49_8d27_af33,
    0x0b7b_0ca0_f26f_7847_38aa_3212_2dcf_e448,
    0x0d32_7761_e611_fe5b_6427_c95e_9001_e713,
    0x0ed6_3382_b0dd_a7b4_56fe_445e_cbc3_a8d0,
    0x1065_7e94_db30_cfc5_496d_4139_6c34_a2b8,
    0x11e0_0bab_defe_b3f3_6b90_6bc2_ccb8_86e9,
    0x1345_f01c_ce37_bb44_0844_df1c_4409_fe78,
    0x1497_8fa3_269e_e124_8335_0fe5_48af_b594,
    0x15d5_8987_169b_1810_028e_4bc5_e7ca_40e1,
    0x1700_a7c5_7846_33ce_7965_b4aa_4214_8888,
    0x1819_d0b7_158a_4cc8_113b_ac58_8dd2_5f45,
    0x1921_fb54_442d_1846_9898_cc51_701b_839a,
];

/// The `num` nearest to the sine of an angle, where that is sure, or to that of the angle
/// so many quarters ahead of it. The angle is 2^-27 at the least, to either side of 0.
pub(in super::super) fn nearest_wave(x: f64, ahead: u32) -> Option<f64> {
    let (below, size) = wave_of(x, ahead)?;
    let size = told(&size)?;
    Some(if below { -size } else { size })
}

/// Whether that is below 0, and its size.
fn wave_of(x: f64, ahead: u32) -> Option<(bool, Size)> {
    let (quarters, before, r) = quarters(x.abs())?;
    let quarters = quarters + ahead;
    let is_sine = quarters & 1 == 0;
    // An angle below 0 has the cosine of the one above, and its sine with the other sign.
    let turned = ahead == 0 && x < 0.0;
    let below = turned ^ (quarters & 2 != 0) ^ (is_sine && before);
    Some((below, if is_sine { sine(&r) } else { cosine(&r) }))
}

/// How many quarters of a turn are nearest to an angle, but for whole fours, whether the
/// angle is before those, and by how much.
fn quarters(x: f64) -> Option<(u32, bool, Size)> {
    if x < std::f64::consts::FRAC_PI_4 {
        return Some((0, false, size_of(x)));
    }
    let (part, exponent) = parts(x);
    // The first bit that is taken makes twos, with the highest bit of the product. The
    // exponent is from -53 to 971.
    let first = (exponent + 62) as usize;
    let limb = |at: usize| {
        let two = [first / 64 + at, first / 64 + at + 1].map(|at| u128::from(TWO_BY_PI[at]));
        ((two[0] << 64 | two[1]) >> (64 - first % 64)) as u64
    };
    let (mut product, mut carry) = ([0; 4], 0);
    for at in (0..4).rev() {
        let sum = u128::from(limb(at)) * u128::from(part) + carry;
        (product[at], carry) = (sum & u128::from(u64::MAX), sum >> 64);
    }
    let [one, two, three, four] = product;
    let (high, low) = (one << 64 | two, three << 64 | four);
    let whole = (high >> 126) as u32;
    let (mut high, mut low) = (high << 2 | low >> 126, low << 2);
    let before = high >> 127 == 1;
    if before {
        low = low.wrapping_neg();
        high = (!high).wrapping_add(u128::from(low == 0));
    }
    let up = high.leading_zeros();
    if up == 128 {
        return None;
    }
    let bits = high << up | low >> 1 >> (127 - up);
    let r = Size::new(upper(bits, HALF_OF_PI), 1 - up as i32);
    Some((whole + u32::from(before), before, r))
}

/// 1 divided by the factorials of 15 numbers, each two less than the one before, down to the
/// one that is said. All of their bits are behind the point.
const fn factorials(last: u128) -> [u128; 15] {
    let (mut parts, mut at, mut factorial, mut number) = ([0; 15], 15, 1, 1);
    while at > 0 {
        while number < last + 2 * (15 - at as u128) {
            number += 1;
            factorial *= number;
        }
        at -= 1;
        parts[at] = u128::MAX / factorial;
    }
    parts
}

/// What is taken away from 1 for the powers of an `r` below 1: `r^2/2! - r^4/4!` and so on,
/// or `r^2/3! - r^4/5!`, with all of its bits behind the point.
fn taken(r: &Size, parts: &[u128; 15]) -> u128 {
    let square = square(r);
    let less = |more, part: &u128| part - upper(square, more);
    upper(square, parts.iter().fold(0, less))
}

/// The square of a number below 1, with all of its bits behind the point.
fn square(of: &Size) -> u128 {
    let bits = upper(of.bits, of.bits);
    bits.checked_shr(of.exponent.unsigned_abs() * 2)
        .unwrap_or(0)
}

/// The sine of an angle above 0 and below 1.
fn sine(r: &Size) -> Size {
    /// 1/31!, 1/29! and so on up to 1/3!.
    const PARTS: [u128; 15] = factorials(3);
    Size::new(r.bits - upper(r.bits, taken(r, &PARTS)), r.exponent)
}

/// The cosine of an angle above 0 and below 1.
fn cosine(r: &Size) -> Size {
    /// 1/30!, 1/28! and so on up to 1/2!.
    const PARTS: [u128; 15] = factorials(2);
    Size::new(taken(r, &PARTS).max(1).wrapping_neg(), 0)
}

/// The `num` nearest to the angle of a point, where that is sure. Neither side is 0, and
/// neither is less than 2^-58 of the other.
pub(in super::super) fn nearest_angle(y: f64, x: f64) -> Option<f64> {
    let size = told(&angle_of(y, x)?)?;
    Some(if y < 0.0 { -size } else { size })
}

/// The size of that angle, or `None` where it is 0.
fn angle_of(y: f64, x: f64) -> Option<Size> {
    let is_steep = y.abs() > x.abs();
    let (least, most) = if is_steep { (x, y) } else { (y, x) };
    let ((n, n_exponent), (d, d_exponent)) = (parts(least), parts(most));
    // Below 2^53 and 2^111.
    let (n, d) = (u128::from(n), u128::from(d) << (d_exponent - n_exponent));
    let near = ((least / most).abs() * 16.0).round() as usize;
    let (above, below) = (16 * n, near as u128 * d);
    let left = atan(above.abs_diff(below), 16 * d + near as u128 * n);
    if near == 0 && !is_steep && x > 0.0 {
        return left;
    }
    let left = left.map_or(0, |left| {
        let down = (128 - PLACES - left.exponent) as u32;
        left.bits.checked_shr(down).unwrap_or(0) as i128
    });
    let mut angle = ATANS[near] + if above < below { -left } else { left };
    if is_steep {
        angle = PI / 2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    Some(Size::new(angle.unsigned_abs(), 128 - PLACES))
}

/// The angle whose tangent is `n / d`, or `None` for 0: `s - s^3/3 + s^5/5` and so on, up to
/// `s^25/25`. The tangent is 1/31 at the most, and both are below 2^116.
fn atan(n: u128, d: u128) -> Option<Size> {
    /// 1/25, 1/23 and so on up to 1/3, all of whose bits are behind the point.
    const PARTS: [u128; 12] = {
        let (mut parts, mut at) = ([0; 12], 0);
        while at < 12 {
            parts[at] = u128::MAX / (25 - 2 * at as u128);
            at += 1;
        }
        parts
    };
    if n == 0 {
        return None;
    }
    let (n_up, d_up) = (n.leading_zeros(), d.leading_zeros());
    let (mut n, d) = (n << n_up, d << d_up);
    let mut exponent = d_up as i32 - n_up as i32;
    if n >= d {
        // The lowest bit is 0, for it was shifted up.
        n >>= 1;
        exponent += 1;
    }
    let s = Size {
        bits: quotient(n, d),
        exponent,
    };
    let square = square(&s);
    let less = |more, part: &u128| part - upper(square, more);
    let more = upper(square, PARTS.iter().fold(0, less));
    Some(Size::new(s.bits - upper(s.bits, more), exponent))
}

#[cfg(test)]
mod tests {
    use super::super::super::{LIMBS, angles as with_limbs, product, times};
    use super::super::tests::off;
    use super::*;

    /// Angles of every size from 2^-27 on, with those next to an eighth of a turn, and the
    /// one that lies nearest to a whole number of quarters.
    fn angles() -> Vec<f64> {
        let mut angles = vec![6381956970095103.0 * 2_f64.powi(797), f64::MAX];
        for exponent in (-27..1024).step_by(9) {
            for part in [1.234_567_890_123, 2.0 - f64::EPSILON] {
                angles.push(part * 2_f64.powi(exponent));
            }
        }
        for eighths in 1..40 {
            let near = f64::from(eighths) * std::f64::consts::FRAC_PI_4;
            angles.extend([near.next_down(), near, near.next_up()]);
        }
        angles
    }

    /// As far off as the text above says, at the most.
    #[test]
    fn a_wave_is_no_further_off_than_is_said() {
        let mut most = 0;
        for x in angles() {
            for ahead in [0, 1] {
                let (below, size) = wave_of(x, ahead).expect("more than 0");
                let (exact_below, exact) = with_limbs::wave_of(x, ahead, LIMBS);
                assert_eq!(below, exact_below, "{x:e} {ahead}");
                most = most.max(off(&size, &exact));
            }
        }
        assert!(most < 1 << 5, "{most}");
    }

    #[test]
    fn an_angle_is_no_further_off_than_is_said() {
        let (mut most, mut most_alone) = (0, 0);
        let mut hold = |y: f64, x: f64| {
            let Some(size) = angle_of(y, x) else {
                panic!("{y:e} {x:e}");
            };
            let off = off(&size, &with_limbs::angle_of(y, x, LIMBS));
            let is_alone = x > 0.0 && (y / x).abs() < 1.0 / 32.0;
            let of = if is_alone { &mut most_alone } else { &mut most };
            *of = off.max(*of);
        };
        for at in (1..=640_u32).step_by(9) {
            let near = f64::from(at) / 640.0;
            for part in [near.next_down(), near, near * 2_f64.powi(-(at as i32 % 58))] {
                for (y, x) in [(part, 1.0), (1.0, part), (part * 7.0, 7.1)] {
                    for (y, x) in [(y, x), (-y, x), (y, -x), (-y, -x)] {
                        if (y / x).abs().min((x / y).abs()) > 2_f64.powi(-58) {
                            hold(y, x);
                        }
                    }
                }
            }
        }
        assert!(most < 1 << 10, "{most}");
        assert!(most_alone < 1 << 3, "{most_alone}");
    }

    /// These lie so near to the middle between two numbers that 128 bits do not tell.
    #[test]
    fn what_is_not_sure_is_left_open() {
        let mut open = [0; 3];
        for odd in (1..400).step_by(2) {
            let half = f64::from(odd) * 2_f64.powi(-79);
            let sides = [
                (half * 6.0).cbrt(),
                (f64::from(odd) * 2_f64.powi(-53)).sqrt(),
            ];
            for (ahead, x) in sides.into_iter().enumerate() {
                open[ahead] += u32::from(nearest_wave(x, ahead as u32).is_none());
            }
            open[2] += u32::from(nearest_angle((half * 3.0).cbrt(), 1.0).is_none());
        }
        assert!(open.iter().all(|open| *open > 0), "{open:?}");
    }

    #[test]
    fn the_tables_are_the_ones_that_are_worked_out() {
        for (at, angle) in ATANS.into_iter().enumerate().skip(1) {
            let exact = with_limbs::angle_of(at as f64, 16.0, LIMBS);
            assert_eq!(rounded(&exact), angle, "{at}");
        }
        let quarter = with_limbs::quarter(LIMBS);
        let mut half = quarter.clone();
        times(&mut half, 2);
        assert_eq!(rounded(&half), PI);
        // The highest bit of a quarter is before the point.
        let behind = u128::from(quarter[LIMBS - 1]) << 64 | u128::from(quarter[LIMBS - 2]);
        assert_eq!(HALF_OF_PI, 1 << 127 | behind >> 1);

        // The two make 1, but for what follows the last limb of the table: less than one of its
        // last places, times a quarter.
        let limbs = TWO_BY_PI.len();
        let two: Vec<u64> = TWO_BY_PI.into_iter().chain([0]).rev().collect();
        let one = product(&two, &with_limbs::quarter(limbs), limbs);
        assert!(one[1] >= u64::MAX - 1, "{one:?}");
        assert!(one[2..limbs].iter().all(|limb| *limb == u64::MAX));
        assert_eq!(one[limbs], 0);
    }

    /// The first 125 places behind the point, to the nearest whole number of the last.
    fn rounded(of: &[u64]) -> i128 {
        let [.., second, first, whole] = of else {
            panic!("three limbs at the least");
        };
        let behind = i128::from(*first) << 61 | i128::from(second >> 3);
        (i128::from(*whole) << PLACES) + behind + i128::from(second >> 2 & 1)
    }
}

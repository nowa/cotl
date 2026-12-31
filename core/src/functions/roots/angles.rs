//! `math.sin`, `math.cos` and `math.atan2`: each gives the `num` that is nearest to the exact
//! result.
//!
//! They are worked out as [`super`] works out a logarithm: with whole numbers, together with
//! how far off a result may be, and again with twice the places where that leaves two `num`s
//! open. [`quick`] tries first with 128 bits. That ends always, for no result but 0 and 1 is
//! a fraction, and only a fraction lies just between two `num`s:
//!
//! - The sine and the cosine of a fraction other than 0 are none.
//! - Neither is the angle of a point whose sides are fractions, other than on the side of
//!   the first quarter: were it one, its tangent would be none.
//!
//! What is next to 0 is told apart without places, as each function says.

use std::f64::consts::{FRAC_PI_2, PI};

use super::powers::{more, scaled};
use super::{Fixed, LIMBS, add, nearest_quotient, odd_powers, off_by, one, over, product, quick};
use super::{parts, take, times, trim};

/// 2 at the power -55. An angle is not told by its places where one side is a smaller part
/// of the other.
const LEAST_PART: f64 = f64::from_bits((1023 - 55) << 52);

/// The `num` nearest to the sine of an angle.
///
/// It is less than the angle by a sixth of its third power. Up to 2^-26 that is less than half
/// of what is between the angle and the `num` below it.
pub(super) fn sin(x: f64) -> f64 {
    const LEAST: f64 = f64::from_bits((1023 - 26) << 52);
    if x.abs() <= LEAST { x } else { wave(x, 0) }
}

/// The `num` nearest to the cosine of an angle.
///
/// It is less than 1 by half of the second power of the angle. Up to 2^-27 that is less than
/// half of what is between 1 and the `num` below it.
pub(super) fn cos(x: f64) -> f64 {
    const LEAST: f64 = f64::from_bits((1023 - 27) << 52);
    if x.abs() <= LEAST { 1.0 } else { wave(x, 1) }
}

/// The `num` nearest to the angle at which a point stands from the origin, from -pi to pi.
///
/// Where the lesser side is less than 2^-55 of the greater, the angle is the quotient of the
/// two, or as near to a half or a quarter of a turn. Half of a turn is further from the middle
/// between two `num`s than that.
pub(super) fn atan2(y: f64, x: f64) -> f64 {
    let is_steep = y.abs() > x.abs();
    let (least, most) = if is_steep { (x, y) } else { (y, x) };
    let size = if most == 0.0 {
        0.0
    } else if (least / most).abs() >= LEAST_PART {
        return quick::angles::nearest_angle(y, x).unwrap_or_else(|| atan2_with(y, x, LIMBS));
    } else if is_steep {
        FRAC_PI_2
    } else if x < 0.0 {
        PI
    } else {
        a_little_less(y.abs(), x)
    };
    if y < 0.0 { -size } else { size }
}

/// The `num` nearest to what is a little less than `y / x`, by less than 2^-110 of it.
///
/// The quotient of two `num`s that is not a `num` is further from one by at least 2^-54 of it,
/// and from the middle between two by 2^-107. It is just the middle only below the normal
/// numbers, which have fewer bits. The processor takes the one whose last bit is 0 there, and
/// the lower one is right.
fn a_little_less(y: f64, x: f64) -> f64 {
    let quotient = y / x;
    if quotient == 0.0 || quotient > f64::MIN_POSITIVE {
        return quotient;
    }
    // In halves of the least number: `y / x` is `y_part * 2^up / x_part`. The quotient is below
    // 2^53 of those, and `x` has all of its bits, since `y` is not 0.
    let ((y_part, y_exponent), (x_part, x_exponent)) = (parts(y), parts(x));
    let (up, bits) = (y_exponent - x_exponent + 1075, quotient.to_bits());
    let is_middle =
        up >= 0 && u128::from(y_part) << up == u128::from(2 * bits - 1) * u128::from(x_part);
    f64::from_bits(bits - u64::from(is_middle))
}

/// The `num` nearest to the sine of an angle of 2^-27 or more to either side of 0, or to that
/// of the angle one quarter ahead of it, which is its cosine.
fn wave(x: f64, ahead: u32) -> f64 {
    quick::angles::nearest_wave(x, ahead).unwrap_or_else(|| wave_with(x, ahead, LIMBS))
}

/// [`wave`] without the quick way, tried with so many limbs first: 3 or more.
fn wave_with(x: f64, ahead: u32, limbs: usize) -> f64 {
    more(limbs, |limbs| {
        let (below, size) = wave_of(x, ahead, limbs);
        let size = told(size, limbs)?;
        Some(if below { -size } else { size })
    })
}

/// What [`wave`] is with so many limbs: whether it is below 0, and its size.
pub(super) fn wave_of(x: f64, ahead: u32, limbs: usize) -> (bool, Fixed) {
    let (quarters, before, r) = quarters(x.abs(), limbs);
    let quarters = quarters.wrapping_add(ahead);
    let is_sine = quarters & 1 == 0;
    let turned = ahead == 0 && x < 0.0;
    let below = turned ^ (quarters & 2 != 0) ^ (is_sine && before);
    let first = if is_sine { r.clone() } else { one(limbs) };
    let size = factorials(first, 1 + u64::from(is_sine), &r, limbs);
    (below, size)
}

/// How many quarters of a turn are nearest to an angle above 0, but for whole fours, whether
/// the angle is before those, and by how much.
///
/// The angle is halved until it is below 1, and doubled as often again, while each quarter is
/// taken away. What the quarter is off by is doubled too, up to 1,024 times. So there are 17
/// limbs more, of which 63 bits are left for that of the quarter itself.
fn quarters(x: f64, limbs: usize) -> (u32, bool, Fixed) {
    const MORE: usize = 17;
    let limbs = limbs + MORE;
    let quarter = quarter(limbs);
    let less = |a: &Fixed, b: &Fixed| a.iter().rev().lt(b.iter().rev());
    let (part, exponent) = parts(x);
    let first = exponent.min(-53);
    let mut left = scaled(one(limbs), part, first).expect("a number below 1");
    let mut quarters = 0_u32;
    for _ in first..exponent {
        times(&mut left, 2);
        quarters = quarters.wrapping_mul(2);
        if !less(&left, &quarter) {
            take(&mut left, &quarter);
            quarters += 1;
        }
    }
    let mut rest = quarter;
    take(&mut rest, &left);
    let before = less(&rest, &left);
    if before {
        left = rest;
        quarters += 1;
    }
    left.drain(..MORE);
    (quarters, before, left)
}

/// A quarter of a turn, which is half of pi: `8 * atan(1/5) - 2 * atan(1/239)`.
pub(super) fn quarter(limbs: usize) -> Fixed {
    let (mut quarter, mut less) = (atan(1, 5, 0, limbs), atan(1, 239, 0, limbs));
    times(&mut quarter, 8);
    times(&mut less, 2);
    take(&mut quarter, &less);
    quarter
}

/// The first part, and what follows it in the sum of a sine or of a cosine: each is the one
/// before times the square of `r`, divided by the next two whole numbers, and with the other
/// sign. The first is `r`, and the next number is 2, or it is 1, and the next number is 1.
fn factorials(first: Fixed, number: u64, r: &Fixed, limbs: usize) -> Fixed {
    let square = product(r, r, limbs);
    let (mut sum, mut step) = (first.clone(), first);
    for (at, number) in (number..).step_by(2).enumerate() {
        step = product(&step, &square, limbs);
        over(&mut step, number * (number + 1));
        trim(&mut step);
        if step.is_empty() {
            break;
        }
        if at % 2 == 0 {
            take(&mut sum, &step);
        } else {
            add(&mut sum, &step);
        }
    }
    sum
}

/// [`atan2`] without the quick way, tried with so many limbs first: 3 or more. Neither side
/// is less than [`LEAST_PART`] of the other.
fn atan2_with(y: f64, x: f64, limbs: usize) -> f64 {
    let size = more(limbs, |limbs| told(angle_of(y, x, limbs), limbs));
    if y < 0.0 { -size } else { size }
}

/// The size of the angle of a point, with so many limbs.
pub(super) fn angle_of(y: f64, x: f64, limbs: usize) -> Fixed {
    let is_steep = y.abs() > x.abs();
    let (least, most) = if is_steep { (x, y) } else { (y, x) };
    let ((n, n_exponent), (d, d_exponent)) = (parts(least), parts(most));
    let down = (d_exponent - n_exponent) as u32;
    // From one side of the first eighth of a turn, or from the other: how many eighths are
    // near, whether the angle is before those, and the tangent of what is between.
    let is_near_0 = (least / most).abs() <= 0.5;
    let (mut eighths, mut before) = if is_near_0 { (0, false) } else { (1, true) };
    let (n, d, down) = match is_near_0 {
        true => (n, d, down),
        // The lesser side is more than half of the greater, so this shifts by 53 at the most
        // where that has no more than one bit.
        false => ((d << down) - n, (d << down) + n, 0),
    };
    if is_steep {
        (eighths, before) = (2 - eighths, !before);
    }
    if x < 0.0 {
        (eighths, before) = (4 - eighths, !before);
    }
    let r = atan(n, d, down, limbs);
    let mut angle = quarter(limbs);
    times(&mut angle, eighths);
    over(&mut angle, 2);
    if before {
        take(&mut angle, &r);
    } else {
        add(&mut angle, &r);
    }
    angle
}

/// The angle whose tangent is `n / d / 2^down`, which is 1/2 at the most.
fn atan(n: u64, d: u64, down: u32, limbs: usize) -> Fixed {
    let mut tangent = one(limbs);
    times(&mut tangent, n);
    over(&mut tangent, d);
    over(&mut tangent, 1 << down);
    odd_powers(tangent, limbs, true)
}

/// The `num` nearest to a number that is off by no more than [`off_by`] says, where the
/// places that are left tell it.
fn told(size: Fixed, limbs: usize) -> Option<f64> {
    let highest = size.iter().rposition(|limb| *limb != 0)?;
    let held = 64 * highest + size[highest].ilog2() as usize + 1;
    let sure = held.min(64 * limbs).checked_sub(off_by(limbs) + 2)?;
    // What is not sure of them is not looked at.
    (sure > 56).then(|| nearest_quotient(size, one(limbs), sure))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    /// What the reference data has: the function, its two numbers, and the nearest `num`.
    fn cases() -> Vec<(&'static str, f64, f64, f64)> {
        let mut cases = Vec::new();
        for line in include_str!("../../../tests/angles.jsonl").lines() {
            let case = Json::read(line).expect(line);
            let of = |name: &str| match case.get(name) {
                Some(Json::Text(bits)) => {
                    Some(f64::from_bits(u64::from_str_radix(bits, 16).expect(line)))
                }
                _ => None,
            };
            let x = of("x").expect(line);
            for name in ["sin", "cos", "atan2"] {
                if let Some(nearest) = of(name) {
                    cases.push((name, of("y").unwrap_or(0.0), x, nearest));
                }
            }
        }
        cases
    }

    /// Held against another program, which worked them out to 130 digits in tens
    /// (`tests/angles.py`): angles and points of every size, those next to where another way
    /// is taken, and the numbers that lie nearest to a whole number of quarters of a turn.
    #[test]
    fn what_is_given_is_the_num_that_is_nearest() {
        let cases = cases();
        for (name, y, x, nearest) in &cases {
            let given = match *name {
                "sin" => sin(*x),
                "cos" => cos(*x),
                _ => atan2(*y, *x),
            };
            // There is one 0.
            let bits = (given + 0.0).to_bits();
            assert_eq!(bits, nearest.to_bits(), "{name} {y:e} {x:e}");
        }
        assert_eq!(cases.len(), 3748);
    }

    /// The same without the quick way. With fewer places it takes more rounds, and the same
    /// number comes out.
    #[test]
    fn the_places_that_are_tried_first_do_not_change_what_is_given() {
        for (at, (name, y, x, nearest)) in cases().into_iter().enumerate() {
            let limbs = [LIMBS, 3, 4, 7][at % 4];
            let given = match name {
                "sin" if x.abs() > 1e-7 => wave_with(x, 0, limbs),
                "cos" if x.abs() > 1e-7 => wave_with(x, 1, limbs),
                "atan2" if (y / x).abs() > 1e-16 && (x / y).abs() > 1e-16 => {
                    atan2_with(y, x, limbs)
                }
                _ => continue,
            };
            assert_eq!(given.to_bits(), nearest.to_bits(), "{name} {y:e} {x:e}");
        }
    }
}
